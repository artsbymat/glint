use super::super::pipeline_meta::ParsedDocMeta;
use super::*;
use obsidian_plugin_excalidraw_rs::port;
pub(super) const START: &str = "<glint-drawing ";
// Stands for a note or base until the shared embed pass has every page.
pub(super) const EMBED: &str = "<glint-embed ";
#[derive(Clone, Copy)]
pub(super) struct Options {
    pub limits: port::Limits,
    pub strict: bool,
    export_fallback: bool,
    interaction: bool,
    fullscreen: bool,
    presentation: bool,
    inline: Option<bool>,
    external: bool,
    depth: usize,
}

pub(super) fn options(cfg: &PipelineConfig) -> io::Result<Option<Options>> {
    let Some(opts) = cfg.plugin_options("obsidian-plugin-excalidraw") else {
        return Ok(None);
    };
    fn check(value: &Value, path: &str, keys: &[&str]) -> io::Result<()> {
        let Some(map) = value.as_object() else {
            return Err(io::Error::other(format!(
                "obsidian-plugin-excalidraw{path} must be a mapping"
            )));
        };
        for key in map.keys() {
            if !keys.contains(&key.as_str()) {
                return Err(io::Error::other(format!(
                    "unknown obsidian-plugin-excalidraw{path}.{key:?}, expected {}",
                    keys.join(", ")
                )));
            }
        }
        Ok(())
    }
    if !opts.is_null() {
        check(
            opts,
            "",
            &[
                "interaction",
                "fullscreen",
                "presentation",
                "embed",
                "build",
                "limits",
                "fonts",
            ],
        )?;
    }
    for (key, keys) in [
        ("build", &["strict", "exportFallback"][..]),
        ("fonts", &["directory", "families"][..]),
        ("embed", &["interaction", "external", "maxDepth"][..]),
        (
            "limits",
            &["maxSourceBytes", "maxDecodedBytes", "maxElements"][..],
        ),
    ] {
        if let Some(v) = opts.get(key) {
            check(v, &format!(".{key}"), keys)?;
        }
    }
    if let Some(dir) = opts.pointer("/fonts/directory")
        && !dir.as_str().is_some_and(public_font_path)
    {
        return Err(io::Error::other(
            "obsidian-plugin-excalidraw.fonts.directory must be a public content-relative directory",
        ));
    }
    if let Some(map) = opts.pointer("/fonts/families") {
        let families = map.as_object().ok_or_else(|| {
            io::Error::other("obsidian-plugin-excalidraw.fonts.families must be a mapping")
        })?;
        for (name, file) in families {
            if name.trim().is_empty()
                || name.len() > 256
                || name.chars().any(char::is_control)
                || !file
                    .as_str()
                    .is_some_and(|path| public_font_path(path) && port::font_path(path))
            {
                return Err(io::Error::other(
                    "obsidian-plugin-excalidraw.fonts.families requires a family name and a content-relative WOFF2, WOFF, TTF or OTF path",
                ));
            }
        }
    }
    let boolean = |path: &str| {
        opts.pointer(path)
            .map(|v| {
                v.as_bool().ok_or_else(|| {
                    io::Error::other(format!("obsidian-plugin-excalidraw{path} must be boolean"))
                })
            })
            .transpose()
    };
    let size = |key: &str, max: usize| -> io::Result<usize> {
        let Some(value) = opts["limits"].get(key) else {
            return Ok(max);
        };
        value
            .as_u64()
            .filter(|v| (1..=max as u64).contains(v))
            .map(|v| v as usize)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "obsidian-plugin-excalidraw.limits.{key} must be an integer from 1 to {max}"
                ))
            })
    };
    let defaults = port::Limits::default();
    Ok(Some(Options {
        export_fallback: boolean("/build/exportFallback")?.unwrap_or(false),
        strict: boolean("/build/strict")?.unwrap_or(false),
        interaction: boolean("/interaction")?.unwrap_or(true),
        fullscreen: boolean("/fullscreen")?.unwrap_or(true),
        presentation: boolean("/presentation")?.unwrap_or(true),
        inline: boolean("/embed/interaction")?,
        external: boolean("/embed/external")?.unwrap_or(true),
        depth: match opts.pointer("/embed/maxDepth") {
            None => 8,
            Some(v) => v.as_u64().filter(|d| (1..=32).contains(d)).ok_or_else(|| {
                io::Error::other(
                    "obsidian-plugin-excalidraw.embed.maxDepth must be an integer from 1 to 32",
                )
            })? as usize,
        },
        limits: port::Limits {
            source: size("maxSourceBytes", defaults.source)?,
            decoded: size("maxDecodedBytes", defaults.decoded)?,
            elements: size("maxElements", defaults.elements)?,
        },
    }))
}

/// Applies embed modifiers such as `static|600x400|left-wrap` in any order.
pub(super) fn inline_viewer(body: &str, alias: &str) -> String {
    let words: Vec<_> = alias.split(['|', ' ']).map(str::trim).collect();
    // The page mode is already static when the administrator disables all controls.
    let interactive = match extract_attr(body, "data-inline").as_deref() {
        Some("off") => false,
        Some("on") => true,
        _ if words.contains(&"static") => false,
        _ if words.contains(&"interactive") => true,
        _ => extract_attr(body, "data-prefer-static").as_deref() != Some("true"),
    };
    let mode = if interactive { "inline" } else { "static" };
    let mut body = body.replacen("data-mode=\"page\"", &format!("data-mode=\"{mode}\""), 1);
    let pixels = |s: &str| s.parse::<u16>().ok().filter(|n| *n > 0);
    let size = words.iter().find_map(|word| match word.split_once('x') {
        Some((w, h)) => Some((pixels(w)?, Some(pixels(h)?))),
        None => Some((pixels(word)?, None)),
    });
    if let Some((width, height)) = size {
        let height = height.map_or(String::new(), |h| format!("height:{h}px;"));
        body = body.replacen(
            "width:100%;max-height:70vh",
            &format!("width:{width}px;max-width:100%;{height}"),
            1,
        );
        let place = words.iter().find_map(|word| match *word {
            "left" => Some("margin-right:auto"),
            "center" => Some("margin-inline:auto"),
            "right" => Some("margin-left:auto"),
            "left-wrap" => Some("float:left;margin:0 35px 20px 0"),
            "right-wrap" => Some("float:right;margin:0 0 20px 20px"),
            _ => None,
        });
        if let Some(place) = place {
            body = body.replacen(
                "overflow:hidden\"",
                &format!("overflow:hidden;width:fit-content;max-width:100%;{place}\""),
                1,
            );
        }
    }
    body
}
// Reserve both drawing suffixes before the generic asset copier runs.
pub(super) fn drawing_file(path: &str) -> bool {
    let stem = match path.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("md") => stem,
        _ => path,
    };
    stem.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("excalidraw"))
}

pub(super) fn drawing(meta: &ParsedDocMeta) -> bool {
    drawing_file(&meta.relative_path) || meta.raw_frontmatter.contains_key("excalidraw-plugin")
}
fn public_font_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 1024
        && !path.contains(['\\', ':', '%', '?', '#'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && part.trim() == part)
}

fn local_fonts(
    root: &Path,
    files: &[String],
    cfg: &PipelineConfig,
    strict: bool,
) -> io::Result<port::LocalFonts> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut result = port::LocalFonts::default();
    let Some(settings) = cfg
        .plugin_options("obsidian-plugin-excalidraw")
        .and_then(|p| p.get("fonts"))
    else {
        return Ok(result);
    };
    let directory = settings["directory"].as_str();
    let mut aliases = BTreeMap::<&str, Vec<&str>>::new();
    let mut explicit = HashSet::new();
    if let Some(families) = settings["families"].as_object() {
        for (name, file) in families {
            aliases
                .entry(file.as_str().unwrap())
                .or_default()
                .push(name);
            explicit.insert(name.as_str());
        }
    }
    let mut discovered = HashMap::<&str, Option<&str>>::new();
    let mut routes = port::PathIndex::default();
    let mut candidates = HashSet::new();
    for rel in files.iter().filter(|rel| port::font_path(rel)) {
        candidates.insert(rel.as_str());
        let slug = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
        routes.insert(&slug, rel);
        if let Some((parent, file)) = rel.rsplit_once('/')
            && Some(parent) == directory
            && public_font_path(rel)
        {
            let stem = file.rsplit_once('.').unwrap().0;
            if !explicit.contains(stem) && stem != "4" {
                discovered
                    .entry(stem)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(rel));
            }
        }
    }
    for (name, rel) in discovered {
        if let Some(rel) = rel {
            aliases.entry(rel).or_default().push(name);
        }
    }
    for (rel, keys) in aliases {
        let slug = slugify_file_path(rel.to_owned(), false).map_err(io::Error::other)?;
        let path = root.join(rel);
        let eligible = candidates.contains(rel)
            && routes.resolve("", &format!("/{slug}")).ok() == Some(rel)
            && excluded_by(cfg, &Map::new(), rel, &[])?.is_none();
        let load = || -> Option<Vec<u8>> {
            if !eligible || path.canonicalize().ok()? != path {
                return None;
            }
            let file = fs::File::open(&path).ok()?;
            let metadata = file.metadata().ok()?;
            if !metadata.is_file() || metadata.len() > port::LIMIT as u64 {
                return None;
            }
            let mut data = Vec::new();
            file.take(port::LIMIT as u64 + 1)
                .read_to_end(&mut data)
                .ok()?;
            (data.len() <= port::LIMIT && port::font_header(rel, &data)).then_some(data)
        };
        let Some(bytes) = load() else {
            let message =
                "obsidian-plugin-excalidraw.fonts: unavailable, ambiguous or invalid font file";
            if strict {
                return Err(io::Error::other(message));
            }
            eprintln!("Warning: {message}");
            continue;
        };
        let digest = Sha256::digest(&bytes).into();
        let route = format!("{}/{}", cfg.site_base_path.trim_end_matches('/'), slug);
        for key in keys {
            result
                .insert(key, &route, &digest)
                .map_err(io::Error::other)?;
        }
    }
    Ok(result)
}

pub(super) struct Catalog {
    fonts: port::LocalFonts,
    root: std::path::PathBuf,
    exports: HashSet<String>,
    opts: Options,
    base: String,
    paths: port::PathIndex,
    languages: HashMap<String, port::PathIndex>,
    slugs: HashMap<String, String>,
    routes: port::PathIndex,
    public: HashSet<String>,
    drawings: HashMap<String, String>,
    theme_settings: HashMap<String, (Option<bool>, bool)>,
    notes: HashMap<String, std::sync::Arc<Vec<u8>>>,
    boards: HashMap<String, String>,
    bases: HashSet<String>,
    latex: LatexConfig,
    pages: std::cell::RefCell<HashMap<String, String>>,
    assets: HashSet<String>,
}

fn wiki(s: &str) -> Option<&str> {
    s.trim()
        .trim_start_matches('!')
        .strip_prefix("[[")?
        .split_once("]]")
        .map(|p| p.0)
}

fn embedded_files(body: &str) -> HashMap<&str, &str> {
    let mut section = false;
    let mut files = HashMap::new();
    for line in body.lines().map(str::trim) {
        if line.starts_with('#') || line == "%%" {
            section = matches!(line, "# Embedded Files" | "## Embedded Files");
        } else if section && let Some((id, target)) = line.split_once(':') {
            // Invalid or conflicting provenance must suppress cached data too.
            files
                .entry(id.trim())
                .and_modify(|v| *v = "")
                .or_insert(wiki(target).unwrap_or(""));
        }
    }
    files
}

/// Viewer text in the language of the page. The same file serves the controls.
pub(in crate::units) fn label<'a>(locale: &str, text: &'a str) -> std::borrow::Cow<'a, str> {
    static LABELS: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../assets/excalidraw-labels.json")).unwrap()
    });
    [locale, locale.split('-').next().unwrap_or(locale)]
        .iter()
        .find_map(|key| LABELS[*key][text].as_str())
        .map_or(text.into(), |label| label.to_owned().into())
}

/// `## Element Links` lines. Obsidian updates them when a note is renamed,
/// but not the scene, which can be compressed.
fn element_links(body: &str) -> HashMap<&str, &str> {
    let mut section = false;
    let mut links = HashMap::new();
    for line in body.lines().map(str::trim) {
        if line.starts_with('#') || line == "%%" {
            section = matches!(line, "# Element Links" | "## Element Links");
        } else if section && let Some((id, target)) = line.split_once(':') {
            links.insert(id.trim(), target.trim());
        }
    }
    links
}

/// `## Text Elements` entries, `text ^elementid`, for the same reason.
fn text_sources(body: &str) -> HashMap<&str, &str> {
    let mut found = HashMap::new();
    let Some((_, mut rest)) = body
        .split_once("## Text Elements\n")
        .or_else(|| body.split_once("# Text Elements\n"))
    else {
        return found;
    };
    rest = rest.split("\n%%").next().unwrap_or(rest);
    rest = rest.split("\n## ").next().unwrap_or(rest);
    let mut start = 0;
    for (at, _) in rest.match_indices(" ^") {
        let Some(id) = rest.get(at + 2..at + 10) else {
            break;
        };
        let after = &rest[at + 10..];
        if at >= start
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            && (after.is_empty() || after.starts_with(['\n', '\r']))
        {
            found.insert(id, rest[start..at].trim());
            start = at + 10;
        }
    }
    found
}

/// Link targets in the source of a text element, without `![[transclusions]]`.
fn text_links(raw: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = raw;
    while let Some(at) = rest.find('[') {
        let embed = rest[..at].ends_with('!');
        let tail = &rest[at..];
        let (link, end) = if let Some(end) = tail.find("]]").filter(|_| tail.starts_with("[[")) {
            (Some(tail[..end + 2].to_string()), end + 2)
        } else if let Some((label, url)) = tail.split_once("](")
            && !label[1..].contains(['[', ']', '\n'])
            && let Some(end) = url.find(')')
        {
            (Some(url[..end].to_string()), label.len() + end + 3)
        } else {
            (None, 1)
        };
        found.extend(link.filter(|_| !embed));
        rest = &tail[end..];
    }
    found
}

/// Two files can share a route when one is an automatic export of the other.
pub(super) fn equivalent(root: &Path, a: &str, b: &str, limits: port::Limits) -> bool {
    let elements = |rel: &str| {
        let source = read_source(root, rel, limits.source).ok()?;
        let (_, body) = super::super::pipeline_meta::split_frontmatter(&source);
        let mut scene = port::parse(body, limits).ok()?;
        let elements = scene["elements"].as_array_mut()?;
        elements.retain(|el| el["isDeleted"] != true);
        Some(scene["elements"].take())
    };
    elements(a).is_some_and(|scene| Some(scene) == elements(b))
}

impl Catalog {
    pub(super) fn is_drawing(&self, slug: &str) -> bool {
        self.routes
            .resolve("", &format!("/{slug}"))
            .is_ok_and(|rel| self.drawings.contains_key(rel) && self.public.contains(rel))
    }

    /// Files of the same language win when a short name matches several files.
    fn find(&self, owner: &str, path: &str) -> Result<&str, &'static str> {
        self.paths.resolve(owner, path).or_else(|error| {
            if error != "ambiguous reference" {
                return Err(error);
            }
            self.languages
                .get(self.language(owner))
                .ok_or(error)?
                .resolve(owner, path)
                .map_err(|_| error)
        })
    }

    fn language<'a>(&self, rel: &'a str) -> &'a str {
        rel.split_once('/')
            .map(|(first, _)| first)
            .filter(|first| self.languages.contains_key(*first))
            .unwrap_or("")
    }

    pub(super) fn new(
        opts: Options,
        root: &Path,
        cfg: &PipelineConfig,
        files: &[String],
        metas: &mut [ParsedDocMeta],
        enc: Option<&encrypted::Encryption>,
        codes: Option<&HashSet<String>>,
    ) -> io::Result<Self> {
        let mut paths = port::PathIndex::default();
        // One index per language folder. The empty key holds the default language.
        let mut languages: HashMap<String, port::PathIndex> = codes
            .into_iter()
            .flat_map(|codes| codes.iter().map(String::as_str).chain([""]))
            .map(|code| (code.to_string(), port::PathIndex::default()))
            .collect();
        let mut localized = |path: &str, rel: &str| {
            let code = rel.split_once('/').map_or("", |(first, _)| first);
            let code = if languages.contains_key(code) {
                code
            } else {
                ""
            };
            if let Some(index) = languages.get_mut(code) {
                index.insert(path, rel);
            }
        };
        let mut slugs = HashMap::new();
        let mut public = HashSet::new();
        let mut theme_settings = HashMap::new();
        let mut drawings = HashMap::new();
        let mut assets = HashSet::new();
        let mut exports = HashSet::new();
        for rel in files {
            if rel.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "svg" | "gif" | "webp" | "pdf"
                ) || (opts.export_fallback && ext.eq_ignore_ascii_case("png"))
            }) && excluded_by(cfg, &Map::new(), rel, &[])?.is_none()
            {
                exports.insert(rel.clone());
            }
            paths.insert(rel, rel);
            localized(rel, rel);
            if rel.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png"
                        | "jpg"
                        | "jpeg"
                        | "webp"
                        | "gif"
                        | "avif"
                        | "pdf"
                        | "mp3"
                        | "mp4"
                        | "webm"
                        | "ogg"
                        | "wav"
                )
            }) {
                assets.insert(rel.clone());
                slugs.insert(
                    rel.clone(),
                    slugify_file_path(rel.clone(), false).map_err(io::Error::other)?,
                );
            }
        }
        for m in metas {
            let rel = &m.relative_path;
            slugs.insert(rel.clone(), m.slug.clone());
            if !unlisted(cfg, &m.frontmatter)
                && enc.is_none_or(|e| !e.is_protected(&m.slug))
                && m.frontmatter.get("publish") != Some(&Value::Bool(false))
                && m.frontmatter.get("draft") != Some(&Value::Bool(true))
            {
                public.insert(rel.clone());
            }
            for alias in &m.alias_slugs {
                paths.insert(alias, rel);
                localized(alias, rel);
            }
            if drawing(m) {
                let setting = |key: &str| m.raw_frontmatter.get(key).and_then(|v| v.as_bool());
                theme_settings.insert(
                    rel.clone(),
                    (
                        setting("excalidraw-export-dark"),
                        setting("excalidraw-export-transparent") == Some(true),
                    ),
                );
                drawings.insert(rel.clone(), std::mem::take(&mut m.body));
            }
        }
        let mut routes = port::PathIndex::default();
        for (rel, slug) in &slugs {
            routes.insert(slug, rel);
        }
        let root = root.canonicalize()?;
        Ok(Self {
            fonts: local_fonts(&root, files, cfg, opts.strict)?,
            root,
            exports,
            opts,
            routes,
            base: cfg.site_base_path.trim_end_matches('/').to_string(),
            paths,
            languages,
            slugs,
            public,
            drawings,
            theme_settings,
            notes: HashMap::new(),
            boards: HashMap::new(),
            bases: HashSet::new(),
            latex: LatexConfig::from_config(&cfg.raw_config),
            pages: Default::default(),
            assets,
        })
    }

    pub(super) fn note(&mut self, doc: &SiteDoc, tree: &std::sync::Arc<Vec<u8>>) {
        if let Some(rel) = &doc.relative_path
            && self.public.contains(rel)
            && !doc.unlisted
            && !self.drawings.contains_key(rel)
        {
            self.notes.insert(rel.clone(), tree.clone());
        }
    }

    pub(super) fn canvases(
        &mut self,
        root: &Path,
        files: &[String],
        cfg: &PipelineConfig,
        protected: &HashSet<String>,
    ) -> io::Result<()> {
        for rel in files {
            let plugin = match rel.rsplit_once('.') {
                Some((_, "canvas")) => "canvas-page",
                Some((_, "base")) => "bases-page",
                _ => continue,
            };
            if cfg.plugin_options(plugin).is_none() {
                continue;
            }
            let slug = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
            // Canvas inherits password protection from referencing documents.
            if protected.contains(&slug) || excluded_by(cfg, &Map::new(), rel, &[])?.is_some() {
                continue;
            }
            let Ok(raw) = read_source(root, rel, self.opts.limits.source) else {
                continue;
            };
            if raw.len() > self.opts.limits.source {
                continue;
            }
            if plugin == "canvas-page" {
                self.boards.insert(rel.clone(), raw);
            } else {
                self.bases.insert(rel.clone());
            }
            self.routes.insert(&slug, rel);
            self.slugs.insert(rel.clone(), slug);
            self.public.insert(rel.clone());
        }
        Ok(())
    }
    // Only exact, discovered attachments are eligible. Never resolve a failed
    // drawing by basename or widen a failed partial selection to an export.
    fn attachment_bytes(&self, rel: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        if !self.exports.contains(rel) {
            return None;
        }
        let path = self.root.join(rel);
        if !path.starts_with(&self.root) || path.canonicalize().ok()? != path {
            return None;
        }
        let file = fs::File::open(&path).ok()?;
        let meta = file.metadata().ok()?;
        let limit = self.opts.limits.source;
        if !meta.is_file() || meta.len() > limit as u64 {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
        (bytes.len() <= limit).then_some(bytes)
    }

    fn attachment_preview(
        &self,
        rel: &str,
        walk: &mut port::Traversal,
    ) -> Option<port::DrawingImage> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let bytes = self.attachment_bytes(rel)?;
        // Vector parsing charges its own input. Raster decoding charges decoded pixels.
        if rel.to_ascii_lowercase().ends_with(".svg") {
            return port::vector_preview(&bytes, walk).map(Into::into);
        }
        walk.charge(bytes.len()).ok()?;
        if !rel.to_ascii_lowercase().ends_with(".png") {
            port::motion_preview(&bytes, walk)
        } else {
            port::raster_preview(
                &format!("data:image/png;base64,{}", STANDARD.encode(bytes)),
                walk,
            )
            .map(Into::into)
        }
    }

    fn pdf_page(
        &self,
        rel: &str,
        reference: &str,
        el: &Value,
        walk: &mut port::Traversal,
    ) -> Option<port::DrawingImage> {
        let fragment = reference.split('|').next()?.split_once('#');
        let fragment = fragment.map_or("", |(_, fragment)| fragment);
        // Twice the displayed size stays sharp on dense screens and when zoomed.
        let shown = el["width"].as_f64()?.abs();
        let part = el["crop"]["width"].as_f64().filter(|w| *w > 0.);
        let whole = el["crop"]["naturalWidth"].as_f64();
        let ratio = part.zip(whole).map_or(1., |(part, whole)| whole / part);
        let width = (shown * ratio * 2.).clamp(1., 8192.).round();
        let key = format!("{width}:{rel}#{fragment}");
        if let Some(page) = self.pages.borrow().get(&key) {
            return Some(page.clone().into());
        }
        let page = self
            .attachment_bytes(rel)
            .and_then(|bytes| port::pdf_preview(bytes, fragment, width, walk))?;
        self.pages.borrow_mut().insert(key, page.clone());
        Some(page.into())
    }

    /// Notes inside drawings follow the same link rules as drawing elements.
    pub(super) fn safe_html(&self, html: &str) -> String {
        port::safe_html(html, |url| self.href("", url, &mut Vec::new()))
    }

    /// Canvas shows notes before their embeds resolve. Queue the drawings in them.
    pub(super) fn queue(&self, html: &str) -> String {
        const OPEN: &str = r#"<div class="transclude "#;
        const CLOSE: &str = "</a></div>";
        let mut parts = html.split(OPEN);
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let url = extract_attr(part, "data-url").unwrap_or_default();
            let drawing = self
                .routes
                .resolve("", &format!("/{url}"))
                .is_ok_and(|rel| self.drawings.contains_key(rel));
            if drawing && let Some((_, rest)) = part.split_once(CLOSE) {
                let attribute = |name| html_escape(&extract_attr(part, name).unwrap_or_default());
                out.push_str(&format!(
                    r#"{EMBED}data-url="{}" data-block="{}" data-embed-alias="{}"></glint-embed>{rest}"#,
                    attribute("data-url"),
                    attribute("data-block"),
                    attribute("data-embed-alias")
                ));
            } else {
                out.push_str(OPEN);
                out.push_str(part);
            }
        }
        out
    }

    /// Notes and bases keep their published markup, filled in by the embed pass.
    fn embed_html(&self, rel: &str, reference: &str, el: &Value) -> port::Html {
        let (target, alias) = reference.split_once('|').unwrap_or((reference, ""));
        let block = match target.split_once('#') {
            Some((_, fragment)) if fragment.starts_with('^') || self.bases.contains(rel) => {
                format!("#{fragment}")
            }
            Some((_, fragment)) => format!("#{}", paths_rs::port::heading(fragment)),
            None => String::new(),
        };
        let still = el["type"] == "image";
        let scale = if still {
            // Images of notes are laid out at the plugin's default page width.
            let page = alias
                .split(['|', 'x'])
                .next()
                .and_then(|width| width.trim().parse::<f64>().ok())
                .filter(|width| (20. ..=10_000.).contains(width))
                .unwrap_or(500.);
            el["width"].as_f64().unwrap_or(page).abs() / page
        } else {
            el["scale"][0].as_f64().unwrap_or(1.)
        };
        port::Html {
            body: format!(
                r#"<div class="drawing-html drawing-note"{}>{EMBED}data-url="{}" data-block="{}"></glint-embed></div>"#,
                if still { " inert" } else { "" },
                html_escape(&self.slugs[rel]),
                html_escape(&block)
            ),
            scale: scale.clamp(0.05, 20.),
        }
    }

    fn fallback(&self, owner: &str, walk: &mut port::Traversal) -> Option<String> {
        if !self.opts.export_fallback || !self.public.contains(owner) {
            return None;
        }
        let stem = owner.strip_suffix(".md").unwrap_or(owner);
        if !stem.to_ascii_lowercase().ends_with(".excalidraw") {
            return None;
        }
        for ext in ["svg", "png"] {
            let candidate = format!("{stem}.{ext}");
            if let Ok(rel) = self.paths.resolve("", &format!("/{candidate}"))
                && rel == candidate
                && let Some(src) = self.attachment_preview(rel, walk)
            {
                let src = src.poster;
                return Some(format!(
                    r#"<img src="{src}" alt="Static drawing export" style="max-width:100%;max-height:70vh"><small>Static export. Drawing controls and links are unavailable.</small>"#
                ));
            }
        }
        None
    }

    fn target<'a>(&'a self, owner: &'a str, reference: &str) -> Result<&'a str, String> {
        let path = reference.split(['|', '#']).next().unwrap_or("").trim();
        let rel = if path.is_empty() {
            owner
        } else {
            self.find(owner, path)?
        };
        if self.public.contains(rel) || self.assets.contains(rel) {
            let route = &self.slugs[rel];
            if route.starts_with('/')
                || route.contains('\\')
                || route.split('/').any(|c| c == ".." || c == ".")
            {
                return Err("invalid output path".into());
            }
            if self.routes.resolve("", &format!("/{route}"))? != rel {
                return Err("ambiguous output path".into());
            }
            Ok(rel)
        } else {
            Err("unavailable reference".into())
        }
    }
    fn href(&self, owner: &str, raw: &str, links: &mut Vec<String>) -> Option<String> {
        let mut name = raw.trim();
        let converted;
        if let Ok(url) = url::Url::parse(name) {
            match url.scheme() {
                "http" | "https" if url.username().is_empty() && url.password().is_none() => {
                    return Some(url.into());
                }
                "mailto" | "tel" => return Some(url.into()),
                "obsidian" if matches!(url.host_str(), Some("advanced-uri" | "adv-uri")) => {
                    // Only addresses that open a document. Any other key could run
                    // a command or write to a note.
                    let mut path = None;
                    let mut fragment = String::new();
                    for (key, value) in url.query_pairs() {
                        match &*key {
                            "vault" | "viewmode" | "openmode" => {}
                            "filepath" => path = Some(value.into_owned()),
                            "heading" => fragment = format!("#{value}"),
                            "block" => fragment = format!("#^{value}"),
                            _ => return None,
                        }
                    }
                    converted = path? + &fragment;
                    name = &converted;
                }
                "obsidian" if url.host_str() == Some("open") => {
                    converted = url.query_pairs().find(|(k, _)| k == "file")?.1.into_owned();
                    name = &converted;
                }
                _ => return None,
            }
        }
        let name = wiki(name).unwrap_or(name).split('|').next()?;
        let rel = self.target(owner, name).ok()?;
        let slug = self.slugs.get(rel)?;
        if !self.assets.contains(rel) && !links.contains(slug) {
            links.push(slug.clone());
        }
        let fragment = name.find('#').map_or("", |i| &name[i..]);
        Some(format!("{}/{slug}{fragment}", self.base))
    }
    fn warn(&self, owner: &str, reason: &str) -> Result<(), String> {
        if self.opts.strict {
            return Err(reason.into());
        }
        eprintln!("Warning: {owner}: {reason}");
        Ok(())
    }
    fn expand(
        &self,
        owner: &str,
        reference: &str,
        walk: &mut port::Traversal,
        links: &mut Vec<String>,
    ) -> Result<port::Preview, String> {
        let rel = self.target(owner, reference)?;
        let fragment = reference
            .split('|')
            .next()
            .unwrap_or("")
            .split_once('#')
            .map_or("", |p| p.1);
        if self.assets.contains(rel) {
            return Err("expected a document for text transclusion".into());
        }
        let slug = &self.slugs[rel];
        walk.visit(rel, |walk| {
            if !links.contains(slug) {
                links.push(slug.clone());
            }
            if self.bases.contains(rel) {
                return Ok(port::Preview {
                    svg: String::new(),
                    text: String::new(),
                    html: None,
                });
            }
            if let Some(bytes) = self.notes.get(rel) {
                walk.charge(bytes.len())?;
                let tree: Value = serde_json::from_slice(bytes).map_err(|_| "invalid note tree")?;
                let mut text = String::new();
                if fragment.is_empty() {
                    self.note_text(&tree, rel, walk, links, &mut text)?;
                } else if fragment.starts_with('^') {
                    let block = find_block_node(&tree, fragment).ok_or("unavailable block")?;
                    self.note_text(&block, rel, walk, links, &mut text)?;
                } else {
                    let children = tree["children"].as_array().ok_or("missing note body")?;
                    let section =
                        slice_heading_section(children, &paths_rs::port::heading(fragment))
                            .ok_or("unavailable heading")?;
                    for child in section {
                        self.note_text(&child, rel, walk, links, &mut text)?;
                    }
                }
                Ok(port::Preview {
                    svg: String::new(),
                    text,
                    html: None,
                })
            } else {
                self.scene(rel, fragment, walk, links)
            }
        })
    }
    fn note_text(
        &self,
        node: &Value,
        owner: &str,
        walk: &mut port::Traversal,
        links: &mut Vec<String>,
        out: &mut String,
    ) -> Result<(), String> {
        if node["type"] == "text" {
            out.push_str(node["value"].as_str().unwrap_or(""));
        } else if node["type"] == "raw"
            && let Some(raw) = node["value"].as_str()
            && raw.starts_with("<div class=\"transclude ")
            && let Some(url) = extract_attr(raw, "data-url")
        {
            let block = extract_attr(raw, "data-block").unwrap_or_default();
            let result = self
                .routes
                .resolve("", &format!("/{url}"))
                .map_err(str::to_owned)
                .and_then(|rel| self.expand(owner, &format!("/{rel}{block}"), walk, links));
            match result {
                Ok(child) => out.push_str(&child.text),
                Err(e) => {
                    self.warn(owner, &e)?;
                    out.push_str("Unavailable");
                }
            }
        } else if let Some(children) = node["children"].as_array() {
            for child in children {
                self.note_text(child, owner, walk, links, out)?;
            }
            if matches!(
                node["tagName"].as_str(),
                Some("p" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            ) {
                out.push('\n');
            }
        }
        if out.len() > port::LIMIT {
            return Err("transclusion size limit".into());
        }
        Ok(())
    }

    fn scene(
        &self,
        owner: &str,
        fragment: &str,
        walk: &mut port::Traversal,
        links: &mut Vec<String>,
    ) -> Result<port::Preview, String> {
        let body = self.drawings.get(owner).map_or("", String::as_str);
        walk.charge(body.len())?;
        let mut scene = if let Some(board) = self.boards.get(owner) {
            walk.charge(board.len())?;
            let board = serde_json::from_str(board).map_err(|_| "invalid canvas")?;
            port::canvas_scene(&board, self.opts.limits.elements, |edge, from, to| {
                call_json(navigation(
                    json!(["edge", {
                        "from": from, "to": to,
                        "fromSide": edge["fromSide"], "toSide": edge["toSide"],
                    }])
                    .to_string(),
                ))
                .ok()
            })?
        } else {
            port::parse(body, self.opts.limits)?
        };
        if let Some(&(dark, transparent)) = self.theme_settings.get(owner) {
            if !scene["appState"].is_object() {
                scene["appState"] = json!({});
            }
            if let Some(dark) = dark {
                scene["appState"]["theme"] = json!(if dark { "dark" } else { "light" });
            }
            if transparent {
                scene["appState"]["viewBackgroundColor"] = json!("transparent");
            }
        }
        port::subset(&mut scene, fragment)?;
        let refs = embedded_files(body);
        let equations = port::equations(body);
        let element_links = element_links(body);
        let text_sources = text_sources(body);
        let stored = scene["files"].take();
        let mut images = HashMap::new();
        let mut nested = HashMap::new();
        let mut total = 0;
        for (index, el) in scene["elements"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            let kind = el["type"].as_str().unwrap_or_default().to_owned();
            let label = port::element_id(el)
                .map(str::to_owned)
                .unwrap_or_else(|| index.to_string());
            if !matches!(
                kind.as_str(),
                "rectangle"
                    | "stickynote"
                    | "diamond"
                    | "ellipse"
                    | "frame"
                    | "magicframe"
                    | "text"
                    | "line"
                    | "arrow"
                    | "freedraw"
                    | "image"
                    | "iframe"
                    | "embeddable"
            ) && !(matches!(kind.as_str(), "note" | "canvas-group")
                && self.boards.contains_key(owner))
            {
                self.warn(
                    owner,
                    &format!("element {label}: unsupported visual, showing placeholder"),
                )?;
                el["type"] = json!("unavailable");
                el["link"] = Value::Null;
                continue;
            }
            if kind == "note" {
                let text = el["text"].as_str().unwrap_or_default();
                let mut tree = ofm_rs::port::parse_markdown_value(text, false, false, true)?;
                // Canvas text cards render Markdown without accepting raw HTML.
                fn drop_html(node: &mut Value) {
                    if let Some(children) = node["children"].as_array_mut() {
                        children.retain(|child| child["type"] != "html");
                        for child in children {
                            drop_html(child);
                        }
                    }
                }
                drop_html(&mut tree);
                let html = hast_to_html(&ast_rs::port::to_hast_tree(&tree));
                let html = port::safe_html(&html, |link| self.href(owner, link, links));
                total += html.len();
                if total > port::LIMIT {
                    return Err("canvas preview size limit".into());
                }
                nested.insert(
                    index,
                    port::Preview {
                        svg: String::new(),
                        text: text.to_owned(),
                        html: Some(port::Html {
                            body: format!(
                                r#"<div class="drawing-html drawing-canvas-text">{html}</div>"#
                            ),
                            scale: 1.,
                        }),
                    },
                );
                continue;
            }
            let saved_link = element_links.get(label.as_str());
            if let Some(link) = saved_link
                && el["link"].as_str().is_some_and(|old| !old.is_empty())
            {
                el["link"] = json!(link);
            }
            if kind == "text" {
                let source = text_sources.get(label.as_str()).copied();
                let found = source
                    .into_iter()
                    .chain(
                        ["rawText", "originalText", "text"].map(|f| el[f].as_str().unwrap_or("")),
                    )
                    .find(|s| s.contains('['))
                    .map(text_links)
                    .unwrap_or_default();
                // Obsidian opens the first link of a text element and indexes all of them.
                for link in &found {
                    self.href(owner, link, links);
                }
                if let Some(first) = found.into_iter().next()
                    && (source.is_some() || el["link"].as_str().is_none_or(str::is_empty))
                {
                    el["link"] = json!(first);
                }
                if !self.fonts.available(&el["fontFamily"]) {
                    eprintln!(
                        "Warning: {owner}: element {label}: font unavailable, using fallback"
                    );
                }
                let raw = ["rawText", "originalText", "text"]
                    .into_iter()
                    .filter_map(|field| el[field].as_str())
                    .find(|s| s.contains("![["));
                if let Some(mut rest) = raw {
                    let mut text = String::new();
                    while let Some((before, after)) = rest.split_once("![[") {
                        text.push_str(before);
                        let Some((reference, tail)) = after.split_once("]]") else {
                            text.push_str("![[");
                            rest = after;
                            break;
                        };
                        rest = tail;
                        // `![[note]]{40}` wraps the inserted text at 40 characters.
                        let wrap = rest.strip_prefix('{').and_then(|tail| {
                            let (count, tail) = tail.split_once('}')?;
                            let count = count.parse::<u16>().ok().filter(|n| *n > 0)?;
                            rest = tail;
                            Some(count as usize)
                        });
                        match self.expand(owner, reference, walk, links) {
                            Ok(child) => match wrap {
                                Some(limit) => {
                                    text.push_str(&port::wrap_text(child.text.trim(), limit));
                                }
                                None => text.push_str(child.text.trim()),
                            },
                            Err(e) => {
                                self.warn(owner, &format!("element {label}: {e}"))?;
                                text.push_str("Unavailable");
                            }
                        }
                        if total + text.len() > port::LIMIT {
                            return Err("transclusion size limit".into());
                        }
                    }
                    text.push_str(rest);
                    total += text.len();
                    el["text"] = Value::String(text);
                }
                continue;
            }
            let id = &el["fileId"].as_str().unwrap_or("").to_owned();
            let saved = || stored[id]["dataURL"].as_str().is_some();
            if kind == "image" && !saved() {
                let mermaid = el["customData"]["mermaidText"].as_str();
                let html = if let Some(latex) = equations.get(id) {
                    let LatexConfig { macros, mathml, .. } = &self.latex;
                    let markup =
                        super::super::latex_render::render_katex_html(latex, true, macros, *mathml);
                    let height = el["height"].as_f64().unwrap_or(0.).abs();
                    port::math_html(&markup, height).map(|html| (html, latex.clone()))
                } else {
                    // The site script that draws diagrams in notes finds this one too.
                    mermaid.map(|source| {
                        let html = port::Html {
                            body: format!(
                                r#"<div class="drawing-html drawing-mermaid"><div class="mermaid" data-clipboard="{}">{}</div></div>"#,
                                html_escape(&json!(source).to_string()),
                                html_escape(source)
                            ),
                            scale: 1.,
                        };
                        (html, String::new())
                    })
                };
                if let Some((html, text)) = html {
                    total += html.body.len();
                    if total > port::LIMIT {
                        return Err("transclusion size limit".into());
                    }
                    nested.insert(
                        index,
                        port::Preview {
                            svg: String::new(),
                            text,
                            html: Some(html),
                        },
                    );
                    continue;
                }
            }
            let reference = match kind.as_str() {
                "image" => refs.get(id.as_str()).copied(),
                "embeddable" | "iframe" => el["link"].as_str().and_then(wiki),
                _ => None,
            };
            let Some(reference) = reference.map(str::to_owned) else {
                if kind == "image" {
                    if images.contains_key(id) {
                        continue;
                    }
                    let preview = stored[id]["dataURL"]
                        .as_str()
                        .and_then(|data| port::inline_preview(data, walk));
                    if let Some(data) = preview {
                        total += data.encoded_len();
                        if total > port::LIMIT {
                            return Err("image preview size limit".into());
                        }
                        images.insert(id.to_owned(), Some(data));
                    } else {
                        images.insert(id.to_owned(), None);
                        self.warn(owner, &format!("element {label}: unavailable raster"))?;
                    }
                }
                continue;
            };
            let reference = reference.as_str();
            if kind == "image"
                && let Ok(rel) = self.find(owner, reference.split('|').next().unwrap_or(""))
                && rel.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(ext.to_ascii_lowercase().as_str(), "svg" | "gif" | "webp")
                })
            {
                if !images.contains_key(id) {
                    let preview = self.attachment_preview(rel, walk);
                    if let Some(src) = &preview {
                        total += src.encoded_len();
                        if total > port::LIMIT {
                            return Err("image preview size limit".into());
                        }
                    } else {
                        self.warn(owner, &format!("element {label}: unavailable image"))?;
                    }
                    images.insert(id.to_owned(), preview);
                }
                continue;
            }
            let result = if reference.is_empty() {
                Err("invalid embedded reference".into())
            } else if let Ok(rel) = self.target(owner, reference)
                && self.assets.contains(rel)
            {
                let href = format!("{}/{}", self.base, self.slugs[rel]);
                let ext = rel
                    .rsplit_once('.')
                    .map(|(_, ext)| ext.to_ascii_lowercase());
                let pdf = ext.as_deref() == Some("pdf");
                if pdf {
                    let key = if kind == "image" {
                        id.to_owned()
                    } else {
                        el["type"] = json!("pdf");
                        el["link"] = json!(format!("[[{reference}]]"));
                        el["fileId"] = json!(format!("pdf:{index}"));
                        format!("pdf:{index}")
                    };
                    if !images.contains_key(&key) {
                        let page = self.pdf_page(rel, reference, el, walk);
                        total += page.as_ref().map_or(0, |page| page.encoded_len());
                        if total > port::LIMIT {
                            return Err("image preview size limit".into());
                        }
                        if page.is_none() {
                            self.warn(owner, &format!("element {label}: unavailable PDF page"))?;
                        }
                        images.insert(key, page);
                    }
                } else if kind == "image" && port::raster(rel) {
                    images.insert(id.to_owned(), Some(href.into()));
                } else {
                    el["type"] = match ext.as_deref() {
                        Some("webm" | "mp4") => json!("video"),
                        Some("mp3" | "ogg" | "wav") => json!("audio"),
                        _ => json!("embeddable"),
                    };
                    el["link"] = json!(format!("[[{reference}]]"));
                }
                continue;
            } else {
                self.expand(owner, reference, walk, links)
            };
            match result {
                Ok(mut child) => {
                    total += child.svg.len() + child.text.len();
                    if total > port::LIMIT {
                        return Err("transclusion size limit".into());
                    }
                    el["link"] = Value::Null;
                    if child.svg.is_empty() {
                        let rel = self.target(owner, reference)?;
                        child.html = Some(self.embed_html(rel, reference, el));
                    }
                    nested.insert(index, child);
                }
                Err(e) => {
                    self.warn(owner, &format!("element {label}: {e}"))?;
                    el["type"] = json!("unavailable");
                    el["link"] = Value::Null;
                }
            }
        }
        port::render_with_fonts(
            &scene,
            |raw| self.href(owner, raw, links),
            &nested,
            &images,
            &self.fonts,
        )
        .map_err(str::to_owned)
    }

    pub(super) fn render_doc(&self, doc: &mut SiteDoc) -> io::Result<()> {
        let Some(owner) = doc
            .relative_path
            .as_deref()
            .filter(|r| self.drawings.contains_key(*r))
        else {
            return Ok(());
        };
        let opts = self.opts;
        let preferred = doc.bases_raw_props.get("glint-excalidraw-interaction");
        if preferred.is_some_and(|v| !v.is_boolean()) {
            self.warn(owner, "glint-excalidraw-interaction must be boolean")
                .map_err(|e| io::Error::other(format!("{owner}: {e}")))?;
        }
        let mut links = Vec::new();
        let mut walk = port::Traversal::new(owner, opts.depth);
        let scene = self.scene(owner, "", &mut walk, &mut links);
        let (svg, text) = match scene {
            Ok(v) => (v.svg, v.text),
            Err(e) => {
                self.warn(owner, &e)
                    .map_err(|e| io::Error::other(format!("{owner}: {e}")))?;
                links.clear();
                (
                    self.fallback(owner, &mut walk)
                        .unwrap_or_else(|| "<p>Drawing unavailable</p>".into()),
                    String::new(),
                )
            }
        };
        let mode = if opts.interaction { "page" } else { "static" };
        let full = opts.fullscreen;
        let present = opts.presentation;
        let inline = match opts.inline {
            Some(true) => "on",
            Some(false) => "off",
            None => "inherit",
        };
        let prefer_static = preferred == Some(&Value::Bool(false));
        doc.has_math = svg.contains(r#"class="katex"#);
        let external = opts.external;
        doc.body_html = format!(
            r#"{START}data-mode="{mode}" data-full="{full}" data-present="{present}" data-inline="{inline}" data-prefer-static="{prefer_static}" data-external="{external}" style="display:block;position:relative;overflow:hidden">{svg}</glint-drawing>"#
        );
        // Publication and encryption have already evaluated the original properties.
        // Do not expose editor or device fields to Bases and page templates.
        for fields in [&mut doc.bases_raw_props, &mut doc.frontmatter] {
            fields.retain(|key, _| {
                matches!(
                    key.as_str(),
                    "title"
                        | "description"
                        | "tags"
                        | "tag"
                        | "alias"
                        | "aliases"
                        | "date"
                        | "created"
                        | "modified"
                        | "published"
                        | "publish"
                        | "draft"
                        | "stealth"
                        | "unlisted"
                        | "lang"
                        | "translationKey"
                        | "comments"
                        | "permalink"
                        | "noindex"
                        | "robots"
                        | "socialImage"
                )
            });
        }
        doc.bases_file_tags = doc.tags.clone();
        doc.page_text = text;
        doc.outgoing_links = links;
        Ok(())
    }

    pub(super) fn partial(
        &self,
        slug: &str,
        block: &str,
        body: &str,
        ancestors: &HashSet<String>,
    ) -> io::Result<String> {
        let Ok(owner) = self.routes.resolve("", &format!("/{slug}")) else {
            return Ok("Unavailable".into());
        };
        if !self.public.contains(owner) || !self.drawings.contains_key(owner) {
            return Ok("Unavailable".into());
        }
        if ancestors.contains(slug) || ancestors.len() > self.opts.depth {
            self.warn(owner, "circular transclusion or embed depth limit")
                .map_err(io::Error::other)?;
            return Ok("Unavailable".into());
        }
        let parents = ancestors
            .iter()
            .filter_map(|s| self.routes.resolve("", &format!("/{s}")).ok());
        let mut walk = port::Traversal::nested(owner, self.opts.depth, parents);
        match self.scene(owner, block, &mut walk, &mut Vec::new()) {
            Ok(v) => {
                let header = body.split_once('>').ok_or(io::ErrorKind::InvalidData)?.0;
                Ok(format!("{header}>{}</glint-drawing>", v.svg))
            }
            Err(e) => {
                self.warn(owner, &e)
                    .map_err(|e| io::Error::other(format!("{owner}: {e}")))?;
                Ok("Unavailable".into())
            }
        }
    }
}

// Ordinary Markdown may be larger than the drawing budget. For such files
// inspect only a bounded frontmatter prefix before allowing the full read.
pub(super) fn read_source(root: &Path, rel: &str, limit: usize) -> io::Result<String> {
    use std::io::Read;
    let path = root.join(rel);
    if !path.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(io::Error::other("source outside content root"));
    }
    let mut file = fs::File::open(&path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular source file"));
    }
    let named = drawing_file(rel) || rel.ends_with(".canvas");
    let mut bytes = Vec::new();
    file.by_ref()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        if named {
            return Err(io::Error::other(format!(
                "drawing exceeds maxSourceBytes ({limit})"
            )));
        }
        const PROBE: usize = 64 * 1024;
        if bytes.len() < PROBE {
            file.by_ref()
                .take((PROBE - bytes.len()) as u64)
                .read_to_end(&mut bytes)?;
        }
        let prefix = String::from_utf8_lossy(&bytes);
        let (fm, _) = super::super::pipeline_meta::split_frontmatter(&prefix);
        if fm.is_empty()
            && matches!(
                prefix
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .next()
                    .map(str::trim),
                Some("---" | "---yaml" | "---yml")
            )
        {
            return Err(io::Error::other(
                "cannot classify oversized Markdown with unterminated frontmatter",
            ));
        }
        if !fm.is_empty() {
            let json = metadata_rs::port::read_properties(fm.to_owned())
                .map_err(|_| io::Error::other("invalid frontmatter in oversized Markdown"))?;
            if serde_json::from_str::<Value>(&json)?
                .get("excalidraw-plugin")
                .is_some()
            {
                return Err(io::Error::other(format!(
                    "drawing exceeds maxSourceBytes ({limit})"
                )));
            }
        }
        file.read_to_end(&mut bytes)?;
    }
    let source = String::from_utf8(bytes).map_err(|_| io::Error::other("invalid UTF-8 source"))?;
    let (fm, _) = super::super::pipeline_meta::split_frontmatter(&source);
    if fm.is_empty()
        && source.trim_start_matches('\u{feff}').starts_with("---")
        && (named
            || source
                .lines()
                .any(|line| line.starts_with("excalidraw-plugin:")))
    {
        return Err(io::Error::other("unterminated drawing frontmatter"));
    }
    if (named || fm.contains("excalidraw-plugin")) && !fm.is_empty() {
        metadata_rs::port::read_properties(fm.to_owned())
            .map_err(|_| io::Error::other("invalid drawing frontmatter"))?;
    }
    Ok(source)
}
