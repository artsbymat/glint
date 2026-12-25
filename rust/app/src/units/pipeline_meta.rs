use super::dates::{DateSource, FileDates, GitRepoCache, resolve_file_dates};
use super::pipeline_md::percent_decode_str;
use hast_rs::port::SlugIndex;
use markdown_rs::port::{front_links, normalize_lists};
use metadata_rs::port::{metadata_fields, read_properties};
use paths_rs::port::slugify_file_path;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ParsedDocMeta {
    pub relative_path: String,
    #[serde(skip)]
    pub file_path: PathBuf,
    pub body: String,
    pub frontmatter: Map<String, Value>,
    pub raw_frontmatter: Map<String, Value>,
    pub bases_file_tags: Vec<String>,
    pub bases_embeds: Vec<String>,
    pub bases_note_tags: Option<Vec<String>>,
    pub path_slug: String,
    pub slug: String,
    pub alias_slugs: Vec<String>,
    pub front_links: Vec<String>,
    pub dates: FileDates,
}

fn with_hash_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('#') {
        trimmed.to_string()
    } else {
        format!("#{trimmed}")
    }
}

fn is_valid_bases_tag(tag: &str) -> bool {
    let s = tag.strip_prefix('#').unwrap_or(tag);
    if s.is_empty() {
        return false;
    }
    let mut all_digit_or_slash = true;
    for ch in s.chars() {
        if !(ch.is_alphanumeric() || matches!(ch, '_' | '-' | '/')) {
            return false;
        }
        if !(ch.is_ascii_digit() || ch == '/') {
            all_digit_or_slash = false;
        }
    }
    !all_digit_or_slash
}

fn strip_non_prose_for_tags(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let lines: Vec<&str> = body.split('\n').collect();
    let mut in_fence: Option<(&str, usize)> = None;
    for line in lines {
        let trimmed = line.trim_start();
        if let Some((fc, flen)) = in_fence {
            if let Some(rest) = trimmed.strip_prefix(fc)
                && rest.chars().take_while(|&c| c.to_string() == fc).count() + fc.len() >= flen
                && trimmed.trim_start_matches(fc).trim().is_empty()
            {
                in_fence = None;
            }
            out.push('\n');
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fc = if trimmed.starts_with("```") { "`" } else { "~" };
            let flen = trimmed
                .bytes()
                .take_while(|&b| b == fc.as_bytes()[0])
                .count();
            in_fence = Some((fc, flen));
            out.push(' ');
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    // Strip inline code `...`, HTML comments <!-- -->, and Obsidian comments %% %%
    let mut cleaned = String::with_capacity(out.len());
    let bytes = out.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(end) = out[i + 1..]
                .find('`')
                .filter(|&e| !out[i + 1..i + 1 + e].contains('\n'))
            {
                cleaned.push(' ');
                i += end + 2;
                continue;
            }
        } else if out[i..].starts_with("<!--") {
            if let Some(end) = out[i + 4..].find("-->") {
                cleaned.push(' ');
                i += end + 7;
                continue;
            }
        } else if out[i..].starts_with("%%")
            && let Some(end) = out[i + 2..].find("%%")
        {
            cleaned.push(' ');
            i += end + 4;
            continue;
        }
        let ch = out[i..].chars().next().unwrap();
        cleaned.push(ch);
        i += ch.len_utf8();
    }
    cleaned
}

/// Targets of `![[file]]` and local `![](file)`, as wikilinks for `file.embeds`.
fn extract_embeds(body: &str) -> Vec<String> {
    if !body.contains("![") {
        return Vec::new();
    }
    let prose = strip_non_prose_for_tags(body);
    let mut found = Vec::new();
    for part in prose.split("![").skip(1) {
        let line = part.lines().next().unwrap_or_default();
        let target = if let Some(rest) = line.strip_prefix('[') {
            rest.split_once("]]")
                .map(|(inner, _)| inner.split('|').next().unwrap_or(inner).to_string())
        } else {
            line.split_once("](").and_then(|(_, rest)| {
                let url = match rest.strip_prefix('<') {
                    Some(rest) => rest.split_once('>')?.0,
                    None => rest.split([')', ' ']).next()?,
                };
                (!url.contains(':') && !url.starts_with("//")).then(|| percent_decode_str(url))
            })
        };
        if let Some(target) = target.filter(|t| !t.trim().is_empty()) {
            let link = format!("[[{}]]", target.trim());
            if !found.contains(&link) {
                found.push(link);
            }
        }
    }
    found
}

fn extract_bases_tags(
    raw_fm: &Map<String, Value>,
    body: &str,
) -> (Vec<String>, Option<Vec<String>>) {
    let raw_note = raw_fm
        .get("tags")
        .or_else(|| raw_fm.get("tag"))
        .and_then(|v| {
            if v.is_null() {
                return None;
            }
            let list: Vec<String> = match v {
                Value::Array(arr) => arr
                    .iter()
                    .filter_map(|x| {
                        x.as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(with_hash_tag)
                    })
                    .collect(),
                Value::String(s) if !s.trim().is_empty() => vec![with_hash_tag(s)],
                _ => Vec::new(),
            };
            if list.is_empty() && matches!(v, Value::String(s) if s.trim().is_empty()) {
                None
            } else {
                Some(list)
            }
        });

    let prose = strip_non_prose_for_tags(body);
    let mut file_tags: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut prev_ws = true;
    let mut idx = 0;
    while idx < prose.len() {
        let ch = prose[idx..].chars().next().unwrap();
        if ch == '#' && prev_ws {
            let start = idx;
            idx += 1;
            while idx < prose.len() {
                let c = prose[idx..].chars().next().unwrap();
                if c.is_alphanumeric() || matches!(c, '_' | '-' | '/') {
                    idx += c.len_utf8();
                } else {
                    break;
                }
            }
            let tag = &prose[start..idx];
            if tag.len() > 1 && is_valid_bases_tag(tag) && seen.insert(tag.to_string()) {
                file_tags.push(tag.to_string());
            }
            prev_ws = false;
            continue;
        }
        prev_ws = ch.is_whitespace();
        idx += ch.len_utf8();
    }
    if let Some(note_tags) = &raw_note {
        for tag in note_tags {
            if is_valid_bases_tag(tag) && seen.insert(tag.clone()) {
                file_tags.push(tag.clone());
            }
        }
    }
    (file_tags, raw_note)
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SlugGraph {
    pub permalinks: HashMap<String, String>,
    pub aliases: HashMap<String, String>,
    pub all_slugs: Vec<String>,
    #[serde(skip)]
    pub pages: Arc<SlugIndex>,
    #[serde(skip)]
    pub slugs: Arc<SlugIndex>,
    pub image_variants: HashMap<String, String>,
    #[serde(skip)]
    pub(super) language_links: Option<LanguageLinks>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct LanguageLinks {
    pub prefixes: HashSet<String>,
    pub notes: HashMap<String, Arc<SlugIndex>>,
    pub tags: HashMap<String, HashSet<String>>,
}

impl LanguageLinks {
    pub fn prefix<'a>(&self, slug: &'a str) -> &'a str {
        slug.split_once('/').map_or("", |(first, _)| {
            if self.prefixes.contains(first) {
                first
            } else {
                ""
            }
        })
    }
}

/// Splits leading YAML frontmatter (`---` ... `---`) from Markdown body.
pub fn split_frontmatter(source: &str) -> (&str, &str) {
    let trimmed = source.trim_start_matches('\u{feff}');
    let Some(after_open) = trimmed.strip_prefix("---") else {
        return ("", trimmed);
    };
    if after_open.starts_with('-') {
        return ("", trimmed);
    }
    let Some((first_line, rest)) = after_open.split_once('\n') else {
        return ("", trimmed);
    };
    if !matches!(first_line.trim(), "" | "yaml" | "yml") {
        return ("", trimmed);
    }
    if let Some(body) = rest.strip_prefix("---") {
        let body = body.strip_prefix('\r').unwrap_or(body);
        let body = body.strip_prefix('\n').unwrap_or(body);
        let fm_len = source.len() - body.len();
        return (&source[..fm_len], body);
    }
    if let Some((_fm_inner, after)) = rest.split_once("\n---") {
        let after = after.strip_prefix('\r').unwrap_or(after);
        let body = after.strip_prefix('\n').unwrap_or(after);
        let fm_len = source.len() - body.len();
        return (&source[..fm_len], body);
    }
    ("", trimmed)
}

fn normalize_permalink(raw: &Value) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    let s = match raw {
        Value::String(t) => t.clone(),
        other => other.to_string(),
    };
    let clean = s.trim().replace('\\', "/").trim_matches('/').to_string();
    if clean.is_empty() || clean == "." {
        return None;
    }
    slugify_file_path(format!("{clean}.md"), false).ok()
}

pub fn parse_doc_metadata(
    content_dir: &Path,
    relative_path: &str,
    priority: &[DateSource],
    default_date_type: &str,
    now_ms: i64,
    git_cache: &mut GitRepoCache,
) -> io::Result<ParsedDocMeta> {
    let full_path = content_dir.join(relative_path);
    let source = std::fs::read_to_string(&full_path)
        .map_err(|err| io::Error::new(err.kind(), format!("{relative_path}: {err}")))?;
    metadata_from_source(
        &full_path,
        relative_path,
        priority,
        default_date_type,
        now_ms,
        git_cache,
        &source,
    )
}

pub(super) fn metadata_from_source(
    full_path: &Path,
    relative_path: &str,
    priority: &[DateSource],
    default_date_type: &str,
    now_ms: i64,
    git_cache: &mut GitRepoCache,
    source: &str,
) -> io::Result<ParsedDocMeta> {
    let (fm_source, body) = split_frontmatter(source);

    let props_json = read_properties(fm_source.to_string()).unwrap_or_else(|_| {
        crate::terminal::warning(format_args!(
            "{relative_path}: invalid frontmatter, ignoring its properties"
        ));
        "{}".into()
    });
    let raw_frontmatter: Map<String, Value> = serde_json::from_str(&props_json).unwrap_or_default();
    let (bases_file_tags, bases_note_tags) = extract_bases_tags(&raw_frontmatter, body);
    let fields_json = metadata_fields(props_json).map_err(io::Error::other)?;
    let mut data: Map<String, Value> = serde_json::from_str(&fields_json)?;

    let lists_json = normalize_lists(serde_json::to_string(&data)?).map_err(io::Error::other)?;
    let lists: Value = serde_json::from_str(&lists_json)?;
    if let Some(tags) = lists.get("tags").filter(|v| !v.is_null()) {
        data.insert("tags".into(), tags.clone());
    }
    if let Some(aliases) = lists.get("aliases").filter(|v| !v.is_null()) {
        data.insert("aliases".into(), aliases.clone());
    }
    let alias_slugs: Vec<String> = lists["slugs"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let default_title = Path::new(relative_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled");
    if !data
        .get("title")
        .is_some_and(|v| matches!(v, Value::String(s) if !s.trim().is_empty()))
    {
        data.insert("title".into(), Value::String(default_title.to_string()));
    }

    let fm_val = Value::Object(data.clone());
    let dates = resolve_file_dates(
        &full_path,
        Some(&fm_val),
        priority,
        default_date_type,
        now_ms,
        git_cache,
    );

    let links_in = serde_json::to_string(&fm_val)?;
    let links = front_links(links_in).unwrap_or_default();
    let path_slug =
        slugify_file_path(relative_path.to_string(), false).map_err(io::Error::other)?;

    Ok(ParsedDocMeta {
        relative_path: relative_path.to_string(),
        file_path: full_path.to_owned(),
        body: body.to_string(),
        frontmatter: data,
        raw_frontmatter,
        bases_file_tags,
        bases_embeds: extract_embeds(body),
        bases_note_tags,
        path_slug: path_slug.clone(),
        slug: path_slug,
        alias_slugs,
        front_links: links,
        dates,
    })
}

pub fn build_slug_graph(all_files: &[String], docs: &mut [ParsedDocMeta]) -> io::Result<SlugGraph> {
    build_slug_graph_with_languages(all_files, docs, None)
}

pub(super) fn build_slug_graph_with_languages(
    all_files: &[String],
    docs: &mut [ParsedDocMeta],
    languages: Option<&super::multilingual::Multilingual>,
) -> io::Result<SlugGraph> {
    let local_route = |doc: &ParsedDocMeta, slug: String| {
        let Some(settings) = languages else {
            return Ok(slug);
        };
        let language = settings.for_path(&doc.path_slug);
        let prefix = settings.prefix(language);
        if !prefix.is_empty() && !slug.starts_with(&format!("{prefix}/")) {
            return Ok(super::multilingual::route(prefix, &slug));
        }
        if settings.for_path(&slug).code != language.code {
            return Err(super::multilingual::invalid(format!(
                "{}: route {slug:?} belongs to a different language",
                doc.relative_path
            )));
        }
        Ok(slug)
    };
    if languages.is_some() {
        for doc in docs.iter_mut() {
            doc.alias_slugs = doc
                .alias_slugs
                .iter()
                .map(|alias| local_route(doc, alias.clone()))
                .collect::<io::Result<_>>()?;
        }
    }

    let mut path_slug_owners: HashMap<String, String> = HashMap::new();
    let mut path_slugs = Vec::with_capacity(all_files.len());
    for file in all_files {
        let slug = slugify_file_path(file.clone(), false).map_err(io::Error::other)?;
        if file.ends_with(".md") {
            path_slug_owners
                .entry(slug.clone())
                .or_insert_with(|| file.clone());
        }
        path_slugs.push(slug);
    }

    let mut permalinks: HashMap<String, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for doc in docs.iter_mut() {
        let Some(raw_perm) = doc.frontmatter.get("permalink") else {
            continue;
        };
        let Some(slug) = normalize_permalink(raw_perm) else {
            continue;
        };
        if slug.split('/').any(|seg| seg == "." || seg == "..") {
            continue;
        }
        let slug = local_route(doc, slug)?;
        if slug == doc.path_slug || path_slug_owners.contains_key(&slug) || taken.contains(&slug) {
            continue;
        }
        taken.insert(slug.clone());
        permalinks.insert(doc.relative_path.clone(), slug.clone());
        doc.slug = slug;
        if !doc.alias_slugs.contains(&doc.path_slug) {
            doc.alias_slugs.push(doc.path_slug.clone());
        }
    }

    let mut pages_set: HashSet<String> = path_slugs.iter().cloned().collect();
    pages_set.extend(permalinks.values().cloned());

    let mut aliases: HashMap<String, String> = HashMap::new();
    for doc in docs.iter() {
        for alias in &doc.alias_slugs {
            if alias == &doc.slug || pages_set.contains(alias) || aliases.contains_key(alias) {
                continue;
            }
            aliases.insert(alias.clone(), doc.slug.clone());
        }
    }

    let mut all_slugs = Vec::new();
    let mut seen = HashSet::new();
    for s in path_slugs
        .into_iter()
        .chain(
            docs.iter()
                .filter_map(|doc| permalinks.get(&doc.relative_path).cloned()),
        )
        .chain(
            docs.iter()
                .flat_map(|doc| doc.alias_slugs.iter())
                .filter(|key| aliases.contains_key(*key))
                .cloned(),
        )
    {
        if seen.insert(s.clone()) {
            all_slugs.push(s);
        }
    }

    // Preview builds create a new graph before selecting documents to transform.
    let slugs = Arc::new(SlugIndex::new(all_slugs.iter().map(String::as_str)));
    let pages = if aliases.is_empty() {
        Arc::clone(&slugs)
    } else {
        Arc::new(SlugIndex::new(
            all_slugs
                .iter()
                .filter(|s| !aliases.contains_key(*s))
                .map(String::as_str),
        ))
    };
    Ok(SlugGraph {
        pages,
        slugs,
        permalinks,
        aliases,
        all_slugs,
        image_variants: HashMap::new(),
        language_links: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docs_frontmatter_dates_permalinks_and_aliases() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let docs_dir = repo.join("fixtures/site/content");
        let mut cache = GitRepoCache::default();
        let priority = [
            DateSource::Frontmatter,
            DateSource::Git,
            DateSource::Filesystem,
        ];
        let files = vec![
            "index.md".to_string(),
            "features/Latex.md".to_string(),
            "features/syntax highlighting.md".to_string(),
        ];
        let mut docs = Vec::new();
        for f in &files {
            docs.push(
                parse_doc_metadata(
                    &docs_dir,
                    f,
                    &priority,
                    "modified",
                    1_797_117_927_000,
                    &mut cache,
                )
                .unwrap(),
            );
        }
        assert_eq!(docs[1].slug, "features/latex");
        assert_eq!(
            docs[1].frontmatter.get("title").and_then(Value::as_str),
            Some("LaTeX")
        );
        assert!(docs[1].body.contains("## Syntax"));

        let graph = build_slug_graph(&files, &mut docs).unwrap();
        assert!(graph.all_slugs.contains(&"features/latex".to_string()));
        assert!(
            graph
                .all_slugs
                .contains(&"features/syntax-highlighting".to_string())
        );
    }
}
