use super::super::pipeline_meta::ParsedDocMeta;
use super::*;
use obsidian_plugin_excalidraw_rs::port;
pub(super) const START: &str = "<glint-drawing ";
#[derive(Clone, Copy)]
pub(super) struct Options {
    pub limits: port::Limits,
    pub strict: bool,
    interaction: bool,
    fullscreen: bool,
    inline: Option<bool>,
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
            &["interaction", "fullscreen", "embed", "build", "limits"],
        )?;
    }
    for (key, keys) in [
        ("build", &["strict"][..]),
        ("embed", &["interaction", "maxDepth"][..]),
        (
            "limits",
            &["maxSourceBytes", "maxDecodedBytes", "maxElements"][..],
        ),
    ] {
        if let Some(v) = opts.get(key) {
            check(v, &format!(".{key}"), keys)?;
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
        strict: boolean("/build/strict")?.unwrap_or(false),
        interaction: boolean("/interaction")?.unwrap_or(true),
        fullscreen: boolean("/fullscreen")?.unwrap_or(true),
        inline: boolean("/embed/interaction")?,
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

pub(super) fn inline_viewer(body: &str, alias: &str) -> String {
    // The page mode is already static when the administrator disables all controls.
    let interactive = match extract_attr(body, "data-inline").as_deref() {
        Some("off") => false,
        Some("on") => true,
        _ => match alias {
            "static" => false,
            "interactive" => true,
            _ => extract_attr(body, "data-prefer-static").as_deref() != Some("true"),
        },
    };
    let mode = if interactive { "inline" } else { "static" };
    body.replacen("data-mode=\"page\"", &format!("data-mode=\"{mode}\""), 1)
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
pub(super) struct Catalog {
    opts: Options,
    base: String,
    paths: port::PathIndex,
    slugs: HashMap<String, String>,
    routes: port::PathIndex,
    public: HashSet<String>,
    drawings: HashMap<String, String>,
    notes: HashMap<String, std::sync::Arc<Vec<u8>>>,
    boards: HashMap<String, String>,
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

impl Catalog {
    pub(super) fn new(
        opts: Options,
        cfg: &PipelineConfig,
        files: &[String],
        metas: &mut [ParsedDocMeta],
        enc: Option<&encrypted::Encryption>,
    ) -> io::Result<Self> {
        let mut paths = port::PathIndex::default();
        let mut slugs = HashMap::new();
        let mut public = HashSet::new();
        let mut drawings = HashMap::new();
        let mut assets = HashSet::new();
        for rel in files {
            paths.insert(rel, rel);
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
            }
            if drawing(m) {
                drawings.insert(rel.clone(), std::mem::take(&mut m.body));
            }
        }
        let mut routes = port::PathIndex::default();
        for (rel, slug) in &slugs {
            routes.insert(slug, rel);
        }
        Ok(Self {
            opts,
            routes,
            base: cfg.site_base_path.trim_end_matches('/').to_string(),
            paths,
            slugs,
            public,
            drawings,
            notes: HashMap::new(),
            boards: HashMap::new(),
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
        if cfg.plugin_options("canvas-page").is_none() {
            return Ok(());
        }
        for rel in files.iter().filter(|f| f.ends_with(".canvas")) {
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
            self.boards.insert(rel.clone(), raw);
            self.routes.insert(&slug, rel);
            self.slugs.insert(rel.clone(), slug);
            self.public.insert(rel.clone());
        }
        Ok(())
    }
    fn target<'a>(&'a self, owner: &'a str, reference: &str) -> Result<&'a str, String> {
        let path = reference.split(['|', '#']).next().unwrap_or("").trim();
        let rel = if path.is_empty() {
            owner
        } else {
            self.paths.resolve(owner, path)?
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
            port::canvas_scene(&board, self.opts.limits.elements)?
        } else {
            port::parse(body, self.opts.limits)?
        };
        port::subset(&mut scene, fragment)?;
        let refs = embedded_files(body);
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
            if kind == "text" {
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
                        match self.expand(owner, reference, walk, links) {
                            Ok(child) => text.push_str(child.text.trim()),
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
            let id = el["fileId"].as_str().unwrap_or("");
            let reference = match kind.as_str() {
                "image" => refs.get(id).copied(),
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
                        .and_then(|data| port::raster_preview(data, walk));
                    if let Some(data) = preview {
                        total += data.len();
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
            let result = if reference.is_empty() {
                Err("invalid embedded reference".into())
            } else if let Ok(rel) = self.target(owner, reference)
                && self.assets.contains(rel)
            {
                let href = format!("{}/{}", self.base, self.slugs[rel]);
                if kind == "image" && port::raster(rel) {
                    images.insert(id.to_owned(), Some(href));
                } else {
                    el["type"] = json!("embeddable");
                    el["link"] = json!(format!("[[{reference}]]"));
                }
                continue;
            } else {
                self.expand(owner, reference, walk, links)
            };
            match result {
                Ok(child) => {
                    total += child.svg.len() + child.text.len();
                    if total > port::LIMIT {
                        return Err("transclusion size limit".into());
                    }
                    el["link"] = Value::Null;
                    if child.svg.is_empty() {
                        el["type"] = json!("text");
                        el["text"] = Value::String(child.text);
                    } else {
                        nested.insert(index, child);
                    }
                }
                Err(e) => {
                    self.warn(owner, &format!("element {label}: {e}"))?;
                    el["type"] = json!("unavailable");
                    el["link"] = Value::Null;
                }
            }
        }
        port::render_nested(&scene, |raw| self.href(owner, raw, links), &nested, &images)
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
                ("<p>Drawing unavailable</p>".into(), String::new())
            }
        };
        let mode = if opts.interaction { "page" } else { "static" };
        let full = opts.fullscreen;
        let inline = match opts.inline {
            Some(true) => "on",
            Some(false) => "off",
            None => "inherit",
        };
        let prefer_static = preferred == Some(&Value::Bool(false));
        doc.body_html = format!(
            r#"{START}data-mode="{mode}" data-full="{full}" data-inline="{inline}" data-prefer-static="{prefer_static}" style="display:block;position:relative;overflow:hidden">{svg}</glint-drawing>"#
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
