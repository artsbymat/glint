use super::dates::{DateSource, FileDates, GitRepoCache, resolve_file_dates};
use markdown_rs::port::{front_links, normalize_lists};
use metadata_rs::port::{metadata_fields, read_properties};
use paths_rs::port::slugify_file_path;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ParsedDocMeta {
    pub relative_path: String,
    pub file_path: PathBuf,
    pub body: String,
    pub frontmatter: Map<String, Value>,
    pub path_slug: String,
    pub slug: String,
    pub alias_slugs: Vec<String>,
    pub front_links: Vec<String>,
    pub dates: FileDates,
}

#[derive(Clone, Debug, Default)]
pub struct SlugGraph {
    pub permalinks: HashMap<String, String>,
    pub aliases: HashMap<String, String>,
    pub all_slugs: Vec<String>,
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
    let clean = s
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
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
    let source = std::fs::read_to_string(&full_path)?;
    let (fm_source, body) = split_frontmatter(&source);

    let props_json = read_properties(fm_source.to_string()).unwrap_or_else(|_| "{}".into());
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
    let path_slug = slugify_file_path(relative_path.to_string(), false).map_err(io::Error::other)?;

    Ok(ParsedDocMeta {
        relative_path: relative_path.to_string(),
        file_path: full_path,
        body: body.to_string(),
        frontmatter: data,
        path_slug: path_slug.clone(),
        slug: path_slug,
        alias_slugs,
        front_links: links,
        dates,
    })
}

pub fn build_slug_graph(all_files: &[String], docs: &mut [ParsedDocMeta]) -> io::Result<SlugGraph> {
    let mut path_slug_owners: HashMap<String, String> = HashMap::new();
    let mut path_slugs = Vec::with_capacity(all_files.len());
    for file in all_files {
        let slug = slugify_file_path(file.clone(), false).map_err(io::Error::other)?;
        if file.ends_with(".md") {
            path_slug_owners.entry(slug.clone()).or_insert_with(|| file.clone());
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
        if slug.split('/').any(|seg| seg == "." || seg == "..") || slug == doc.path_slug {
            continue;
        }
        if path_slug_owners.contains_key(&slug) || taken.contains(&slug) {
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
        .chain(permalinks.values().cloned())
        .chain(aliases.keys().cloned())
    {
        if seen.insert(s.clone()) {
            all_slugs.push(s);
        }
    }

    Ok(SlugGraph {
        permalinks,
        aliases,
        all_slugs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_docs_frontmatter_dates_permalinks_and_aliases() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let docs_dir = repo.join("packages/quartz/docs");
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
                parse_doc_metadata(&docs_dir, f, &priority, "modified", 1_797_117_927_000, &mut cache)
                    .unwrap(),
            );
        }
        assert_eq!(docs[1].slug, "features/latex");
        assert_eq!(docs[1].frontmatter.get("title").and_then(Value::as_str), Some("LaTeX"));
        assert!(docs[1].body.contains("## Syntax"));

        let graph = build_slug_graph(&files, &mut docs).unwrap();
        assert!(graph.all_slugs.contains(&"features/latex".to_string()));
        assert!(graph.all_slugs.contains(&"features/syntax-highlighting".to_string()));
    }
}
