use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
struct Project(PathBuf);
impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("quartz-local-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn output(&self, cmd: &str, stdin: &str) -> std::process::Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_glint"))
            .current_dir(&self.0)
            .args(cmd.split_ascii_whitespace())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    fn cli(&self, cmd: &str, stdin: &str, ok: bool) -> String {
        let output = self.output(cmd, stdin);
        assert_ne!(output.status.code(), Some(101), "panic in {cmd}");
        assert_eq!(
            output.status.success(),
            ok,
            "{cmd}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
    fn fails(&self, cmd: &str) -> String {
        let output = self.output(cmd, "");
        assert_ne!(output.status.code(), Some(101), "panic in {cmd}");
        assert!(!output.status.success(), "{cmd} unexpectedly succeeded");
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
    fn run(&self, cmd: &str) -> String {
        self.cli(cmd, "", true)
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.0.join(rel)).unwrap()
    }
    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap()
    }
    fn asset(&self, prefix: &str) -> String {
        let dir = self.0.join("public");
        let file = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name().to_string_lossy().starts_with(prefix)
                    && e.path()
                        .extension()
                        .is_some_and(|ext| ext == "css" || ext == "js")
            })
            .unwrap();
        fs::read_to_string(file.path()).unwrap()
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn generates_completion_without_a_project() {
    let p = Project::new("completion");
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let script = p.run(&format!("completion {shell}"));
        for value in ["glint", "build", "create", "completion", "serve", "eject"] {
            assert!(script.contains(value), "{shell}: missing {value}");
        }
    }
    p.cli("completion", "", false);
    p.cli("completion unknown-shell", "", false);
    assert!(!p.0.join("glint.config.yaml").exists());
}

#[test]
fn wizard_copies_existing_content_without_adding_a_starter_note() {
    let p = Project::new("copy-content");
    p.write("source notes/nested/Topic.md", "# Imported");
    p.write("source notes/.obsidian/settings.json", "{}");
    let output = p.output("create", "2\nsource notes\n\n\n\n");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let prompt = String::from_utf8_lossy(&output.stderr);
    assert!(prompt.contains(&format!(
        "Choose how to initialize the content in `{}`",
        p.0.join("content").display()
    )));
    assert!(prompt.contains("1. Empty Glint"));
    assert!(prompt.contains("2. Copy an existing folder"));
    assert!(prompt.contains("3. Symlink an existing folder"));
    assert_eq!(p.read("content/nested/Topic.md"), "# Imported");
    assert_eq!(p.read("content/.obsidian/settings.json"), "{}");
    assert!(!p.0.join("content/index.md").exists());
    p.write("content/nested/Topic.md", "# Local change");
    assert_eq!(p.read("source notes/nested/Topic.md"), "# Imported");

    let output = p.output("create --force", "2\nsource notes\n");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Content destination already exists"));
    assert_eq!(p.read("content/nested/Topic.md"), "# Local change");
}

#[test]
fn wizard_rejects_import_into_the_source_folder() {
    let p = Project::new("recursive-content");
    p.write("source/Topic.md", "# Original");
    let output = p.output("create -d source/content", "2\nsource\n");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("destination cannot be inside the source")
    );
    assert!(!p.0.join("source/content").exists());
    assert!(!p.0.join("glint.config.yaml").exists());
}

#[cfg(unix)]
#[test]
fn wizard_symlinks_existing_content_and_builds_it() {
    let p = Project::new("symlink-content");
    p.write(
        "source/index.md",
        "---\ntitle: Imported note\npublish: true\n---\n\nA linked note",
    );
    p.cli("create", "3\nsource\n\n\n\n", true);
    assert!(
        fs::symlink_metadata(p.0.join("content"))
            .unwrap()
            .is_symlink()
    );
    p.run("build --no-og");
    assert!(p.read("public/index.html").contains("A linked note"));
    p.run("create --force --no-interactive");
    assert!(p.read("source/index.md").contains("A linked note"));
}

#[test]
fn wizard_eject_replace_extend_reset() {
    let p = Project::new("components");
    p.cli("create --full", "1\nA: title\n2\n1\n", true);
    let yaml = p.read("glint.config.yaml");
    let cfg: serde_json::Value = serde_yaml::from_str(&yaml).unwrap();
    assert_eq!(cfg["configuration"]["pageTitle"], "A: title");
    assert_eq!(cfg["configuration"]["theme"]["name"], "catppuccin");
    assert_eq!(cfg["plugins"]["explicit-publish"], true);
    assert_eq!(cfg["plugins"]["graph"]["enabled"], true);
    assert!(p.run("component list").contains("explorer"));
    p.write("assets/styles/custom.scss", ".unfinished {");
    assert!(p.fails("build").contains("assets/styles/custom.css"));
    fs::remove_file(p.0.join("assets/styles/custom.scss")).unwrap();
    p.run("component eject explorer --style");
    assert!(!p.0.join("components/explorer/script.js").exists());
    p.run("component eject explorer --script");
    assert!(p.read("components/explorer/script.js").lines().count() > 100);
    p.write(
        "components/explorer/style.css",
        ".my-explorer { content: 'م'; } .extended { opacity: .5; }",
    );
    p.write(
        "components/explorer/script.js",
        "window.customExplorer = true;",
    );
    p.write(
        "components/explorer/extra.js",
        "window.extraExplorer = true;",
    );
    p.cli("component eject explorer", "", false);
    p.cli("component reset explorer", "", false);
    p.cli("build -o components", "", false);
    p.run("build");
    let comp = p.asset("component-");
    assert!(
        comp.contains(".my-explorer")
            && comp.contains("م")
            && comp.contains(".explorer{flex-direction:")
    );
    let index = p.asset("index-");
    assert!(comp.contains(".extended") && index.contains("#8839ef"));
    let js = p.asset("postscript-");
    assert!(js.contains("scripts/explorer-") && js.contains("explorer-extra-"));
    assert!(!js.contains("scripts/script-4-") && !js.contains("scripts/script-5-"));
    p.run("component reset explorer --yes");
    let backup = fs::read_dir(p.0.join(".glint/backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        fs::read_to_string(backup.join("script.js")).unwrap(),
        "window.customExplorer = true;"
    );
    p.run("build");
    assert!(p.asset("component-").contains(".explorer{flex-direction:"));
    let restored_js = p.asset("postscript-");
    assert!(restored_js.contains("explorer-extra-"));
    assert_ne!(restored_js, js);
    fs::rename(backup, p.0.join("components/explorer")).unwrap();
    p.run("build");
    assert_eq!(p.asset("component-"), comp);
    assert_eq!(p.asset("index-"), index);
    assert_eq!(p.asset("postscript-"), js);
}

#[test]
fn local_plugin_theme_and_public_files() {
    let p = Project::new("plugins");
    p.run("create --no-interactive");
    p.cli("plugin create ../bad", "", false);
    p.run("plugin create demo");
    p.cli("plugin create demo", "", false);
    p.write("static/og-image.png", "custom OG");
    p.write("static/robots.txt", "User-agent: *");
    p.write("static/.hidden", "do not publish");
    p.write("assets/fonts/example.woff2", "font");
    p.write("plugins/demo/style.css", ".plugin-example{color:red}");
    p.write(
        "plugins/demo/script.js",
        "window.value=pluginOptions.value;",
    );
    p.write(
        "themes/sample/theme.yaml",
        "colors:\n  lightMode:\n    secondary: '#123456'\n",
    );
    p.write("themes/sample/style.css", ".theme-example{color:blue}");
    p.write("assets/styles/custom.css", ".last-example{color:green}");
    let config = p
        .read("glint.config.yaml")
        .replacen("name: default", "name: sample", 1)
        .replacen(
            "plugins:\n",
            "plugins:\n  ./plugins/demo:\n    enabled: true\n    value: 123\n",
            1,
        );
    p.write("glint.config.yaml", &config);
    p.run("build");
    let css = p.asset("index-");
    assert!(css.contains("#123456"));
    let css = p.asset("component-");
    assert!(css.find(".plugin-example").unwrap() < css.find(".theme-example").unwrap());
    assert!(css.find(".theme-example").unwrap() < css.find(".last-example").unwrap());
    assert_eq!(p.read("public/robots.txt"), "User-agent: *");
    assert!(!p.0.join("public/.hidden").exists());
    assert_eq!(p.read("public/static/og-image.png"), "custom OG");
    assert!(!p.0.join("public/og-image.png").exists());
    assert_eq!(p.read("public/static/fonts/example.woff2"), "font");
    let module = fs::read_dir(p.0.join("public/static/scripts"))
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("plugin-demo-"))
        .unwrap();
    assert!(
        fs::read_to_string(module.path())
            .unwrap()
            .contains("\"value\":123")
    );
    p.write(
        "plugins/demo/plugin.yaml",
        "name: demo\nassets: {scripts: ['../../private.js']}",
    );
    p.cli("build", "", false);
    p.write(
        "glint.config.yaml",
        &config.replacen("enabled: true", "enabled: false", 1),
    );
    p.run("build");
    assert!(!p.asset("postscript-").contains("plugin-demo-"));
    assert!(!p.asset("component-").contains(".plugin-example"));
}

#[test]
fn design_modes_use_their_own_assets_and_config_discovery() {
    let p = Project::new("design-modes");
    p.run("create --no-interactive");
    let config = p.read("glint.config.yaml");
    assert!(!p.0.join("themes/default").exists());
    let palette = include_str!("../src/units/assets/palettes/default.yaml");
    assert!(palette.contains("#fdf6e3"));
    assert!(p.read("content/index.md").contains("Welcome to Glint"));
    for path in ["components", "assets", "themes/default/og"] {
        assert!(!p.0.join(path).exists());
    }
    // A copied config must also build without any local asset directories.
    let bare = Project::new("bare-design");
    bare.write("glint.config.yaml", &config);
    bare.write("content/index.md", "# Notes");
    assert!(bare.run("info --json").contains("glint.config.yaml"));
    bare.run("build");
    let html = bare.read("public/index.html");
    assert!(html.contains(r#"Created with <a href="https://artsbymat.github.io/glint">Glint</a>"#));
    assert!(html.contains("https://github.com/artsbymat/glint"));
    assert!(
        !html.contains("Legacy title")
            && !html.contains("Quartz v")
            && !html.contains("Discord Community")
    );
    assert!(bare.asset("index-").contains("#fdf6e3"));
    assert!(bare.asset("postscript-").contains("table-of-contents-"));
    assert!(bare.asset("postscript-").contains("search-extra-"));
    assert!(bare.asset("postscript-").contains("scripts/custom-"));
    assert!(bare.asset("component-").contains("3.25rem"));
    let glint_card = fs::read(bare.0.join("public/index-og-image.webp")).unwrap();

    bare.run("component eject search");
    assert_eq!(
        bare.read("components/search/extra.js"),
        include_str!("../src/units/glint_defaults/components/search/extra.js")
    );
    bare.run("component reset search --yes");
    bare.run("component eject og --html");
    assert_eq!(
        bare.read("themes/default/og/style.css"),
        include_str!("../src/units/glint_defaults/og/style.css")
    );
    bare.run("component reset og --yes");

    assert_eq!(
        fs::read(bare.0.join("public/index-og-image.webp")).unwrap(),
        glint_card
    );
    fs::rename(
        bare.0.join("glint.config.yaml"),
        bare.0.join("alternate.yaml"),
    )
    .unwrap();
    assert!(bare.fails("build").contains("glint.config.yaml"));
    bare.run("build --config alternate.yaml");

    p.write(
        "themes/default/theme.yaml",
        &palette.replace("#3a94c5", "#231bac"),
    );
    p.run("build");
    assert!(p.asset("index-").contains("#231bac"));
}

#[test]
fn wizard_offers_glint_palettes_and_keeps_the_default_layout() {
    let p = Project::new("glint-palettes");
    let output = p.output("create", "1\n\n2\n2\n");
    assert!(output.status.success());
    let prompt = String::from_utf8_lossy(&output.stderr);
    assert!(prompt.contains("Site title [Glint]"));
    assert!(prompt.contains("1. default\n  2. catppuccin\n  3. nord\n  4. tokyo-night"));
    assert!(!prompt.contains("Preset") && !prompt.contains(". quartz\n"));
    let config: serde_json::Value = serde_yaml::from_str(&p.read("glint.config.yaml")).unwrap();
    assert_eq!(config["configuration"]["baseUrl"], "example.com");
    assert_eq!(config["configuration"]["theme"]["name"], "catppuccin");
    assert_eq!(config["plugins"]["explicit-publish"], false);
    assert!(p.read("themes/catppuccin/theme.yaml").contains("#8839ef"));

    let default = Project::new("glint-default-palette");
    default.run("create --no-interactive");
    let default: serde_json::Value =
        serde_yaml::from_str(&default.read("glint.config.yaml")).unwrap();
    for template in [config, default] {
        assert!(template.get("layout").is_none());
        assert!(
            template["configuration"]["theme"]
                .get("typography")
                .is_none()
        );
        assert_eq!(template["configuration"]["ignorePatterns"][0], "private");
    }
}

#[test]
fn partial_mapping_controls_toc_and_publication() {
    let p = Project::new("partial");
    p.run("create --no-interactive");
    let config = p.read("glint.config.yaml");
    let settings = config.split_once("\nplugins:\n").unwrap().0;
    p.write("glint.config.yaml",&format!("{settings}\nplugins:\n  explicit-publish: true\n  table-of-contents:\n    minDepth: 2\n    maxDepth: 2\n"));
    p.write(
        "content/index.md",
        "---\ntitle: Test\npublish: true\n---\n# One\n\n## Two\n\n### Three\n\n## Four\n",
    );
    p.write(
        "content/hidden.md",
        "---\ntitle: Hidden\n---\nNever publish",
    );
    p.run("build");
    let html = p.read("public/index.html");
    assert!(!p.0.join("public/hidden.html").exists());
    for slug in ["two", "four"] {
        assert!(html.contains(&format!("data-for=\"{slug}\"")));
    }
    for slug in ["one", "three"] {
        assert!(!html.contains(&format!("data-for=\"{slug}\"")));
    }
}

#[test]
fn og_template_follows_active_theme_and_reset_preserves_assets() {
    let p = Project::new("og");
    p.cli("create", "1\nGarden\n2\n1\n", true);
    let card = || fs::read(p.0.join("public/index-og-image.webp")).unwrap();
    p.run("build");
    let original = card();
    p.run("component eject og");
    let file = "themes/catppuccin/og.yaml";
    assert!(p.read(file).contains("titleSize:"));
    assert!(
        p.run("component list")
            .lines()
            .any(|line| line.starts_with("og ") && line.contains("local"))
    );
    p.cli("component eject og", "", false);
    p.run("build");
    let pixel = || {
        image::load_from_memory(&card())
            .unwrap()
            .to_rgba8()
            .get_pixel(0, 0)
            .0
    };
    assert_eq!(pixel(), [30, 30, 46, 255]);
    p.write(file, "titleFont: ../theme.yaml");
    p.cli("build", "", false);
    p.run("build --no-og");
    let html = p.read("public/index.html");
    assert!(html.contains("/static/og-image.png"));
    assert!(html.contains(r#"property="og:image:height" content="675""#));
    assert!(!html.contains("index-og-image.webp"));
    let dir = p.0.join("themes/catppuccin");
    fs::create_dir_all(dir.join("fonts")).unwrap();
    fs::copy(p.0.join("public/static/icon.png"), dir.join("brand.png")).unwrap();
    let font = dir.join("fonts/title.ttf");
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/units/og_fonts");
    fs::copy(fonts.join("PlusJakartaSans-400.ttf"), &font).unwrap();
    p.write(file,"titleFont: fonts/title.ttf\nicon: brand.png\ncolors: { light: '#123456' }\ntitleSize: 52\npadding: 55\nshowDate: false\n");
    p.run("build");
    assert_eq!(pixel(), [18, 52, 86, 255]);
    let first = card();
    fs::copy(fonts.join("PlusJakartaSans-700.ttf"), &font).unwrap();
    p.run("build");
    assert!(card() != first);
    p.cli("component reset og", "", false);
    p.run("component reset og --yes");
    assert!(font.exists() && dir.join("theme.yaml").exists() && !dir.join("og.yaml").exists());
    p.run("build");
    assert!(card() == original);
}

#[test]
fn native_html_og_uses_css_and_invalidates_cache() {
    let p = Project::new("og-html");
    p.run("create --no-interactive");

    p.write(
        "content/index.md",
        "---\ntitle: 'A & B <raw> {{date}}'\npublish: true\n---\nHello",
    );
    p.run("build");
    let card = || fs::read(p.0.join("public/index-og-image.webp")).unwrap();
    let original = card();
    p.run("component eject og --html");
    assert!(!p.0.join("themes/default/og.yaml").exists());
    assert!(
        p.run("component list")
            .lines()
            .any(|s| s.starts_with("og ") && s.contains("local"))
    );

    p.run("build");
    let first = card();
    assert!(first == original);
    let css = "themes/default/og/style.css";
    p.write(
        css,
        &p.read(css).replace("var(--color-background)", "#124578"),
    );
    p.run("build");
    let second = card();
    assert!(first != second);
    let decoded = image::load_from_memory(&second).unwrap().to_rgba8();
    assert_eq!(decoded.get_pixel(0, 0).0, [18, 69, 120, 255]);
    assert!(
        decoded
            .enumerate_pixels()
            .any(|(_, y, px)| (120..285).contains(&y) && px.0 != [18, 69, 120, 255])
    );
    p.write(
        "themes/default/og/template.html",
        "<article><h1>Other</h1></article>",
    );
    p.run("build");
    assert!(card() != second);
    p.run("component reset og --yes");
    p.run("build");
    assert!(card() == original);
    assert!(!p.0.join(css).exists());
    assert!(
        fs::read_dir(p.0.join(".glint/backups"))
            .unwrap()
            .any(|entry| entry.unwrap().path().join("og/style.css").is_file())
    );
}

#[test]
fn plugin_switches_and_links() {
    let p = Project::new("switches");
    p.run("create --no-interactive --full");
    let base = p.read("glint.config.yaml");
    let build = |cfg: &str| {
        p.write("glint.config.yaml", cfg);
        p.run("build --no-og");
    };
    let exists = |file: &str| p.0.join("public").join(file).exists();
    let page = || p.read("public/lab/detail.html");
    p.write(
        "content/lab/detail.md",
        r#"---
title: Detail
aliases: [old]
tags: [garden]
published: '2024-02-11'
modified: '2025-03-25'
---
## First

==highlight== ~~strike~~ [[small]] #inline

> [!tip]+ Test

## Second

| a | b |
|---|---|
| c | d |

[external](https://example.org/)

![image](https://example.org/image.png)

```ts
const key = 1
```
"#,
    );
    p.write("content/archive/small.md", "[detail](../lab/detail.md)");
    build(&base);
    for path in [
        "old.html",
        "favicon.ico",
        "CNAME",
        "tags/index.html",
        "archive/index.html",
        "sitemap.xml",
        "index.xml",
    ] {
        assert!(exists(path), "{path}");
    }
    for marker in [
        "<mark",
        "<del",
        "<table",
        "role=\"anchor\"",
        "--shiki-light",
        "article:published_time",
        "article:modified_time",
        "../archive/small",
    ] {
        assert!(page().contains(marker), "{marker}");
    }
    let mut cfg = base.clone();
    for plugin in [
        "created-modified-date",
        "syntax-highlighting",
        "obsidian-flavored-markdown",
        "description",
        "alias-redirects",
        "favicon",
        "cname",
        "folder-page",
        "tag-page",
        "enableRSS",
    ] {
        cfg = cfg.replace(&format!("{plugin}: true"), &format!("{plugin}: false"));
    }
    build(&cfg);
    for path in [
        "old.html",
        "favicon.ico",
        "CNAME",
        "tags/index.html",
        "archive/index.html",
        "index.xml",
    ] {
        assert!(!exists(path), "{path}");
    }
    assert!(exists("sitemap.xml"));
    let html = page();
    for marker in [
        "==highlight==",
        "[[small]]",
        "[!tip]+",
        "<del",
        "<table",
        "min read",
        "const key",
    ] {
        assert!(html.contains(marker), "{marker}");
    }
    for marker in [
        "--shiki-light",
        "article:published_time",
        "article:modified_time",
        "<time ",
        "tags/inline",
        "No description provided",
        "name=\"description\"",
    ] {
        assert!(!html.contains(marker), "{marker}");
    }
    let index: serde_json::Value =
        serde_json::from_str(&p.read("public/static/contentIndex.json")).unwrap();
    assert!(index["lab/detail"].get("date").is_none());
    for (strategy, href) in [("absolute", "../small"), ("relative", "./small")] {
        build(&base.replace("github-flavored-markdown: true","github-flavored-markdown: false").replace("enableSiteMap: true","enableSiteMap: false").replace("shortest",&format!("{strategy}\n    lazyLoad: true\n    openLinksInNewTab: true\n    externalLinkIcon: false")));
        let html = page();
        for marker in [
            "~~strike~~",
            "<mark",
            "target=\"_blank\"",
            "loading=\"lazy\"",
            &format!("href=\"{href}\""),
        ] {
            assert!(html.contains(marker), "{marker}");
        }
        for marker in ["<table", "<del", "role=\"anchor\"", "external-icon"] {
            assert!(!html.contains(marker), "{marker}");
        }
        assert!(!exists("sitemap.xml") && exists("index.xml"));
    }
    build(&base.replace("content-page: true", "content-page: false"));
    assert!(
        !exists("lab/detail.html") && exists("archive/index.html") && exists("tags/index.html")
    );
}

fn create_legacy_site(p: &Project) {
    p.run("create --no-interactive");
    let mut legacy: serde_json::Value =
        serde_yaml::from_str(glint::units::embedded::DEFAULT_CONFIG_YAML).unwrap();
    legacy["configuration"]["theme"]["name"] = "quartz".into();
    legacy["configuration"]["baseUrl"] = "example.com".into();
    let plugins = legacy["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plugin| {
            let name = plugin["source"].as_str().unwrap();
            let enabled = name != "explicit-publish" && plugin["enabled"] == true;
            (name.to_owned(), enabled.into())
        })
        .collect::<serde_json::Map<_, _>>();
    legacy["plugins"] = plugins.into();
    p.write(
        "glint.config.yaml",
        &serde_yaml::to_string(&legacy).unwrap(),
    );
}

#[test]
fn locale_sidebar_and_footer() {
    let p = Project::new("localized");
    create_legacy_site(&p);
    let base = p
        .read("glint.config.yaml")
        .replace(
            "table-of-contents: true",
            "table-of-contents: {layout: {position: left, priority: 5, display: desktop-only}}",
        )
        .replace("footer: true", "footer: {layout: {display: mobile-only}}")
        .replace(
            "comments: false",
            "comments: {options: {options: {optIn: true, repo: a/b, repoId: x, category: C, categoryId: y}}}",
        );
    p.write(
        "content/detail.md",
        "---\nmodified: '2025-03-25'\ntags: [garden]\n---\n## First\n\n## Second\n\n## Last",
    );
    p.write("content/index.md", "[[detail]]");
    for (locale, dir, date, toc, backlinks, footer, error) in [
        (
            "ar-SA",
            "rtl",
            "٢٥ مارس ٢٠٢٥",
            "فهرس المحتويات",
            "وصلات العودة",
            "أُنشئ باستخدام",
            "غير موجود",
        ),
        (
            "ja-JP",
            "ltr",
            "2025年3月25日",
            "目次",
            "バックリンク",
            "作成",
            "ページが存在しないか、非公開設定になっています。",
        ),
    ] {
        p.write("glint.config.yaml", &base.replace("en-US", locale));
        p.run("build --no-og");
        let html = p.read("public/detail.html");
        for marker in [
            date,
            toc,
            backlinks,
            footer,
            "class=\"giscus\"",
            "class=\"search-button\"",
            "class=\"explorer\"",
            "class=\"graph\"",
            "<div class=\"mobile-only\"><footer",
            &format!("dir=\"{dir}\""),
        ] {
            assert!(html.contains(marker), "{marker}");
        }
        let pos = html
            .find("<div class=\"desktop-only\"><div class=\"toc\"")
            .unwrap();
        assert!(pos < html.find("data-glint-plugin=\"page-title\"").unwrap());
        assert!(p.read("public/404.html").contains(error));
    }
}

#[test]
fn hard_line_breaks_are_opt_in_and_only_change_text_line_endings() {
    let p = Project::new("hard-line-breaks");
    p.write(
        "content/index.md",
        "First line\r\nSecond line\n\nThird line  \nFourth line\n\n```\nCode line\nCode continuation\n```\n",
    );
    for (settings, enabled) in [
        ("  obsidian-flavored-markdown: true", true),
        ("  obsidian-flavored-markdown: false", false),
        (
            "  obsidian-flavored-markdown: {strictLineBreaks: true}",
            false,
        ),
        (
            "  obsidian-flavored-markdown: {strictLineBreaks: false}",
            true,
        ),
        (
            "  obsidian-flavored-markdown: false\n  hard-line-breaks: true",
            true,
        ),
    ] {
        p.write(
            "glint.config.yaml",
            &format!(
                "configuration:\n  pageTitle: Line breaks\n  baseUrl: example.com\nplugins:\n{settings}\n"
            ),
        );
        p.run("build --no-og");
        let html = p.read("public/index.html");
        assert_eq!(html.contains("First line<br"), enabled, "{settings}");
        assert!(html.contains("Third line<br"), "{settings}");
        assert!(html.contains("Code line\nCode continuation"), "{settings}");
        assert!(html.contains("Second line</p>"), "{settings}");
    }
}

#[test]
fn omits_description_metadata_when_a_page_has_no_description() {
    let p = Project::new("missing-description");
    create_legacy_site(&p);
    p.write(
        "content/index.md",
        "---\ntitle: Start\ntags: [example]\n---\nGenerated text.",
    );
    p.write("content/diagram.canvas", r#"{"nodes":[],"edges":[]}"#);
    p.write(
        "content/detail.md",
        "---\ntitle: Details\ndescription: Own\nsocialDescription: Social & preview\n---\nBody text.",
    );
    p.run("build --no-og");

    for path in ["diagram.canvas.html", "tags/example.html"] {
        let html = p.read(&format!("public/{path}"));
        let title = html
            .split_once("<title>")
            .unwrap()
            .1
            .split_once("</title>")
            .unwrap()
            .0;
        for name in [
            "name=\"description\"",
            "name=\"twitter:description\"",
            "property=\"og:description\"",
        ] {
            assert!(!html.contains(name), "{path}: unexpected {name}");
        }
        assert!(
            html.contains(&format!("property=\"og:image:alt\" content=\"{title}\"")),
            "{path}"
        );
    }
    let detail = p.read("public/detail.html");
    for name in [
        "name=\"description\"",
        "name=\"twitter:description\"",
        "property=\"og:description\"",
    ] {
        assert!(detail.contains(&format!("{name} content=\"Social &amp; preview\"")));
    }
    assert!(
        p.read("public/index.html")
            .contains("name=\"description\" content=\"Generated text.\"")
    );
}

#[test]
fn font_sources_and_plugin_roles() {
    let p = Project::new("fonts");
    create_legacy_site(&p);
    p.write("content/lab/detail.md", "# Fonts");
    let base = p.read("glint.config.yaml");
    let build = |cfg: String| {
        p.write("glint.config.yaml", &cfg);
        p.run("build --no-og");
        p.read("public/lab/detail.html")
    };
    let html = build(base.replace("cdnCaching: true", "cdnCaching: false"));
    assert!(html.contains("../static/fonts/glint-fonts.css"));
    assert!(!html.contains("fonts.googleapis.com"));
    let css = p.read("public/static/fonts/glint-fonts.css");
    for name in ["Plus Jakarta Sans", "Inter", "JetBrains Mono"] {
        assert!(css.contains(name));
    }
    assert_eq!(css.matches("url(").count(), 4);
    for src in css.split("url(").skip(1) {
        let name = src.split_once(')').unwrap().0;
        assert!(
            fs::read(p.0.join("public/static/fonts").join(name))
                .unwrap()
                .starts_with(b"wOF2")
        );
    }
    let html = build(base.replace(
        "header: Plus Jakarta Sans",
        "header: Outfit\n      h1: Lora\n      interface: Lora",
    ));
    assert!(html.contains("family=Outfit") && !html.contains("family=Lora"));
    let styles = || {
        fs::read_dir(p.0.join("public/static"))
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("resource-style-")
            })
            .map(|e| fs::read_to_string(e.path()).unwrap())
            .collect::<String>()
    };
    let html = build(
        base.replace(
            "configuration:",
            "configuration:\n  fonts: {body: Lora, fontOrigin: googleFonts}",
        )
        .replace(
            "fontOrigin: googleFonts\n    cdnCaching",
            "fontOrigin: local\n    cdnCaching",
        ),
    );
    assert!(html.contains("family=Lora") && styles().contains("--font-text-override:Lora"));
    let css = styles();
    assert!(css.contains(r#"--font-text-override:Lora, "Lora Fallback", serif"#));
    assert!(css.contains(r#"font-family:"Lora Fallback";src:local("Times New Roman")"#));
    assert!(css.contains("font-weight:550 900;ascent-override:"));
    assert!(css.contains("line-gap-override:") && css.contains("size-adjust:"));
    build(base.replace("fontOrigin: googleFonts", "fontOrigin: local"));
    assert!(!styles().contains("size-adjust:"));
    let html = build(base.replace(
        "configuration:",
        "configuration:\n  fonts: {enabled: false, body: Lora}",
    ));
    assert!(
        !html.contains("family=Lora")
            && !styles().contains("@layer glint-fonts")
            && !styles().contains("--h1-font")
    );
}

#[test]
fn markdown_listings_and_shortlinks() {
    let p = Project::new("listings");
    p.run("create --no-interactive --full");
    let config = p.read("glint.config.yaml").replace(
        "short-permalinks: true",
        "short-permalinks:\n    optIn: true\n    prefix: go",
    );
    p.write("glint.config.yaml", &config);
    p.write("content/lab/index.md", "Folder introduction");
    p.write("content/tags/botany.md", "Tag introduction");
    p.write(
        "content/lab/child.md",
        "---\ntitle: Child\ntags: [botany]\nshortlink: plant\n---\nLeaf",
    );
    p.run("build --no-og");
    for (path, intro) in [
        ("lab/index", "Folder introduction"),
        ("tags/botany", "Tag introduction"),
        ("tags/index", "Tag introduction"),
    ] {
        let html = p.read(&format!("public/{path}.html"));
        assert!(
            html.contains(intro) && html.contains("section-li") && html.contains("lab/child"),
            "{path}"
        );
    }
    assert!(p.read("public/go/plant.html").contains("lab/child"));
    let child = p.read("public/lab/child.html");
    assert!(child.contains("short-permalink-copy") && child.contains("go/plant"));
    assert!(
        !p.read("public/lab/index.html")
            .contains("short-permalink-copy")
    );
    p.write(
        "glint.config.yaml",
        &config.replace("folder-page: true", "folder-page: false"),
    );
    p.run("build --no-og");
    let folder = p.read("public/lab/index.html");
    assert!(folder.contains("Folder introduction") && !folder.contains("section-li"));
    p.write(
        "glint.config.yaml",
        &config.replace("prefix: go", "prefix: ../go"),
    );
    p.cli("build --no-og", "", false);
}

#[test]
fn accessible_math_from_yaml() {
    let p = Project::new("mathml");
    p.run("create --no-interactive --full");
    p.write("content/index.md", r"Inline $\ratio{a}{b}$");
    let cfg = p.read("glint.config.yaml").replace(
        "latex: true",
        r"latex:
    customMacros:
      '\ratio': '\frac{#1}{#2}'
    katexOptions:
      output: htmlAndMathml",
    );
    p.write("glint.config.yaml", &cfg);
    p.run("build --no-og");
    let page = p.read("public/index.html");
    assert!(page.contains("<mfrac>") && page.contains(r#"class="katex-html" aria-hidden="true""#));
    assert!(page.contains(r#"encoding="application/x-tex">\ratio{a}{b}"#));
}

#[test]
fn reports_unknown_theme_and_missing_local_plugin() {
    let p = Project::new("config-errors");
    p.run("create --no-interactive --title T");
    let cfg = p
        .read("glint.config.yaml")
        .replace("    name: default", "    name: ghost-theme");
    p.write("glint.config.yaml", &cfg);
    let err = p.fails("build");
    assert!(
        err.contains("Unknown theme 'ghost-theme'"),
        "unclear theme error: {err}"
    );
    assert!(!err.contains("os error 2"), "raw theme error: {err}");

    let cfg = cfg
        .replace("    name: ghost-theme", "    name: default")
        .replace(
            "plugins:\n",
            "plugins:\n  ./plugins/ghost:\n    enabled: true\n",
        );
    p.write("glint.config.yaml", &cfg);
    let err = p.fails("build");
    assert!(
        err.contains("Local plugin not found: plugins/ghost/plugin.yaml"),
        "unclear plugin error: {err}"
    );
    assert!(!err.contains("os error 2"), "raw plugin error: {err}");
}

#[test]
fn resizes_custom_icon_and_rejects_unreadable_icons() {
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x02, 0x00, 0x00, 0x00, 0x4b,
        0x6d, 0x29, 0xdc, 0x00, 0x00, 0x00, 0x14, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x3c,
        0x21, 0x67, 0xc3, 0x80, 0x0d, 0x30, 0x61, 0x15, 0x1d, 0xb4, 0x12, 0x00, 0xe7, 0xe0, 0x01,
        0x32, 0x67, 0x1f, 0xda, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42,
        0x60, 0x82,
    ];
    let p = Project::new("favicon");
    p.run("create --no-interactive --title F");
    fs::create_dir_all(p.0.join("static")).unwrap();
    fs::write(p.0.join("static/icon.png"), PNG).unwrap();
    p.run("build --no-og");
    let fav = fs::read(p.0.join("public/favicon.ico")).unwrap();
    assert!(fav.starts_with(b"\x89PNG"), "favicon is not a PNG");

    fs::write(p.0.join("static/icon.png"), b"not an image").unwrap();
    let err = p.fails("build --no-og");
    assert!(
        err.contains("icon.png must be a supported image"),
        "unclear favicon error: {err}"
    );
    assert!(
        !err.contains("invalid type: null"),
        "raw favicon error: {err}"
    );
}

#[test]
fn default_static_uses_brand_and_static_flag_overrides_assets() {
    let p = Project::new("brand-static");
    p.run("create --no-interactive --title B");
    p.run("build --no-og");

    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let brand = repo.join("rust/app/src/units/brand");
    let custom = p.0.join("custom-static");
    fs::create_dir(&custom).unwrap();
    fs::copy(brand.join("og-image.png"), custom.join("icon.png")).unwrap();
    fs::copy(brand.join("icon.png"), custom.join("og-image.png")).unwrap();
    assert_eq!(
        fs::read(p.0.join("public/static/icon.png")).unwrap(),
        fs::read(brand.join("icon.png")).unwrap()
    );
    assert_eq!(
        fs::read(p.0.join("public/static/og-image.png")).unwrap(),
        fs::read(brand.join("og-image.png")).unwrap()
    );
    assert_eq!(
        fs::read(p.0.join("public/static/glint.svg")).unwrap(),
        fs::read(brand.join("glint.svg")).unwrap()
    );
    assert!(p.0.join("public/favicon.ico").is_file());

    let custom_static = custom.canonicalize().unwrap();
    p.cli(
        &format!("build --no-og --static {}", custom_static.display()),
        "",
        true,
    );
    assert_eq!(
        fs::read(p.0.join("public/static/icon.png")).unwrap(),
        fs::read(custom.join("icon.png")).unwrap()
    );
    assert_eq!(
        fs::read(p.0.join("public/static/og-image.png")).unwrap(),
        fs::read(custom.join("og-image.png")).unwrap()
    );
    assert!(!p.0.join("public/static/glint.svg").exists());
    let err = p.fails("build --no-og --static missing-static-dir");
    assert!(
        err.contains("Static assets directory not found"),
        "unclear static directory error: {err}"
    );
}

#[test]
fn plugin_order_controls_local_asset_order() {
    let p = Project::new("plugin-order");
    p.run("create --no-interactive --title O");
    for (name, color) in [("pa", "red"), ("pb", "blue")] {
        p.write(
            &format!("plugins/{name}/plugin.yaml"),
            &format!("name: \"{name}\"\nversion: 1.0.0\nassets:\n  styles: [style.css]\n"),
        );
        p.write(
            &format!("plugins/{name}/style.css"),
            &format!(".order-probe {{ color: {color}; }}\n"),
        );
    }
    let base = p.read("glint.config.yaml");
    let config = |a: u32, b: u32| {
        base.replace(
            "plugins:\n",
            &format!(
                "plugins:\n  ./plugins/pa:\n    enabled: true\n    order: {a}\n  ./plugins/pb:\n    enabled: true\n    order: {b}\n"
            ),
        )
    };
    p.write("glint.config.yaml", &config(10, 90));
    p.run("build --no-og");
    let css = p.asset("component-");
    let red = css.find(".order-probe { color: red; }").unwrap();
    let blue = css.find(".order-probe { color: blue; }").unwrap();
    assert!(red < blue, "pa should render before pb");

    p.write("glint.config.yaml", &config(90, 10));
    p.run("build --no-og");
    let css = p.asset("component-");
    let red = css.find(".order-probe { color: red; }").unwrap();
    let blue = css.find(".order-probe { color: blue; }").unwrap();
    assert!(blue < red, "pb should render before pa after reordering");
}

#[test]
fn build_uses_the_selected_public_url_for_subpaths_and_metadata() {
    let project = Project::new("subpath");
    project.run("create --no-interactive --baseUrl example.com/team/docs/");
    project.write(
        "content/index.md",
        include_str!("../../../fixtures/subpath/content/index.md"),
    );
    project.write(
        "content/team/topic.md",
        include_str!("../../../fixtures/subpath/content/team/topic.md"),
    );

    project.run("build --no-og --strict-links");
    assert!(
        project
            .read("public/index.html")
            .contains(r#"data-basepath="/team/docs""#)
    );
    assert!(
        project
            .read("public/404.html")
            .contains(r#"href="/team/docs""#)
    );

    let build = |args: &[&str], env_url: &str| {
        Command::new(env!("CARGO_BIN_EXE_glint"))
            .current_dir(&project.0)
            .args(["build", "--no-og"])
            .args(args)
            .env("GLINT_BASE_URL", env_url)
            .output()
            .unwrap()
    };

    let output = build(
        &["--base-url", "http://example.org:8080/group/notes/"],
        "bad?",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let topic = project.read("public/team/topic.html");
    assert!(topic.contains(r#"data-basepath="/group/notes""#));
    assert!(topic.contains(r#"href="http://example.org:8080/group/notes/team/topic""#));
    assert!(topic.contains(r#"href="..""#) || topic.contains(r#"href="../""#));
    let missing = project.read("public/404.html");
    assert!(missing.contains(r#"href="/group/notes""#));
    assert!(missing.contains(r#"fetch("/group/notes/static/pageIndex.json")"#));
    for file in ["sitemap.xml", "index.xml"] {
        assert!(
            project
                .read(&format!("public/{file}"))
                .contains("http://example.org:8080/group/notes/team/topic")
        );
    }

    let output = build(&[], "https://preview.example.org");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        project
            .read("public/404.html")
            .contains(r#"fetch("/static/pageIndex.json")"#)
    );
    assert!(
        project
            .read("public/sitemap.xml")
            .contains("https://preview.example.org/team/topic")
    );

    for bad_url in [
        "https://example.org/?q=",
        "example.org/#",
        "https://user@example.org",
        "ftp://example.org",
    ] {
        let output = build(&[], bad_url);
        assert!(!output.status.success(), "{bad_url}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("GLINT_BASE_URL"));
    }
}

#[test]
fn resolves_slug_links_under_a_subpath() {
    let project = Project::new("slug-links");
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    project.write("glint.config.yaml", &project.run("config defaults"));
    let output = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&project.0)
        .args([
            "build",
            "--no-og",
            "--check-links",
            "--base-url",
            "example.test/subpath",
        ])
        .arg("-d")
        .arg(repo.join("fixtures/slug-links/content"))
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
    assert!(
        log.contains("Broken links (1)") && log.contains("area/source -> missing"),
        "{log}"
    );
    let source = project.read("public/area/source.html");
    let base = url::Url::parse("https://example.test/subpath/area/source").unwrap();
    assert!(source.contains(&format!(r#"rel="canonical" href="{base}""#)));
    for (label, href, slug) in [
        ("heading", "../area/topic#example-heading", "area/topic"),
        ("block", "../area/topic#^sample", "area/topic"),
        ("exact root", "../rooted", "rooted"),
        ("folder", "../area/guide/", "area/guide/index"),
        ("alias", "../destination", "destination"),
        ("permalink", "../destination", "destination"),
        ("missing", "../missing", "missing"),
        ("asset", "../area/diagram.svg", "area/diagram.svg"),
    ] {
        let (before, _) = source.split_once(&format!(">{label}</a>")).unwrap();
        let (_, link) = before.rsplit_once("<a ").unwrap();
        assert!(link.contains(&format!(r#"href="{href}""#)), "{link}");
        assert!(link.contains(&format!(r#"data-slug="{slug}""#)), "{link}");
        assert_eq!(link.contains("broken"), label == "missing");
        assert!(base.join(href).unwrap().path().starts_with("/subpath/"));
    }
    let topic = project.read("public/area/topic.html");
    let backlinks = topic.split_once(r#"class="backlinks"#).unwrap().1;
    assert_eq!(backlinks.matches(r#"href="../area/source""#).count(), 1);
}

#[test]
fn media_embeds_use_players_and_reach_bases() {
    let p = Project::new("media-embeds");
    p.write(
        "glint.config.yaml",
        "configuration:\n  pageTitle: Media\nplugins:\n  canvas-page: true\n  bases-page: true\n  encrypted-pages: true\n",
    );
    for file in [
        "Tone.mp3",
        "Clip.webm",
        "Paper.pdf",
        "Old.3gp",
        "Pic.png",
        "Hidden.png",
    ] {
        p.write(&format!("content/files/{file}"), "x");
    }
    p.write(
        "content/sub/index.md",
        "![[Tone.mp3#t=5]]\n\n![[Clip.webm|300x200]]\n\n![[Paper.pdf#page=2&height=400]]\n\n![[Old.3gp]]\n\n\
         ![Talk](../files/Tone.mp3)\n\n![](https://example.com/a.pdf)\n\n![[Gone.mp4]]\n\n![[Pic.png]]\n\n[[Tone.mp3]]\n",
    );
    p.write("content/Copy.md", "![[sub/index]]");
    p.write(
        "content/Vault.md",
        "---\npassword: example\n---\n![[Hidden.png]]",
    );
    p.write(
        "content/Board.canvas",
        r##"{"nodes":[{"id":"a","type":"file","file":"files/Paper.pdf","subpath":"#page=2","x":0,"y":0,"width":300,"height":200},
        {"id":"b","type":"file","file":"files/Clip.webm","x":400,"y":0,"width":300,"height":200}],"edges":[]}"##,
    );
    p.write(
        "content/All.base",
        "formulas:\n  first: image(file.embeds[6])\n  self: image(file)\nviews:\n  - {type: table, name: Plain, order: [file.name]}\n  \
         - {type: table, name: First, filters: 'file.folder == \"sub\"', order: [formula.first]}\n  \
         - {type: cards, name: Files, filters: 'file.ext != \"md\"', image: file.file, order: [file.name]}\n",
    );
    p.run("build --no-og");

    let html = p.read("public/sub/index.html");
    for expected in [
        r#"<audio aria-label="Tone.mp3" controls preload="metadata" src="../files/tone.mp3#t=5">"#,
        r#"src="../files/clip.webm" style="width:300px;height:200px;"></video>"#,
        r#"<iframe class="pdf" title="Paper.pdf" loading="lazy" src="../files/paper.pdf#page=2" style="height:400px;">"#,
        r#"<audio aria-label="Old.3gp""#,
        r#"<audio aria-label="Talk""#,
        "“Gone.mp4” could not be found.",
        r#"href="../files/tone.mp3""#,
    ] {
        assert!(html.contains(expected), "{expected}");
    }
    assert!(!html.contains(r#"<iframe src="https://example.com"#));
    assert!(
        p.read("public/copy.html")
            .contains(r#"src="./files/paper.pdf#page=2""#)
    );
    let board = p.read("public/board.canvas.html");
    assert!(board.contains(r#"src="./files/paper.pdf#page=2"></iframe>"#));
    assert!(board.contains(r#"src="./files/clip.webm"></video>"#));

    let base = p.read("public/all.base.html");
    let views: Vec<_> = base.split(r#"tabindex="0" data-view-index=""#).collect();
    let view = |name: &str| *views.iter().find(|part| part.starts_with(name)).unwrap();
    assert!(
        !view("0").contains("Tone.mp3"),
        "Rows need a file.ext filter"
    );
    assert!(view("1").contains(r#"<img class="bases-image" src="./files/pic.png""#));
    let files = view("2");
    assert!(files.contains("url(&quot;./files/pic.png&quot;)"));
    assert!(files.contains("Tone.mp3") && !files.contains("url(&quot;./files/tone.mp3"));
    assert!(
        !base.contains("Hidden.png"),
        "Protected notes keep their file names"
    );
}

#[test]
fn renders_lazy_tweet_embeds() {
    let p = Project::new("tweet-html");
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut config: serde_json::Value =
        serde_yaml::from_str(include_str!("../../../fixtures/site/glint.config.yaml")).unwrap();
    config["plugins"]["explicit-publish"] = false.into();
    p.write(
        "glint.config.yaml",
        &serde_yaml::to_string(&config).unwrap(),
    );
    let result = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&p.0)
        .args(["build", "--no-og"])
        .arg("-d")
        .arg(repo.join("fixtures/tweets/content"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for file in ["public/posts.html", "public/copy.html"] {
        let html = p.read(file);
        assert!(html.contains(r#"href="https://x.com/example/status/1234567890123456789""#));
        assert!(html.contains("Tweet by @example"));
        assert_eq!(html.matches("<glint-tweet ").count(), 2);
        assert!(html.contains(r#"data-id="9876543210987654321""#));
    }
    assert!(
        p.asset("postscript-")
            .contains("platform.twitter.com/widgets.js")
    );
    assert!(
        p.read("public/static/contentIndex.json")
            .contains("Tweet by @example")
    );
}

#[cfg(unix)]
#[test]
fn only_explicit_self_hosting_downloads_custom_fonts() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new("offline");
    create_legacy_site(&p);
    p.write(
        "content/index.md",
        "![](https://twitter.com/example/status/12345)",
    );
    p.write("bin/curl", r#"#!/bin/sh
for url do :; done
echo "$url" >> "$CURL_LOG"
case "$url" in
  https://fonts.googleapis.com/*) echo '@font-face{src:url(https://fonts.gstatic.com/example.woff2)}' ;;
  https://fonts.gstatic.com/example.woff2) echo 'synthetic font' ;;
  *) exit 1 ;;
esac
"#);
    fs::set_permissions(p.0.join("bin/curl"), fs::Permissions::from_mode(0o755)).unwrap();
    let base = p.read("glint.config.yaml");
    let log = p.0.join("requests");
    let build = |config: &str| {
        p.write("glint.config.yaml", config);
        Command::new(env!("CARGO_BIN_EXE_glint"))
            .current_dir(&p.0)
            .env_remove("QUARTZ_OFFLINE")
            .env("PATH", p.0.join("bin"))
            .env("CURL_LOG", &log)
            .args(["build", "--no-og"])
            .output()
            .unwrap()
    };
    let custom = base.replace("Plus Jakarta Sans", "Example Sans");
    for config in [
        &base,
        &custom,
        &base.replace("cdnCaching: true", "cdnCaching: false"),
    ] {
        let result = build(config);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(p.read("public/index.html").contains("<glint-tweet "));
        assert!(!log.exists());
    }
    let implicit = custom.replace(
        "configuration:",
        "configuration:\n  fonts: {fontOrigin: selfHosted}",
    );
    let result = build(&implicit);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("cdnCaching: false"));
    assert!(!log.exists());
    let result = build(&custom.replace("cdnCaching: true", "cdnCaching: false"));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let requests = p.read("requests");
    assert_eq!(requests.lines().count(), 2);
    assert!(requests.starts_with("https://fonts.googleapis.com/"));
    assert!(requests.ends_with("https://fonts.gstatic.com/example.woff2\n"));
    assert!(
        !p.read("public/static/fonts/glint-fonts.css")
            .contains("https:")
    );
}

#[test]
fn applies_component_layout_to_rendered_pages() {
    let p = Project::new("component-layout");
    let config = include_str!("../../../fixtures/component-layout/glint.config.yaml");
    let marker = |name: &str| format!(r#"data-glint-plugin="{name}""#);
    p.write(
        "content/index.md",
        include_str!("../../../fixtures/component-layout/content/index.md"),
    );
    p.write(
        "content/Board.canvas",
        include_str!("../../../fixtures/component-layout/content/Board.canvas"),
    );
    p.write(
        "content/Records.base",
        include_str!("../../../fixtures/component-layout/content/Records.base"),
    );
    p.write("glint.config.yaml", "configuration: {}\nplugins: {}\n");
    p.run("build --no-og");
    let html = p.read("public/index.html");
    let (_, body) = html.split_once(r#"class="left sidebar""#).unwrap();
    let (left, _) = body.split_once("</aside>").unwrap();
    let mut previous = 0;
    for name in [
        "page-title",
        "search",
        "darkmode",
        "reader-mode",
        "explorer",
    ] {
        let position = left.find(&marker(name)).unwrap();
        assert!(position > previous, "{name}");
        previous = position;
    }
    assert!(left.contains("flex-direction: row; flex-wrap: nowrap; gap: 0.5rem;"));
    assert!(p.read("public/404.html").contains(&marker("footer")));

    p.write("glint.config.yaml", config);
    p.run("build --no-og");
    let html = p.read("public/index.html");
    assert!(!html.contains(&marker("explorer")));
    let (_, body) = html.split_once(r#"class="left sidebar""#).unwrap();
    let (left, rest) = body.split_once("</aside>").unwrap();
    assert!(!left.contains(&marker("search")));
    assert!(left.contains("flex-direction: column; flex-wrap: nowrap; gap: 2rem;"));
    assert!(left.contains("flex-grow: 1; flex-shrink: 0;"));
    assert!(left.find(&marker("reader-mode")).unwrap() < left.find(&marker("darkmode")).unwrap());
    let (_, header) = rest.split_once("<header>").unwrap();
    assert!(
        header
            .split_once("</header>")
            .unwrap()
            .0
            .contains(&marker("page-title"))
    );
    let (_, before_body) = rest.split_once(r#"class="popover-hint""#).unwrap();
    assert!(
        before_body.find(&marker("table-of-contents")).unwrap()
            < before_body.find(&marker("article-title")).unwrap()
    );
    let (_, right) = rest.split_once(r#"class="right sidebar""#).unwrap();
    let right = right.split_once("</aside>").unwrap().0;
    assert!(right.contains(&marker("search")));
    assert!(right.contains("flex-direction: column; flex-wrap: nowrap; gap: 2rem;"));
    assert!(right.contains(r#"class="flex-component desktop-only""#));
    assert!(!right.contains(&marker("table-of-contents")));

    let canvas = p.read("public/board.canvas.html");
    assert!(
        canvas
            .split_once(r#"class="canvas-stage""#)
            .unwrap()
            .0
            .contains(&marker("search"))
    );
    let bases = p.read("public/records.base.html");
    assert!(
        bases
            .split_once(r#"class="page-footer""#)
            .unwrap()
            .1
            .split_once("</main>")
            .unwrap()
            .0
            .contains(&marker("footer"))
    );
    assert!(!p.read("public/404.html").contains(&marker("footer")));

    p.write(
        "glint.config.yaml",
        &config.replace("left: [search]", "right: [search]"),
    );
    let error = p.fails("build --no-og");
    assert!(
        error.contains("layout.byPageType.canvas.positions.right"),
        "{error}"
    );
    assert!(error.contains("search"), "{error}");
}

#[test]
fn renders_project_templates_and_local_widgets_at_build_time() {
    let p = Project::new("markup-overrides");
    p.write(
        "content/index.md",
        "---\ntitle: 'A & B'\n---\n## Example\n\nA [[notes/leaf|note]].",
    );
    p.write("content/notes/leaf.md", "---\ntags: [blue]\n---\nA leaf.");
    p.write(
        "content/Board.canvas",
        include_str!("../../../fixtures/component-layout/content/Board.canvas"),
    );
    p.write(
        "content/Records.base",
        include_str!("../../../fixtures/component-layout/content/Records.base"),
    );
    p.write(
        "glint.config.yaml",
        r#"
configuration:
  pageTitle: Template fixture
  baseUrl: example.com
  labels:
    search: 'Find <notes>'
    searchPlaceholder: 'Choose & search'
plugins:
  ./plugins/banner:
    message: '<strong>Local & visible</strong>'
layout:
  byPageType:
    content:
      positions:
        header: [./plugins/banner]
    canvas:
      positions:
        left: [./plugins/banner]
    "404":
      positions:
        footer: [./plugins/banner]
"#,
    );
    p.run("plugin create banner --widget");
    p.write(
        "plugins/banner/widget.html",
        r#"<aside class="local-banner" data-kind="{{pageType}}">{{options.message}}</aside>"#,
    );
    p.run("component eject page-shell --html");
    let shell = p.read("components/page-shell/template.html");
    p.write(
        "components/page-shell/template.html",
        &shell.replace("<html ", "<html data-shell=\"custom\" "),
    );
    p.run("component eject article-title --html");
    let path = "components/article-title/template.html";
    assert_eq!(p.read(path), "{{{open}}}{{{content}}}{{{close}}}");
    p.write(
        path,
        r#"<section class="custom-title" data-title="{{title}}">{{{default}}}</section>"#,
    );
    p.fails("component eject article-title --html");
    for name in [
        "404",
        "folder-page",
        "tag-page",
        "canvas-page",
        "canvas-controls",
        "bases-page",
    ] {
        p.run(&format!("component eject {name} --html"));
        let content = if matches!(name, "folder-page" | "tag-page") {
            "{{{open}}}{{{article}}}<section>{{{listing}}}</section>{{{close}}}"
        } else {
            "{{{default}}}"
        };
        p.write(
            &format!("components/{name}/template.html"),
            &format!(r#"<div data-custom="{name}">{content}</div>"#),
        );
    }
    p.write("components/search/icons/1.svg",
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" class="local-search-icon"><circle cx="5" cy="5" r="4"/></svg>"#);
    p.run("build --no-og --cache-dir .glint-cache");

    let html = p.read("public/index.html");
    for marker in [
        r#"data-shell="custom""#,
        r#"data-title="A &amp; B""#,
        r#"id="glint-root""#,
        r#"data-slug="index""#,
        r#"data-basepath"#,
        r#"rel="canonical""#,
        "postscript-",
        "<h1",
        "A &amp; B</h1>",
        r#"class="search-button""#,
        "Find &lt;notes&gt;",
        r#"placeholder="Choose &amp; search""#,
        "local-search-icon",
        r#"<header><aside class="local-banner" data-kind="content">&lt;strong&gt;Local &amp; visible&lt;/strong&gt;</aside></header>"#,
    ] {
        assert!(html.contains(marker), "{marker}");
    }
    assert!(!html.contains("<strong>Local"));
    let canvas = p.read("public/board.canvas.html");
    assert!(canvas.contains(r#"data-custom="canvas-page""#));
    assert!(canvas.contains(r#"data-custom="canvas-controls""#));
    assert!(canvas.contains(r#"class="canvas-container""#));
    let (left, _) = canvas.split_once(r#"class="canvas-stage""#).unwrap();
    assert!(left.contains(r#"data-kind="canvas""#));
    let bases = p.read("public/records.base.html");
    assert!(bases.contains(r#"data-custom="bases-page""#));
    assert!(bases.contains(r#"data-initial-view="0""#));
    assert!(
        p.read("public/notes/index.html")
            .contains(r#"data-custom="folder-page""#)
    );
    assert!(
        p.read("public/tags/blue.html")
            .contains(r#"data-custom="tag-page""#)
    );
    let not_found = p.read("public/404.html");
    assert!(not_found.contains(r#"data-custom="404""#));
    assert!(not_found.contains(r#"data-kind="404""#));
    assert!(not_found.contains("window.location.replace"));

    p.write(
        "plugins/banner/widget.html",
        "<aside>Updated {{options.message}}</aside>",
    );
    p.run("build --no-og --cache-dir .glint-cache");
    assert!(
        p.read("public/index.html")
            .contains("Updated &lt;strong&gt;")
    );
    p.write(
        "components/content-page/template.html",
        "<article>{{title}}</article>",
    );
    p.run("build --no-og --cache-dir .glint-cache");
    p.write("content/notes/leaf.md", "[[index]]");
    let log = p.run("build --no-og --cache-dir .glint-cache");
    assert!(
        log.contains("Build cache hit") && !log.contains("Build cache fallback"),
        "{log}"
    );
    let html = p.read("public/index.html");
    assert!(html.contains("<article>A &amp; B</article>"));
    assert!(html.contains("data-glint-plugin=\"backlinks\""));
    p.write("plugins/banner/widget.html", "{{{options.message}}}");
    let error = p.fails("build --no-og --cache-dir .glint-cache");
    assert!(
        error.contains("widget.html") && error.contains("trusted HTML slot"),
        "{error}"
    );
}

#[test]
fn runs_versioned_markdown_hooks_in_order_and_bypasses_stale_artifacts() {
    let p = Project::new("markdown-hooks");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/build-hooks");
    for path in [
        "content/index.md",
        "content/target.md",
        "content/snippet.md",
        "plugins/annotate/plugin.yaml",
        "plugins/annotate/hooks.mjs",
        "plugins/annotate/heading.mjs",
        "plugins/finish/plugin.yaml",
        "plugins/finish/hooks.mjs",
    ] {
        p.write(path, &fs::read_to_string(fixture.join(path)).unwrap());
    }
    let config = fs::read_to_string(fixture.join("glint.config.yaml")).unwrap();
    let build = "build --no-og --cache-dir cache --jobs 4";
    p.write("glint.config.yaml", "configuration: {}\nplugins: {}\n");
    p.run(build);
    assert!(p.read("public/index.html").contains("Heading placeholder"));

    p.write("glint.config.yaml", &config);
    let log = p.run(build);
    assert!(log.contains("enabled Markdown hooks require a clean build"));
    let html = p.read("public/index.html");
    assert!(
        html.contains(r#"id="prepared-in-plugin-order-by-the-ast-hook""#),
        "{html}"
    );
    assert!(html.contains(r##"href="#prepared-in-plugin-order-by-the-ast-hook""##));
    assert!(html.contains("Transclusion body from the snippet."));
    assert!(html.contains(r#"id="html-only-hook""#));
    let target = p.read("public/target.html");
    assert!(target.contains(r#"data-glint-plugin="backlinks""#));
    assert!(target.contains(">Hooks fixture</a>"));
    let index = p.read("public/static/contentIndex.json");
    assert!(index.contains("Searchable AST marker"));
    assert!(!index.contains("HTML-only annotation"));

    p.write(
        "plugins/annotate/heading.mjs",
        "export const heading = 'after dependency edit';\n",
    );
    p.run(build);
    assert!(
        p.read("public/index.html")
            .contains("Prepared in plugin order after dependency edit")
    );

    p.write(
        "glint.config.yaml",
        &config.replace("prefix: Prepared", "prefix: Updated"),
    );
    p.run(build);
    assert!(
        p.read("public/index.html")
            .contains("Updated in plugin order after dependency edit")
    );

    let module = p.read("plugins/finish/hooks.mjs");
    p.write(
        "plugins/finish/hooks.mjs",
        "export const preMarkdown = () => ({invalid: true});",
    );
    let error = p.fails(build);
    for expected in [
        "Plugin finish",
        "preMarkdown",
        "index.md",
        "expected a string",
    ] {
        assert!(error.contains(expected), "{error}");
    }
    p.write(
        "plugins/finish/hooks.mjs",
        "export function preMarkdown() { throw new Error('Fixture failure'); }",
    );
    let error = p.fails(build);
    for expected in [
        "Plugin finish",
        "preMarkdown",
        "index.md",
        "Fixture failure",
    ] {
        assert!(error.contains(expected), "{error}");
    }
    p.write("plugins/finish/hooks.mjs", &module);
    let manifest = p.read("plugins/finish/plugin.yaml");
    p.write(
        "plugins/finish/plugin.yaml",
        &manifest.replace("apiVersion: 1", "apiVersion: 99"),
    );
    let error = p.fails(build);
    assert!(
        error.contains("plugins/finish/plugin.yaml") && error.contains("apiVersion: 1"),
        "{error}"
    );

    p.run("plugin create scaffold --build --widget");
    let scaffold = p.read("plugins/scaffold/plugin.yaml");
    assert!(scaffold.contains("apiVersion: 1") && scaffold.contains("widget:"));
    p.write(
        "glint.config.yaml",
        "configuration: {}\nplugins:\n  ./plugins/scaffold: true\n",
    );
    p.run(build);
    assert!(p.read("public/index.html").contains("Hello from Glint"));
}

#[test]
fn reports_source_files_that_cannot_publish_as_written() {
    let p = Project::new("source-warnings");
    p.write(
        "glint.config.yaml",
        "configuration:\n  pageTitle: Test\nplugins:\n  obsidian-plugin-excalidraw: false\n",
    );
    p.write("content/index.md", "Home");
    p.write("content/A b.md", "First");
    p.write("content/a-b.md", "Second");
    p.write("content/Broken.md", "---\ntitle: [open\n---\nBody");
    let output = p.output("build --no-og", "");
    assert!(output.status.success());
    let log = String::from_utf8(output.stderr).unwrap();
    assert!(log.contains("Broken.md: invalid frontmatter"), "{log}");
    assert!(
        log.contains("A b.md and a-b.md share the route /a-b. Only a-b.md is published"),
        "{log}"
    );
    assert!(p.read("public/a-b.html").contains("Second"));

    fs::write(p.0.join("content/Bytes.md"), b"bad \xff").unwrap();
    assert!(p.fails("build --no-og").contains("Bytes.md: "));
}

#[test]
fn drawing_viewer_is_opt_in_and_filters_scene_data() {
    let p = Project::new("excalidraw");
    let config = "configuration:\n  pageTitle: Test\nplugins:\n  obsidian-plugin-excalidraw: ";
    p.write("glint.config.yaml", &format!("{config}false"));
    p.write("content/index.md", "![[Sketch.excalidraw]]");
    p.write("content/Other.md", "Other");
    p.write("content/Sketch.excalidraw",r#"{"elements":[{"type":"text","text":"Public","link":"obsidian://open?file=Other"},{"type":"text","isDeleted":true,"text":"DELETED_SENTINEL"},{"type":"text","link":"javascript:alert(1)","text":"<script>unsafe</script>"}]}"#);
    p.run("build --no-og");
    assert!(!p.read("public/index.html").contains("<glint-drawing "));
    let page = p.read("public/other.html");
    let name = page.split("./postscript-").nth(1).unwrap();
    let name = name.split('"').next().unwrap();
    assert!(
        !p.read(&format!("public/postscript-{name}"))
            .contains("glint-drawing")
    );
    p.write("glint.config.yaml", &format!("{config}true"));
    p.run("build --no-og");
    assert!(!p.0.join("public/sketch.excalidraw").exists());
    for path in ["public/index.html", "public/sketch.excalidraw.html"] {
        let html = p.read(path);
        assert!(html.contains("<glint-drawing "));
        assert!(html.contains("href=\"/other\""));
        for denied in [
            "DELETED_SENTINEL",
            "obsidian://",
            "javascript:alert",
            "<script>unsafe",
        ] {
            assert!(!html.contains(denied));
        }
    }
    let script = || {
        let page = p.read("public/other.html");
        let name = page.split("./postscript-").nth(1).unwrap();
        p.read(&format!(
            "public/postscript-{}",
            name.split('"').next().unwrap()
        ))
    };
    assert!(script().contains("glint-drawing"));
    let search = p.read("public/static/contentIndex.json");
    assert!(search.contains("Public") && !search.contains("DELETED_SENTINEL"));
    p.write("content/Sketch.excalidraw", "invalid");
    p.write(
        "glint.config.yaml",
        &format!("{config}\n    build:\n      strict: true"),
    );
    assert!(
        p.fails("build --no-og")
            .contains("Sketch.excalidraw: invalid drawing JSON")
    );
    p.write(
        "glint.config.yaml",
        &format!("{config}\n    fullscreen: invalid"),
    );
    assert!(
        p.fails("build --no-og")
            .contains("fullscreen must be boolean")
    );
}

#[test]
fn drawing_policy_and_legacy_sources() {
    let p = Project::new("drawing-policy");
    let configure = |settings: &str| {
        p.write("glint.config.yaml",&format!("configuration:\n  pageTitle: Test\nplugins:\n  obsidian-plugin-excalidraw:\n{settings}"))
    };
    let build = "build --no-og";
    p.write(
        "content/Legacy.md",
        include_str!("../../../fixtures/excalidraw/formats/Legacy.md"),
    );
    p.write(
        "content/Compressed.excalidraw.md",
        include_str!("../../../fixtures/excalidraw/formats/Compressed.excalidraw.md"),
    );
    p.write(
        "content/index.md",
        "![[Legacy]]\n\n![[Legacy|interactive]]\n\n![[Compressed.excalidraw|static]]",
    );
    configure("    enabled: true");
    p.run(build);
    let index = p.read("public/index.html");
    assert_eq!(index.matches("data-mode=\"static\"").count(), 2);
    assert_eq!(index.matches("data-mode=\"inline\"").count(), 1);
    assert!(!index.contains("HIDDEN_SENTINEL"));
    assert!(
        p.read("public/compressed.excalidraw.html")
            .contains("Legacy 🖊")
    );
    p.write(
        "content/index.md",
        "![[Legacy|interactive|300x200|right-wrap]]\n\n![[Legacy|0x10|left]]",
    );
    configure("    presentation: false");
    p.run(build);
    let index = p.read("public/index.html");
    assert_eq!(index.matches("data-present=\"false\"").count(), 2);
    assert_eq!(
        index
            .matches("width:300px;max-width:100%;height:200px")
            .count(),
        1
    );
    assert_eq!(index.matches("float:right").count(), 1);
    assert_eq!(index.matches("width:fit-content").count(), 1);
    p.write(
        "content/index.md",
        "![[Legacy]]\n\n![[Legacy|interactive]]\n\n![[Compressed.excalidraw|static]]",
    );
    configure("    options:\n      embed:\n        interaction: false\n      fullscreen: false");
    p.run(build);
    assert_eq!(
        p.read("public/index.html")
            .matches("data-mode=\"static\"")
            .count(),
        3
    );
    assert!(
        p.read("public/legacy.html")
            .contains("data-mode=\"page\" data-full=\"false\"")
    );
    configure("    interaction: false\n    embed:\n      interaction: true");
    p.run(build);
    assert_eq!(
        p.read("public/index.html")
            .matches("data-mode=\"static\"")
            .count(),
        3
    );
    assert!(
        p.read("public/legacy.html")
            .contains("data-mode=\"static\"")
    );
    configure("    enabled: false");
    p.run(build);
    assert!(!p.read("public/index.html").contains("<glint-drawing "));
    assert!(!p.0.join("public/static/excalidraw").exists());
}

#[test]
fn drawing_limits_and_invalid_config() {
    let p = Project::new("drawing-limits");
    let config = |settings: &str| {
        p.write("glint.config.yaml",&format!("configuration:\n  pageTitle: Test\nplugins:\n  obsidian-plugin-excalidraw:\n{settings}"))
    };
    let build = "build --no-og";
    p.write("content/index.md", &"ordinary note ".repeat(30));
    p.write(
        "content/Legacy.md",
        include_str!("../../../fixtures/excalidraw/formats/Legacy.md"),
    );
    for (bad, key) in [
        ("    build:\n      strcit: true", "strcit"),
        ("    fullscreen: secret-value", "fullscreen"),
        ("    embed: true", "embed"),
        ("    embed:\n      maxDepth: 0", "maxDepth"),
        ("    embed:\n      maxDepth: 33", "maxDepth"),
        ("    limits:\n      maxSourceBytes: -1", "maxSourceBytes"),
        ("    limits:\n      maxDecodedBytes: 0", "maxDecodedBytes"),
        ("    limits:\n      maxElements: 100001", "maxElements"),
        ("    obsidianProtocol: true", "obsidianProtocol"),
    ] {
        config(bad);
        let message = p.fails(build);
        assert!(message.contains(key), "{message}");
        assert!(!message.contains("secret-value"));
    }
    config("    limits:\n      maxSourceBytes: 100");
    let output = p.output(build, "");
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && log.contains("Legacy.md: drawing exceeds maxSourceBytes"),
        "{log}"
    );
    assert!(!log.contains("HIDDEN_SENTINEL"));
    assert!(p.read("public/index.html").contains("ordinary note"));
    assert!(!p.0.join("public/legacy.html").exists());
    config("    build:\n      strict: true\n    limits:\n      maxSourceBytes: 100");
    assert!(
        p.fails(build)
            .contains("Legacy.md: drawing exceeds maxSourceBytes")
    );
}

fn drawing_resolution_project(name: &str, settings: &str) -> Project {
    let p = Project::new(name);
    p.write("glint.config.yaml",&format!("configuration:\n  pageTitle: Resolver\n  ignorePatterns: [private]\nplugins:\n  obsidian-plugin-excalidraw:\n    enabled: true\n{settings}"));
    p
}

#[test]
fn drawing_subsets_siblings_and_cross_format_cycles() {
    let p = drawing_resolution_project("drawing-walk", "");
    let src =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/excalidraw/resolution");
    for file in fs::read_dir(src).unwrap() {
        let path = file.unwrap().path();
        p.write(
            &format!("content/{}", path.file_name().unwrap().to_str().unwrap()),
            &fs::read_to_string(path).unwrap(),
        );
    }
    p.write("content/Badge.png", "synthetic attachment");
    p.write(
        "content/Outer.excalidraw",
        r#"{"elements":[
        {"type":"embeddable","link":"[[Diagram.excalidraw#^a]]","width":300,"height":100},
        {"type":"embeddable","link":"[[Diagram.excalidraw#^a]]","width":300,"height":100,"y":120}
    ]}"#,
    );
    p.write("content/Named.md", "![[Diagram.excalidraw#frame=First]]");
    p.write("content/Partial.canvas",r##"{"nodes":[{"id":"partial","type":"file","file":"Diagram.excalidraw.md","subpath":"#^frame=frame1","x":0,"y":0,"width":300,"height":300}],"edges":[]}"##);
    p.write("content/Group.md", "![[Diagram.excalidraw#^group=a]]");
    p.write(
        "content/Missing.md",
        "![[Diagram.excalidraw#^frame=absent]]",
    );
    let output = p.output("build --no-og", "");
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && log.contains("circular transclusion"),
        "{log}"
    );
    let loop_page = p.read("public/loop.excalidraw.html");
    assert!(loop_page.contains("Single block"));
    let page = p.read("public/index.html");
    assert_eq!(page.matches("Repeated sibling").count(), 2);
    assert!(page.contains("/badge.png"));
    for hidden in ["OUTSIDE_FRAME", "OUTSIDE_SECTION", "Single block"] {
        assert!(!page.contains(hidden), "{hidden}");
    }
    for path in [
        "public/named.html",
        "public/partial.canvas.html",
        "public/outer.excalidraw.html",
    ] {
        let host = p.read(path);
        assert_eq!(host.matches("Repeated sibling").count(), 2, "{path}");
        assert!(!host.contains("OUTSIDE_FRAME"));
    }
    let group = p.read("public/group.html");
    assert_eq!(group.matches("Repeated sibling").count(), 2);
    assert!(!group.contains("/badge.png") && !group.contains("OUTSIDE_FRAME"));
    let missing = p.read("public/missing.html");
    assert!(!missing.contains("Repeated sibling") && !missing.contains("OUTSIDE_FRAME"));
    p.write("glint.config.yaml","configuration:\n  pageTitle: Limit\nplugins:\n  obsidian-plugin-excalidraw:\n    embed:\n      maxDepth: 1");
    let output = p.output("build --no-og", "");
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && log.contains("embed depth limit"),
        "{log}"
    );
    assert!(!log.contains("circular transclusion"));
    assert!(
        p.read("public/loop.excalidraw.html")
            .contains("Single block")
    );
}

#[test]
fn drawing_rejects_denied_ambiguous_and_escaping_references() {
    let p = drawing_resolution_project("drawing-boundaries", "");
    p.write("content/private/Off.md", "PRIVATE_SENTINEL");
    p.write(
        "content/Unlisted.md",
        "---\nunlisted: true\n---\nUNLISTED_SENTINEL",
    );
    p.write(
        "content/Protected.md",
        "---\npassword: synthetic-fixture\n---\nLOCKED_SENTINEL",
    );
    p.write("content/A/Icon.png", "a");
    p.write("content/B/Icon.png", "b");
    p.write("Outside.png", "EXTERNAL_SENTINEL");
    #[cfg(unix)]
    std::os::unix::fs::symlink(p.0.join("Outside.png"), p.0.join("content/Escape.png")).unwrap();
    p.write(
        "content/Folder/Host.excalidraw.md",
        r#"## Embedded Files
a: [[Icon.png]]
b: [[../A/Icon.png]]
c: [[../../Outside.png]]
d: [[Escape.png]]
e: [[private/Off.md]]
%%
## Drawing
```json
{"elements":[
{"type":"image","fileId":"a"},
{"type":"image","fileId":"b"},
{"type":"image","fileId":"c"},
{"type":"image","fileId":"d"},
{"type":"image","fileId":"e"},
{"type":"text","text":"STALE_SENTINEL","rawText":"![[Protected]]"},
{"type":"text","text":"![[Unlisted]]"},
{"type":"embeddable","link":"[[private/Off]]"}
],"files":{"e":{"dataURL":"data:image/png;base64,U0VDUkVU"}}}
```
%%"#,
    );
    let output = p.output("build --no-og", "");
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success()
            && log.contains("ambiguous reference")
            && log.contains("path outside vault"),
        "{log}"
    );
    let page = p.read("public/folder/host.excalidraw.html");
    assert_eq!(page.matches("<image ").count(), 1);
    assert!(page.contains("/a/icon.png"));
    for bad in [
        "_SENTINEL",
        "U0VDUkVU",
        "private/Off",
        "escape.png",
        "outside.png",
        "/b/icon.png",
    ] {
        assert!(!page.contains(bad), "{bad}");
    }
    assert!(!p.0.join("public/escape.png").exists());
}

#[test]
fn drawing_publication_scans_every_artifact() {
    fn scan(dir: &std::path::Path) -> usize {
        let mut count = 0;
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink(), "{path:?}");
            assert!(!entry.file_name().to_string_lossy().contains("SENTINEL"));
            if kind.is_dir() {
                count += scan(&path);
                continue;
            }
            assert!(kind.is_file());
            let bytes = fs::read(&path).unwrap();
            for denied in [
                "SENTINEL",
                "denied.invalid",
                "PHN2ZyBvbmxvYWQ9ImFsZXJ0KDEpIi8+",
                "data:image/png;base64,AAAA===",
                "U0VDUkVU",
                "<script>window.injected",
            ] {
                assert!(
                    !bytes.windows(denied.len()).any(|w| w == denied.as_bytes()),
                    "found {denied} in {path:?}"
                );
            }
            count += 1;
        }
        count
    }
    let p = drawing_resolution_project(
        "drawing-artifacts",
        "    limits:\n      maxSourceBytes: 4096",
    );
    p.write("content/index.md", "![[Boundary.excalidraw]]");
    p.write(
        "content/Upper.EXCALIDRAW",
        r#"{"elements":[{"type":"text","text":"Mixed extension"}],"history":"RAW_SENTINEL"}"#,
    );
    p.write("content/Mixed.Excalidraw.MD", "WRAPPED_SENTINEL");
    p.write(
        "content/Boundary.excalidraw.md",
        include_str!("../../../fixtures/excalidraw/content/Boundary.excalidraw.md"),
    );
    p.write(
        "content/Broken.excalidraw",
        r#"{"elements":[{"text":"BROKEN_SENTINEL"}"#,
    );
    p.write("content/Huge.excalidraw", &"OVERSIZE_SENTINEL".repeat(300));
    p.write("content/private/Secret.md", "PRIVATE_SENTINEL");
    p.write(
        "Outside.excalidraw",
        r#"{"elements":[{"type":"text","text":"ESCAPE_SENTINEL"}]}"#,
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        p.0.join("Outside.excalidraw"),
        p.0.join("content/Escape.excalidraw"),
    )
    .unwrap();
    p.write(
        "content/Nested.excalidraw",
        r#"{"elements":[
        {"type":"embeddable","link":"[[Boundary.excalidraw]]"},
        {"type":"embeddable","link":"[[private/Secret]]"},
        {"type":"embeddable","link":"[[../Outside.excalidraw]]"},
        {"type":"embeddable","link":"[[Escape.excalidraw]]"}
    ]}"#,
    );
    let result = p.output("build", "");
    let log = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{log}");
    for reason in [
        "invalid drawing JSON",
        "maxSourceBytes",
        "path outside vault",
        "unavailable raster",
    ] {
        assert!(log.contains(reason), "{log}");
    }
    assert!(!log.contains("SENTINEL"));
    assert!(!p.0.join("public/escape.excalidraw.html").exists());
    assert!(!p.0.join("public/huge.excalidraw.html").exists());
    for file in [
        "index.html",
        "boundary.excalidraw.html",
        "nested.excalidraw.html",
        "static/contentIndex.json",
    ] {
        assert!(
            p.read(&format!("public/{file}"))
                .contains("Public projection"),
            "{file}"
        );
    }
    assert!(scan(&p.0.join("public")) > 4);
}

#[test]
fn drawing_embeds_resolve_published_notes_bases_and_pdf_pages() {
    let p = drawing_resolution_project("drawing-embeds", "    embed:\n      external: false");
    let pdf = include_bytes!("../../../fixtures/excalidraw/content/Paper.pdf");
    for path in ["content/Paper.pdf", "content/private/Hidden.pdf"] {
        fs::create_dir_all(p.0.join(path).parent().unwrap()).unwrap();
        fs::write(p.0.join(path), pdf).unwrap();
    }
    p.write("content/private/Secret.md", "PRIVATE_SENTINEL");
    p.write("content/Draft.md", "---\ndraft: true\n---\nDRAFT_SENTINEL");
    p.write(
        "content/Note.md",
        "## Part\n\n**Kept** [link](Deep/Other.md)\n\n![[Deep/Loop.excalidraw]]\n\n![[Draft]]\n\n## Rest\n\nOMITTED",
    );
    p.write("content/Deep/Other.md", "Other");
    p.write(
        "content/All.base",
        "views:\n  - type: table\n    name: All\n",
    );
    p.write(
        "content/Deep/Loop.excalidraw",
        r#"{"elements":[
        {"type":"embeddable","link":"[[Note#Part]]","width":300,"height":200},
        {"type":"embeddable","link":"[[All.base]]","width":300,"height":200},
        {"type":"embeddable","link":"[[Paper.pdf#page=2]]","width":200,"height":100},
        {"type":"embeddable","link":"[[private/Hidden.pdf]]"},
        {"type":"embeddable","link":"[[private/Secret]]"},
        {"type":"embeddable","link":"[[Draft]]"},
        {"type":"pdf","link":"[[private/Hidden.pdf]]"},
        {"type":"note","text":"FORGED_SENTINEL","html":"<b>FORGED_SENTINEL</b>"},
        {"type":"embeddable","link":"https://example.com/\"><script>"}
    ]}"#,
    );
    let result = p.output("build", "");
    let log = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{log}");
    let page = p.read("public/deep/loop.excalidraw.html");
    let view = page.split_once("<glint-drawing ").unwrap().1;
    let view = view.rsplit_once("</glint-drawing>").unwrap().0;
    assert!(view.contains("data-external=\"false\""));
    assert!(view.contains("<strong>Kept</strong>") && !view.contains("OMITTED"));
    // Links in the note are relative to the page that shows the drawing.
    assert!(
        view.contains("href=\"../deep/other\"") || view.contains("href=\"./other\""),
        "{view}"
    );
    assert!(view.contains("bases-page"));
    assert_eq!(view.matches("data-local-pdf").count(), 1);
    assert_eq!(view.matches("data:image/png;base64,").count(), 1);
    assert!(!view.contains("glint-embed") && !view.contains("<script"));
    assert!(log.contains("circular transclusion"), "{log}");
    for file in ["deep/loop.excalidraw.html", "note.html"] {
        assert!(
            !p.read(&format!("public/{file}")).contains("SENTINEL"),
            "{file}"
        );
    }
    assert!(!log.contains("SENTINEL"));
}

#[test]
fn drawing_export_fallback_requires_opt_in_and_never_expands_a_selection() {
    let p = drawing_resolution_project("drawing-export", "");
    p.write("content/Broken.excalidraw", "{");
    p.write(
        "content/Broken.excalidraw.svg",
        r#"<svg viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#,
    );
    p.write("content/index.md", "![[Broken.excalidraw#^part]]");
    p.run("build --no-og");
    assert!(
        p.read("public/broken.excalidraw.html")
            .contains("Drawing unavailable")
    );
    p.write("glint.config.yaml","configuration:\n  pageTitle: Export\nplugins:\n  obsidian-plugin-excalidraw:\n    build:\n      exportFallback: true");
    p.run("build --no-og");
    let page = p.read("public/broken.excalidraw.html");
    assert!(page.contains("Static drawing export") && page.contains("data:image/svg+xml;base64,"));
    assert!(
        !p.read("public/index.html")
            .contains("Static drawing export")
    );
    p.write(
        "content/Broken.excalidraw.svg",
        r#"<svg><image href="https://denied.invalid"/></svg>"#,
    );
    let png = image::RgbaImage::new(1, 1);
    png.save(p.0.join("content/Broken.excalidraw.png")).unwrap();
    p.run("build --no-og");
    let page = p.read("public/broken.excalidraw.html");
    assert!(page.contains("Static drawing export") && page.contains("data:image/png;base64,"));
    assert!(!page.contains("denied.invalid"));
}

#[test]
fn drawing_custom_fonts_follow_publication_and_override_order() {
    let p = Project::new("drawing-fonts");
    let config = include_str!("../../../fixtures/excalidraw/custom-fonts/glint.config.yaml");
    p.write("glint.config.yaml", config);
    p.write(
        "content/Type.excalidraw.md",
        include_str!("../../../fixtures/excalidraw/custom-fonts/Type.excalidraw.md"),
    );
    let faces = p.0.join("content/faces");
    fs::create_dir_all(&faces).unwrap();
    let hand = include_bytes!("../src/units/drawing_fonts/Virgil-Regular.woff2");
    let print = include_bytes!("../src/units/drawing_fonts/Assistant-Regular.woff2");
    fs::write(faces.join("Hand.woff2"), hand).unwrap();
    fs::write(faces.join("Print.woff2"), print).unwrap();
    let build = "build --no-og";
    p.run(build);
    let html = p.read("public/type.excalidraw.html");
    assert_eq!(html.matches("@font-face{font-family:GlintLocal").count(), 2);
    assert_eq!(html.matches("font-family=\"GlintLocal").count(), 3);
    assert!(!html.contains("FONT_SENTINEL"));
    assert!(html.contains("/faces/hand.woff2?v="));
    p.write(
        "glint.config.yaml",
        &config.replace(
            "configuration:",
            "configuration:\n  baseUrl: example.org/team/docs",
        ),
    );
    p.run(build);
    assert!(
        p.read("public/type.excalidraw.html")
            .contains("/team/docs/faces/hand.woff2?v=")
    );
    p.write("glint.config.yaml", config);
    fs::write(faces.join("Hand.woff2"), print).unwrap();
    p.run(build);
    let changed = p.read("public/type.excalidraw.html");
    assert_eq!(
        changed.matches("@font-face{font-family:GlintLocal").count(),
        1
    );
    fs::write(faces.join("Hand.woff2"), hand).unwrap();
    // A duplicate stem disables discovery while the exact mapping still resolves.
    p.write("content/faces/Hand.otf", "invalid data");
    p.run(build);
    let html = p.read("public/type.excalidraw.html");
    assert_eq!(html.matches("font-family=\"GlintLocal").count(), 2);
    p.write(
        "glint.config.yaml",
        &format!("{config}        Hand: faces/Print.woff2\n"),
    );
    p.run(build);
    let html = p.read("public/type.excalidraw.html");
    let family = |id: &str| {
        html.split_once(&format!("data-element=\"{id}\""))
            .unwrap()
            .1
            .split_once("font-family=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(family("configured"), family("discovered"));
    assert_ne!(family("configured"), family("legacy"));
    fs::create_dir_all(p.0.join("content/private")).unwrap();
    fs::write(p.0.join("content/private/Hidden.woff2"), hand).unwrap();
    p.write(
        "glint.config.yaml",
        &config.replace("faces/Hand.woff2", "private/Hidden.woff2"),
    );
    p.run(build);
    let html = p.read("public/type.excalidraw.html");
    assert!(!html.contains("/private/hidden.woff2"));
    assert_eq!(html.matches("font-family=\"GlintLocal").count(), 1);
    assert!(!p.0.join("public/private/hidden.woff2").exists());
    p.write(
        "glint.config.yaml",
        &config
            .replace("    fonts:", "    build:\n      strict: true\n    fonts:")
            .replace("faces/Hand.woff2", "faces/Hand.otf"),
    );
    assert!(p.fails(build).contains("invalid font file"));
    for invalid in [
        "../outside.ttf",
        "/outside.woff",
        ".obsidian/fonts/font.woff2",
        "https://example.org/remote.ttf",
        "faces/script.js",
    ] {
        p.write(
            "glint.config.yaml",
            &config.replace("faces/Hand.woff2", invalid),
        );
        assert!(p.fails(build).contains("fonts.families"));
    }
}

fn drawing_note(front: &str, sections: &str, elements: &str) -> String {
    format!(
        "---\nexcalidraw-plugin: parsed\n{front}---\n# Excalidraw Data\n{sections}\n%%\n## Drawing\n```json\n{{\"elements\":[{elements}]}}\n```\n%%\n"
    )
}

fn drawing_index(p: &Project, file: &str) -> serde_json::Value {
    serde_json::from_str(&p.read(&format!("public/static/{file}"))).unwrap()
}

#[test]
fn drawing_links_titles_and_boards_join_the_site() {
    let p = drawing_resolution_project("drawing-site", "");
    p.write("content/Target.md", "Target");
    p.write("content/Renamed.md", "Renamed");
    p.write("content/Second.md", "Second");
    p.write(
        "content/Map.excalidraw.md",
        &drawing_note(
            "socialImage: Cover.png\n",
            "## Text Elements\nsee [[Target|it]] and [[Second]] ^textaaaa\n\n## Element Links\nboxaaaaa: [[Renamed]]\n",
            r#"{"type":"text","id":"textaaaa","text":"see it and Second","width":200,"height":25},{"type":"rectangle","id":"boxaaaaa","width":50,"height":50,"y":50,"link":"[[Old name]]"}"#,
        ),
    );
    p.write("content/Cover.png", "synthetic");
    p.write("content/Raw.excalidraw", r#"{"elements":[]}"#);
    p.write("content/Board.canvas",r#"{"nodes":[{"id":"a","type":"file","file":"Map.excalidraw.md","x":0,"y":0,"width":300,"height":300}],"edges":[]}"#);
    p.run("build --no-og");
    let index = drawing_index(&p, "contentIndex.json");
    let map = &index["map.excalidraw"];
    assert_eq!(map["title"], "Map");
    assert_eq!(index["raw.excalidraw"]["title"], "Raw");
    let links = map["links"].as_array().unwrap();
    for target in ["target", "second", "renamed"] {
        assert!(links.contains(&target.into()), "{target}: {links:?}");
        assert!(
            p.read(&format!("public/{target}.html"))
                .contains("map.excalidraw"),
            "{target} backlink"
        );
    }
    assert_eq!(
        index["board.canvas"]["links"],
        serde_json::json!(["map.excalidraw"])
    );
    let page = p.read("public/map.excalidraw.html");
    let drawing = &page[page.find("<glint-drawing").unwrap()..];
    assert!(drawing.contains(r#"href="/target"><g data-element="textaaaa""#));
    assert!(drawing.contains(r#"href="/renamed"><g data-element="boxaaaaa""#));
    assert!(!page.contains("Old name"));
}

#[test]
fn drawing_pairs_share_a_route_only_when_equal() {
    let p = drawing_resolution_project("drawing-pairs", "");
    let shape = r#"{"type":"text","id":"one","text":"PAIR"}"#;
    p.write(
        "content/Pair.excalidraw.md",
        &drawing_note("title: Kept\n", "", shape),
    );
    p.write(
        "content/Pair.excalidraw",
        &format!(r#"{{"elements":[{shape},{{"type":"text","isDeleted":true,"text":"gone"}}]}}"#),
    );
    p.run("build --no-og");
    let index = drawing_index(&p, "contentIndex.json");
    assert_eq!(index["pair.excalidraw"]["title"], "Kept");
    assert_eq!(index["pair.excalidraw"]["filePath"], "Pair.excalidraw.md");
    p.write(
        "content/Pair.excalidraw",
        r#"{"elements":[{"type":"text","id":"one","text":"CHANGED"}]}"#,
    );
    let error = p.fails("build --no-og");
    assert!(
        error.contains("Pair.excalidraw: conflicting drawing paths, Pair.excalidraw.md"),
        "{error}"
    );
    fs::remove_file(p.0.join("content/Pair.excalidraw")).unwrap();
    p.write("content/A b.excalidraw", r#"{"elements":[]}"#);
    p.write("content/a-B.excalidraw", r#"{"elements":[]}"#);
    let error = p.fails("build --no-og");
    assert!(
        error.contains("A b.excalidraw") && error.contains("a-B.excalidraw"),
        "{error}"
    );
}

#[test]
fn drawings_prefer_their_own_language() {
    let p = Project::new("drawing-languages");
    p.write("glint.config.yaml","configuration:\n  pageTitle: Languages\n  baseUrl: example.com/garden\n  locale: id-ID\n  multilingual:\n    defaultLanguage: id\n    languages:\n      - { code: id, locale: id-ID, label: Indonesia }\n      - { code: en, locale: en-US, label: English }\nplugins:\n  obsidian-plugin-excalidraw: true\n");
    for (dir, word) in [("", "SATU"), ("en/", "ONE")] {
        p.write(&format!("content/{dir}index.md"), "![[Map.excalidraw]]");
        p.write(&format!("content/{dir}Target.md"), word);
        p.write(&format!("content/{dir}Inner.md"), &format!("INNER_{word}"));
        p.write(
            &format!("content/{dir}Map.excalidraw"),
            r#"{"elements":[{"type":"rectangle","id":"box","width":50,"height":50,"link":"[[Target]]"},{"type":"embeddable","id":"note","width":200,"height":100,"y":60,"link":"[[Inner]]"}]}"#,
        );
    }
    p.run("build --no-og");
    let page = p.read("public/map.excalidraw.html");
    assert!(page.contains(r#"href="/garden/target""#) && page.contains("INNER_SATU"));
    assert!(!page.contains("INNER_ONE"));
    let page = p.read("public/en/map.excalidraw.html");
    assert!(page.contains(r#"href="/garden/en/target""#) && page.contains("INNER_ONE"));
    assert!(!page.contains("INNER_SATU"));
    assert!(p.read("public/index.html").contains(">Buka gambar</a>"));
    assert!(p.read("public/en/index.html").contains(">Open drawing</a>"));
}

fn tree(root: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.insert(rel.to_owned(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn withdrawn_drawings_and_sources_leave_no_stale_output() {
    // Each case has its own project, so the slow builds can run side by side.
    std::thread::scope(|scope| {
        let cases: Vec<_> = (0..11)
            .map(|case| scope.spawn(move || withdraw(case)))
            .collect();
        for case in cases {
            case.join().unwrap();
        }
    });
}

fn withdraw(case: usize) {
    let p = Project::new(&format!("drawing-withdrawn-{case}"));
    p.write("glint.config.yaml","configuration:\n  pageTitle: Withdrawn\n  baseUrl: example.com\n  ignorePatterns: [private]\nplugins:\n  obsidian-plugin-excalidraw: true\n  og-image: true\n  encrypted-pages: true\n  unlisted-pages: true\n");
    let text = |word: &str| format!(r#"{{"type":"text","id":"t","text":"{word}"}}"#);
    let public = || {
        p.write("content/index.md", "![[Outer.excalidraw]]");
        p.write(
            "content/Outer.excalidraw.md",
            &drawing_note(
                "",
                "## Embedded Files\npic: [[Pic.png]]\npdf: [[Paper.pdf#page=1]]\n",
                r#"{"type":"text","id":"o","text":"OUTER"},{"type":"embeddable","id":"d","width":200,"height":100,"y":40,"link":"[[Inner.excalidraw]]"},{"type":"embeddable","id":"n","width":200,"height":100,"y":160,"link":"[[Note]]"},{"type":"image","id":"i","fileId":"pic","width":80,"height":80,"y":280},{"type":"image","id":"paper","fileId":"pdf","width":80,"height":80,"y":380}"#,
            ),
        );
        p.write(
            "content/Inner.excalidraw.md",
            &drawing_note("", "", &text("INNER_SECRET")),
        );
        p.write("content/Note.md", "NOTE_SECRET");
        fs::write(
            p.0.join("content/Paper.pdf"),
            include_bytes!("../../../fixtures/excalidraw/content/Paper.pdf"),
        )
        .unwrap();
        fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/excalidraw/content/Tiles.png"),
            p.0.join("content/Pic.png"),
        )
        .unwrap();
    };
    let build = |args: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_glint"))
            .current_dir(&p.0)
            .args(args.split_ascii_whitespace())
            .env("GLINT_FIXED_NOW", "1797120000000")
            .env("TZ", "UTC")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let locked = |front: &str, word: &str| drawing_note(front, "", &text(word));
    type Change<'a> = (&'a str, &'a [&'a str], Box<dyn Fn() + 'a>);
    let changes: Vec<Change> = vec![
        (
            "inner draft",
            &["INNER_SECRET"],
            Box::new(|| {
                p.write(
                    "content/Inner.excalidraw.md",
                    &locked("draft: true\n", "INNER_SECRET"),
                );
            }),
        ),
        (
            "inner password",
            &["INNER_SECRET"],
            Box::new(|| {
                p.write(
                    "content/Inner.excalidraw.md",
                    &locked("password: fixture\n", "INNER_SECRET"),
                );
            }),
        ),
        (
            "inner removed",
            &["INNER_SECRET"],
            Box::new(|| {
                fs::remove_file(p.0.join("content/Inner.excalidraw.md")).unwrap();
            }),
        ),
        (
            "inner excluded",
            &["INNER_SECRET"],
            Box::new(|| {
                fs::create_dir_all(p.0.join("content/private")).unwrap();
                fs::rename(
                    p.0.join("content/Inner.excalidraw.md"),
                    p.0.join("content/private/Inner.excalidraw.md"),
                )
                .unwrap();
            }),
        ),
        (
            "note draft",
            &["NOTE_SECRET"],
            Box::new(|| {
                p.write("content/Note.md", "---\ndraft: true\n---\nNOTE_SECRET");
            }),
        ),
        (
            "note password",
            &["NOTE_SECRET"],
            Box::new(|| {
                p.write(
                    "content/Note.md",
                    "---\npassword: fixture\n---\nNOTE_SECRET",
                );
            }),
        ),
        (
            "pdf removed",
            &[],
            Box::new(|| fs::remove_file(p.0.join("content/Paper.pdf")).unwrap()),
        ),
        (
            "image removed",
            &[],
            Box::new(|| {
                fs::remove_file(p.0.join("content/Pic.png")).unwrap();
            }),
        ),
        (
            "outer password",
            &["OUTER"],
            Box::new(|| {
                p.write(
                    "content/Outer.excalidraw.md",
                    &locked("password: fixture\n", "OUTER"),
                );
            }),
        ),
        (
            "outer draft",
            &["OUTER"],
            Box::new(|| {
                p.write(
                    "content/Outer.excalidraw.md",
                    &locked("draft: true\n", "OUTER"),
                );
            }),
        ),
        (
            "inner unlisted",
            &[],
            Box::new(|| {
                p.write(
                    "content/Inner.excalidraw.md",
                    &locked("unlisted: true\n", "INNER_SECRET"),
                );
            }),
        ),
    ];
    assert_eq!(changes.len(), 11);
    for (name, secrets, change) in changes.into_iter().skip(case).take(1) {
        let images = name.starts_with("outer") || name == "image removed";
        let cards = if images { "" } else { " --no-og" };
        public();
        build(&format!("build --cache-dir cache{cards}"));
        let before = tree(&p.0.join("public"));
        for secret in ["OUTER", "INNER_SECRET", "NOTE_SECRET"] {
            assert!(
                before
                    .values()
                    .any(|b| String::from_utf8_lossy(b).contains(secret)),
                "{name}: {secret} starts public"
            );
        }
        change();
        build(&format!("build --cache-dir cache{cards}"));
        build(&format!("build -o clean{cards}"));
        let cached = tree(&p.0.join("public"));
        let clean = tree(&p.0.join("clean"));
        // Encrypted pages use a new salt in every build.
        let differ: Vec<_> = cached
            .keys()
            .chain(clean.keys())
            .filter(|file| cached.get(*file) != clean.get(*file))
            .filter(|file| {
                !(clean.contains_key(*file)
                    && cached.contains_key(*file)
                    && String::from_utf8_lossy(&clean[*file]).contains("encrypted"))
            })
            .collect();
        assert!(differ.is_empty(), "{name}: {differ:?}");
        for secret in secrets {
            for (file, bytes) in &cached {
                assert!(
                    !String::from_utf8_lossy(bytes).contains(secret),
                    "{name}: {file} still holds {secret}"
                );
            }
        }
        if name == "outer password" || name == "image removed" {
            assert_ne!(
                before["outer.excalidraw-og-image.webp"], cached["outer.excalidraw-og-image.webp"],
                "{name}: old social image"
            );
        }
        if name == "outer draft" {
            assert!(!cached.contains_key("outer.excalidraw-og-image.webp"));
        }
        if name == "inner unlisted" {
            assert!(cached.contains_key("inner.excalidraw.html"));
            let index = String::from_utf8_lossy(&cached["static/contentIndex.json"]).into_owned();
            assert!(!index.contains("inner.excalidraw") && !index.contains("INNER_SECRET"));
            for file in ["sitemap.xml", "index.xml"] {
                assert!(!String::from_utf8_lossy(&cached[file]).contains("inner.excalidraw"));
            }
        }
    }
}

#[test]
fn drawing_alias_listings_and_social_override() {
    let p = Project::new("drawing-listings");
    p.write("glint.config.yaml", "configuration:\n  pageTitle: Gallery\n  baseUrl: example.com/garden\nplugins:\n  obsidian-plugin-excalidraw: true\n  og-image: true\n");
    p.write("content/index.md", "[[Plans/Map.excalidraw]]");
    p.write("content/Cover.png", "synthetic");
    p.write(
        "content/Plans/Map.excalidraw.md",
        &drawing_note(
            "aliases: [Atlas]\ntags: [maps]\nsocialImage: Cover.png\n",
            "",
            r#"{"id":"word","type":"text","width":180,"height":30,"text":"Cartography"}"#,
        ),
    );
    p.run("build --no-og");
    for file in [
        "atlas.html",
        "tags/maps.html",
        "plans/index.html",
        "sitemap.xml",
    ] {
        assert!(
            p.read(&format!("public/{file}"))
                .contains("plans/map.excalidraw"),
            "{file}"
        );
    }
    let page = p.read("public/plans/map.excalidraw.html");
    assert!(
        page.contains(r#"rel="canonical" href="https://example.com/garden/plans/map.excalidraw""#)
    );
    assert!(page.contains(r#"property="og:image" content="https://example.com/garden/cover.png""#));
    let index = drawing_index(&p, "contentIndex.json");
    assert!(
        index["plans/map.excalidraw"]["content"]
            .as_str()
            .unwrap()
            .contains("Cartography")
    );
    assert!(index.get("atlas").is_none());
}

#[test]
fn note_properties_follow_their_options() {
    let p = Project::new("note-properties");
    let config = |options: &str| {
        p.write(
            "glint.config.yaml",
            &format!(
                "configuration:\n  pageTitle: Properties\n  baseUrl: example.com\nplugins:\n  encrypted-pages: true\n  og-image: false\n  note-properties:\n    enabled: true\n{options}"
            ),
        );
    };
    let keys = |page: &str| -> Vec<String> {
        p.read(page)
            .split(r#"data-property-key=""#)
            .skip(1)
            .map(|part| part.split('"').next().unwrap().to_owned())
            .collect()
    };
    p.write(
        "content/index.md",
        concat!(
            "---\nrating: 5\ndescription: Hello\ntrip_date: 2025-04-03\nstart: 2025-04-03T09:30:00\nfeatured: true\n",
            "related:\n  - \"[[Other|A <b>note</b>]]\"\n  - \"[[Absent]]\"\nsite: https://example.org/a?b=1&c=2\n",
            "cover: x.png\nempty:\ntext: \"<script>\"\nquartz-properties-collapse: false\n---\nBody\n",
        ),
    );
    p.write("content/Other.md", "Other note\n");
    p.write(
        "content/Locked.md",
        "---\npassword: secret-word\nbudget: 900\ntags: [trip]\n---\nHidden\n",
    );

    config("");
    p.run("build");
    assert_eq!(keys("public/index.html"), ["description"]);

    config("    includeAll: true\n    excludedProperties: [cover]\n");
    p.run("build");
    assert_eq!(
        keys("public/index.html"),
        [
            "description",
            "rating",
            "trip_date",
            "start",
            "featured",
            "related",
            "site",
            "empty",
            "text"
        ]
    );
    let html = p.read("public/index.html");
    for expected in [
        r#"<span class="note-properties-number">5</span>"#,
        r#"<time datetime="2025-04-03">"#,
        r#"<time datetime="2025-04-03T09:30:00">"#,
        r#"aria-label="featured" disabled checked>"#,
        r#"class="internal internal-link note-properties-link" data-slug="other">A &lt;b&gt;note&lt;/b&gt;</a>"#,
        r#"note-properties-link broken" data-slug="absent">Absent</a>"#,
        r#"<a href="https://example.org/a?b=1&amp;c=2" class="external"#,
        r#"<span class="note-properties-text">&lt;script&gt;</span>"#,
    ] {
        assert!(html.contains(expected), "missing {expected}");
    }
    // A protected page shows only its tags, and never the password.
    assert_eq!(keys("public/locked.html"), ["tags"]);
    assert!(!p.read("public/locked.html").contains("secret-word"));

    // The same page comes out of a restored cache after another note changes.
    p.run("build --cache-dir .cache");
    p.write("content/Other.md", "Changed note\n");
    p.run("build --cache-dir .cache");
    assert_eq!(p.read("public/index.html"), html);

    config("    includedProperties: [rating, password]\n");
    p.run("build");
    assert_eq!(keys("public/index.html"), ["rating"]);
    assert!(keys("public/locked.html").is_empty());

    config("    includeAll: true\n    hidePropertiesView: true\n");
    p.run("build");
    assert!(keys("public/index.html").is_empty());

    config("    includeAll: 'yes'\n");
    assert!(
        p.fails("build")
            .contains("plugins.note-properties.includeAll must be true or false")
    );
    config("    excludedProperties: cover\n");
    assert!(
        p.fails("build")
            .contains("plugins.note-properties.excludedProperties must be a list")
    );
}

#[test]
fn passwords_stay_out_of_properties_when_encryption_is_off() {
    let p = Project::new("note-properties-password");
    p.write(
        "glint.config.yaml",
        "configuration:\n  pageTitle: Properties\n  baseUrl: example.com\nplugins:\n  encrypted-pages:\n    enabled: false\n    passwordField: passcode\n  og-image: false\n  note-properties:\n    includeAll: true\n",
    );
    p.write(
        "content/index.md",
        "---\npassword: secret-word\npasscode: secret-word\nrating: 5\n---\nBody\n",
    );
    p.run("build");
    let html = p.read("public/index.html");
    assert!(html.contains(r#"data-property-key="rating""#));
    assert!(!html.contains("secret-word"));
}

#[test]
fn lightbox_is_opt_in_and_uses_the_site_language() {
    let p = Project::new("lightbox");
    p.run("create --no-interactive --full");
    let config = p.read("glint.config.yaml");
    let module = |p: &Project| {
        fs::read_dir(p.0.join("public/static/scripts"))
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("lightbox-"))
            .map(|e| fs::read_to_string(e.path()).unwrap())
    };
    p.run("build --no-og");
    assert!(module(&p).is_none());
    assert!(!p.asset("component").contains("glint-lightbox"));

    let enabled = config
        .replace("lightbox: false", "lightbox: true")
        .replace("locale: en-US", "locale: id-ID");
    p.write("glint.config.yaml", &enabled);
    p.run("build --no-og");
    let script = module(&p).unwrap();
    assert!(script.contains("\"Tutup\"") && !script.contains("\"Close\""));
    assert!(p.asset("postscript").contains("lightbox-"));

    p.write(
        "glint.config.yaml",
        &config.replace("lightbox: false", "lightbox: maybe"),
    );
    assert!(
        p.fails("build --no-og")
            .contains("configuration.assets.lightbox")
    );
}

#[test]
fn config_commands_check_projects_without_building() {
    let p = Project::new("config-commands");
    let defaults = p.run("config defaults");
    let schema: serde_json::Value = serde_json::from_str(&p.run("config schema")).unwrap();
    assert_eq!(
        schema["properties"]["plugins"]["properties"]["explicit-publish"]["default"],
        false
    );
    assert_eq!(
        schema["properties"]["configuration"]["properties"]["enableSPA"]["type"],
        "boolean"
    );
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 0);
    p.run("create --full --no-interactive");
    assert_eq!(p.read("glint.config.yaml"), defaults);
    p.run("config validate");
    assert!(!p.0.join("public").exists());
    p.write(
        "other.yaml",
        "configuration: {}\nplugins:\n  explicit-publsh: true\n",
    );
    let err = p.fails("config validate -c other.yaml");
    assert!(
        err.contains("other.yaml") && err.contains("Did you mean 'explicit-publish'"),
        "{err}"
    );
    p.write(
        "other.yaml",
        "configuration: {}\nplugins:\n  search: {enabled: wrong}\n",
    );
    assert!(
        p.fails("config validate -c other.yaml")
            .contains("plugins.search.enabled")
    );
    p.write(
        "other.yaml",
        "configuration:\n  enableSPA: invalid-private-value\nplugins: {}\n",
    );
    let error = p.fails("config validate -c other.yaml");
    assert!(
        error.contains("configuration.enableSPA") && !error.contains("invalid-private-value"),
        "{error}"
    );
    p.write("other.yaml", "configuration:\n  theme:\n    typography:\n      header: {name: Inter, weights: [400]}\nplugins: {}\n");
    p.run("config validate -c other.yaml");
    assert!(!p.0.join("public").exists());
}

#[test]
fn config_reference_covers_plugin_options_without_enabling_examples() {
    let p = Project::new("plugin-reference");
    let defaults = p.run("config defaults");
    let cfg: serde_json::Value = serde_yaml::from_str(&defaults).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&p.run("config schema")).unwrap();
    let plugins = &schema["properties"]["plugins"]["properties"];
    let baseline: serde_json::Value =
        serde_yaml::from_str(glint::units::embedded::DEFAULT_CONFIG_YAML).unwrap();
    for entry in baseline["plugins"].as_array().unwrap() {
        let name = entry["source"].as_str().unwrap();
        assert!(cfg["plugins"].get(name).is_some(), "{name}");
        assert!(plugins.get(name).is_some(), "{name}");
        assert!(defaults.contains(&format!("#   {name}:")), "{name}");
    }
    for name in [
        "fonts",
        "remove-draft",
        "hard-line-breaks",
        "obsidian-plugin-excalidraw",
    ] {
        assert!(cfg["plugins"].get(name).is_none());
        assert!(plugins.get(name).is_some());
        assert!(defaults.contains(&format!("#   {name}: false")));
    }
    assert_eq!(
        plugins["graph"]["oneOf"][1]["properties"]["layout"]["properties"]["priority"]["type"],
        "integer"
    );
    let settings = &schema["properties"]["configuration"]["properties"];
    assert_eq!(
        settings["multilingual"]["properties"]["languages"]["items"]["properties"]["code"]["type"],
        "string"
    );
    assert_eq!(
        settings["fonts"]["properties"]["body"]["type"],
        serde_json::json!(["string", "object"])
    );
    for (raw, field) in [
        (
            "configuration: {fonts: {h6: {weights: [heavy]}}}",
            "fonts.h6.weights[0]",
        ),
        (
            "configuration: {}\nplugins: {comments: {enabled: false, options: {options: {strict: 1}}}}",
            "comments.options.strict",
        ),
    ] {
        p.write("invalid.yaml", raw);
        assert!(p.fails("config validate -c invalid.yaml").contains(field));
    }
    for (name, field) in [("crawl-links", "links"), ("content-index", "contentIndex")] {
        assert!(plugins.get(name).is_none());
        p.write(
            "old.yaml",
            &format!("configuration: {{}}\nplugins:\n  {name}: false\n"),
        );
        assert!(
            p.fails("config validate -c old.yaml")
                .contains(&format!("configuration.{field}"))
        );
    }
    let toc = &plugins["table-of-contents"]["oneOf"][1]["properties"];
    assert_eq!(toc["minDepth"]["type"], "number");
    assert_eq!(toc["minDepth"], toc["options"]["properties"]["minDepth"]);
    assert!(toc["minDepth"].get("default").is_none());
    for settings in [
        "{enabled: false, mobile: 'yes'}",
        "{options: {mobile: 'yes'}}",
    ] {
        p.write(
            "glint.config.yaml",
            &format!("configuration: {{}}\nplugins:\n  table-of-contents: {settings}\n"),
        );
        let err = p.fails("config validate");
        assert!(err.contains("plugins.table-of-contents.mobile"), "{err}");
    }
}

#[test]
fn config_reports_are_read_only_and_hide_private_options() {
    let p = Project::new("config-report");
    let input = r#"configuration:
  pageTitle: Garden
  analytics: {provider: google, tagId: synthetic-hidden-marker}
  theme: {name: default}
  ignorePatterns: [private]
plugins:
  explicit-publish: true
  graph: false
  table-of-contents: {mobile: true, order: 12, layout: {priority: 22}}
  comments: {enabled: false, options: {options: {token: synthetic-hidden-marker}}}
  ./plugins/example: {enabled: false, arbitrary: synthetic-hidden-marker, limit: 99991}
"#;
    p.write("custom.yaml", input);
    let report = |cmd| {
        let text = p.run(cmd);
        assert!(!text.contains("synthetic-hidden-marker") && !text.contains("99991"));
        serde_yaml::from_str::<serde_json::Value>(&text).unwrap()
    };
    let shown = report("config show -c custom.yaml");
    assert_eq!(shown["configuration"]["pageTitle"], "Garden");
    assert_eq!(shown["configuration"]["contentIndex"]["rssLimit"], 10);
    assert_eq!(shown["publication"]["explicitPublish"], true);
    assert_eq!(shown["publication"]["hideDrafts"], true);
    assert_eq!(shown["plugins"]["graph"]["enabled"], false);
    assert_eq!(
        shown["plugins"]["./plugins/example"]["redactedOptions"],
        true
    );
    assert_eq!(
        shown["plugins"]["table-of-contents"]["options"]["mobile"],
        true
    );
    assert_eq!(
        shown["plugins"]["table-of-contents"]["layout"]["priority"],
        22
    );
    assert_eq!(shown["layout"]["groups"]["toolbar"]["priority"], 25);
    let preview = report("config migrate --dry-run --config custom.yaml");
    assert_eq!(preview["sourceFormat"], "mapping");
    assert_eq!(preview["executionOrder"]["changed"], false);
    assert_eq!(preview["proposedPlugins"], shown["plugins"]);
    assert_eq!(preview["optionsChanged"], serde_json::json!([]));
    assert!(
        p.fails("config migrate -c custom.yaml")
            .contains("--dry-run")
    );
    assert_eq!(p.read("custom.yaml"), input);
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 1);
}

#[test]
fn migration_reports_ties_and_preserves_publication_filters() {
    let p = Project::new("migration-list");
    let input = r#"configuration:
  pageTitle: Example
plugins:
  - {source: "@quartz-community/content-page", enabled: true, order: 9}
  - {source: explicit-publish, enabled: true, order: 9}
  - {source: remove-draft, enabled: false}
  - {source: unlisted-pages, enabled: false}
  - {source: encrypted-pages, enabled: true, options: {unlistWhenEncrypted: true}}
"#;
    p.write("glint.config.yaml", input);
    assert!(
        p.fails("config validate")
            .contains("config migrate --dry-run")
    );
    let preview: serde_json::Value =
        serde_yaml::from_str(&p.run("config migrate --dry-run")).unwrap();
    assert_eq!(preview["sourceFormat"], "list");
    assert_eq!(preview["enabledAdded"], serde_json::json!([]));
    assert_eq!(preview["enabledRemoved"], serde_json::json!([]));
    assert_eq!(preview["executionOrder"]["changed"], true);
    assert_eq!(preview["executionOrder"]["before"][0], "content-page");
    assert_eq!(preview["executionOrder"]["after"][0], "explicit-publish");
    assert_eq!(preview["publication"]["changed"], false);
    let rules = &preview["publication"]["after"];
    assert_eq!(rules["hideDrafts"], false);
    assert_eq!(rules["unlistedPages"], false);
    assert_eq!(rules["explicitPublish"], true);
    assert_eq!(rules["unlistWhenEncrypted"], true);
    assert_eq!(preview["proposedPlugins"]["search"]["enabled"], false);
    assert_eq!(preview["proposedPlugins"]["content-page"]["order"], 9.0);
    assert!(
        preview["explicitlyDisabled"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("search"))
    );
    assert_eq!(p.read("glint.config.yaml"), input);
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 1);
}

#[test]
fn invalid_config_reports_never_echo_option_values_or_collapse_duplicates() {
    let p = Project::new("migration-errors");
    for input in [
        "configuration: {}\nplugins:\n  og-image: {webpPreset: synthetic-hidden-marker}\n",
        "configuration: {}\nplugins:\n  - {source: search, enabled: true}\n  - {source: '@quartz-community/search', enabled: false}\n",
    ] {
        p.write("glint.config.yaml", input);
        for command in ["config show", "config migrate --dry-run"] {
            let error = p.fails(command);
            assert!(
                error.contains("glint.config.yaml") && !error.contains("synthetic-hidden-marker")
            );
        }
        assert_eq!(p.read("glint.config.yaml"), input);
    }
}

#[test]
fn config_show_includes_local_widget_layout_without_manifest_options() {
    let p = Project::new("widget-report");
    p.write(
        "glint.config.yaml",
        "configuration: {}\nplugins:\n  ./plugins/banner: {layout: {priority: 7}}\n",
    );
    p.write("plugins/banner/plugin.yaml", "name: banner\noptions: {message: synthetic-widget-marker}\nwidget:\n  template: banner.html\n  layout: {position: left, priority: 10}\n");
    p.write("plugins/banner/banner.html", "<span>Banner</span>");
    let text = p.run("info");
    let json: serde_json::Value = serde_json::from_str(&p.run("info --json")).unwrap();
    let names: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
        .collect();
    assert!(names.contains(&"graph"));
    assert!(names.contains(&"./plugins/banner"));
    assert!(!text.contains("@quartz-community/"));
    assert_eq!(json["activePlugins"], serde_json::json!(names));
    for (command, field) in [
        ("config show", "plugins"),
        ("config migrate --dry-run", "proposedPlugins"),
    ] {
        let output = p.run(command);
        assert!(!output.contains("synthetic-widget-marker"));
        let report: serde_json::Value = serde_yaml::from_str(&output).unwrap();
        let widget = &report[field]["./plugins/banner"];
        assert_eq!(widget["layout"]["position"], "left");
        assert_eq!(widget["layout"]["priority"], 7);
        assert_eq!(widget["redactedOptions"], true);
    }
}

#[test]
fn native_component_rules_are_additive_and_invalidate_cached_pages() {
    let p = Project::new("native-tag-list");
    p.run("create --no-interactive");
    p.write(
        "glint.config.yaml",
        "configuration:\n  theme: {name: default, fontOrigin: local}\nplugins: {tag-list: true}\n",
    );
    p.run("component eject page-shell --style");
    p.write("components/page-shell/style.css", "body { --shell: 1; }");
    p.run("component eject tag-list --style");
    assert!(!p.read("components/tag-list/style.css").contains(".tags"));
    p.run("build --no-og --cache-dir cache");
    let before = p.read("public/index.html");
    p.write(
        "components/tag-list/style.css",
        ".tags :is(a, span) { --sample: 1  2; }",
    );
    p.write("assets/styles/custom.css", ".tags { --global: 2; }");
    p.run("build --no-og --cache-dir cache");
    let css = p.asset("component-");
    assert!(css.contains("span.tag-link"));
    assert!(css.contains("--shell: 1"));
    assert!(css.contains(".tags :is(a, span) { --sample: 1  2; }"));
    assert!(css.find("--sample").unwrap() < css.find("--global").unwrap());
    assert_ne!(before, p.read("public/index.html"));
}
