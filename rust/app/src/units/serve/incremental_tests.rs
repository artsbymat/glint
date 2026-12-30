use super::{tests::Temp, *};
use crate::units::pipeline_emit::{
    OgCache, Preview, ProjectSpec, build_project_end_to_end, build_with_phases,
};

#[test]
fn incremental_matches_clean_build() {
    let temp = Temp::new("incremental");
    let root = &temp.0;
    let content = root.join("content");
    let output = root.join("live");
    let stage = root.join("stage");
    let clean = root.join("clean");
    let overrides = root.join("overrides");
    fs::create_dir_all(root.join("assets/styles")).unwrap();
    fs::create_dir(&content).unwrap();
    fs::create_dir(&output).unwrap();
    let config = root.join("glint.config.yaml");
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/site/glint.config.yaml"),
    )
    .unwrap();
    let mut cfg: serde_json::Value = serde_yaml::from_str(&raw).unwrap();
    for entry in cfg["plugins"].as_array_mut().unwrap() {
        if entry["source"] == "@quartz-community/explicit-publish" {
            entry["enabled"] = true.into();
        }
    }
    fs::write(&config, serde_yaml::to_string(&cfg).unwrap()).unwrap();
    let note = |name: &str, props: &str, body: &str| {
        fs::write(
            content.join(name),
            format!(
                "---\npublish: true\ndate: 2025-01-01\nmodified: 2025-01-01\n{props}\n---\n{body}"
            ),
        )
        .unwrap();
    };
    fs::create_dir(content.join("tags")).unwrap();
    note("tags/example.md", "title: Example", "Tag introduction");
    note("A.md", "title: Alpha", "First");
    note("B.md", "title: Bravo", "[[A]]");
    note("C.md", "title: Other", "No links");
    let spec = ProjectSpec {
        base_url_override: None,
        preview_base_path: None,
        jobs: Some(2),
        no_og: false,
        check_links: false,
        fixed_now_ms: Some(1_797_118_715_803),
        config_path: config.clone(),
        content_dir: content.clone(),
        overrides_dir: Some(overrides.clone()),
        pack_dir: None,
        static_dir: None,
        icon_path: None,
        pele_dir: None,
        repo_root: None,
    };
    let site = RwLock::new(Site {
        root: output.clone(),
        files: HashSet::new(),
        prefix: String::new(),
    });
    let mut session = Preview::new(&output);
    let mut og = OgCache::new(&output);
    let mut watcher = snapshot(&config, Some(&overrides), &content).unwrap();
    let mut step = 0;
    let mut check = || {
        let changes = watcher.poll(&config, Some(&overrides), &content).unwrap();
        assert!(step == 0 || changes.any());
        step += 1;
        session.begin(changes);
        build_with_phases(
            &spec,
            &stage,
            None,
            &|_| {},
            Some(&mut og),
            Some(&mut session),
        )
        .unwrap();
        publish(&site, &stage, None, std::mem::take(&mut session.keep)).unwrap();
        build_project_end_to_end(&spec, &clean, None).unwrap();
        let files = |dir: &Path| {
            let mut f = HashSet::new();
            collect(dir, Path::new(""), &mut f).unwrap();
            f
        };
        let actual = files(&output);
        assert!(actual == files(&clean));
        for path in actual {
            assert!(
                fs::read(output.join(&path)).unwrap() == fs::read(clean.join(&path)).unwrap(),
                "step {step}: {path:?}"
            );
        }
        (session.parsed, session.transformed, session.rendered)
    };
    check();
    let unchanged = || {
        output
            .join("c.html")
            .metadata()
            .unwrap()
            .modified()
            .unwrap()
    };
    let before = unchanged();
    note("A.md", "title: Alpha", "An ordinary edit");
    assert_eq!(check(), (1, 1, 1));
    assert_eq!(before, unchanged());
    note("A.md", "title: Alpha", "A new link to [[B]]");
    check();
    note(
        "A.md",
        "title: Renamed\naliases: [Alias]\ntags: [example]",
        "A changed link to [[B]]",
    );
    check();
    note("tags/example.md", "title: Example", "Updated introduction");
    check();
    assert!(
        fs::read_to_string(output.join("tags/index.html"))
            .unwrap()
            .contains("Updated introduction")
    );
    let has_crumbs = || {
        fs::read_to_string(output.join("tags/index.html"))
            .unwrap()
            .contains("breadcrumb-container")
    };
    assert!(has_crumbs());
    fs::remove_file(content.join("tags/example.md")).unwrap();
    check();
    assert!(!has_crumbs());
    note("B.md", "title: Bravo", "[[Alias]] and ![[A]]");
    check();
    note("A.md", "title: Changed\npermalink: new-path", "More words");
    check();
    fs::write(content.join("A.md"), "---\npublish: false\n---\nPrivate").unwrap();
    check();
    fs::write(
        root.join("assets/styles/custom.css"),
        "article { color: blue; }",
    )
    .unwrap();
    let (parsed, transformed, _) = check();
    assert_eq!((parsed, transformed), (0, 0));
    for (path, text) in [
        ("assets/scripts/custom.js", "window.testMarker = 1"),
        ("components/graph/style.css", ".graph { color: blue; }"),
        ("static/robots.txt", "User-agent: *"),
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let (parsed, transformed, _) = check();
    assert_eq!((parsed, transformed), (0, 0));
    fs::write(
        root.join("assets/scripts/custom.js"),
        "window.testMarker = 123",
    )
    .unwrap();
    let (parsed, transformed, _) = check();
    assert_eq!((parsed, transformed), (0, 0));
    fs::create_dir(content.join("folder")).unwrap();
    note("folder/tagged.md", "title: Example\ntags: [a/b]", "test");
    check();
    note("folder/tagged.md", "title: Example\ntags: [a/b]", "updated");
    assert_eq!(check(), (1, 1, 1));
    note("folder/tagged.md", "title: Example 2\ntags: [c]", "updated");
    check();
    note("folder/source.md", "title: Source", "[[Choice]]");
    note("tags/Choice.md", "title: Far", "Far");
    let target = |slug: &str| {
        let html = fs::read_to_string(output.join("folder/source.html")).unwrap();
        assert!(html.contains(&format!(r#"data-slug="{slug}""#)));
    };
    check();
    target("tags/choice");
    note("folder/Choice.md", "title: Near", "Near");
    check();
    target("folder/choice");
    fs::rename(
        content.join("folder/Choice.md"),
        content.join("folder/Other.md"),
    )
    .unwrap();
    check();
    target("tags/choice");
    note("Choice.md", "title: Root", "Root");
    check();
    target("choice");
    fs::remove_file(content.join("Choice.md")).unwrap();
    check();
    target("tags/choice");
    note("D.md", "title: New", "[[C]]");
    check();
    fs::rename(content.join("D.md"), content.join("E.md")).unwrap();
    check();
    note("E.md", "title: Nest", "![[B]]");
    check();
    note("B.md", "title: Bravo", "![[C]]");
    check();
    note("E.md", "title: Nest", "Edit ![[B]]");
    check();
    note("C.md", "title: Other", "Updated inner");
    check();
    fs::remove_file(content.join("B.md")).unwrap();
    check();
    fs::write(content.join("asset.txt"), "asset").unwrap();
    check();
    fs::remove_file(content.join("asset.txt")).unwrap();
    check();
    fs::write(&config, format!("{raw}\n# config refresh\n")).unwrap();
    assert!(check().0 > 1);

    let sheet = content.join("Sheet.base");
    let board = content.join("Board.canvas");
    fs::write(&sheet, "views: [{type: table}, {type: list}]").unwrap();
    fs::write(&board, r#"{"nodes":[{"id":"a","type":"file","file":"C.md","x":0,"y":0,"width":240,"height":120}]}"#).unwrap();
    note(
        "Host.md",
        "title: Host",
        "![[Sheet.base]]\n\n![[Board.canvas]]\n\n![[Board.canvas]]",
    );
    check();
    let host = || fs::read_to_string(output.join("host.html")).unwrap();
    assert!(host().contains("bases-table"));
    note(
        "C.md",
        "title: Revised\ntags: [selected]",
        "## Target\n\nUpdated canvas text",
    );
    check();
    assert_eq!(host().matches("Updated canvas text").count(), 2);
    fs::write(
        &sheet,
        r#"filters:
  and: ['file.hasTag("selected")']
views:
  - type: table
    order: [file.name]
    sort: [{property: file.name, direction: DESC}]"#,
    )
    .unwrap();
    check();
    let html = host();
    let rows = html
        .split_once("<tbody>")
        .unwrap()
        .1
        .split_once("</tbody>")
        .unwrap()
        .0;
    assert_eq!(rows.matches("<tr").count(), 1);
    assert!(rows.contains(r#"data-slug="c""#));
    fs::write(&board, r#"{"nodes":[]}"#).unwrap();
    check();
    assert!(!host().contains("Updated canvas text"));

    // A manifest edit affects both rendered widgets and browser modules.
    let plugin = root.join("plugins/banner");
    fs::create_dir_all(&plugin).unwrap();
    fs::write(
        plugin.join("widget.html"),
        "<aside>{{options.message}}</aside>",
    )
    .unwrap();
    fs::write(
        plugin.join("script.js"),
        "window.banner = pluginOptions.message;",
    )
    .unwrap();
    fs::write(
        &config,
        format!("{raw}\n  - source: ./plugins/banner\n    enabled: true\n"),
    )
    .unwrap();
    for message in ["Original banner", "Edited banner text"] {
        fs::write(plugin.join("plugin.yaml"), format!(
            "name: banner\noptions: {{message: {message}}}\nassets: {{scripts: [script.js]}}\nwidget:\n  template: widget.html\n  layout: {{position: left, priority: 10}}\n"
        )).unwrap();
        check();
        assert!(host().contains(message));
    }

    // Compare with the prior publication because encryption uses fresh salts.
    note(
        "locked.md",
        "title: Locked\npassword: 1234",
        "SensitiveContent",
    );
    let mut rebuild = || {
        session.begin(watcher.poll(&config, Some(&overrides), &content).unwrap());
        build_with_phases(
            &spec,
            &stage,
            None,
            &|_| {},
            Some(&mut og),
            Some(&mut session),
        )
        .unwrap();
        publish(&site, &stage, None, std::mem::take(&mut session.keep)).unwrap();
        let html = fs::read_to_string(output.join("locked.html")).unwrap();
        assert!(html.contains("data-encrypted") && !html.contains("SensitiveContent"));
        (
            html,
            fs::read(output.join("static/encryptedContentIndex.json")).unwrap(),
        )
    };
    let locked = rebuild();
    note("C.md", "title: Other", "Another edit");
    assert!(locked == rebuild());
}

#[test]
fn optional_webp_assets_publish_and_refresh() {
    let temp = Temp::new("webp-assets");
    let content = temp.0.join("content");
    let output = temp.0.join("public");
    let stage = temp.0.join("stage");
    fs::create_dir(&content).unwrap();
    fs::create_dir(&output).unwrap();
    let config = temp.0.join("glint.config.yaml");
    let configure = |setting: &str| {
        fs::write(
            &config,
            format!("configuration:\n  baseUrl: example.test/blog\n  ignorePatterns: []\n{setting}plugins: {{}}\n"),
        )
        .unwrap();
    };
    let source = "![Photo](photo.jpg)\n\n![[image.png|120]]\n\n<img src=\"./image.png\" alt=\"Raw HTML\">\n\n![Corrupt](broken.png)\n\n![Already small](small.jpg)";
    fs::write(content.join("index.md"), source).unwrap();
    let photo = content.join("photo.jpg");
    image::RgbImage::from_pixel(256, 256, image::Rgb([20, 100, 180]))
        .save(&photo)
        .unwrap();
    let png = content.join("image.png");
    let write_png = |color| {
        image::RgbaImage::from_pixel(256, 256, image::Rgba(color))
            .save(&png)
            .unwrap();
    };
    write_png([120, 60, 32, 127]);
    fs::write(content.join("broken.png"), b"synthetic corrupt image").unwrap();
    let small = image::RgbImage::from_fn(128, 128, |x, y| {
        let level = ((x.wrapping_mul(41) ^ y.wrapping_mul(73)) % 256) as u8;
        image::Rgb([level; 3])
    });
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        fs::File::create(content.join("small.jpg")).unwrap(),
        1,
    )
    .encode_image(&small)
    .unwrap();
    configure("");
    let spec = ProjectSpec {
        base_url_override: None,
        preview_base_path: None,
        jobs: Some(1),
        no_og: true,
        check_links: false,
        fixed_now_ms: Some(1_797_118_715_803),
        config_path: config.clone(),
        content_dir: content.clone(),
        overrides_dir: None,
        pack_dir: None,
        static_dir: None,
        icon_path: None,
        pele_dir: None,
        repo_root: None,
    };
    let site = RwLock::new(Site {
        root: output.clone(),
        files: HashSet::new(),
        prefix: String::new(),
    });
    let mut preview = Preview::new(&output);
    let mut watcher = snapshot(&config, None, &content).unwrap();
    let mut rebuild = || {
        preview.begin(watcher.poll(&config, None, &content).unwrap());
        build_with_phases(&spec, &stage, None, &|_| {}, None, Some(&mut preview)).unwrap();
        let retained = std::mem::take(&mut preview.keep);
        publish(&site, &stage, None, retained.clone()).unwrap();
        (
            fs::read_to_string(output.join("index.html")).unwrap(),
            retained,
        )
    };

    let (html, _) = rebuild();
    assert!(html.contains("src=\"./photo.jpg\""));
    assert!(!output.join("photo.jpg.webp").exists());

    configure("  assets: {webp: true}\n");
    let (html, _) = rebuild();
    assert!(html.contains("src=\"./photo.jpg.webp\""), "{html}");
    assert!(html.contains("src=\"./image.png.webp\""), "{html}");
    assert!(html.contains("src=\"./image.png\" alt=\"Raw HTML\""));
    assert!(html.contains("src=\"./broken.png\""));
    assert!(!output.join("broken.png.webp").exists());
    assert!(html.contains("src=\"./small.jpg\""));
    assert!(!output.join("small.jpg.webp").exists());
    for (path, file) in [(&photo, "photo.jpg"), (&png, "image.png")] {
        assert_eq!(
            fs::read(path).unwrap(),
            fs::read(output.join(file)).unwrap()
        );
        assert!(
            fs::metadata(output.join(format!("{file}.webp")))
                .unwrap()
                .len()
                < fs::metadata(path).unwrap().len()
        );
    }
    let derivative = output.join("image.png.webp");
    let pixels = image::open(&derivative).unwrap().into_rgba8();
    assert_eq!(pixels.get_pixel(0, 0).0, [120, 60, 32, 127]);

    fs::write(content.join("image.png.webp"), b"existing asset").unwrap();
    let (html, retained) = rebuild();
    assert!(retained.contains(Path::new("photo.jpg.webp")));
    assert!(html.contains("src=\"./image.png-2.webp\""));
    assert_eq!(fs::read(&derivative).unwrap(), b"existing asset");
    let renamed = output.join("image.png-2.webp");
    assert_eq!(image::open(&renamed).unwrap().into_rgba8(), pixels);

    write_png([17, 30, 89, 141]);
    let (_, retained) = rebuild();
    assert!(retained.contains(Path::new("photo.jpg.webp")));
    assert_eq!(
        image::open(&renamed)
            .unwrap()
            .into_rgba8()
            .get_pixel(0, 0)
            .0,
        [17, 30, 89, 141]
    );
    fs::remove_file(png).unwrap();
    let (html, _) = rebuild();
    assert!(!html.contains("image.png-2.webp"));
    assert!(!renamed.exists());

    configure("  assets: {webp: false}\n");
    let (html, _) = rebuild();
    assert!(html.contains("src=\"./photo.jpg\""));
    assert!(!output.join("photo.jpg.webp").exists());
    assert_eq!(
        fs::read_to_string(content.join("index.md")).unwrap(),
        source
    );
}
