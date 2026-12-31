use base64::Engine;
use layout_rs::port::layout;
use paths_rs::port::slugify_file_path;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct AfterScript {
    pub path: String,
    pub module: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct HashedResources {
    pub file_count: usize,
    pub index_css: String,
    pub component_css: String,
    pub prescript_js: String,
    pub postscript_js: String,
    pub resource_styles: Vec<String>,
    pub resource_after: Vec<AfterScript>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AssetsPackManifest {
    config_sha256: String,
    named: HashMap<String, String>,
    #[serde(default)]
    pub(super) prescript_owners: Vec<String>,
    #[serde(default)]
    pub(super) script_owners: HashMap<String, String>,
    #[serde(default)]
    pub(super) resource_style_owners: HashMap<String, String>,
    #[serde(default)]
    pub(super) resource_after_owners: HashMap<String, String>,
    #[serde(default)]
    pub(super) optional_styles: HashMap<String, String>,
    #[serde(default)]
    pub(super) optional_scripts: HashMap<String, String>,
    #[serde(default)]
    pub(super) optional_files: HashMap<String, String>,
    #[serde(default)]
    resource_styles: Vec<String>,
    #[serde(default)]
    resource_after: Vec<AfterScript>,
    files: HashMap<String, String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn copy_creating_parent(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, dst)?;
    Ok(())
}

fn walk_files(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk_files(&path, root, out)?;
        } else if kind.is_file() {
            let rel = path.strip_prefix(root).map_err(io::Error::other)?;
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

fn is_ignored_rel(rel: &Path, ignore_patterns: &[String]) -> bool {
    rel.components().any(|comp| {
        comp.as_os_str()
            .to_str()
            .is_some_and(|s| ignore_patterns.iter().any(|p| p == s))
    })
}

pub fn emit_static_portable(
    quartz_static_dir: Option<&Path>,
    overrides_static_dir: Option<&Path>,
    ignore_patterns: &[String],
    output_dir: &Path,
) -> io::Result<Vec<PathBuf>> {
    emit_static_with_defaults(
        quartz_static_dir,
        overrides_static_dir,
        ignore_patterns,
        output_dir,
        super::embedded::GLINT_STATIC_ASSETS,
    )
}

pub(super) fn emit_static_with_defaults(
    quartz_static_dir: Option<&Path>,
    overrides_static_dir: Option<&Path>,
    ignore_patterns: &[String],
    output_dir: &Path,
    defaults: &[(&str, &[u8])],
) -> io::Result<Vec<PathBuf>> {
    let dest_root = output_dir.join("static");
    fs::create_dir_all(&dest_root)?;
    let mut emitted = Vec::new();

    if let Some(dir) = quartz_static_dir.filter(|d| d.is_dir()) {
        let mut rels = Vec::new();
        walk_files(dir, dir, &mut rels)?;
        for rel in rels {
            if is_ignored_rel(&rel, ignore_patterns) {
                continue;
            }
            let dst = dest_root.join(&rel);
            copy_creating_parent(&dir.join(&rel), &dst)?;
            emitted.push(dst);
        }
    } else {
        for (rel_str, bytes) in defaults {
            let rel = Path::new(rel_str);
            if is_ignored_rel(rel, ignore_patterns) {
                continue;
            }
            let dst = dest_root.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dst, bytes)?;
            emitted.push(dst);
        }
    }

    if let Some(over_dir) = overrides_static_dir.filter(|d| d.is_dir()) {
        let mut over_rels = Vec::new();
        walk_files(over_dir, over_dir, &mut over_rels)?;
        for rel in over_rels {
            let dst = dest_root.join(&rel);
            copy_creating_parent(&over_dir.join(&rel), &dst)?;
            if !emitted.contains(&dst) {
                emitted.push(dst);
            }
        }
    }

    Ok(emitted)
}

pub fn emit_static(
    quartz_static_dir: &Path,
    overrides_static_dir: Option<&Path>,
    ignore_patterns: &[String],
    output_dir: &Path,
) -> io::Result<Vec<PathBuf>> {
    emit_static_portable(
        Some(quartz_static_dir),
        overrides_static_dir,
        ignore_patterns,
        output_dir,
    )
}

pub fn normalize_asset_target(to: &str) -> Option<String> {
    let trimmed = to.trim_matches('/');
    if trimmed.is_empty() || trimmed.contains('\\') {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return None;
    }
    Some(parts.join("/"))
}

pub fn emit_plugin_assets(
    plugin_assets: &[(&Path, &str)],
    output_dir: &Path,
) -> io::Result<Vec<PathBuf>> {
    let mut claimed: HashSet<String> = HashSet::new();
    let mut emitted = Vec::new();

    for (from, raw_to) in plugin_assets {
        let Some(target) = normalize_asset_target(raw_to) else {
            continue;
        };
        if !claimed.insert(target.clone()) {
            continue;
        }
        let Ok(meta) = fs::metadata(from) else {
            continue;
        };
        let dest_root = output_dir.join("static/plugins").join(&target);
        if meta.is_dir() {
            let mut rels = Vec::new();
            walk_files(from, from, &mut rels)?;
            for rel in rels {
                let dst = dest_root.join(&rel);
                copy_creating_parent(&from.join(&rel), &dst)?;
                emitted.push(dst);
            }
        } else if meta.is_file() {
            copy_creating_parent(from, &dest_root)?;
            emitted.push(dest_root);
        }
    }

    Ok(emitted)
}

pub fn emit_content_assets(
    content_dir: &Path,
    discovered_files: &[String],
    page_extensions: &[&str],
    output_dir: &Path,
) -> io::Result<Vec<PathBuf>> {
    let mut emitted = Vec::new();
    for rel in discovered_files {
        if rel.ends_with(".md") || page_extensions.iter().any(|ext| rel.ends_with(ext)) {
            continue;
        }
        let slug = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
        let dst = output_dir.join(slug);
        copy_creating_parent(&content_dir.join(rel), &dst)?;
        emitted.push(dst);
    }
    Ok(emitted)
}

pub fn emit_pele_assets_portable(
    pele_dir: Option<&Path>,
    output_dir: &Path,
) -> io::Result<Vec<PathBuf>> {
    if let Some(dir) = pele_dir.filter(|d| d.is_dir()) {
        return emit_plugin_assets(&[(dir, "obsidian-flavored-markdown/pele")], output_dir);
    }
    let dest_root = output_dir.join("static/plugins/obsidian-flavored-markdown/pele");
    let mut emitted = Vec::new();
    for (rel, bytes) in super::embedded::PELE_PLUGIN_ASSETS {
        let dst = dest_root.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dst, bytes)?;
        emitted.push(dst);
    }
    Ok(emitted)
}

pub fn emit_favicon_bytes(icon_bytes: &[u8], output_dir: &Path) -> io::Result<PathBuf> {
    let hash = sha256_hex(icon_bytes);
    let out = layout(serde_json::json!(["favicon", {"hash": hash}]).to_string())
        .map_err(io::Error::other)?;
    // The precomputed default icon is cached by hash; other icons are resized
    // here so a custom `static/icon.png` still produces a favicon.
    let bytes = match serde_json::from_str::<String>(&out) {
        Ok(encoded) => base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(io::Error::other)?,
        Err(_) => resize_favicon(icon_bytes).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "icon.png must be a supported image (PNG, JPEG, WebP) to generate favicon.ico",
            )
        })?,
    };
    let dst = output_dir.join("favicon.ico");
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dst, bytes)?;
    Ok(dst)
}

fn resize_favicon(icon_bytes: &[u8]) -> Option<Vec<u8>> {
    let icon = image::load_from_memory(icon_bytes).ok()?;
    let mut png = Vec::new();
    icon.resize_to_fill(48, 48, image::imageops::FilterType::Lanczos3)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

pub fn emit_favicon(icon_path: &Path, output_dir: &Path) -> io::Result<PathBuf> {
    emit_favicon_bytes(&fs::read(icon_path)?, output_dir)
}

pub fn emit_favicon_portable(
    overrides_static_dir: Option<&Path>,
    icon_path: Option<&Path>,
    output_dir: &Path,
) -> io::Result<PathBuf> {
    if let Some(ovr) = overrides_static_dir
        .map(|d| d.join("icon.png"))
        .filter(|p| p.is_file())
    {
        return emit_favicon(&ovr, output_dir);
    }
    if let Some(p) = icon_path.filter(|p| p.is_file()) {
        return emit_favicon(p, output_dir);
    }
    let bytes = super::embedded::lookup(super::embedded::GLINT_STATIC_ASSETS, "icon.png")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing embedded icon.png"))?;
    emit_favicon_bytes(bytes, output_dir)
}

pub(super) mod dynamic;
mod font_fallbacks;
pub(crate) mod local;

pub(crate) const FONT_ROLES: [&str; 11] = [
    "header",
    "body",
    "code",
    "title",
    "interface",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];

pub(super) fn font_name(font: &serde_json::Value) -> Option<&str> {
    font.as_str()
        .or_else(|| font["name"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(super) fn is_community_plugin_source(source: &serde_json::Value, name: &str) -> bool {
    let raw = source
        .as_str()
        .or_else(|| source["repo"].as_str())
        .unwrap_or_default();
    if let Some(rest) = raw.strip_prefix("@quartz-community/") {
        return rest.split('@').next().unwrap_or(rest) == name;
    }
    let trimmed = raw
        .split('#')
        .next()
        .unwrap_or(raw)
        .trim_end_matches(".git");
    trimmed.ends_with(&format!("quartz-community/{name}")) || trimmed.ends_with(&format!("/{name}"))
}

fn is_fonts_plugin_source(source: &serde_json::Value) -> bool {
    is_community_plugin_source(source, "fonts")
        || is_community_plugin_source(source, "quartz-fonts")
}

fn fonts_enabled(config: &serde_json::Value) -> bool {
    let fonts = &config["configuration"]["fonts"];
    fonts != false && fonts["enabled"] != false
}

/// Returns explicit font plugin options from `configuration.fonts` or an enabled
/// `@quartz-community/fonts` / `@quartz-community/quartz-fonts` plugin entry.
pub(super) fn fonts_plugin_options(config: &serde_json::Value) -> Option<&serde_json::Value> {
    let cfg_fonts = &config["configuration"]["fonts"];
    if cfg_fonts.is_object() {
        return (cfg_fonts["enabled"].as_bool() != Some(false)).then_some(cfg_fonts);
    }
    if cfg_fonts.as_bool() == Some(false) {
        return None;
    }
    config["plugins"].as_array().and_then(|plugins| {
        plugins.iter().find_map(|p| {
            (p["enabled"] == true && is_fonts_plugin_source(&p["source"])).then_some(&p["options"])
        })
    })
}

/// Resolves the active font specification for `role` (`fonts` options first,
/// falling back to `configuration.theme.typography`).
pub(super) fn resolve_font_spec<'a>(
    config: &'a serde_json::Value,
    role: &str,
) -> Option<&'a serde_json::Value> {
    if let Some(opts) = fonts_plugin_options(config) {
        let spec = &opts[role];
        if font_name(spec).is_some() {
            return Some(spec);
        }
    }
    if !matches!(role, "title" | "header" | "body" | "code") {
        return None;
    }
    let spec = &config["configuration"]["theme"]["typography"][role];
    font_name(spec).map(|_| spec)
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

fn default_font_weights(role: &str) -> &'static [u16] {
    match role {
        "body" | "code" | "interface" => &[400, 600],
        _ => &[400, 700],
    }
}

fn default_font_italic(role: &str) -> bool {
    role == "body"
}

struct MergedGoogleFont<'a> {
    name: &'a str,
    weights: BTreeSet<u16>,
    italic: bool,
}

/// Builds the Google Fonts CSS2 stylesheet URL matching Quartz v5's font-merging rules
/// (`weights`, `includeItalic`, `title`/`interface`/`h1..h6`, and `fontOrigin`).
pub fn google_fonts_href(config: &serde_json::Value) -> Option<String> {
    (font_origin(config) == "googleFonts")
        .then(|| font_url(config))
        .flatten()
}

fn font_origin(config: &serde_json::Value) -> &str {
    let theme = &config["configuration"]["theme"];
    if let Some(origin) = fonts_plugin_options(config).and_then(|o| o["fontOrigin"].as_str()) {
        return origin;
    }
    if theme["fontOrigin"] == "local" {
        "local"
    } else if theme["cdnCaching"] == false {
        "selfHosted"
    } else {
        "googleFonts"
    }
}

fn download_font_asset(url: &str) -> io::Result<Vec<u8>> {
    let output = std::process::Command::new("curl")
        .args([
            "-q",
            "-fsS",
            "--globoff",
            "--max-time",
            "25",
            "--max-filesize",
            "16777216",
            url,
        ])
        .output()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(io::Error::other(
            "Cannot download Google Fonts for self-hosting",
        ));
    }
    Ok(output.stdout)
}

fn self_host_fonts(
    url: &str,
    allow_download: bool,
    files: &mut HashMap<String, Vec<u8>>,
) -> io::Result<()> {
    let defaults =
        serde_yaml::from_str(super::embedded::DEFAULT_CONFIG_YAML).map_err(io::Error::other)?;
    if font_url(&defaults).as_deref() == Some(url) {
        for (name, bytes) in super::embedded::DEFAULT_FONTS {
            files.insert(format!("static/fonts/{name}"), bytes.to_vec());
        }
        return Ok(());
    }
    if !allow_download {
        return Err(io::Error::other(
            "Self-hosting custom Google Fonts requires configuration.theme.cdnCaching: false",
        ));
    }
    let css = String::from_utf8(download_font_asset(url)?).map_err(io::Error::other)?;
    let mut local = String::new();
    let mut rest = css.as_str();
    while let Some((prefix, tail)) = rest.split_once("url(") {
        let (src, end) = tail.split_once(')').ok_or(io::ErrorKind::InvalidData)?;
        let src = src.trim_matches(['\'', '"']);
        if !src.starts_with("https://fonts.gstatic.com/") {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let ext = match src.rsplit('.').next() {
            Some(ext @ ("woff" | "woff2" | "ttf" | "otf")) => ext,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let name = format!("{}.{ext}", &sha256_hex(src.as_bytes())[..16]);
        if let std::collections::hash_map::Entry::Vacant(entry) =
            files.entry(format!("static/fonts/{name}"))
        {
            entry.insert(download_font_asset(src)?);
        }
        local.push_str(prefix);
        local.push_str(&format!("url({name})"));
        rest = end;
    }
    if local.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    local.push_str(rest);
    files.insert("static/fonts/glint-fonts.css".into(), local.into_bytes());
    Ok(())
}

fn font_url(config: &serde_json::Value) -> Option<String> {
    let mut merged: Vec<MergedGoogleFont<'_>> = Vec::new();
    for role in FONT_ROLES {
        let Some(spec) = resolve_font_spec(config, role) else {
            continue;
        };
        let Some(name) = font_name(spec) else {
            continue;
        };
        let mut weights: BTreeSet<u16> = spec["weights"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_u64().and_then(|n| u16::try_from(n).ok()))
            .filter(|w| (1..=1000).contains(w))
            .collect();
        if weights.is_empty() {
            weights.extend(default_font_weights(role));
        }
        let italic = spec["includeItalic"]
            .as_bool()
            .unwrap_or_else(|| default_font_italic(role));
        if let Some(existing) = merged.iter_mut().find(|e| e.name == name) {
            existing.weights.extend(weights);
            existing.italic |= italic;
        } else {
            merged.push(MergedGoogleFont {
                name,
                weights,
                italic,
            });
        }
    }
    if merged.is_empty() {
        return None;
    }

    let params: Vec<String> = merged
        .into_iter()
        .map(|entry| {
            let weights: Vec<u16> = entry.weights.into_iter().collect();
            let default_weight = weights.len() == 1 && weights[0] == 400;
            let spec = if entry.italic {
                if default_weight {
                    format!("{}:ital@0;1", entry.name)
                } else {
                    let tuples: Vec<String> = weights
                        .iter()
                        .map(|w| format!("0,{w}"))
                        .chain(weights.iter().map(|w| format!("1,{w}")))
                        .collect();
                    format!("{}:ital,wght@{}", entry.name, tuples.join(";"))
                }
            } else if default_weight {
                entry.name.to_string()
            } else {
                let list: Vec<String> = weights.iter().map(u16::to_string).collect();
                format!("{}:wght@{}", entry.name, list.join(";"))
            };
            format!("family={}", encode_uri_component(&spec))
        })
        .collect();

    Some(format!(
        "https://fonts.googleapis.com/css2?{}&display=swap",
        params.join("&")
    ))
}

fn read_verified_pack_file(
    pack_dir: Option<&Path>,
    rel: &str,
    expected: &str,
    fallback_embedded: bool,
) -> io::Result<Vec<u8>> {
    if normalize_asset_target(rel).as_ref() != Some(&rel.to_string()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let data: Vec<u8> = match pack_dir {
        Some(dir) if !fallback_embedded || dir.join(rel).is_file() => fs::read(dir.join(rel))?,
        _ => super::embedded::lookup(super::embedded::PACKED_ASSETS, rel)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, format!("missing embedded {rel}"))
            })?
            .to_vec(),
    };
    if sha256_hex(&data) != expected {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "assets-pack checksum mismatch",
        ));
    }
    Ok(data)
}

// Preserve disabled entries for asset selection. The rendering pipeline
// filters them out after resolving widget layouts and publication rules.
pub(super) struct AssetInputs {
    pub config: serde_json::Value,
    pub plugins: Vec<local::LocalPlugin>,
    theme: Option<PathBuf>,
    pub config_hash: [u8; 32],
}

impl AssetInputs {
    pub(super) fn resolve(
        root: &Path,
        raw: &[u8],
        mut config: serde_json::Value,
    ) -> io::Result<Self> {
        local::check_legacy_paths(&root.join("overrides"))?;
        let plugins = local::resolve_plugins(root, &config)?;
        let theme = local::theme(root, &mut config)?;
        Ok(Self {
            config,
            plugins,
            theme,
            config_hash: Sha256::digest(raw).into(),
        })
    }
}

pub fn emit_component_resources_portable(
    pack_dir: Option<&Path>,
    config_path: &Path,
    overrides_dir: Option<&Path>,
    output_dir: &Path,
) -> io::Result<HashedResources> {
    let root = config_path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let raw = fs::read(config_path)?;
    let inputs = AssetInputs::resolve(root, &raw, super::pipeline::parse_config(&raw)?)?;
    emit_resolved_resources(pack_dir, root, &inputs, overrides_dir, output_dir)
}

pub(super) fn emit_resolved_resources(
    pack_dir: Option<&Path>,
    root: &Path,
    inputs: &AssetInputs,
    overrides_dir: Option<&Path>,
    output_dir: &Path,
) -> io::Result<HashedResources> {
    let manifest_bytes: Vec<u8> = match pack_dir {
        Some(dir) => fs::read(dir.join("manifest.json"))?,
        None => super::embedded::lookup(super::embedded::PACKED_ASSETS, "manifest.json")
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "missing embedded manifest.json")
            })?
            .to_vec(),
    };
    let manifest: AssetsPackManifest = serde_json::from_slice(&manifest_bytes)?;

    let mut res = resources(&manifest)?;
    let mut files = HashMap::new();
    for (rel, expected) in &manifest.files {
        files.insert(
            rel.clone(),
            read_verified_pack_file(pack_dir, rel, expected, false)?,
        );
    }
    let changed = hex::encode(inputs.config_hash) != manifest.config_sha256;
    if let Some(dir) = overrides_dir {
        local::check_legacy_paths(dir)?;
    }
    let local = local::DIRS.iter().any(|name| root.join(name).is_dir());
    let mut extra = 0;
    let config = &inputs.config;
    let glint = super::pipeline::glint_design(config);
    let lightbox = config["configuration"]["assets"]["lightbox"] == true;
    let extras = lightbox || dynamic::plugin_enabled(config, "reading-order");
    files.insert(res.component_css.clone(), local::component_css(config)?);
    let customize = changed || local || glint || extras;
    let theme = &inputs.theme;
    let font_fallbacks = font_fallbacks::Fallbacks::for_config(config)?;
    files.insert(
        res.index_css.clone(),
        dynamic::stylesheet(config, &font_fallbacks)?.into_bytes(),
    );
    if customize {
        if changed || theme.is_some() {
            dynamic::scripts(&mut files, &mut res, config, &manifest)?;
            dynamic::optional_assets(&mut files, &mut res, config, &manifest, |rel| {
                let expected = manifest
                    .optional_files
                    .get(rel)
                    .ok_or(io::ErrorKind::InvalidData)?;
                read_verified_pack_file(pack_dir, rel, expected, true)
            })?;
            if font_origin(config) == "selfHosted"
                && let Some(url) = font_url(config)
            {
                let allow_download = config["configuration"]["theme"]["cdnCaching"] == false;
                self_host_fonts(&url, allow_download, &mut files)?;
                res.resource_styles
                    .push("static/fonts/glint-fonts.css".into());
            }
        }
        if local || glint || extras || !inputs.plugins.is_empty() {
            local::apply(root, inputs, &manifest, &res, &mut files)?;
            extra = local::copy_public(root, theme.as_deref(), output_dir)?;
        }
        if dynamic::plugin_enabled(config, "short-permalinks") {
            dynamic::short_assets(&mut files, &res)?;
        }
    }
    if changed || theme.is_some() || !font_fallbacks.css.is_empty() {
        for rel_path in &mut res.resource_styles {
            let text = std::str::from_utf8(files.get(rel_path).ok_or(io::ErrorKind::InvalidData)?)
                .map_err(io::Error::other)?;
            let updated = if text.starts_with("@layer quartz-fonts{")
                || text.starts_with("@layer glint-fonts{")
            {
                Some(dynamic::fonts_layered_css(config, &font_fallbacks)?)
            } else if text.starts_with("h1,h2,h3,h4,h5,h6{font-family:") {
                Some(dynamic::fonts_unlayered_css(config, &font_fallbacks)?)
            } else {
                None
            };
            if let Some(css_text) = updated {
                let bytes = css_text.into_bytes();
                let hash = sha256_hex(&bytes);
                if manifest.files.get(rel_path).map(String::as_str) != Some(hash.as_str()) {
                    files.remove(rel_path);
                    *rel_path = format!("static/resource-style-{}.css", &hash[..8]);
                    files.insert(rel_path.clone(), bytes);
                }
            }
        }
    }
    dynamic::lazy_widgets(&mut files, &res, &manifest)?;
    if !config["configuration"]["multilingual"].is_null() {
        dynamic::multilingual_scripts(&mut files, &res)?;
    }
    files
        .get_mut(&res.component_css)
        .ok_or(io::ErrorKind::InvalidData)?
        .extend_from_slice(b"@layer components{");
    if dynamic::plugin_enabled(config, "table-of-contents") {
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(b"@media (max-width: 1200px){.toc.toc-desktop-only{display:none}}");
    }
    if config["plugins"].as_array().is_some_and(|plugins| {
        plugins.iter().any(|plugin| {
            is_community_plugin_source(&plugin["source"], "table-of-contents")
                && plugin["enabled"] == true
                && plugin["options"]["mobile"] == true
        })
    }) {
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/mobile-toc.css"));
        files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/mobile-toc.js"));
    }
    if dynamic::plugin_enabled(config, "search") {
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/search-results.css"));
        files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/search-results.js"));
    }
    let canvas = dynamic::plugin_enabled(config, "canvas-page");
    let drawings = dynamic::plugin_enabled(config, "obsidian-plugin-excalidraw");
    let viewer_import = if canvas || drawings {
        let code = include_bytes!("assets/viewer.js");
        let name = format!("viewer-{}.js", &sha256_hex(code)[..12]);
        files.insert(format!("static/scripts/{name}"), code.to_vec());
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/viewer.css"));
        format!("import {{viewer}} from './{name}';\n")
    } else {
        String::new()
    };
    if canvas {
        // Project scripts may already have replaced the packed Canvas module.
        for (old, owner) in &manifest.script_owners {
            if owner != "plugin:canvas-page" || files.remove(old).is_none() {
                continue;
            }
            let code = viewer_import.clone() + include_str!("assets/canvas-viewer.js");
            let path = format!(
                "static/scripts/canvas-{}.js",
                &sha256_hex(code.as_bytes())[..12]
            );
            let post = files
                .get_mut(&res.postscript_js)
                .ok_or(io::ErrorKind::InvalidData)?;
            *post = std::str::from_utf8(post)
                .map_err(io::Error::other)?
                .replace(old, &path)
                .into_bytes();
            files.insert(path, code.into_bytes());
        }
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/canvas-appearance.css"));
    }
    if drawings {
        dynamic::drawing_search(&mut files, &res)?;
        for (name, bytes) in super::embedded::DRAWING_FONTS {
            files.insert(format!("static/excalidraw/{name}"), bytes.to_vec());
        }
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/excalidraw.css"));
        let drawing = viewer_import
            + concat!(
                "const DRAWING_LABELS=",
                include_str!("assets/excalidraw-labels.json"),
                ";\n",
                include_str!("assets/excalidraw.js")
            );
        let path = format!(
            "./static/scripts/drawing-{}.js",
            &sha256_hex(drawing.as_bytes())[..8]
        );
        files.insert(path[2..].to_owned(), drawing.as_bytes().to_vec());
        let loader = include_str!("assets/lazy-drawing.js").replace("__MODULE__", &path);
        files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?
            .splice(0..0, loader.bytes());
    }
    if dynamic::plugin_enabled(config, "obsidian-flavored-markdown") {
        files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/mermaid-mobile.css"));
        files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/mermaid-mobile.js"));
        // SPA navigation keeps the initial postscript, even when the first page has no Tweets.
        files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?
            .extend_from_slice(include_bytes!("assets/tweets.js"));
    }
    files
        .get_mut(&res.component_css)
        .ok_or(io::ErrorKind::InvalidData)?
        .extend_from_slice(include_bytes!("assets/embeds.css"));

    files
        .get_mut(&res.component_css)
        .ok_or(io::ErrorKind::InvalidData)?
        .push(b'}');
    if dynamic::plugin_enabled(config, "slides") {
        let dir = root.join("components/slides");
        // The component loader imports a local replacement as an ES module.
        if !dir.join("script.js").is_file() {
            let postscript = files
                .get_mut(&res.postscript_js)
                .ok_or(io::ErrorKind::InvalidData)?;
            postscript.splice(..0, include_bytes!("assets/slides.js").iter().copied());
        }
        // Keep both sets of slide rules above the unlayered article typography.
        let css = files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?;
        css.extend_from_slice(include_bytes!("assets/slides.css"));
        let path = dir.join("style.css");
        if path.is_file() {
            local::validate(root, &path)?;
            css.extend_from_slice(local::style(root, &path)?.as_bytes());
        }
    }
    // Normalize embedded resources after verifying the adopted sources.
    let mut renamed_resources = HashMap::new();
    for (path, bytes) in &mut files {
        if !path.ends_with(".css") && !path.ends_with(".js") {
            continue;
        }
        let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
        let mermaid = manifest
            .resource_after_owners
            .get(path)
            .is_some_and(|owner| owner == "plugin:obsidian-flavored-markdown");
        let packed =
            path.starts_with("static/resource-") || path.starts_with("static/scripts/script-");
        if mermaid || packed || text.contains("quartz") {
            let mut renamed = text
                .replace("quartz-root", "glint-root")
                .replace("quartz-body", "glint-body")
                .replace("data-quartz-", "data-glint-")
                .replace("@layer quartz-base", "@layer components")
                .replace("@layer quartz-fonts", "@layer base")
                .replace("quartz-fonts.css", "glint-fonts.css")
                .replace("__quartzSpa", "__glintSpa")
                .replace("__quartzPrefetchMode", "__glintPrefetchMode")
                .replace("quartzPrefetch", "glintPrefetch")
                .replace("quartzStaticUrl", "glintStaticUrl");
            if packed {
                // Translate only built-in resources. Never rewrite project CSS or scripts.
                for (old, token) in [
                    ("--textHighlight", "--color-mark"),
                    ("--lightgray", "--color-border"),
                    ("--secondary", "--color-accent"),
                    ("--highlight", "--color-highlight"),
                    ("--darkgray", "--color-text"),
                    ("--tertiary", "--color-accent-hover"),
                    ("--light", "--color-background"),
                    ("--gray", "--color-text-muted"),
                    ("--dark", "--color-heading"),
                ] {
                    renamed = renamed.replace(old, token);
                }
            }
            if mermaid {
                // Inline Mermaid uses the Expand button. Keep zoom inside the dialog.
                renamed = renamed.replace(
                    "mountAsync:r})=>r(t,e)",
                    "mountAsync:r})=>r(t,e,{zoom:false})",
                );
                // Lazy diagram rendering can finish after SPA navigation. Expose
                // the control only once its SVG and click handler are ready.
                renamed = renamed.replace(
                    r#"n.addEventListener("click",a),y(i,o)"#,
                    r#"n.addEventListener("click",a),n.disabled=false,y(i,o)"#,
                );
                // The content fills the dialog width, but zoom should pivot on the SVG.
                renamed = renamed
                    .replace(
                        "function L(t,e,n,i,r,a){let o=Math.min(Math.max(e+n,r),a),l=i.width/2/e,c=i.height/2/e,d=o-e;return{pan:{x:t.x-l*d,y:t.y-c*d},scale:o}}",
                        r#"function L(pan, scale, delta, content, minScale, maxScale) {
  const nextScale = Math.min(Math.max(scale + delta, minScale), maxScale);
  const svg = content.querySelector("svg").getBoundingClientRect();
  const origin = content.getBoundingClientRect();
  // Use the displayed scale to recover the SVG's local center during a transition.
  const displayedScale = new DOMMatrixReadOnly(getComputedStyle(content).transform).a;
  const centerX = (svg.left - origin.left + svg.width / 2) / displayedScale;
  const centerY = (svg.top - origin.top + svg.height / 2) / displayedScale;
  const change = nextScale - scale;
  return {
    pan: { x: pan.x - centerX * change, y: pan.y - centerY * change },
    scale: nextScale,
  };
}"#,
                    )
                    .replace("this.content.getBoundingClientRect(),n=L(", "this.content,n=L(");
            }
            if renamed != text {
                if path.starts_with("static/resource-style-")
                    || path.starts_with("static/resource-after-")
                {
                    let prefix = path.rsplit_once('-').unwrap().0;
                    let extension = path.rsplit_once('.').unwrap().1;
                    let hash = sha256_hex(renamed.as_bytes());
                    renamed_resources
                        .insert(path.clone(), format!("{prefix}-{}.{extension}", &hash[..8]));
                }
                *bytes = renamed.into_bytes();
            }
        }
    }
    for (old, new) in &renamed_resources {
        let bytes = files.remove(old).ok_or(io::ErrorKind::InvalidData)?;
        files.insert(new.clone(), bytes);
    }
    for path in res
        .resource_styles
        .iter_mut()
        .chain(res.resource_after.iter_mut().map(|script| &mut script.path))
    {
        if let Some(new) = renamed_resources.get(path) {
            path.clone_from(new);
        }
    }
    for (stem, name, ext) in [
        ("index", &mut res.index_css, "css"),
        ("component", &mut res.component_css, "css"),
        ("prescript", &mut res.prescript_js, "js"),
        ("postscript", &mut res.postscript_js, "js"),
    ] {
        let hash = sha256_hex(files.get(name).ok_or(io::ErrorKind::InvalidData)?);
        if hash != manifest.files[name] {
            let data = files.remove(name).unwrap();
            *name = format!("{stem}-{}.{ext}", &hash[..8]);
            files.insert(name.clone(), data);
        }
    }
    res.file_count = files.len() + extra;
    for (rel, bytes) in files {
        let dst = output_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dst, bytes)?;
    }
    Ok(res)
}

pub fn emit_component_resources(
    pack_dir: &Path,
    fixture_dir: &Path,
    output_dir: &Path,
) -> io::Result<HashedResources> {
    emit_component_resources_portable(
        Some(pack_dir),
        &fixture_dir.join("glint.config.yaml"),
        Some(&fixture_dir.join("overrides")),
        output_dir,
    )
}

pub fn load_hashed_resources_portable(pack_dir: Option<&Path>) -> io::Result<HashedResources> {
    let manifest_bytes: Vec<u8> = match pack_dir {
        Some(dir) => fs::read(dir.join("manifest.json"))?,
        None => super::embedded::lookup(super::embedded::PACKED_ASSETS, "manifest.json")
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "missing embedded manifest.json")
            })?
            .to_vec(),
    };
    resources(&serde_json::from_slice(&manifest_bytes)?)
}

pub fn load_hashed_resources(pack_dir: &Path) -> io::Result<HashedResources> {
    load_hashed_resources_portable(Some(pack_dir))
}

fn resources(manifest: &AssetsPackManifest) -> io::Result<HashedResources> {
    let get_named = |key: &str| {
        manifest
            .named
            .get(key)
            .filter(|rel| manifest.files.contains_key(*rel))
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("missing {key}")))
    };
    Ok(HashedResources {
        file_count: manifest.files.len(),
        index_css: get_named("index.css")?,
        component_css: get_named("component.css")?,
        prescript_js: get_named("prescript.js")?,
        postscript_js: get_named("postscript.js")?,
        resource_styles: manifest.resource_styles.clone(),
        resource_after: manifest.resource_after.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_static_overrides_pele_favicon_and_assets_pack() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixture = repo.join("fixtures/site");
        let out = std::env::temp_dir().join(format!("quartz-assets-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).unwrap();

        let static_files = emit_static(
            &repo.join("rust/app/src/units/brand"),
            Some(&fixture.join("static")),
            &[],
            &out,
        )
        .unwrap();
        assert!(static_files.iter().any(|p| p.ends_with("example.txt")));
        assert_eq!(
            fs::read(fixture.join("static/example.txt")).unwrap(),
            fs::read(out.join("static/example.txt")).unwrap()
        );
        assert_eq!(
            fs::read(out.join("static/icon.png")).unwrap(),
            fs::read(repo.join("rust/app/src/units/brand/icon.png")).unwrap()
        );
        assert_eq!(
            fs::read(out.join("static/og-image.png")).unwrap(),
            fs::read(repo.join("rust/app/src/units/brand/og-image.png")).unwrap()
        );
        assert!(out.join("static/glint.svg").is_file());

        let pele_dir = repo.join("rust/app/baseline/pele");
        let plugin_files =
            emit_plugin_assets(&[(&pele_dir, "obsidian-flavored-markdown/pele")], &out).unwrap();
        assert!(!plugin_files.is_empty());
        assert!(
            out.join("static/plugins/obsidian-flavored-markdown/pele/core.js")
                .is_file()
        );

        let fav = emit_favicon(&repo.join("rust/app/src/units/brand/icon.png"), &out).unwrap();
        assert_eq!(
            image::load_from_memory(&fs::read(fav).unwrap())
                .unwrap()
                .width(),
            48
        );

        let res =
            emit_component_resources(&repo.join("rust/app/baseline/pack"), &fixture, &out).unwrap();
        assert!(out.join(&res.index_css).is_file());
        assert!(out.join(&res.component_css).is_file());
        assert!(out.join(&res.prescript_js).is_file());
        assert!(out.join(&res.postscript_js).is_file());
        let mermaid_script = res
            .resource_after
            .iter()
            .map(|resource| fs::read_to_string(out.join(&resource.path)).unwrap())
            .find(|script| script.contains("Could not render a Mermaid diagram"))
            .expect("generated Mermaid script");
        assert!(mermaid_script.contains("mountAsync:r})=>r(t,e,{zoom:false})"));

        // Test content asset slugification and copy cleanly using a temp directory.
        let fake_content = out.join("_fake_content");
        fs::create_dir_all(fake_content.join("Attachments")).unwrap();
        fs::write(fake_content.join("Attachments/My Photo.png"), b"PNGDATA").unwrap();
        fs::write(fake_content.join("Note.md"), b"# Note").unwrap();
        fs::write(fake_content.join("Board.canvas"), b"{}").unwrap();
        let copied = emit_content_assets(
            &fake_content,
            &[
                "Attachments/My Photo.png".into(),
                "Note.md".into(),
                "Board.canvas".into(),
            ],
            &[".base", ".canvas"],
            &out,
        )
        .unwrap();
        assert_eq!(copied.len(), 1);
        assert_eq!(
            fs::read(out.join("attachments/my-photo.png")).unwrap(),
            b"PNGDATA"
        );

        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn default_static_assets_use_glint_brand() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let brand = manifest.join("src/units/brand");
        let out = std::env::temp_dir().join(format!("quartz-brand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).unwrap();

        let emitted = emit_static_portable(None, None, &[], &out).unwrap();
        assert!(emitted.iter().any(|p| p.ends_with("static/icon.png")));
        assert_eq!(
            fs::read(out.join("static/icon.png")).unwrap(),
            fs::read(brand.join("icon.png")).unwrap()
        );
        assert_eq!(
            fs::read(out.join("static/og-image.png")).unwrap(),
            fs::read(brand.join("og-image.png")).unwrap()
        );
        assert_eq!(
            fs::read(out.join("static/glint.svg")).unwrap(),
            fs::read(brand.join("glint.svg")).unwrap()
        );
        assert!(out.join("static/giscus/dark.css").is_file());

        let fav = emit_favicon_portable(None, None, &out).unwrap();
        let fav_bytes = fs::read(fav).unwrap();
        assert!(fav_bytes.starts_with(b"\x89PNG"));
        let decoded = image::load_from_memory(&fav_bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (48, 48));

        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn builds_google_fonts_urls_and_applies_fonts_plugin_overrides() {
        let fixture_cfg: serde_json::Value = serde_yaml::from_str(
            &fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/site/glint.config.yaml"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            google_fonts_href(&fixture_cfg).as_deref(),
            Some(
                "https://fonts.googleapis.com/css2?family=Inter%3Aital%2Cwght%400%2C400%3B0%2C600%3B0%2C700%3B1%2C400%3B1%2C600%3B1%2C700&family=JetBrains%20Mono%3Awght%40400%3B600&display=swap"
            )
        );

        let split_cfg = serde_json::json!({
            "configuration": {
                "theme": {
                    "fontOrigin": "googleFonts",
                    "cdnCaching": true,
                    "typography": {
                        "title": "Playfair Display",
                        "header": "Outfit",
                        "body": { "name": "Lora", "weights": [400, 700], "includeItalic": false }
                    }
                },
                "fonts": {
                    "interface": "Plus Jakarta Sans",
                    "h1": { "name": "Fraunces", "weights": [400] }
                }
            }
        });
        assert_eq!(
            google_fonts_href(&split_cfg).as_deref(),
            Some(
                "https://fonts.googleapis.com/css2?family=Outfit%3Awght%40400%3B700&family=Lora%3Awght%40400%3B700&family=Playfair%20Display%3Awght%40400%3B700&family=Plus%20Jakarta%20Sans%3Awght%40400%3B600&family=Fraunces&display=swap"
            )
        );

        let css = dynamic::stylesheet(&split_cfg, &font_fallbacks::Fallbacks::default()).unwrap();
        assert!(css.contains(r#"--titleFont:"Playfair Display""#));
        assert!(css.contains(r#"--headerFont:"Outfit""#));
        assert!(css.contains(r#"--bodyFont:"Lora""#));
        assert!(css.contains(r#"--font-interface:"Plus Jakarta Sans""#));
        let layered =
            dynamic::fonts_layered_css(&split_cfg, &font_fallbacks::Fallbacks::default()).unwrap();
        assert!(layered.contains("--titleFont:Playfair Display"));
        assert!(layered.contains("--headerFont:Outfit"));
        assert!(layered.contains("--bodyFont:Lora"));
        assert!(layered.contains("--font-interface:Plus Jakarta Sans"));
        assert!(layered.contains("--h1-font:Fraunces"));
        let unlayered =
            dynamic::fonts_unlayered_css(&split_cfg, &font_fallbacks::Fallbacks::default())
                .unwrap();
        assert!(unlayered.contains("h1{font-family:Fraunces}"));
        assert!(unlayered.contains("h2{font-family:Outfit}"));

        let local_override = serde_json::json!({
            "configuration": {
                "theme": { "fontOrigin": "googleFonts", "cdnCaching": true, "typography": { "header": "Inter" } },
                "fonts": { "fontOrigin": "local" }
            }
        });
        assert!(google_fonts_href(&local_override).is_none());
    }
}
