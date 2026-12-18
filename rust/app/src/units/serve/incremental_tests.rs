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
    fs::create_dir_all(overrides.join("styles")).unwrap();
    fs::create_dir(&content).unwrap();
    fs::create_dir(&output).unwrap();
    let config = root.join("quartz.config.yaml");
    let raw = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/site/quartz.config.yaml"),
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
        overrides.join("styles/custom.scss"),
        "article { color: blue; }",
    )
    .unwrap();
    let (parsed, transformed, _) = check();
    assert_eq!((parsed, transformed), (0, 0));
    for (path, text) in [
        ("assets/scripts/custom.js", "window.testMarker = 1"),
        ("components/graph/extra.scss", ".graph { color: blue; }"),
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
