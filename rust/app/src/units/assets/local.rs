use super::super::embedded::{COMPONENT_SOURCES, glint_default, lookup};
use super::super::pipeline_emit::excalidraw::label;
use super::*;
use serde_json::{Value, json};

const GLINT_PALETTE: &str = include_str!("palettes/default.yaml");
pub(crate) const PALETTES: &[(&str, &str)] = &[
    ("default", GLINT_PALETTE),
    ("catppuccin", include_str!("palettes/catppuccin.yaml")),
    ("nord", include_str!("palettes/nord.yaml")),
    ("tokyo-night", include_str!("palettes/tokyo-night.yaml")),
];
pub(crate) fn builtin_palette(name: &str) -> Option<&'static str> {
    if name == "quartz" {
        return Some(super::super::embedded::DEFAULT_PALETTE);
    }
    PALETTES
        .iter()
        .find_map(|(id, palette)| (*id == name).then_some(*palette))
}

pub(crate) const DIRS: [&str; 5] = ["assets", "static", "components", "themes", "plugins"];
pub(crate) fn component_names() -> BTreeSet<&'static str> {
    COMPONENT_SOURCES
        .iter()
        .filter_map(|(p, _)| p.split_once('/').map(|x| x.0))
        .chain(["slides"])
        .collect()
}
pub(crate) fn check_name(s: &str) -> io::Result<()> {
    if s.is_empty()
        || !s
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return Err(io::Error::other(
            "Use letters, digits, underscores or hyphens for local names",
        ));
    }
    Ok(())
}
pub(crate) fn safe_dir(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists && fs::symlink_metadata(path)?.is_dir() =>
        {
            Ok(())
        }
        other => other,
    }
}
pub(crate) fn validate(root: &Path, path: &Path) -> io::Result<()> {
    let mut current = root.to_owned();
    for part in path
        .strip_prefix(root)
        .map_err(io::Error::other)?
        .components()
    {
        let std::path::Component::Normal(part) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(m) if m.is_symlink() => {
                return Err(io::Error::other(
                    "Symlinks are not supported in local assets",
                ));
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
fn list(root: &Path, dir: &Path) -> io::Result<Vec<PathBuf>> {
    validate(root, dir)?;
    let mut paths = vec![];
    if dir.is_dir() {
        walk_files(dir, dir, &mut paths)?;
    }
    paths.retain(|p| !p.iter().any(|s| s.to_string_lossy().starts_with('.')));
    Ok(paths)
}
fn yaml(path: &Path) -> io::Result<Value> {
    serde_yaml::from_slice(&fs::read(path)?)
        .map_err(|_| io::Error::other("Invalid local asset YAML"))
}
pub(crate) fn merge(base: &mut Value, patch: Value) {
    if let (Some(dst), Some(src)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            merge(dst.entry(k).or_insert(Value::Null), v.clone());
        }
    } else {
        *base = patch;
    }
}
pub(crate) fn theme(root: &Path, cfg: &mut Value) -> io::Result<Option<PathBuf>> {
    if super::super::pipeline::glint_design(cfg) {
        let mut typography = super::super::pipeline::glint_defaults()["typography"].clone();
        let theme = &mut cfg["configuration"]["theme"];
        if !theme["typography"].is_null() {
            merge(&mut typography, theme["typography"].take());
        }
        theme["typography"] = typography;
    }
    let Some(name) = cfg["configuration"]["theme"]["name"].as_str() else {
        return Ok(None);
    };
    if name.is_empty() {
        return Ok(None);
    }
    check_name(name)?;
    let dir = root.join("themes").join(name);
    let path = dir.join("theme.yaml");
    validate(root, &path)?;
    let mut patch = Value::Null;
    if let Some(palette) = builtin_palette(name) {
        if !matches!(name, "default" | "quartz") {
            patch = serde_yaml::from_str(GLINT_PALETTE).map_err(io::Error::other)?;
        }
        merge(
            &mut patch,
            serde_yaml::from_str(palette).map_err(io::Error::other)?,
        );
    }
    let inline = &cfg["configuration"]["theme"]["colors"];
    if !patch.is_null() && inline.is_object() {
        merge(&mut patch["colors"], inline.clone());
    }
    if path.try_exists()? {
        let local = yaml(&path)?;
        if !local.is_object() {
            return Err(io::Error::other("theme.yaml must contain a mapping"));
        }
        merge(&mut patch, local);
    } else if patch.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "Unknown theme '{name}' (not found in themes/{name}/theme.yaml or built-in palettes)"
            ),
        ));
    }
    let theme = &mut cfg["configuration"]["theme"];
    // Partial palettes inherit Quartz tokens such as highlight and textHighlight.
    if theme["colors"].is_null() {
        let mut defaults: Value = serde_yaml::from_str(super::super::embedded::DEFAULT_PALETTE)
            .map_err(io::Error::other)?;
        theme["colors"] = defaults["colors"].take();
    }
    if !theme["overrides"].is_null() && !theme["overrides"].is_object() {
        return Err(io::Error::other("Theme overrides must be a mapping"));
    }
    for key in ["colors", "typography", "fontOrigin", "cdnCaching"] {
        if !patch[key].is_null() {
            merge(&mut theme[key], patch[key].take());
        }
    }
    if !theme["overrides"].is_null() {
        let overrides = theme["overrides"].take();
        let name = theme["name"].clone();
        merge(theme, overrides);
        theme["name"] = name;
    }
    Ok(Some(dir))
}

pub(crate) fn protect_output(config: &Path, out: &Path) -> io::Result<()> {
    let root = config
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?
        .canonicalize()?;
    let dest = out.canonicalize()?;
    for name in DIRS
        .into_iter()
        .chain([".glint", ".quartz", "assets-pack", "overrides"])
    {
        let source = root.join(name);
        if dest.starts_with(&source) || source.starts_with(&dest) {
            return Err(io::Error::other(
                "Output overlaps a project source directory",
            ));
        }
    }
    Ok(())
}

pub(crate) fn icon(root: &Path) -> io::Result<Option<PathBuf>> {
    for rel in ["static/icon.png", "assets/images/icon.png"] {
        let path = root.join(rel);
        validate(root, &path)?;
        if path.is_file() {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub(super) fn copy_public(root: &Path, theme: Option<&Path>, out: &Path) -> io::Result<usize> {
    let mut dirs = vec![
        (root.join("static"), PathBuf::new()),
        (root.join("assets/fonts"), "static/fonts".into()),
        (root.join("assets/images"), "static/images".into()),
    ];
    if let Some(dir) = theme {
        dirs.push((dir.join("fonts"), "static/theme/fonts".into()));
    }
    let mut count = 0;
    for (dir, prefix) in dirs {
        for path in list(root, &dir)? {
            if prefix.as_os_str().is_empty() && path == Path::new("og-image.png") {
                let dst = out.join("static/og-image.png");
                count += usize::from(!dst.exists());
                copy_creating_parent(&dir.join(path), &dst)?;
                continue;
            }
            let dst = out.join(&prefix).join(&path);
            if dst.exists() && dst != out.join("favicon.ico") {
                return Err(io::Error::other(
                    "Local static asset conflicts with a generated file",
                ));
            }
            copy_creating_parent(&dir.join(path), &dst)?;
            count += 1;
        }
    }
    Ok(count)
}

pub(super) fn check_legacy_paths(dir: &Path) -> io::Result<()> {
    for (old, new) in [("styles", "assets/styles"), ("static", "static")] {
        if dir.join(old).is_dir() && fs::read_dir(dir.join(old))?.next().is_some() {
            return Err(io::Error::other(format!(
                "Move overrides/{old} to {new}. Convert Sass variables, mixins and imports to native CSS before building."
            )));
        }
    }
    Ok(())
}

pub(super) fn style(root: &Path, path: &Path) -> io::Result<String> {
    validate(root, path)?;
    let relative = path.strip_prefix(root).unwrap_or(path);
    if path.extension().is_some_and(|e| e == "scss") {
        return Err(io::Error::other(format!(
            "Convert {} to {} using native CSS. Replace Sass variables, mixins and imports before renaming.",
            relative.display(),
            relative.with_extension("css").display()
        )));
    }
    let text = fs::read_to_string(path).map_err(|error| {
        io::Error::new(error.kind(), format!("{}: {error}", relative.display()))
    })?;
    if text.lines().any(|line| {
        let line = line.trim_start();
        ["@use ", "@mixin ", "@include ", "@forward ", "$"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
    }) {
        return Err(io::Error::other(format!(
            "Convert Sass syntax in {} to native CSS",
            relative.display()
        )));
    }
    let text = if relative.starts_with("assets/styles") {
        project_urls(&text)
    } else {
        text
    };
    Ok(format!("\n{text}\n"))
}

// CSS bundles live at the output root. Rebase project image and font URLs
// without changing absolute URLs, fragments, strings or comments.
fn project_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut input = text;
    while !input.is_empty() {
        if input.starts_with("/*") {
            let end = input.find("*/").map_or(input.len(), |i| i + 2);
            out.push_str(&input[..end]);
            input = &input[end..];
            continue;
        }
        if input
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("url("))
        {
            out.push_str(&input[..4]);
            input = &input[4..];
            let value = input.trim_start();
            let path = value.strip_prefix(['\'', '"']).unwrap_or(value);
            if let Some(tail) = path.strip_prefix("../")
                && (tail.starts_with("images/") || tail.starts_with("fonts/"))
            {
                let prefix = input.len() - path.len();
                out.push_str(&input[..prefix]);
                out.push_str("static/");
                input = tail;
                if value.len() != path.len() {
                    let quote = value.chars().next().unwrap();
                    let end = input.find(quote).map_or(input.len(), |i| i + 1);
                    out.push_str(&input[..end]);
                    input = &input[end..];
                }
            }
            continue;
        }
        let first = input.chars().next().unwrap();
        out.push(first);
        input = &input[first.len_utf8()..];
        if matches!(first, '\'' | '"') {
            let mut escaped = false;
            for c in input.chars() {
                out.push(c);
                input = &input[c.len_utf8()..];
                if !escaped && c == first {
                    break;
                }
                escaped = !escaped && c == '\\';
            }
        }
    }
    out
}

#[test]
fn project_css_urls_preserve_literals() {
    assert_eq!(
        project_urls(
            r#"/*url(../images/old)*/a{content:"url(../images/old)";background:url('../images/icon.png');src:url(../fonts/font.woff2)}"#
        ),
        r#"/*url(../images/old)*/a{content:"url(../images/old)";background:url('static/images/icon.png');src:url(static/fonts/font.woff2)}"#
    );
}

type Files = HashMap<String, Vec<u8>>;
fn module(files: &mut Files, name: &str, code: String) -> String {
    let file = format!(
        "static/scripts/{name}-{}.js",
        &sha256_hex(code.as_bytes())[..12]
    );
    files.insert(file.clone(), code.into_bytes());
    format!(
        "await import(\"./{file}\").catch(error => console.error(\"Glint module {name} failed\", error));\n"
    )
}

// Preserve the original cascade order without depending on packed byte ranges.
pub(super) fn component_css(cfg: &Value) -> io::Result<Vec<u8>> {
    let glint = super::super::pipeline::glint_design(cfg);
    let mut css = String::from("@layer components{");
    for name in [
        "breadcrumbs",
        "article-title",
        "note-properties",
        "content-meta",
        "canvas-page",
        "page-title",
        "search",
        "darkmode",
        "reader-mode",
        "explorer",
        "graph",
        "table-of-contents",
        "backlinks",
        "footer",
        "bases-page",
        "encrypted-pages",
    ] {
        if !dynamic::plugin_enabled(cfg, name) {
            continue;
        }
        let key = format!("{name}/style.css");
        let source = super::super::embedded::component_source(glint, &key)
            .ok_or_else(|| io::Error::other(format!("Missing component source {key}")))?;
        let source = std::str::from_utf8(source).map_err(io::Error::other)?;
        css.push_str(&dynamic::minify_css(source));
    }
    if dynamic::plugin_enabled(cfg, "tag-page") || dynamic::plugin_enabled(cfg, "folder-page") {
        css.push_str(&dynamic::minify_css(include_str!(
            "../../../baseline/resources/page-listing.css"
        )));
    }
    css.push('}');
    Ok(css.into_bytes())
}

pub(super) fn apply(
    root: &Path,
    inputs: &super::AssetInputs,
    manifest: &AssetsPackManifest,
    res: &HashedResources,
    files: &mut Files,
) -> io::Result<()> {
    let cfg = &inputs.config;
    let theme = inputs.theme.as_deref();
    let glint = super::super::pipeline::glint_design(cfg);
    let mut css = String::from("@layer components{");
    let mut scripts = String::new();
    let glint_style = glint
        .then(|| glint_default("assets/styles/custom.css"))
        .flatten();
    if let Some(source) = glint_style {
        let css = format!("@layer theme{{{}}}", dynamic::minify_css(source));
        files
            .get_mut(&res.index_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(css.as_bytes());
    }
    let custom = root.join("assets/scripts/custom.js");
    if glint {
        validate(root, &custom)?;
        let code = if custom.is_file() {
            fs::read_to_string(&custom)?
        } else {
            glint_default("assets/scripts/custom.js")
                .unwrap()
                .to_owned()
        };
        scripts.push_str(&module(files, "custom", code));
        if dynamic::plugin_enabled(cfg, "bases-page") {
            scripts.push_str(&module(
                files,
                "bases",
                glint_default("assets/scripts/bases.js").unwrap().to_owned(),
            ));
        }
        if dynamic::plugin_enabled(cfg, "canvas-page") {
            scripts.push_str(&module(
                files,
                "canvas-move",
                glint_default("assets/scripts/canvas-move.js")
                    .unwrap()
                    .to_owned(),
            ));
        }
    }
    if cfg["configuration"]["assets"]["lightbox"] == true {
        let close = json!(label(
            cfg["configuration"]["locale"].as_str().unwrap_or("en-US"),
            "Close"
        ))
        .to_string();
        let code = glint_default("assets/scripts/lightbox.js")
            .unwrap()
            .replace("\"Close\"", &close);
        scripts.push_str(&module(files, "lightbox", code));
        css.push_str(glint_default("assets/styles/lightbox.css").unwrap());
    }
    if dynamic::plugin_enabled(cfg, "reading-order") {
        css.push_str(glint_default("assets/styles/reading-order.css").unwrap());
    }
    let (mut post, extras) = components(root, cfg, manifest, res, files, &mut scripts)?;
    css.push_str("}@layer plugins{");
    plugins(root, &inputs.plugins, files, &mut css, &mut scripts)?;
    css.push_str("}@layer theme{");
    if let Some(dir) = theme {
        for path in [
            dir.join("style.scss"),
            dir.join("theme.css"),
            dir.join("style.css"),
        ] {
            if path.is_file() {
                css.push_str(&style(root, &path)?);
            }
        }
        let components = dir.join("components");
        for file in list(root, &components)? {
            if let Some(name) = file.file_stem().and_then(|s| s.to_str())
                && dynamic::plugin_enabled(cfg, name)
                && matches!(
                    file.extension().and_then(|s| s.to_str()),
                    Some("css" | "scss")
                )
            {
                css.push_str(&style(root, &components.join(file))?);
            }
        }
    }
    css.push_str("}@layer overrides{");
    for path in extras {
        css.push_str(&style(root, &path)?);
    }
    let styles = root.join("assets/styles");
    for path in list(root, &styles)? {
        if path
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with('_'))
            || !matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("css" | "scss")
            )
        {
            continue;
        }
        let path = styles.join(path);
        validate(root, &path)?;
        if let Some(source) = glint_style
            && path == styles.join("custom.css")
            && fs::read(&path)? == source.as_bytes()
        {
            continue;
        }
        css.push_str(&style(root, &path)?);
    }
    css.push('}');
    let js = root.join("assets/scripts");
    for path in list(root, &js)? {
        if path.extension().is_some_and(|s| s == "js") && !(glint && path == Path::new("custom.js"))
        {
            scripts.push_str(&module(files, "custom", fs::read_to_string(js.join(path))?));
        }
    }
    // Project styles cascade after the embedded Glint component styles.
    let stylesheet = &res.component_css;
    files
        .get_mut(stylesheet)
        .ok_or(io::ErrorKind::InvalidData)?
        .extend_from_slice(css.as_bytes());

    // Extensions register handlers after built-ins but before SPA emits its first nav.
    if !scripts.is_empty() {
        let at = post
            .find("]);\n")
            .map(|i| i + 4)
            .ok_or_else(|| io::Error::other("Unsupported postscript layout for local modules"))?;
        post.insert_str(at, &scripts);
    }
    files.insert(res.postscript_js.clone(), post.into_bytes());
    Ok(())
}

fn components(
    root: &Path,
    cfg: &Value,
    manifest: &AssetsPackManifest,
    res: &HashedResources,
    files: &mut Files,
    scripts: &mut String,
) -> io::Result<(String, Vec<PathBuf>)> {
    let mut post = String::from_utf8(
        files
            .remove(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?,
    )
    .map_err(io::Error::other)?;
    let mut extras = vec![];
    let mut early = false;
    let glint = super::super::pipeline::glint_design(cfg);
    let mut names = super::super::markup::names();
    names.extend(["encrypted-pages", "slides"]);
    for name in names {
        let enabled = match name {
            "page-shell" | "404" => true,
            "canvas-controls" => dynamic::plugin_enabled(cfg, "canvas-page"),
            "mobile-toc-panel" | "mobile-toc-toggle" => {
                dynamic::plugin_enabled(cfg, "table-of-contents")
            }
            "language-switcher" => !cfg["configuration"]["multilingual"].is_null(),
            _ => dynamic::plugin_enabled(cfg, name),
        };
        if !enabled {
            continue;
        }
        let dir = root.join("components").join(name);
        validate(root, &dir)?;
        let read = |file: &str| -> io::Result<Option<String>> {
            let path = dir.join(file);
            validate(root, &path)?;
            if path.is_file() {
                return fs::read_to_string(path).map(Some);
            }
            Ok(glint
                .then(|| glint_default(&format!("components/{name}/{file}")))
                .flatten()
                .map(str::to_owned))
        };
        if dir.join("style.scss").exists() || dir.join("extra.scss").exists() {
            return Err(io::Error::other(format!(
                "Convert Sass syntax in components/{name} to native CSS and merge differences into components/{name}/style.css"
            )));
        }
        if name != "slides" && dir.join("style.css").is_file() {
            extras.push(dir.join("style.css"));
        }
        if let Some(mut code) = read("script.js")? {
            if matches!(name, "darkmode" | "reader-mode") {
                early = true;
            } else {
                let owner = format!("plugin:{name}");
                for (file, _) in manifest.script_owners.iter().filter(|(_, o)| **o == owner) {
                    post = post
                        .split_inclusive('\n')
                        .filter(|l| !l.contains(file))
                        .collect();
                    files.remove(file);
                }
                if name == "search" && code.contains("flexsearch") {
                    let vendor = include_bytes!("../../../baseline/components/flexsearch.js");
                    let filename = format!("flexsearch-{}.js", &sha256_hex(vendor)[..12]);
                    files.insert(format!("static/scripts/{filename}"), vendor.to_vec());
                    for quote in ['\'', '"'] {
                        code = code.replace(
                            &format!("from {quote}flexsearch{quote}"),
                            &format!("from \"./{filename}\""),
                        );
                    }
                }
                scripts.push_str(&module(files, name, code));
            }
        }
        if let Some(code) = read("extra.js")? {
            scripts.push_str(&module(files, &format!("{name}-extra"), code));
        }
    }
    if early {
        let mut pre = String::new();
        for name in ["darkmode", "reader-mode"] {
            if !dynamic::plugin_enabled(cfg, name) {
                continue;
            }
            let rel = format!("{name}/script.js");
            let path = root.join("components").join(&rel);
            let code = if path.is_file() {
                fs::read_to_string(path)?
            } else {
                String::from_utf8(
                    lookup(COMPONENT_SOURCES, &rel)
                        .ok_or(io::ErrorKind::InvalidData)?
                        .to_vec(),
                )
                .map_err(io::Error::other)?
            };
            pre.push_str(&format!("(function(){{\n{code}\n}})();\n"));
        }
        files.insert(res.prescript_js.clone(), pre.into_bytes());
    }
    Ok((post, extras))
}

pub(crate) struct LocalPlugin {
    pub index: usize,
    pub name: String,
    pub dir: PathBuf,
    pub spec: Value,
    pub options: std::sync::Arc<Value>,
    pub manifest_hash: [u8; 32],
    pub order: f64,
}

pub(super) fn resolve_plugins(root: &Path, cfg: &Value) -> io::Result<Vec<LocalPlugin>> {
    let mut plugins = Vec::new();
    for (index, entry) in cfg["plugins"].as_array().into_iter().flatten().enumerate() {
        if entry["enabled"] != true {
            continue;
        }
        let Some(name) = entry["source"]
            .as_str()
            .and_then(|s| s.strip_prefix("./plugins/"))
        else {
            continue;
        };
        let plugin = load_plugin(root, name, index, entry).map_err(|error| {
            io::Error::new(error.kind(), format!("plugins/{name}/plugin.yaml: {error}"))
        })?;
        plugins.push(plugin);
    }
    Ok(plugins)
}

fn plugins(
    root: &Path,
    plugins: &[LocalPlugin],
    files: &mut Files,
    css: &mut String,
    scripts: &mut String,
) -> io::Result<()> {
    for LocalPlugin {
        name,
        dir,
        spec,
        options,
        ..
    } in plugins
    {
        for kind in ["styles", "scripts"] {
            if spec["assets"][kind].is_null() {
                continue;
            }
            let paths: Vec<String> = serde_json::from_value(spec["assets"][kind].clone())?;
            for (i, rel) in paths.iter().enumerate() {
                if rel.contains('\\')
                    || rel
                        .split('/')
                        .any(|part| part.starts_with('.') || part.is_empty())
                {
                    return Err(io::Error::other("Expected a relative plugin asset path"));
                }
                let path = dir.join(rel);
                validate(root, &path)?;
                if !path.starts_with(dir) || Path::new(rel).is_absolute() {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                match (kind, path.extension().and_then(|e| e.to_str())) {
                    ("styles", Some("css" | "scss")) => css.push_str(&style(root, &path)?),
                    ("scripts", Some("js")) => scripts.push_str(&module(
                        files,
                        &format!("plugin-{name}-{i}"),
                        format!(
                            "const pluginOptions = {options};\n{}",
                            fs::read_to_string(path)?
                        ),
                    )),
                    _ => return Err(io::Error::other("Invalid browser plugin asset type")),
                }
            }
        }
    }
    Ok(())
}

fn load_plugin(root: &Path, name: &str, index: usize, plugin: &Value) -> io::Result<LocalPlugin> {
    check_name(name)?;
    let dir = root.join("plugins").join(name);
    let path = dir.join("plugin.yaml");
    validate(root, &path)?;
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Local plugin not found: plugins/{name}/plugin.yaml"),
        ));
    }
    let bytes = fs::read(&path)?;
    let mut spec: Value =
        serde_yaml::from_slice(&bytes).map_err(|_| io::Error::other("Invalid local asset YAML"))?;
    if !spec["assets"].is_object()
        && !(spec["assets"].is_null() && (spec["widget"].is_object() || spec["build"].is_object()))
    {
        return Err(io::Error::other("plugin.yaml requires an assets mapping"));
    }
    if spec["name"] != name {
        return Err(io::Error::other("Plugin name must match its directory"));
    }
    if [&spec["options"], &plugin["options"]]
        .iter()
        .any(|opt| !opt.is_null() && !opt.is_object())
    {
        return Err(io::Error::other("Plugin options must be a mapping"));
    }
    let mut options = spec["options"].take();
    if options.is_null() {
        options = serde_json::json!({});
    }
    if !plugin["options"].is_null() {
        merge(&mut options, plugin["options"].clone());
    }
    Ok(LocalPlugin {
        index,
        name: name.into(),
        dir,
        spec,
        manifest_hash: Sha256::digest(&bytes).into(),
        options: options.into(),
        order: plugin["order"].as_f64().unwrap_or(50.0),
    })
}

pub(crate) fn og_path(root: &Path, cfg: &Value) -> io::Result<PathBuf> {
    let name = cfg["configuration"]["theme"]["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("default");
    check_name(name)?;
    let path = root.join("themes").join(name).join("og.yaml");
    validate(root, &path)?;
    Ok(path)
}

pub(crate) fn og_files(yaml: &Path) -> io::Result<Vec<PathBuf>> {
    let theme = yaml.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut files = Vec::new();
    for path in [
        yaml.to_owned(),
        theme.join("og/template.html"),
        theme.join("og/style.css"),
    ] {
        validate(theme, &path)?;
        if path.try_exists()? {
            if !path.is_file() {
                return Err(io::Error::other("Expected an OG template file"));
            }
            files.push(path);
        }
    }
    Ok(files)
}
