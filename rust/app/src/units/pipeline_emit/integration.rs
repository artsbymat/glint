use super::super::assets::emit_component_resources;
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::aead;
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("quartz-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("content")).unwrap();
        Self(dir)
    }
    fn build(&self, repo: &Path) -> PathBuf {
        let out = self.0.join("public");
        build_site_end_to_end(repo, &self.0.join("content"), &out, None).unwrap();
        out
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn inline_tags_link_to_their_generated_pages() {
    let temp = Temp::new("inline-tags");
    let content = temp.0.join("content");
    fs::create_dir(content.join("notes")).unwrap();
    fs::write(
        content.join("notes/post.md"),
        "---\ntags: [frontmatter]\npublish: true\n---\n\nSee #topic and #topic/detail. Ignore `#code`.\n",
    )
    .unwrap();
    fs::write(
        content.join("unlisted.md"),
        "---\nunlisted: true\npublish: true\n---\n\nSee #frontmatter and #unlisted-only.\n",
    )
    .unwrap();
    let mut spec = fixture_spec(&repo(), &content);
    spec.no_og = true;
    let output = temp.0.join("public");
    build_project_end_to_end(&spec, &output, None).unwrap();

    let post = fs::read_to_string(output.join("notes/post.html")).unwrap();
    let body = post.split_once("markdown-preview-view").unwrap().1;
    for (tag, path) in [
        ("topic", "tags/topic/index.html"),
        ("topic/detail", "tags/topic/detail.html"),
    ] {
        assert!(body.contains(&format!("href=\"../tags/{tag}\"")), "{tag}");
        let listing = fs::read_to_string(output.join(path)).unwrap();
        assert!(listing.contains("notes/post"), "{path}");
    }
    assert!(!output.join("tags/code.html").exists());
    assert!(!output.join("tags/unlisted-only.html").exists());
    let unlisted = fs::read_to_string(output.join("unlisted.html")).unwrap();
    assert!(unlisted.contains("href=\"./tags/frontmatter\""));
    assert!(!unlisted.contains("href=\"./tags/unlisted-only\""));

    let mut config: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    for plugin in config["plugins"].as_array_mut().unwrap() {
        if plugin["source"] == "@quartz-community/tag-page" {
            plugin["enabled"] = false.into();
        }
    }
    spec.config_path = temp.0.join("glint.config.yaml");
    fs::write(&spec.config_path, serde_yaml::to_string(&config).unwrap()).unwrap();
    let disabled = temp.0.join("disabled");
    build_project_end_to_end(&spec, &disabled, None).unwrap();
    let post = fs::read_to_string(disabled.join("notes/post.html")).unwrap();
    assert!(post.contains(r#"<span class="tag-link tag">topic</span>"#));
    assert!(!disabled.join("tags/topic/index.html").exists());
}

#[test]
fn listing_pages_keep_their_authored_table_of_contents() {
    let temp = Temp::new("listing-toc");
    let repo = repo();
    let mut spec = fixture_spec(&repo, &repo.join("fixtures/listing-toc"));
    spec.no_og = true;
    spec.config_path = temp.0.join("glint.config.yaml");
    let mut config: Value =
        serde_yaml::from_str(&fs::read_to_string(repo.join("docs/glint.config.yaml")).unwrap())
            .unwrap();
    fs::write(&spec.config_path, serde_yaml::to_string(&config).unwrap()).unwrap();

    let out = temp.0.join("public");
    build_project_end_to_end(&spec, &out, None).unwrap();
    let examples = [
        ("guide/index.html", ["install", "configure"]),
        ("tags/topic.html", ["overview", "examples"]),
    ];
    for (page, anchors) in examples {
        let html = fs::read_to_string(out.join(page)).unwrap();
        let (_, toc) = html.split_once("id=\"toc-list-0\"").unwrap();
        let (toc, _) = toc.split_once("</ul>").unwrap();
        for anchor in anchors {
            assert!(toc.contains(&format!("href=\"#{anchor}\"")), "{page}");
            assert!(html.contains(&format!("id=\"{anchor}\"")), "{page}");
        }
        assert!(html.contains("page-listing"), "{page}");
        for plugin in ["graph", "backlinks", "reader-mode"] {
            assert!(
                !html.contains(&format!("data-glint-plugin=\"{plugin}\"")),
                "{page}"
            );
        }
    }
    let generated = fs::read_to_string(out.join("tags/generated.html")).unwrap();
    assert!(!generated.contains("toc-list-0"));

    config["layout"]["byPageType"] = json!({
        "folder": { "positions": { "right": [] } },
        "tag": { "exclude": ["table-of-contents"] }
    });
    fs::write(&spec.config_path, serde_yaml::to_string(&config).unwrap()).unwrap();
    build_project_end_to_end(&spec, &out, None).unwrap();
    for (page, _) in examples {
        let html = fs::read_to_string(out.join(page)).unwrap();
        assert!(!html.contains("toc-list-0"), "{page}");
        assert!(html.contains("page-listing"), "{page}");
    }
}

#[test]
fn docs_pages() {
    let temp = Temp::new("docs-pages");
    let content = temp.0.join("content");
    for name in ["Canvas.canvas", "Base.base"] {
        fs::copy(
            repo().join("fixtures/site/content").join(name),
            content.join(name),
        )
        .unwrap();
        fs::copy(content.join(name), content.join(format!("Hidden{name}"))).unwrap();
    }
    fs::write(
        content.join("index.md"),
        "---\ntitle: Example\npublish: true\n---\n[[Canvas.canvas]]\n\n![[Base.base]]",
    )
    .unwrap();
    fs::create_dir_all(content.join("features")).unwrap();
    fs::write(
        content.join("features/Canvas.md"),
        "---\ntitle: Canvas Support\npublish: true\n---\n![[Canvas.canvas]]",
    )
    .unwrap();
    fs::write(
        content.join("draft.md"),
        "---\npublish: true\ndraft: true\n---\n[[HiddenCanvas.canvas]] [[HiddenBase.base]]",
    )
    .unwrap();
    fs::create_dir(content.join("tags")).unwrap();
    fs::write(
        content.join("tags/component.md"),
        "---\ntitle: Components\npublish: true\n---\nComponents",
    )
    .unwrap();
    let out = temp.0.join("public");
    build_project_end_to_end(&publication_spec(&repo(), &temp.0, true), &out, None).unwrap();
    let tag = fs::read_to_string(out.join("tags/component.html")).unwrap();
    assert!(tag.contains(r#"<a href="../tags/">tags</a>"#));
    let index = fs::read_to_string(out.join("static/contentIndex.json")).unwrap();
    let sitemap = fs::read_to_string(out.join("sitemap.xml")).unwrap();
    let mut full: Value = serde_json::from_str(&index).unwrap();
    for entry in full.as_object_mut().unwrap().values_mut() {
        assert!(entry.as_object_mut().unwrap().remove("content").is_some());
    }
    let pages = fs::read(out.join("static/pageIndex.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&pages).unwrap(), full);
    for slug in ["canvas.canvas", "base.base"] {
        assert!(out.join(format!("{slug}.html")).exists(), "{slug}");
        assert!(!out.join(format!("hidden{slug}.html")).exists());
        assert!(index.contains(slug) && sitemap.contains(slug));
    }
    let canvas = fs::read_to_string(out.join("canvas.canvas.html")).unwrap();
    assert!(
        canvas.contains("canvas-frame")
            && canvas.contains("canvas-node-text")
            && canvas.contains("<p>")
    );
    assert!(canvas.contains("id=\"node-title--start\""));
    let data: Value = serde_json::from_str(&index).unwrap();
    assert!(
        !data["index"]["links"]
            .as_array()
            .unwrap()
            .contains(&json!("base.base"))
    );
    assert_eq!(canvas.matches("data-edge-id=").count(), 9);
    assert!(canvas.contains("<path d=\"M ") && canvas.contains(" C "));
    let base = fs::read_to_string(out.join("base.base.html")).unwrap();
    assert!(
        base.contains("All Notes")
            && base.contains("<table")
            && base.contains("bases-view-container")
    );
    let embedded_canvas = fs::read_to_string(out.join("features/canvas.html")).unwrap();
    assert!(embedded_canvas.contains(r#"<article class="canvas-page" data-glint-plugin="canvas-page" data-glint-component="CanvasPage">"#));
    let arrows = embedded_canvas.split(r#" marker-end="url(#"#).skip(1);
    assert_eq!(arrows.clone().count(), 9);
    for arrow in arrows {
        let id = arrow.split_once(')').unwrap().0;
        assert!(embedded_canvas.contains(&format!(r#"<marker id="{id}""#)));
    }
    assert!(embedded_canvas.contains("href=\"#canvas-canvas--node-title--start\""));
    assert!(embedded_canvas.contains(r#"<div class="canvas-container""#));
    assert!(embedded_canvas.contains(r#"href="../canvas.canvas""#));
    assert!(!embedded_canvas.contains("transclude-inner"));
    assert_eq!(
        fs::read_to_string(out.join("static/encryptedContentIndex.json")).unwrap(),
        r#"{"version":1,"entries":[]}"#
    );
}

fn decrypt(data: &str, pw: &str, rounds: u32) -> Option<String> {
    let bytes = STANDARD.decode(data).ok()?;
    let key = call_json(publish(
        json!(["key",{"salt":hex::encode(&bytes[..16]),"password":pw,"rounds":rounds}]).to_string(),
    ))
    .ok()?;
    let key = aead::UnboundKey::new(&aead::AES_256_GCM, &hex::decode(key.as_str()?).ok()?).ok()?;
    let mut body = [&bytes[44..], &bytes[28..44]].concat();
    let plain = aead::LessSafeKey::new(key)
        .open_in_place(
            aead::Nonce::assume_unique_for_key(bytes[16..28].try_into().ok()?),
            aead::Aad::empty(),
            &mut body,
        )
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

#[test]
fn listed_encrypted() {
    let temp = Temp::new("listed-encrypted");
    fs::create_dir(temp.0.join("content/secure")).unwrap();
    fs::write(
        temp.0.join("content/secure/file.md"),
        "---\npublish: true\npassword: 1234\ntitle: Locked\n---\n# SecretHeading\nSensitiveContent",
    )
    .unwrap();
    fs::write(
        temp.0.join("content/index.md"),
        "---\npublish: true\n---\n![[Locked]]",
    )
    .unwrap();
    let out = temp.build(&repo());
    let owner = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        owner.contains(r#"href="./secure/file" class="internal internal-link transclude-src""#)
    );
    assert_eq!(owner.matches(r#"class="encrypted-page""#).count(), 1);
    assert!(!owner.contains("encrypted-page popover-hint"));
    let payload = extract_attr(&owner, "data-encrypted").unwrap();
    assert!(decrypt(&payload, "wrong", 600000).is_none());
    assert!(
        decrypt(&payload, "1234", 600000)
            .unwrap()
            .contains("SensitiveContent")
    );
    assert!(!owner.contains("SensitiveContent") && !owner.contains("SecretHeading"));
    let html = fs::read_to_string(out.join("secure/file.html")).unwrap();
    assert!(!html.contains("SensitiveContent") && !html.contains("SecretHeading"));
    // Search clones every .popover-hint subtree, including nested matches.
    let article = html
        .split_once("<article")
        .unwrap()
        .1
        .split_once("</article>")
        .unwrap()
        .0;
    assert_eq!(article.matches("popover-hint").count(), 1);
    assert!(html.contains(r#"class="encrypted-page popover-hint""#));
    let data = extract_attr(&html, "data-encrypted").unwrap();
    assert!(
        decrypt(&data, "1234", 600000)
            .unwrap()
            .contains("SensitiveContent")
    );
    let index = fs::read_to_string(out.join("static/contentIndex.json")).unwrap();
    assert!(index.contains("Locked") && !index.contains("SensitiveContent"));
    assert_eq!(
        fs::read_to_string(out.join("static/encryptedContentIndex.json")).unwrap(),
        r#"{"version":1,"entries":[]}"#
    );
}

#[cfg(unix)]
#[test]
fn shadow_index() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new("encrypted-pages");
    let fixture = "fixtures/site";
    let root = &temp.0;
    fs::create_dir_all(root.join(fixture)).unwrap();
    fs::create_dir_all(root.join("rust/app")).unwrap();
    for rel in ["rust/app/baseline"] {
        symlink(repo().join(rel), root.join(rel)).unwrap();
    }
    let config = Path::new(fixture).join("glint.config.yaml");
    let yaml = fs::read_to_string(repo().join(&config))
        .unwrap()
        .replace("iterations: 600000", "iterations: 1000")
        .replace("passwordField: password", "passwordField: passcode")
        .replace("unlistWhenEncrypted: false", "unlistWhenEncrypted: true")
        .replace("static/encryptedContentIndex.json", "private/shadow.json");
    fs::write(root.join(config), yaml).unwrap();
    fs::write(root.join("content/locked.md"),"---\ntitle: LockedTitle\npublish: true\npasscode: lock-test-value\n---\nSensitiveContent **strong**\n\n## HiddenHeadingOne\n\n## HiddenHeadingTwo\n\n## HiddenHeadingThree\n\n![[Public]]\n\n[[Board.canvas]]\n\n![[Sheet.base]]\n\n```base\nviews:\n  - type: table\n```").unwrap();
    fs::write(
        root.join("content/index.md"),
        "---\ntitle: Public\npublish: true\n---\nPublic note",
    )
    .unwrap();
    fs::write(
        root.join("content/Public.md"),
        "---\npublish: true\n---\nTranscludedExample",
    )
    .unwrap();
    fs::write(root.join("content/Board.canvas"),r#"{"nodes":[{"type":"text","id":"a","x":1,"y":1,"width":100,"height":100,"text":"HiddenBoard"}]}"#).unwrap();
    fs::write(
        root.join("content/stealth.md"),
        "---\npublish: true\npasscode: lock-test-value\nstealth: true\n---\nStealthExample",
    )
    .unwrap();
    fs::write(
        root.join("content/Sheet.base"),
        "views:\n  - type: table\n    name: Sample",
    )
    .unwrap();
    let out = temp.build(root);
    let html = fs::read_to_string(out.join("locked.html")).unwrap();
    assert!(
        html.contains("encrypted-page popover-hint") && html.contains("data-iterations=\"1000\"")
    );
    assert!(!html.contains("SensitiveContent") && !html.contains("lock-test-value"));
    let pw = "lock-test-value";
    let blob = extract_attr(&html, "data-encrypted").unwrap();
    let plain = decrypt(&blob, pw, 1000).unwrap();
    assert!(
        plain.contains("SensitiveContent")
            && plain.contains("<strong>strong</strong>")
            && plain.contains("bases-view-container")
    );
    assert!(!html.to_lowercase().contains("hiddenheading"));
    assert!(plain.contains(r##"href="#hiddenheadingone" data-for="hiddenheadingone""##));
    assert!(plain.contains("TranscludedExample"));
    assert_eq!(plain.matches("bases-view-container").count(), 2);
    assert!(decrypt(&blob, "wrong", 1000).is_none());
    let board = fs::read_to_string(out.join("board.canvas.html")).unwrap();
    assert!(!board.contains("HiddenBoard"));
    let board_data = extract_attr(&board, "data-encrypted").unwrap();
    assert!(
        decrypt(&board_data, pw, 1000)
            .unwrap()
            .contains("HiddenBoard")
    );
    let shadow: Value =
        serde_json::from_slice(&fs::read(out.join("private/shadow.json")).unwrap()).unwrap();
    assert_eq!(shadow["entries"].as_array().unwrap().len(), 3);
    let first = &shadow["entries"][0];
    assert_eq!(first["iterations"], 1000);
    let entry: Value =
        serde_json::from_str(&decrypt(first["ciphertext"].as_str().unwrap(), pw, 1000).unwrap())
            .unwrap();
    let second = &shadow["entries"][1];
    let inherited: Value =
        serde_json::from_str(&decrypt(second["ciphertext"].as_str().unwrap(), pw, 1000).unwrap())
            .unwrap();
    assert_eq!(inherited["slug"], "board.canvas");
    let sheet = fs::read_to_string(out.join("sheet.base.html")).unwrap();
    assert!(!sheet.contains("<table"));
    assert!(
        decrypt(&extract_attr(&sheet, "data-encrypted").unwrap(), pw, 1000)
            .unwrap()
            .contains("<table")
    );
    assert_eq!(entry["slug"], "locked");
    assert_eq!(entry["entry"]["title"], "LockedTitle");
    assert_eq!(entry["entry"]["content"], "");
    for file in [
        "static/contentIndex.json",
        "static/pageIndex.json",
        "sitemap.xml",
        "index.xml",
        "index.html",
    ] {
        let raw = fs::read_to_string(out.join(file)).unwrap();
        assert!(
            !raw.contains("LockedTitle")
                && !raw.contains("SensitiveContent")
                && !raw.contains("lock-test-value")
        );
    }
    assert!(
        html.contains("__encryptedPagesShadowIndexPath") && html.contains("private/shadow.json")
    );
}

#[cfg(unix)]
#[test]
fn dynamic_browser_assets() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new("dynamic-assets");
    let root = &temp.0;
    let site = "fixtures/site";
    let fixture = root.join(site);
    let styles = fixture.join("assets/styles");
    fs::create_dir_all(&styles).unwrap();
    fs::create_dir(root.join("rust")).unwrap();
    symlink(repo().join("packages"), root.join("packages")).unwrap();
    let pack = root.join("rust/app/baseline/pack");
    let src = repo().join("rust/app/baseline/pack");
    let manifest: Value =
        serde_json::from_slice(&fs::read(src.join("manifest.json")).unwrap()).unwrap();
    for name in manifest["files"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .chain(["manifest.json"])
    {
        let path = pack.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(src.join(name), path).unwrap();
    }
    for file in ["callouts.css", "custom.css"] {
        fs::copy(
            repo().join(site).join("assets/styles").join(file),
            styles.join(file),
        )
        .unwrap();
    }
    symlink(src.join("fonts"), pack.join("fonts")).unwrap();
    let mut yaml = fs::read_to_string(repo().join(site).join("glint.config.yaml"))
        .unwrap()
        .replace("#284b63", "#ff0000")
        .replace("#7b97aa", "#334455")
        .replace("header: Inter", "header: Test Sans");
    for name in ["graph", "search", "explorer", "reader-mode"] {
        let source = format!("@quartz-community/{name}\"\n    enabled: ");
        yaml = yaml.replace(&format!("{source}true"), &format!("{source}false"));
    }
    fs::write(fixture.join("glint.config.yaml"), &yaml).unwrap();
    fs::write(
        root.join("content/index.md"),
        "---\ntitle: Test\npublish: true\n---\nExample",
    )
    .unwrap();
    let out = temp.build(root);
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    let read = |prefix: &str| {
        let entry = fs::read_dir(&out)
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name().to_string_lossy().starts_with(prefix)
                    && e.path()
                        .extension()
                        .is_some_and(|ext| ext == "css" || ext == "js")
            })
            .unwrap();
        assert!(html.contains(entry.file_name().to_str().unwrap()));
        fs::read_to_string(entry.path()).unwrap()
    };
    let css = read("index-");
    for token in [
        "--color-accent:#ff0000",
        "--color-accent:#334455",
        "--accent-h:0;--accent-s:100%;--accent-l:50%",
        r#"--titleFont:"Test Sans""#,
        r#"--headerFont:"Test Sans""#,
    ] {
        assert!(css.contains(token), "{token}");
    }
    assert!(html.contains("Test%20Sans"));
    for name in ["graph", "explorer", "search", "reader-mode"] {
        assert!(!html.contains(&format!("data-glint-plugin=\"{name}\"")));
    }
    let post = read("postscript-");
    assert!(post.contains("await import("));
    for (file, owner) in manifest["scriptOwners"].as_object().unwrap() {
        if matches!(
            owner.as_str(),
            Some("plugin:graph" | "plugin:explorer" | "plugin:search")
        ) {
            assert!(!post.contains(file), "{file}");
        }
    }
    let pre = read("prescript-");
    assert!(pre.contains("darkmode") && !pre.contains("readermode"));
    fs::write(
        fixture.join("glint.config.yaml"),
        yaml.replace("fontOrigin: googleFonts", "fontOrigin: local"),
    )
    .unwrap();
    let cfg = PipelineConfig::load(root).unwrap();
    assert!(cfg.google_fonts_href().is_none());
    fs::write(
        styles.join("custom.css"),
        ".probe { .inner { margin: 7px; } }",
    )
    .unwrap();
    fs::write(
        styles.join("callouts.css"),
        ".callout { &.probe { padding: 11px; } }",
    )
    .unwrap();
    let updated = emit_component_resources(&pack, &fixture, &out).unwrap();
    let css = fs::read_to_string(out.join(updated.component_css)).unwrap();
    assert!(
        css.contains(".probe { .inner { margin: 7px; } }")
            && css.contains(".callout { &.probe { padding: 11px; } }")
    );
    assert!(
        !css.contains(".fixture-highlight")
            && fs::read_to_string(out.join(updated.index_css))
                .unwrap()
                .contains("Test Sans")
    );

    let out_no_spa = temp.0.join("no-spa");
    fs::write(
        fixture.join("glint.config.yaml"),
        yaml.replace("enableSPA: true", "enableSPA: false")
            .replace("enablePopovers: true", "enablePopovers: false"),
    )
    .unwrap();
    let no_spa = emit_component_resources(&pack, &fixture, &out_no_spa).unwrap();
    let no_spa_post = fs::read_to_string(out_no_spa.join(&no_spa.postscript_js)).unwrap();
    assert!(no_spa_post.contains("window.location.assign(url)"));
    assert!(no_spa_post.contains(r#"new CustomEvent("nav""#));
    assert!(!no_spa_post.contains("script-15-"));
    assert!(!no_spa_post.contains("script-12-"));
    assert!(
        !out_no_spa
            .join("static/scripts/script-15-f2af1689.js")
            .exists()
    );
    assert!(
        !out_no_spa
            .join("static/scripts/script-12-54d56322.js")
            .exists()
    );
    let pf_path = fs::read_dir(out_no_spa.join("static/scripts"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("script-14-"))
        .unwrap()
        .path();
    let pf_js = fs::read_to_string(pf_path).unwrap();
    assert!(pf_js.contains("const spa = false"));

    fs::write(
        pack.join(manifest["named"]["index.css"].as_str().unwrap()),
        "bad",
    )
    .unwrap();
    assert_eq!(
        emit_component_resources(&pack, &fixture, &out)
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn publication_toggles() {
    let temp = Temp::new("publication");
    let root = &temp.0;
    let spec = publication_spec(&repo(), root, false);
    for (name, field) in [
        ("index", "title: Example"),
        ("optout", "publish: false"),
        ("draft", "draft: true"),
        ("quiet", "unlisted: true"),
    ] {
        fs::write(
            spec.content_dir.join(format!("{name}.md")),
            format!("---\n{field}\n---\nExample"),
        )
        .unwrap();
    }
    for file in ["Canvas.canvas", "Base.base"] {
        fs::copy(
            repo().join("fixtures/site/content").join(file),
            spec.content_dir.join(file),
        )
        .unwrap();
    }
    let out = root.join("default");
    let stats = build_project_end_to_end(&spec, &out, None).unwrap();
    assert_eq!(stats.filtered_out, 1);
    let index: Value =
        serde_json::from_slice(&fs::read(out.join("static/contentIndex.json")).unwrap()).unwrap();
    for slug in ["index", "optout", "canvas.canvas", "base.base"] {
        assert!(out.join(format!("{slug}.html")).exists());
        assert!(index.get(slug).is_some(), "{slug}");
    }
    assert!(out.join("quiet.html").exists() && index.get("quiet").is_none());
    assert!(!out.join("draft.html").exists());
    let mut cfg: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    cfg["configuration"]["drafts"] = json!({"publish":true});
    for p in cfg["plugins"].as_array_mut().unwrap() {
        if p["source"] == "@quartz-community/unlisted-pages" {
            p["enabled"] = json!(false);
        }
    }
    fs::write(&spec.config_path, serde_yaml::to_string(&cfg).unwrap()).unwrap();
    let out = root.join("preview");
    let stats = build_project_end_to_end(&spec, &out, None).unwrap();
    assert_eq!(stats.filtered_out, 0);
    let index: Value =
        serde_json::from_slice(&fs::read(out.join("static/contentIndex.json")).unwrap()).unwrap();
    assert!(index.get("quiet").is_some() && index.get("draft").is_some());
}

#[test]
fn preview_og_reuses_only_verified_unchanged_cards() {
    let temp = Temp::new("preview-og");
    let spec = publication_spec(&repo(), &temp.0, true);
    let live = temp.0.join("live");
    let stage = temp.0.join("stage");
    let mut cache = OgCache::new(&live);
    let note = spec.content_dir.join("index.md");
    fs::write(&note, "---\npublish: true\ntitle: First\n---\nExample").unwrap();
    let build = |path: &Path, cache: &mut OgCache| {
        cache.hits = 0;
        build_with_phases(&spec, path, None, &|_| {}, Some(cache), None).unwrap();
        fs::read(path.join("index-og-image.webp")).unwrap()
    };
    let first = build(&live, &mut cache);
    assert_eq!(cache.hits, 0);
    assert!(build(&stage, &mut cache) == first);
    let hits = cache.hits;
    assert!(hits > 0);
    let mut disk_cache = OgCache::new(&live);
    assert_eq!(build(&stage, &mut disk_cache), first);
    assert_eq!(disk_cache.hits, 0);
    let mut broken = first.clone();
    broken[0] ^= 1;
    fs::write(live.join("index-og-image.webp"), broken).unwrap();
    assert!(build(&stage, &mut cache) == first);
    assert_eq!(cache.hits, hits - 1);
    fs::write(live.join("index-og-image.webp"), &first).unwrap();
    fs::write(&note, "---\npublish: true\ntitle: Changed\n---\nExample").unwrap();
    assert!(build(&stage, &mut cache) != first);
    assert_eq!(cache.hits, hits - 1);

    let mut config: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    let og_plugin = config["plugins"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|plugin| plugin["source"] == "@quartz-community/og-image")
        .unwrap();
    og_plugin["options"]["webpPreset"] = json!("compact");
    fs::write(&spec.config_path, serde_yaml::to_string(&config).unwrap()).unwrap();
    fs::write(&note, "---\npublish: true\ntitle: First\n---\nExample").unwrap();
    let compact = build(&stage, &mut cache);
    assert_eq!(cache.hits, 0);
    assert_ne!(compact, first);
    assert_eq!(
        image::load_from_memory(&compact).unwrap().to_rgba8(),
        image::load_from_memory(&first).unwrap().to_rgba8()
    );
}

#[test]
fn no_og_skips_cards_but_builds_site_indexes() {
    let temp = Temp::new("no-og");
    let mut spec = publication_spec(&repo(), &temp.0, true);
    spec.no_og = true;
    fs::write(
        spec.content_dir.join("index.md"),
        "---\ntitle: Home\npublish: true\n---\nWelcome",
    )
    .unwrap();
    let out = temp.0.join("public");
    build_project_end_to_end(&spec, &out, None).unwrap();
    assert!(!out.join("index-og-image.webp").exists());
    assert!(out.join("index.html").is_file());
    assert!(out.join("sitemap.xml").is_file());
}

#[test]
fn nested_mixed_case_notes_keep_their_page_and_links() {
    let temp = Temp::new("mixed-case");
    let mut spec = publication_spec(&repo(), &temp.0, true);
    spec.no_og = true;
    let mut cfg: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    cfg["plugins"]
        .as_array_mut()
        .unwrap()
        .push(json!({"source": "@quartz-community/alias-redirects", "enabled": true}));
    fs::write(&spec.config_path, serde_yaml::to_string(&cfg).unwrap()).unwrap();
    fs::create_dir(spec.content_dir.join("Some Folder")).unwrap();
    fs::write(
        spec.content_dir.join("Some Folder/New Note.md"),
        "---\npublish: true\naliases: [some-folder/NEW-NOTE]\n---\nNested body\n",
    )
    .unwrap();
    fs::write(
        spec.content_dir.join("Home.md"),
        "---\npublish: true\n---\n[[New Note]]\n",
    )
    .unwrap();
    let out = temp.0.join("public");
    build_project_end_to_end(&spec, &out, None).unwrap();

    let home = fs::read_to_string(out.join("home.html")).unwrap();
    assert!(home.contains("href=\"./some-folder/new-note\""));
    let page = fs::read_to_string(out.join("some-folder/new-note.html")).unwrap();
    assert!(page.contains("Nested body"));
    // The original spelling resolves to the page itself or to a redirect.
    assert!(out.join("Some-Folder/New-Note.html").is_file());
}

#[test]
fn jobs_one_and_four_emit_identical_files() {
    use sha2::{Digest, Sha256};

    fn files(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, [u8; 32]>) {
        for entry in fs::read_dir(path).unwrap() {
            let file = entry.unwrap().path();
            if file.is_dir() {
                files(root, &file, out);
            } else {
                let rel = file.strip_prefix(root).unwrap().to_owned();
                out.insert(rel, Sha256::digest(fs::read(file).unwrap()).into());
            }
        }
    }
    let temp = Temp::new("jobs");
    let spec = publication_spec(&repo(), &temp.0, true);
    for i in 0..6 {
        let body = if i == 0 { "![[Page 1]]" } else { "[[Page 0]]" };
        fs::write(spec.content_dir.join(format!("Page {i}.md")),format!(
            "---\npublish: true\ntitle: Page {i}\ntags: [demo]\naliases: [Alias {i}]\n---\n# Section {i}\n{body}\n\n**Example** {i}\n"
        )).unwrap();
    }
    let build = |jobs: &str| {
        let mut spec = spec.clone();
        spec.jobs = Some(jobs.parse().unwrap());
        spec.fixed_now_ms = Some(1_797_118_715_803);
        let out = temp.0.join(jobs);
        build_project_end_to_end(&spec, &out, None).unwrap();
        let root = temp.0.join(jobs);
        let mut result = BTreeMap::new();
        files(&root, &root, &mut result);
        result
    };
    let serial = build("1");
    for file in [
        "page-0.html",
        "page-0-og-image.webp",
        "static/contentIndex.json",
        "sitemap.xml",
        "index.xml",
    ] {
        assert!(serial.contains_key(Path::new(file)), "{file}");
    }
    let parallel = build("4");
    let different: Vec<_> = serial.keys().chain(parallel.keys()).collect();
    let different: Vec<_> = different
        .into_iter()
        .filter(|path| serial.get(*path) != parallel.get(*path))
        .map(|path| path.display().to_string())
        .collect();
    assert!(different.is_empty(), "different paths: {different:?}");
}

#[test]
fn glint_builds_bases_map_view_standalone_and_embed() {
    let temp = Temp::new("bases-map");
    let mut spec = publication_spec(&repo(), &temp.0, true);
    let mut cfg: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    cfg["configuration"]["theme"]["name"] = json!("default");
    fs::write(&spec.config_path, serde_yaml::to_string(&cfg).unwrap()).unwrap();
    spec.fixed_now_ms = Some(1_797_118_715_803);
    fs::write(
        spec.content_dir.join("Tokyo.md"),
        "---\npublish: true\ntitle: Tokyo\ntags: [places]\ncoordinates:\n  - \"35.6762\"\n  - \"139.6503\"\nicon: landmark\ncolor: \"#ef4444\"\n---\nTokyo notes.",
    )
    .unwrap();
    fs::write(
        spec.content_dir.join("Places.base"),
        "filters:\n  and:\n    - 'file.hasTag(\"places\")'\nviews:\n  - type: map\n    name: World Map\n    coordinates: note.coordinates\n    markerIcon: note.icon\n    markerColor: note.color\n",
    )
    .unwrap();
    fs::write(
        spec.content_dir.join("index.md"),
        "---\npublish: true\ntitle: Home\n---\n![[Places.base]]\n\n```base\nfilters:\n  and:\n    - 'file.hasTag(\"places\")'\nviews:\n  - type: map\n    name: Inline Map\n```\n",
    )
    .unwrap();

    let out = temp.0.join("out");
    build_project_end_to_end(&spec, &out, None).unwrap();

    let base_page = fs::read_to_string(out.join("places.base.html")).unwrap();
    assert!(base_page.contains(r#"data-view-type="map""#));
    assert!(base_page.contains(r#"data-frame="canvas""#));
    assert!(base_page.contains(r#"class="canvas-sidebar-toggle""#));
    assert!(base_page.contains(r#"data-glint-base-map="true""#));
    assert!(base_page.contains(r#"id="glint-body""#));
    assert!(!base_page.contains("quartz-body"));
    assert!(!base_page.contains("data-quartz-"));
    assert!(base_page.contains(r#"data-map-inline="false""#));
    assert!(base_page.contains(r#"class="internal bases-map-pin-link""#));
    assert!(base_page.contains(r#"data-icon="landmark""#));
    assert!(base_page.contains(r##"data-color="#ef4444""##));

    let index_html = fs::read_to_string(out.join("index.html")).unwrap();
    assert_eq!(index_html.matches(r#"data-map-inline="true""#).count(), 2);
    assert!(!index_html.contains("data-glint-base-map"));
    assert!(index_html.contains(r#"data-slug="tokyo""#));

    let index_css = fs::read_dir(&out)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("index-") && name.ends_with(".css"))
        })
        .unwrap();
    let css = fs::read_to_string(index_css).unwrap();
    assert!(!css.contains("#quartz-body"));
    let bases = css.split_once(".glint-bases{").unwrap().1;
    let badge_css = bases
        .split(".bases-map-pin-badge{")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .unwrap();
    assert!(
        badge_css.contains("background-color:var(--bases-marker-color,var(--color-accent))"),
        "map pins must show their configured marker color"
    );
    let marker_css = bases
        .split(".bases-map-pin-link.is-marker{")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .unwrap();
    assert!(
        !marker_css.contains("transform"),
        "MapLibre owns marker transforms; pin animations must stay on the inner badge"
    );
    assert!(
        bases.contains(".bases-map-pin-link.is-marker:hover .bases-map-pin-badge"),
        "hover scaling must target the inner badge without moving the marker anchor"
    );
}

#[test]
fn multilingual_fixture_emits_scoped_pages_and_translation_metadata() {
    let temp = Temp::new("multilingual");
    let fixture = repo().join("fixtures/multilingual");
    let mut spec = fixture_spec(&repo(), &fixture.join("content"));
    spec.config_path = fixture.join("glint.config.yaml");
    spec.no_og = true;
    spec.check_links = true;
    let out = temp.0.join("public");
    let stats = build_project_end_to_end(&spec, &out, None).unwrap();
    assert!(stats.broken_links.is_empty());

    let read = |path| fs::read_to_string(out.join(path)).unwrap();
    let default = read("guide/install.html");
    let translated = read("en/manual/setup.html");
    assert!(default.contains(r#"<html lang="id-ID""#));
    assert!(translated.contains(r#"<html lang="en-US""#));
    assert!(
        default.contains(r#"hreflang="en-US" href="https://example.com/garden/en/manual/setup""#)
    );
    assert!(
        translated.contains(r#"hreflang="id-ID" href="https://example.com/garden/guide/install""#)
    );
    assert!(translated.contains("English transclusion body."));
    assert!(!translated.contains("Default transclusion body."));
    assert!(!read("en/guide/topic.html").contains("class=\"language-switcher\""));
    assert!(
        read("index.html").contains(r#"hreflang="en-US" href="https://example.com/garden/en/""#)
    );
    assert!(read("tags/setup.html").contains("Default installation"));
    assert!(!read("tags/setup.html").contains("English setup"));
    assert!(read("en/tags/setup.html").contains("English setup"));
    assert!(!read("en/tags/setup.html").contains("Default installation"));
    assert!(read("guide/index.html").contains("Default topic"));
    assert!(!read("guide/index.html").contains("English topic"));
}

fn write_notes(content: &Path, notes: &[(&str, &str)]) {
    for (path, body) in notes {
        let path = content.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
}

fn check_links(root: &Path, config: &str) -> BuildStats {
    let mut spec = fixture_spec(&repo(), &root.join("content"));
    spec.config_path = root.join("glint.config.yaml");
    fs::write(&spec.config_path, config).unwrap();
    spec.no_og = true;
    spec.check_links = true;
    let out = root.join("public");
    let stats = build_project_end_to_end(&spec, &out, None).unwrap();
    assert!(out.join("index.html").is_file());
    stats
}

fn broken_links(root: &Path, config: &str) -> Vec<String> {
    check_links(root, config)
        .broken_links
        .into_iter()
        .map(|link| {
            let reason = link.reason.map(|r| format!(" ({r})")).unwrap_or_default();
            format!("{} -> {}{reason}", link.source_slug, link.target_slug)
        })
        .collect()
}

const LINK_TARGET: &str = "## Café & Más: Tea\n## Day 2\nBlock text ^Blk\n\n\
    ![near](near.png) ![near](../trip/near.png) [[index#Local]] [[#Day 2]]\n\n\
    <div id=\"raw-block\">Text</div>\n";

#[test]
fn check_links_accepts_existing_anchors_and_files() {
    let index = "---\ntitle: Home\n---\n## Local\nText ^Mine\n\n\
        [[#Local]] [[#^Mine]] [local](#local) [top](#top) [empty](#) note[^1]\n\n\
        [[trip/Target#Café & Más: Tea]] [[Target#^Blk]] [m](trip/Target.md#day-2) [r](trip/Target.md#raw-block)\n\n\
        [[Big Photo.PNG]] [[guide.pdf#page=2]] [[data.zip]] [p](My%20Files/Big%20Photo.PNG)\n\n\
        ![[Big Photo.PNG]] ![[guide.pdf#page=2]] ![web](https://example.com/a.png)\n\n\
        ![[Target#Day 2]]\n\n![[Target#^Blk]]\n\n![[Target.md]]\n\n\
        [custom](#Custom) [named](#named) <a id=\"Custom\"></a> <a name='named'></a>\n\n\
        `[[Not A Link#Nope]]`\n\n[[Board.canvas#any]] [[trip/]] [[Other Name#Day 2]]\n\n[^1]: Footnote\n";
    let target = format!("---\naliases: [Other Name]\n---\n{LINK_TARGET}");
    let temp = Temp::new("links-valid");
    write_notes(
        &temp.0.join("content"),
        &[
            ("index.md", index),
            ("trip/Target.md", &target),
            ("trip/near.png", "x"),
            ("My Files/Big Photo.PNG", "x"),
            ("guide.pdf", "x"),
            ("data.zip", "x"),
            ("Board.canvas", r#"{"nodes":[],"edges":[]}"#),
        ],
    );
    assert_eq!(
        broken_links(
            &temp.0,
            "configuration: {}\nplugins:\n  canvas-page: true\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn check_links_reports_missing_anchors_files_and_embeds() {
    let index = "---\ntitle: Home\n---\n## Local\n\n\
        [[#Nope]] [[#^nope]] [case](#Local)\n\n\
        [[Target#Wrong]] [[Target#Wrong]] [[Target#^wrong]]\n\n\
        [[missing.pdf]] [[missing.zip]] ![[missing.png]] ![x](trip/gone.png) ![x](gone.pdf)\n\n\
        ![[Target#Lost]]\n\n![[Target#^lost]]\n\n![[Missing Note]]\n\n![[Draft]]\n\n[[Draft#Any]]\n";
    let temp = Temp::new("links-broken");
    write_notes(
        &temp.0.join("content"),
        &[
            ("index.md", index),
            ("trip/Target.md", LINK_TARGET),
            ("Draft.md", "---\ndraft: true\n---\nHidden.\n"),
        ],
    );
    assert_eq!(
        broken_links(
            &temp.0,
            "configuration: {}\nplugins:\n  canvas-page: true\n"
        ),
        [
            "index -> index#nope",
            "index -> index#^nope",
            "index -> index#Local",
            "index -> trip/target#wrong",
            "index -> trip/target#^wrong",
            "index -> missing.pdf",
            "index -> missing.zip",
            "index -> missing.png",
            "index -> trip/gone.png",
            "index -> gone.pdf",
            "index -> trip/target#lost",
            "index -> trip/target#^lost",
            "index -> missing-note",
            "index -> draft (RemoveDraft)",
            "trip/target -> near.png",
            "trip/target -> trip/near.png",
        ]
    );
}

#[test]
fn check_links_skips_drawing_anchors_and_accepts_webp_variants() {
    let temp = Temp::new("links-drawing");
    let content = temp.0.join("content");
    write_notes(
        &content,
        &[(
            "index.md",
            "![[photo.png]]\n\n[[Map.excalidraw#^frame=Day 1]]\n\n[[photo.png]]\n",
        )],
    );
    let fixtures = repo().join("fixtures/excalidraw/content");
    fs::copy(
        fixtures.join("Boundary.excalidraw.md"),
        content.join("Map.excalidraw.md"),
    )
    .unwrap();
    fs::copy(
        repo().join("rust/app/src/units/brand/og-image.png"),
        content.join("photo.png"),
    )
    .unwrap();
    let found = broken_links(
        &temp.0,
        "configuration:\n  assets:\n    webp: true\nplugins:\n  obsidian-plugin-excalidraw: true\n",
    );
    let html = fs::read_to_string(temp.0.join("public/index.html")).unwrap();
    assert!(html.contains(".webp\""));
    assert!(
        !found.iter().any(|link| link.starts_with("index ->")),
        "{found:?}"
    );
}

#[test]
fn check_links_lists_public_links_to_private_notes() {
    let temp = Temp::new("links-private");
    write_notes(
        &temp.0.join("content"),
        &[
            (
                "index.md",
                "[[Trip]] [[Trip#Plan]] [[Public]] [[Draft]]\n\n![[Journal]]\n",
            ),
            ("Public.md", "![[Trip]]\n"),
            (
                "Trip.md",
                "---\nunlisted: true\n---\n## Plan\n[[Journal]] [[index]]\n",
            ),
            ("Journal.md", "---\npassword: demo\n---\n[[Trip]]\n"),
            ("Draft.md", "---\ndraft: true\n---\nHidden.\n"),
        ],
    );
    let stats = check_links(
        &temp.0,
        "configuration: {}\nplugins:\n  unlisted-pages: true\n  encrypted-pages: true\n",
    );
    let found: Vec<_> = stats
        .private_links
        .iter()
        .map(|link| {
            format!(
                "{} -> {} ({})",
                link.source_slug, link.target_slug, link.reason
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            "public -> trip (unlisted)",
            "index -> trip (unlisted)",
            "index -> journal (password)",
        ]
    );
    assert_eq!(stats.broken_links.len(), 1);
    assert_eq!(stats.broken_links[0].target_slug, "draft");
}

fn feed_site(name: &str, configuration: &str) -> (Temp, io::Result<BuildStats>) {
    let temp = Temp::new(name);
    write_notes(
        &temp.0.join("content"),
        &[
            (
                "index.md",
                "---\ntitle: Home\ndate: 2020-01-01\n---\nHome\n",
            ),
            (
                "places/Kyoto.md",
                "---\ntags: [travel/asia, food]\ndate: 2025-03-01\n---\nKyoto\n",
            ),
            (
                "places/europe/Paris.md",
                "---\ntags: [travel]\ndate: 2025-02-01\n---\nParis\n",
            ),
            (
                "places/Secret.md",
                "---\nunlisted: true\ntags: [travel]\ndate: 2025-04-01\n---\nSecret\n",
            ),
            (
                "en/index.md",
                "---\ntitle: English home\ndate: 2020-01-01\n---\nHome\n",
            ),
            (
                "en/places/Rome.md",
                "---\ntags: [travel]\ndate: 2025-01-01\n---\nRome\n",
            ),
        ],
    );
    let mut spec = fixture_spec(&repo(), &temp.0.join("content"));
    spec.config_path = temp.0.join("glint.config.yaml");
    fs::write(
        &spec.config_path,
        format!(
            "configuration:\n  pageTitle: Trips\n  baseUrl: example.com/garden\n{configuration}\
             plugins:\n  created-modified-date: true\n  content-page: true\n  folder-page: true\n  tag-page: true\n  unlisted-pages: true\n"
        ),
    )
    .unwrap();
    spec.no_og = true;
    let stats = build_project_end_to_end(&spec, &temp.0.join("public"), None);
    (temp, stats)
}

fn feed_links(site: &Temp, path: &str) -> Vec<String> {
    let xml = fs::read_to_string(site.0.join("public").join(path)).unwrap();
    xml.split("<guid>https://example.com/garden/")
        .skip(1)
        .map(|part| part.split_once('<').unwrap().0.to_owned())
        .collect()
}

const LANGUAGES: &str = "  multilingual:\n    defaultLanguage: id\n    languages:\n      - { code: id, locale: id-ID, label: Indonesia }\n      - { code: en, locale: en-US, label: English }\n";

#[test]
fn rss_keeps_one_feed_until_more_are_requested() {
    let (site, stats) = feed_site("feeds-default", "");
    stats.unwrap();
    assert!(feed_links(&site, "index.xml").len() > 5);
    for path in ["tags/travel/index.xml", "places/index.xml", "en/index.xml"] {
        assert!(!site.0.join("public").join(path).exists(), "{path}");
    }
    let html = fs::read_to_string(site.0.join("public/places/index.html")).unwrap();
    assert!(!html.contains("application/rss+xml"));
}

#[test]
fn rss_limit_applies_to_every_feed() {
    let (site, stats) = feed_site(
        "feeds-limit",
        "  contentIndex: { rssLimit: 1, rssFeeds: [folders] }\n",
    );
    stats.unwrap();
    assert_eq!(feed_links(&site, "index.xml"), ["places/kyoto"]);
    assert_eq!(feed_links(&site, "places/index.xml"), ["places/kyoto"]);
    let xml = fs::read_to_string(site.0.join("public/index.xml")).unwrap();
    assert!(xml.contains("<description>Last 1 notes on Trips</description>"));
}

#[test]
fn rss_feeds_split_by_tag_folder_and_language() {
    let (site, stats) = feed_site(
        "feeds-split",
        &format!("  contentIndex: {{ rssFeeds: [tags, folders, languages] }}\n{LANGUAGES}"),
    );
    stats.unwrap();
    let links = |path| feed_links(&site, path);
    assert_eq!(
        links("index.xml"),
        ["places/kyoto", "places/europe/paris", ""]
    );
    assert_eq!(links("en/index.xml"), ["en/places/rome", "en/"]);
    assert_eq!(
        links("places/index.xml"),
        ["places/kyoto", "places/europe/paris"]
    );
    assert_eq!(links("places/europe/index.xml"), ["places/europe/paris"]);
    assert_eq!(links("en/places/index.xml"), ["en/places/rome"]);
    assert_eq!(
        links("tags/travel/index.xml"),
        ["places/kyoto", "places/europe/paris"]
    );
    assert_eq!(links("tags/travel/asia/index.xml"), ["places/kyoto"]);
    assert_eq!(links("tags/food/index.xml"), ["places/kyoto"]);
    assert_eq!(links("en/tags/travel/index.xml"), ["en/places/rome"]);
    let read = |path| fs::read_to_string(site.0.join("public").join(path)).unwrap();
    assert!(read("en/index.xml").contains("<link>https://example.com/garden/en/</link>"));
    assert!(read("en/index.xml").contains("<title>Trips - English</title>"));
    assert!(read("index.xml").contains("10 catatan terakhir"));
    for (page, feed) in [
        ("index.html", "index.xml"),
        ("en/index.html", "en/index.xml"),
        ("places/index.html", "places/index.xml"),
        ("tags/food.html", "tags/food/index.xml"),
    ] {
        assert!(
            read(page).contains(&format!(r#"href="https://example.com/garden/{feed}""#)),
            "{page}"
        );
    }
    assert!(!read("places/kyoto.html").contains("application/rss+xml"));
    assert!(!site.0.join("public/tags/index.xml").exists());
}

#[test]
fn rss_options_reject_invalid_values() {
    for (options, message) in [
        ("rssLimit: 0", "rssLimit must be a positive whole number"),
        ("rssLimit: many", "rssLimit must be a positive whole number"),
        ("rssFeeds: tags", "rssFeeds must be a list"),
        (
            "rssFeeds: [tag]",
            "expected 'tags', 'folders' or 'languages'",
        ),
        ("rssFeeds: [languages]", "needs configuration.multilingual"),
    ] {
        let (_site, stats) = feed_site(
            "feeds-invalid",
            &format!("  contentIndex: {{ {options} }}\n"),
        );
        let err = stats.unwrap_err().to_string();
        assert!(err.contains(message), "{options}: {err}");
        assert!(err.contains("glint.config.yaml"), "{err}");
    }
}

fn reading_order_spec(root: &Path, enabled: bool) -> ProjectSpec {
    let mut spec = fixture_spec(&repo(), &root.join("content"));
    spec.config_path = root.join("glint.config.yaml");
    fs::write(
        &spec.config_path,
        format!(
            "configuration:\n  locale: id-ID\nplugins:\n  content-page: true\n  unlisted-pages: true\n  note-properties: {{ includeAll: true }}\n  reading-order: {enabled}\n"
        ),
    )
    .unwrap();
    spec.no_og = true;
    spec.check_links = true;
    spec
}

fn reading_order_links(root: &Path, page: &str) -> Vec<String> {
    let html = fs::read_to_string(root.join("public").join(page)).unwrap();
    let Some((_, nav)) = html.split_once(r#"<nav class="reading-order""#) else {
        return Vec::new();
    };
    nav.split_once("</nav>")
        .unwrap()
        .0
        .split("<a ")
        .skip(1)
        .map(|link| {
            let href = link.split_once("href=\"").unwrap().1;
            let title = link.split_once("reading-order-title\">").unwrap().1;
            format!(
                "{} {}",
                href.split_once('"').unwrap().0,
                title.split_once('<').unwrap().0
            )
        })
        .collect()
}

#[test]
fn reading_order_nav_links_listed_notes_in_order() {
    let temp = Temp::new("reading-order");
    let root = &temp.0;
    write_notes(
        &root.join("content"),
        &[
            (
                "index.md",
                "---\nreading-order:\n  - \"[[First]]\"\n  - \"[[Draft]]\"\n  - \"[[Hidden]]\"\n  - \"[[Second|Alias]]\"\n  - \"[[Missing]]\"\n  - \"[[Third]]\"\n---\nHome\n",
            ),
            ("First.md", "---\ntitle: One & only\n---\nText\n"),
            ("Draft.md", "---\ndraft: true\n---\nText\n"),
            ("Hidden.md", "---\nunlisted: true\n---\nText\n"),
            ("deep/Second.md", "Text\n"),
            ("Third.md", "Text\n"),
        ],
    );
    let build = |enabled| {
        build_project_end_to_end(
            &reading_order_spec(root, enabled),
            &root.join("public"),
            None,
        )
        .unwrap()
    };
    let stats = build(true);
    assert_eq!(
        reading_order_links(root, "first.html"),
        ["./deep/second Second"]
    );
    assert_eq!(
        reading_order_links(root, "deep/second.html"),
        ["../first One &amp; only", "../third Third"]
    );
    assert_eq!(
        reading_order_links(root, "third.html"),
        ["./deep/second Second"]
    );
    for page in ["index.html", "hidden.html"] {
        assert!(reading_order_links(root, page).is_empty(), "{page}");
    }
    let html = fs::read_to_string(root.join("public/deep/second.html")).unwrap();
    assert!(html.contains("Sebelumnya") && html.contains("Berikutnya"));
    let home = fs::read_to_string(root.join("public/index.html")).unwrap();
    assert!(!home.contains("reading-order"));
    let broken: Vec<_> = stats
        .broken_links
        .iter()
        .map(|link| link.target_slug.as_str())
        .collect();
    assert_eq!(broken, ["draft", "missing"]);
    assert!(stats.private_links.is_empty());

    let stats = build(false);
    assert!(reading_order_links(root, "first.html").is_empty());
    assert!(stats.broken_links.is_empty());
    let home = fs::read_to_string(root.join("public/index.html")).unwrap();
    assert!(home.contains("reading-order"));
}

#[test]
fn reading_order_nav_rejects_unclear_lists() {
    for (list, message) in [
        ("Kyoto", "must be a list of quoted links"),
        ("[[[Kyoto]]]", "must be a list of quoted links"),
        ("[Kyoto]", "must be a list of quoted links"),
        (
            "[\"[[Kyoto]]\", \"[[Kyoto]]\"]",
            "Kyoto.md is listed twice in reading-order: in index.md and index.md",
        ),
    ] {
        let temp = Temp::new("reading-order-invalid");
        write_notes(
            &temp.0.join("content"),
            &[
                (
                    "index.md",
                    &format!("---\nreading-order: {list}\n---\nHome\n"),
                ),
                ("Kyoto.md", "Text\n"),
            ],
        );
        let build = |enabled| {
            build_project_end_to_end(
                &reading_order_spec(&temp.0, enabled),
                &temp.0.join("public"),
                None,
            )
        };
        let err = build(true).unwrap_err().to_string();
        assert!(
            err.contains(message) && err.contains("index.md"),
            "{list}: {err}"
        );
        build(false).unwrap();
    }
}

#[test]
fn plugin_consumers_share_one_build_snapshot() {
    let temp = Temp::new("plugin-snapshot");
    let mut spec = fixture_spec(&repo(), &temp.0.join("content"));
    spec.config_path = temp.0.join("glint.config.yaml");
    spec.no_og = true;
    spec.overrides_dir = None;
    let dir = temp.0.join("plugins/banner");
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("plugin.yaml");
    let configure = |message: &str, prefix: &str| {
        fs::write(&spec.config_path, format!("configuration: {{}}\nplugins:\n  ./plugins/banner: {{message: {message}}}\n  ./plugins/missing: false\n")).unwrap();
        fs::write(
            &manifest,
            format!(
                r#"name: banner
options: {{prefix: {prefix}, message: overridden}}
assets: {{scripts: [browser.js]}}
widget:
  template: banner.html
  layout: {{position: left, priority: 7}}
build:
  apiVersion: 1
  module: hook.mjs
  hooks: [preMarkdown]
"#
            ),
        )
        .unwrap();
    };
    fs::write(
        dir.join("banner.html"),
        "<aside>Widget {{options.prefix}} {{options.message}}</aside>",
    )
    .unwrap();
    fs::write(dir.join("browser.js"), "window.banner = pluginOptions;").unwrap();
    fs::write(dir.join("hook.mjs"), "export function preMarkdown(text, {options}) { return text + ' Hook ' + options.prefix + ' ' + options.message; }").unwrap();
    fs::write(spec.content_dir.join("index.md"), "Example").unwrap();
    let output = temp.0.join("public");
    let verify = |prefix: &str, message: &str| {
        let html = fs::read_to_string(output.join("index.html")).unwrap();
        assert!(html.contains(&format!("Widget {prefix} {message}")));
        assert!(html.contains(&format!("Hook {prefix} {message}")));
        let script = fs::read_dir(output.join("static/scripts"))
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("plugin-banner-")
            })
            .unwrap();
        let script = fs::read_to_string(script.path()).unwrap();
        assert!(
            script.contains(prefix) && script.contains(message) && !script.contains("overridden")
        );
    };
    configure("First", "Original");
    build_with_phases(
        &spec,
        &output,
        None,
        &|phase| {
            if phase == "Preparing assets" {
                configure("Second", "Updated");
            }
        },
        None,
        None,
    )
    .unwrap();
    verify("Original", "First");
    build_project_end_to_end(&spec, &output, None).unwrap();
    verify("Updated", "Second");
}
