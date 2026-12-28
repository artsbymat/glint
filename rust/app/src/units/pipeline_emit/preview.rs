use super::super::{assets::HashedResources, serve::ChangedPaths};
use super::*;
use sha2::{Digest, Sha256};

type Edges = HashMap<String, HashSet<String>>;
type Hash = [u8; 32];

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Dependencies {
    reverse_links: Edges,
    reverse_embeds: Edges,
    by_tag: Edges,
    by_folder: Edges,
    listings: HashMap<String, Hash>,
}
fn keys(slug: &str) -> impl Iterator<Item = &str> {
    let simple = slug.strip_suffix("/index").unwrap_or(slug);
    [slug, simple, simple.rsplit('/').next().unwrap_or(simple)].into_iter()
}
fn add(edges: &mut Edges, target: &str, source: &str) {
    for k in keys(target) {
        edges.entry(k.into()).or_default().insert(source.into());
    }
}
fn dependents<'a>(edges: &'a Edges, slug: &'a str) -> impl Iterator<Item = String> + 'a {
    keys(slug).filter_map(|k| edges.get(k)).flatten().cloned()
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Page {
    key: Hash,
    body: Hash,
    range: Option<std::ops::Range<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original_body: Option<String>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Preview {
    #[serde(skip)]
    pub(super) persistent: bool,
    #[serde(skip)]
    pub(super) refresh_bases: bool,
    pub(super) drawings: bool,
    #[serde(skip)]
    pub root: PathBuf,
    #[serde(skip)]
    pub changes: ChangedPaths,
    #[serde(skip)]
    pub keep: HashSet<PathBuf>,
    pub assets: HashSet<PathBuf>,
    pub resources: Option<HashedResources>,
    pub files: Vec<String>,
    pub(super) image_cache: HashMap<String, Option<String>>,
    pub metadata: HashMap<String, ParsedDocMeta>,
    pub summaries: HashMap<String, SiteDoc>,
    #[serde(skip)]
    pub dirty: HashSet<String>,
    #[serde(skip)]
    pub parsed: usize,
    #[serde(skip)]
    pub transformed: usize,
    #[serde(skip)]
    pub rendered: usize,
    pub(super) shadows: HashMap<String, Value>,
    tags: HashSet<String>,
    graph: SlugGraph,
    removed: HashMap<String, String>,
    pub(super) redirects: HashMap<String, String>,
    deps: Dependencies,
    pub(super) embeds: Edges,
    pub(super) boards: Edges,
    headings: HashMap<String, Hash>,
    link_names: HashMap<String, Vec<String>>,
    pages: HashMap<String, Page>,
}

impl Preview {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            ..Default::default()
        }
    }
    pub fn begin(&mut self, changes: ChangedPaths) {
        if changes.config {
            *self = Self {
                root: self.root.clone(),
                ..Default::default()
            };
        }
        self.changes = changes;
        self.keep.clear();
        self.dirty.clear();
        self.parsed = 0;
        self.transformed = 0;
        self.rendered = 0;
    }

    pub(super) fn remember(&mut self, meta: &ParsedDocMeta) {
        self.parsed += 1;
        self.update_metadata(meta);
    }

    pub(super) fn update_metadata(&mut self, meta: &ParsedDocMeta) {
        let mut copy = meta.clone();
        copy.body = String::new();
        self.metadata.insert(meta.relative_path.clone(), copy);
    }

    pub(super) fn refresh_dates(&mut self, meta: &ParsedDocMeta, summary_slug: Option<&String>) {
        self.refresh_bases = true;
        self.update_metadata(meta);
        if let Some(summary) = summary_slug.and_then(|slug| self.summaries.get_mut(slug)) {
            summary.created_ms = meta.dates.created_ms;
            summary.modified_ms = meta.dates.modified_ms;
            summary.published_ms = meta.dates.published_ms;
            summary
                .fallback_dates
                .clone_from(&meta.dates.fallback_dates);
        }
    }

    pub(super) fn plan(
        &mut self,
        metas: &[ParsedDocMeta],
        graph: &SlugGraph,
        known: &HashSet<String>,
        removed: &HashMap<String, String>,
    ) {
        let mut affected = HashSet::new();
        let mut identity = HashSet::new();
        let mut next = HashSet::new();
        for m in metas {
            next.insert(m.slug.clone());
            let cached = self.summaries.get(&m.slug);
            if self.changes.content.contains(&m.relative_path)
                || cached.is_none_or(|d| d.relative_path.as_ref() != Some(&m.relative_path))
            {
                affected.insert(m.slug.clone());
                let mut hash = Sha256::new();
                for line in m
                    .body
                    .lines()
                    .map(str::trim)
                    .filter(|line| line.starts_with('#') || line.contains('^'))
                {
                    hash.update(line.as_bytes());
                    hash.update([0]);
                }
                if self
                    .headings
                    .insert(m.slug.clone(), hash.finalize().into())
                    .is_none_or(|prev| prev != self.headings[&m.slug])
                    || cached.is_none_or(|d| {
                        d.frontmatter.get("title") != m.frontmatter.get("title")
                            || d.frontmatter.get("aliases") != m.frontmatter.get("aliases")
                    })
                {
                    identity.insert(m.slug.clone());
                }
            }
        }
        for slug in self.summaries.keys().filter(|s| !next.contains(*s)) {
            identity.insert(slug.clone());
        }
        for rel in &self.changes.content {
            if !rel.ends_with(".md")
                && let Ok(slug) = slugify_file_path(rel.clone(), false)
            {
                affected.insert(slug);
            }
        }
        for k in self.removed.keys().chain(removed.keys()) {
            if self.removed.get(k) != removed.get(k) {
                identity.insert(k.clone());
            }
        }
        self.removed.clone_from(removed);
        let old: HashSet<_> = self.graph.all_slugs.iter().collect();
        let new: HashSet<_> = graph.all_slugs.iter().collect();
        identity.extend(old.symmetric_difference(&new).map(|s| (*s).clone()));
        for k in self.graph.aliases.keys().chain(graph.aliases.keys()) {
            if graph.aliases.get(k) != self.graph.aliases.get(k) {
                identity.insert(k.clone());
            }
        }
        for k in self.graph.permalinks.keys().chain(graph.permalinks.keys()) {
            if graph.permalinks.get(k) != self.graph.permalinks.get(k)
                && let Ok(slug) = slugify_file_path(k.clone(), false)
            {
                identity.insert(slug);
            }
        }
        for k in self.tags.symmetric_difference(known) {
            affected.extend(dependents(&self.deps.by_tag, k));
            affected.extend(dependents(&self.deps.reverse_links, &format!("tags/{k}")));
        }
        if !identity.is_empty() || self.tags != *known {
            affected.extend(self.boards.keys().cloned());
        }
        if self.graph.image_variants != graph.image_variants {
            affected.extend(self.summaries.keys().cloned());
        }
        self.tags = known.clone();
        self.graph = graph.clone();
        for slug in &identity {
            affected.extend(dependents(&self.deps.reverse_links, slug));
        }
        affected.extend(identity);
        if self.refresh_bases || !self.changes.content.is_empty() {
            for d in self.summaries.values() {
                if !d.bases_blocks.is_empty() {
                    affected.insert(d.slug.clone());
                }
            }
            affected.extend(
                self.files
                    .iter()
                    .filter(|p| p.ends_with(".base"))
                    .filter_map(|p| slugify_file_path(p.clone(), false).ok()),
            );
        }
        let mut todo: Vec<_> = affected.into_iter().collect();
        while let Some(s) = todo.pop() {
            if self.dirty.insert(s.clone()) {
                todo.extend(dependents(&self.deps.reverse_embeds, &s));
            }
        }
        self.summaries.retain(|k, _| next.contains(k));
        self.embeds.retain(|k, _| next.contains(k));
        self.headings.retain(|k, _| next.contains(k));
        self.link_names.retain(|k, _| next.contains(k));
    }

    pub(super) fn store(&mut self, d: &SiteDoc, urls: HashSet<String>, names: Vec<String>) {
        self.transformed += 1;
        self.embeds.insert(d.slug.clone(), urls);
        self.link_names.insert(d.slug.clone(), names);
        let mut summary = d.clone();
        summary.body_html = String::new();
        summary.hast = None;
        self.summaries.insert(d.slug.clone(), summary);
    }

    pub(super) fn index(&mut self, docs: &[SiteDoc]) -> io::Result<()> {
        let mut deps = Dependencies::default();
        for d in docs {
            let slug = &d.slug;
            for name in d
                .outgoing_links
                .iter()
                .chain(self.link_names.get(slug).into_iter().flatten())
            {
                add(&mut deps.reverse_links, name, slug);
            }
            for url in self.embeds.get(slug).into_iter().flatten() {
                add(&mut deps.reverse_embeds, url, slug);
            }
            if d.unlisted {
                continue;
            }
            let path = d
                .relative_path
                .as_ref()
                .and_then(|p| slugify_file_path(p.clone(), false).ok())
                .unwrap_or_else(|| slug.clone());
            deps.listings.insert(
                slug.clone(),
                Sha256::digest(serde_json::to_vec(&(
                    &path,
                    doc_title(d),
                    d.modified_ms,
                    &d.tags,
                ))?)
                .into(),
            );
            for tag in &d.tags {
                for i in tag.match_indices('/').map(|(i, _)| i).chain([tag.len()]) {
                    deps.by_tag
                        .entry(tag[..i].to_owned())
                        .or_default()
                        .insert(slug.clone());
                }
            }
            for (i, _) in path.match_indices('/') {
                deps.by_folder
                    .entry(path[..i].to_owned())
                    .or_default()
                    .insert(slug.clone());
            }
        }
        for (board, files) in &self.boards {
            for file in files {
                add(&mut deps.reverse_embeds, file, board);
            }
        }
        let changed = |slug: &String| self.deps.listings.get(slug) != deps.listings.get(slug);
        for source in [&self.deps, &deps] {
            for (folder, docs) in &source.by_folder {
                if docs.iter().any(changed) {
                    self.dirty.insert(format!("{folder}/index"));
                }
            }
            for (tag, docs) in &source.by_tag {
                if docs.iter().any(changed) {
                    self.dirty.extend([
                        format!("tags/{tag}"),
                        format!("tags/{tag}/index"),
                        "tags/index".into(),
                        "tags".into(),
                    ]);
                }
            }
        }
        self.deps = deps;
        Ok(())
    }

    pub(super) fn reuse_list(&self, slug: &str) -> bool {
        self.pages.contains_key(slug) && !self.dirty.contains(slug)
    }
}

pub(super) fn references(meta: &ParsedDocMeta, tree: &Value) -> Vec<String> {
    fn resolved(node: &Value, names: &mut Vec<String>) {
        if let Some(target) = node["properties"]["data-slug"].as_str() {
            names.push(target.to_owned());
        }
        if let Some(children) = node["children"].as_array() {
            for child in children {
                resolved(child, names);
            }
        }
    }
    let wiki = meta
        .body
        .split("[[")
        .skip(1)
        .filter_map(|s| s.split_once("]]").map(|x| x.0));
    let md = meta
        .body
        .split("](")
        .skip(1)
        .filter_map(|s| s.split_once(')').map(|x| x.0));
    let mut names: Vec<_> = wiki
        .chain(md)
        .chain(meta.front_links.iter().map(String::as_str))
        .filter_map(|s| {
            slugify_file_path(
                s.split(['|', '#']).next()?.trim().replace("%20", " "),
                false,
            )
            .ok()
        })
        .collect();
    resolved(tree, &mut names);
    names.sort_unstable();
    names.dedup();
    names
}

impl Preview {
    pub(super) fn article(&self, slug: &str) -> io::Result<String> {
        let page = self.pages.get(slug).ok_or(io::ErrorKind::InvalidData)?;
        if let Some(body) = &page.original_body {
            return Ok(body.clone());
        }
        let range = page.range.clone().ok_or(io::ErrorKind::InvalidData)?;
        let root = self.root.canonicalize()?;
        let path = root.join(format!("{slug}.html"));
        if path.canonicalize()? != path {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let html = fs::read_to_string(path)?;
        let content = html.get(range).ok_or(io::ErrorKind::InvalidData)?;
        if Hash::from(Sha256::digest(content.as_bytes())) != page.body {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(content.to_owned())
    }
    pub(super) fn source(&self, doc: &SiteDoc) -> io::Result<ParsedDocMeta> {
        let mut meta = self
            .metadata
            .get(
                doc.relative_path
                    .as_ref()
                    .ok_or(io::ErrorKind::InvalidData)?,
            )
            .ok_or(io::ErrorKind::InvalidData)?
            .clone();
        meta.slug = doc.slug.clone();
        meta.body =
            super::super::pipeline_meta::split_frontmatter(&fs::read_to_string(&meta.file_path)?)
                .1
                .to_owned();
        meta.frontmatter = doc.frontmatter.clone();
        Ok(meta)
    }

    // Published HTML is the backing store for an unchanged article when only its chrome changes.
    pub(super) fn render(
        &self,
        idx: usize,
        doc: &SiteDoc,
        index: &RenderIndex<'_>,
        cfg: &PipelineConfig,
        all: &[String],
        out: &Path,
    ) -> io::Result<Option<Page>> {
        let previous = self.pages.get(&doc.slug);
        let reused = doc.body_html.is_empty()
            && (self.summaries.contains_key(&doc.slug) || doc.is_folder_or_tag_virtual)
            && previous.is_some();
        let body = if reused {
            previous.ok_or(io::ErrorKind::InvalidData)?.body
        } else {
            Sha256::digest(doc.body_html.as_bytes()).into()
        };
        let simple = simplify_slug(doc.slug.clone()).unwrap_or_else(|_| doc.slug.clone());
        let links: Vec<_> = index
            .backlinks
            .get(simple.as_str())
            .into_iter()
            .flatten()
            .map(|i| {
                let p = &index.pages[*i];
                (p.slug, p.title)
            })
            .collect();
        let ancestors: Vec<_> = doc
            .slug
            .match_indices('/')
            .map(|(i, _)| {
                let slug = format!("{}/index", &doc.slug[..i]);
                index.breadcrumb_title(&slug)
            })
            .collect();
        let tags: Vec<_> = doc
            .tags
            .iter()
            .map(|t| tag_page_for(index, t, ""))
            .collect();
        let dates_enabled = cfg.plugin_options("created-modified-date").is_some();
        let modified = (dates_enabled && !doc.is_folder_or_tag_virtual)
            .then(|| format_short_date(doc.modified_ms, &cfg.locale));
        let published = (dates_enabled && !doc.fallback_dates.contains(&"published"))
            .then(|| format_short_date(doc.published_ms, &cfg.locale).0);
        let key = Sha256::digest(serde_json::to_vec(&(
            idx,
            body,
            links,
            ancestors,
            tags,
            &index.recent,
            (
                index.listings.get(doc.slug.as_str()),
                index.reading_order.get(doc.slug.as_str()),
                index.tag_index_crumb(doc, &ListingScope::new(None, "", "")),
            ),
            (
                cfg.encrypted_toc,
                &cfg.resources.index_css,
                &cfg.resources.component_css,
                &cfg.resources.prescript_js,
                &cfg.resources.postscript_js,
                &cfg.resources.resource_styles,
            ),
            doc.frontmatter.contains_key("socialImage").then_some(all),
            &doc.frontmatter,
            modified,
            published,
            &doc.description,
            &doc.fallback_dates,
        ))?)
        .into();
        let rel = format!("{}.html", doc.slug);
        if previous.is_some_and(|p| p.key == key)
            && !self.dirty.contains(&doc.slug)
            && self.root.join(&rel).is_file()
        {
            return Ok(None);
        }
        let mut restored;
        let page = if reused {
            restored = doc.clone();
            restored.body_html = self.article(&doc.slug)?;
            &restored
        } else {
            doc
        };
        let html = render_site_doc_html(cfg, page, index, all, idx)?;
        let range = html
            .find(&page.body_html)
            .map(|i| i..i + page.body_html.len());
        // Templates can replace the article, so published HTML may omit the original body.
        let original_body = range.is_none().then(|| page.body_html.clone());
        write_slug_file(out, &rel, html.as_bytes())?;
        Ok(Some(Page {
            key,
            body,
            range,
            original_body,
        }))
    }

    pub(super) fn rendered(&mut self, slug: &str, page: Option<Page>) {
        if let Some(page) = page {
            self.rendered += 1;
            self.pages.insert(slug.to_owned(), page);
        } else {
            self.keep.insert(format!("{slug}.html").into());
        }
    }
    pub(super) fn prune(&mut self, live: &HashSet<String>) {
        self.boards.retain(|k, _| live.contains(k));
        self.shadows.retain(|k, _| live.contains(k));
        self.pages.retain(|k, _| live.contains(k));
    }
}
