#![forbid(unsafe_code)]
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

fn strip(s: &str) -> &str {
    let s = s.strip_prefix('/').unwrap_or(s);
    s.strip_suffix('/').unwrap_or(s)
}
fn ext(s: &str) -> &str {
    match s.rfind('.') {
        Some(i) if i + 1 < s.len() && s[i + 1..].bytes().all(|b| b.is_ascii_alphanumeric()) => {
            &s[i..]
        }
        _ => "",
    }
}
fn ends(s: &str, tail: &str) -> bool {
    s.rsplit('/').next() == Some(tail)
}
fn forbidden(s: &str) -> bool {
    s.contains([' ', '#', '?', '&'])
}

pub fn slugify_file_path(path: String, exclude: bool) -> Result<String, String> {
    let path = strip(&path);
    let suffix = ext(path);
    let mut slug = slugify_path(&path[..path.len() - suffix.len()]);
    if ends(&slug, "_index") {
        slug.remove(slug.len() - 6);
    }
    if let Some((folder, file)) = slug.rsplit_once('/')
        && ends(folder, file)
    {
        slug = format!("{folder}/index");
    }
    if !exclude && !matches!(suffix, ".md" | ".html") {
        slug.push_str(suffix);
    }
    Ok(slug)
}
pub fn simplify_slug(path: String) -> Result<String, String> {
    let s = if ends(&path, "index") {
        &path[..path.len() - 5]
    } else {
        &path
    };
    let s = s.strip_prefix('/').unwrap_or(s);
    Ok(if s.is_empty() { "/" } else { s }.into())
}
pub fn is_full_slug(path: String) -> Result<bool, String> {
    Ok(!path.starts_with(['.', '/']) && !path.ends_with('/') && !forbidden(&path))
}
pub fn is_simple_slug(path: String) -> Result<bool, String> {
    Ok(!path.starts_with('.')
        && (!path.starts_with('/') || path == "/")
        && !ends(&path, "index")
        && !forbidden(&path)
        && ext(&path).is_empty())
}
pub fn is_file_path(path: String) -> Result<bool, String> {
    Ok(!path.starts_with('.') && !ext(&path).is_empty())
}
pub fn is_folder_path(path: String) -> Result<bool, String> {
    Ok(matches!(
        path.rsplit('/').next(),
        Some("" | "index" | "index.md" | "index.html")
    ) && !path.is_empty())
}
pub fn is_relative_url(path: String) -> Result<bool, String> {
    Ok(path.starts_with('.') && !ends(&path, "index") && !matches!(ext(&path), ".md" | ".html"))
}
pub fn is_absolute_url(path: String) -> Result<bool, String> {
    Ok(url::Url::parse(&path).is_ok())
}
pub fn path_to_root(path: String) -> Result<String, String> {
    let depth = path
        .split('/')
        .filter(|s| !s.is_empty())
        .count()
        .saturating_sub(1);
    Ok(if depth == 0 {
        ".".into()
    } else {
        vec![".."; depth].join("/")
    })
}
pub fn resolve_relative(current: String, target: String) -> Result<String, String> {
    join_segments(vec![path_to_root(current)?, simplify_slug(target)?])
}
pub fn join_segments(parts: Vec<String>) -> Result<String, String> {
    let mut out = parts
        .iter()
        .filter(|s| !s.is_empty() && *s != "/")
        .map(|s| strip(s))
        .collect::<Vec<_>>()
        .join("/");
    if parts.first().is_some_and(|s| s.starts_with('/')) {
        out.insert(0, '/');
    }
    if parts.last().is_some_and(|s| s.ends_with('/')) {
        out.push('/');
    }
    Ok(out)
}
pub fn output_path(output: String, slug: String, ext: String) -> Result<String, String> {
    join_segments(vec![output, slug + &ext])
}
pub fn content_candidate(path: String, ignored: Vec<String>, dotted: bool) -> Result<bool, String> {
    Ok(!path.split('/').any(|p| p.is_empty() || p.starts_with('.'))
        && !ignored.iter().any(|i| {
            path == *i
                || path
                    .strip_prefix(i)
                    .is_some_and(|tail| tail.starts_with('/'))
        })
        && (!dotted || path.rsplit('/').next().is_some_and(|s| s.contains('.'))))
}

pub fn slugify_path(path: &str) -> String {
    let mut name = String::new();
    for c in path.nfc() {
        match c {
            '&' => name.push_str("-and-"),
            '%' => name.push_str("-percent"),
            '?' | '#' | '<' | '>' | ':' | '"' | '|' | '*' => {}
            '\u{feff}' => name.push('-'),
            c if c.is_whitespace() && c != '\u{85}' => name.push('-'),
            _ => name.push(c),
        }
    }
    let mut slug = name.to_lowercase();
    if slug.ends_with('/') {
        slug.pop();
    }
    slug
}
// JS decodeURI preserves reserved separators and rejects malformed sequences.
fn decode(s: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut b = s.as_bytes();
    while let Some(&c) = b.first() {
        if c == b'%' {
            let pair = b.get(1..3)?;
            if !pair.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            let code = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
            if b";/?:@&=+$,#".contains(&code) {
                out.extend_from_slice(&b[..3]);
            } else {
                out.push(code)
            }
            b = &b[3..];
        } else {
            out.push(c);
            b = &b[1..];
        }
    }
    String::from_utf8(out).ok()
}
pub fn link_path_decodes(target: String) -> Result<bool, String> {
    Ok(decode(target.split('#').next().unwrap_or_default()).is_some())
}
pub fn heading(s: &str) -> String {
    static RANGES: std::sync::LazyLock<Vec<(u32, u32)>> = std::sync::LazyLock::new(|| {
        include_str!("anchor-ranges.txt")
            .lines()
            .filter_map(|l| {
                let (a, b) = l.split_once(' ')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            })
            .collect()
    });
    s.to_lowercase()
        .chars()
        .filter(|&c| {
            let n = c as u32;
            let i = RANGES.partition_point(|&(_, hi)| hi < n);
            RANGES.get(i).is_none_or(|&(lo, _)| n < lo)
        })
        .collect::<String>()
        .replace(' ', "-")
}
pub fn anchor(s: &str) -> (&str, String) {
    let mut parts = s.split('#');
    let file = parts.next().unwrap_or_default();
    let a = match parts.next() {
        None => String::new(),
        Some(a) if file.ends_with(".pdf") => format!("#{a}"),
        Some(a) if a.starts_with('^') => format!("#{}", a.to_lowercase()),
        Some(a) => format!("#{}", heading(a)),
    };
    (file, a)
}
fn internal(s: &str) -> Result<String, String> {
    let (file, hash) = anchor(s);
    let (prefix, parts): (Vec<_>, Vec<_>) = file
        .split('/')
        .filter(|s| !s.is_empty())
        .partition(|p| matches!(*p, "." | ".."));
    let slug = slugify_file_path(parts.join("/"), false)?;
    let trail = if is_folder_path(file.into())? || is_folder_path(slug.clone())? {
        "/"
    } else {
        ""
    };
    let simple = simplify_slug(slug)?;
    let mut path = join_segments(vec![strip(&prefix.join("/")).into(), strip(&simple).into()])?;
    if path.is_empty() {
        path.push('.');
    }
    if !path.starts_with('.') {
        path = join_segments(vec![".".into(), path])?;
    }
    Ok(path + trail + &hash)
}
pub fn transform_internal_link(target: String) -> Result<String, String> {
    internal(&decode(&target).unwrap_or(target))
}
/// Immutable lookup tables for a single build's slug set.
#[derive(Clone, Debug, Default)]
pub struct SlugIndex {
    exact: HashSet<Arc<str>>,
    names: HashMap<String, Vec<Arc<str>>>,
    indexes: HashMap<String, Vec<Arc<str>>>,
    folders: HashSet<String>,
}

fn name(slug: &str) -> &str {
    slug.rsplit_once('/').map_or(slug, |(_, last)| last)
}

impl SlugIndex {
    pub fn new<'a>(slugs: impl IntoIterator<Item = &'a str>) -> Self {
        let mut index = Self::default();
        for slug in slugs {
            let value = Arc::<str>::from(slug);
            index.exact.insert(value.clone());
            index
                .names
                .entry(name(slug).into())
                .or_default()
                .push(value.clone());
            if let Some(folder) = slug.strip_suffix("/index") {
                index
                    .indexes
                    .entry(name(folder).into())
                    .or_default()
                    .push(value);
            }
            for (pos, _) in slug.match_indices('/') {
                index.folders.insert(slug[..pos].into());
            }
        }
        index
    }

    pub fn contains(&self, slug: &str) -> bool {
        self.exact.contains(slug)
    }

    pub fn has_folder(&self, folder: &str) -> bool {
        self.folders.contains(folder)
    }

    pub fn has_suffix(&self, target: &str) -> bool {
        self.candidates(target, false)
            .any(|s| matches_path(s, target))
    }

    pub fn is_empty(&self) -> bool {
        self.exact.is_empty()
    }

    pub fn transform_link(
        &self,
        src: &str,
        target: &str,
        strategy: &str,
    ) -> Result<String, String> {
        transform(src, target, strategy, self)
    }
}

// One-shot port callers can still resolve a slice without constructing a site index.
trait Lookup {
    fn exact(&self, target: &str) -> Option<&str>;
    fn candidates(&self, target: &str, indexes: bool) -> impl Iterator<Item = &str>;
}

impl Lookup for SlugIndex {
    fn exact(&self, target: &str) -> Option<&str> {
        self.exact.get(target).map(AsRef::as_ref)
    }

    fn candidates(&self, target: &str, indexes: bool) -> impl Iterator<Item = &str> {
        let table = if indexes { &self.indexes } else { &self.names };
        table
            .get(name(target))
            .into_iter()
            .flatten()
            .map(AsRef::as_ref)
    }
}

impl<S: AsRef<str>> Lookup for [S] {
    fn exact(&self, target: &str) -> Option<&str> {
        self.iter().map(AsRef::as_ref).find(|s| *s == target)
    }

    fn candidates(&self, _: &str, _: bool) -> impl Iterator<Item = &str> {
        self.iter().map(AsRef::as_ref)
    }
}

fn matches_path(slug: &str, target: &str) -> bool {
    slug.strip_suffix(target)
        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('/'))
}

fn shortest<'a>(
    folder: &str,
    target: &str,
    is_folder: bool,
    slugs: &'a (impl Lookup + ?Sized),
) -> Option<&'a str> {
    if let Some(exact) = slugs.exact(target) {
        return Some(exact);
    }
    let multi = target.contains('/');
    let ordinary = slugs
        .candidates(target, false)
        .filter(|s| matches_path(s, target));
    let indexes = || {
        slugs.candidates(target, true).filter(|s| {
            s.strip_suffix("/index")
                .is_some_and(|p| matches_path(p, target))
        })
    };
    // JS compares string length and lexical ties as UTF-16 units.
    let compare = |a: &&str, b: &&str| {
        let nearby = |s: &str| {
            !folder.is_empty() && s.strip_prefix(folder).is_some_and(|p| p.starts_with('/'))
        };
        nearby(b)
            .cmp(&nearby(a))
            .then_with(|| a.encode_utf16().count().cmp(&b.encode_utf16().count()))
            .then_with(|| a.encode_utf16().cmp(b.encode_utf16()))
    };
    if multi && is_folder {
        ordinary.chain(indexes()).min_by(compare)
    } else {
        ordinary.min_by(compare).or_else(|| {
            if multi {
                None
            } else {
                indexes().min_by(compare)
            }
        })
    }
}
fn folder_note(src: &str, decoded: &str) -> Option<String> {
    let file = decoded.split('#').next()?;
    let e = ext(file);
    if file.is_empty()
        || file.starts_with('/')
        || file.ends_with('/')
        || !matches!(e, "" | ".md" | ".html")
    {
        return None;
    }
    let mut parts = file.split('/').collect::<Vec<_>>();
    let last = parts.pop()?;
    let slug = slugify_path(&last[..last.len() - e.len()]);
    if slug == "index" {
        return None;
    }
    let mut resolved = src.split('/').map(str::to_owned).collect::<Vec<_>>();
    resolved.pop();
    for part in &parts {
        match *part {
            "" | "." => {}
            ".." => {
                resolved.pop()?;
            }
            s => resolved.push(slugify_path(s)),
        }
    }
    if resolved.last() != Some(&slug) {
        return None;
    }
    parts.push("index");
    Some(parts.join("/") + e + &decoded[file.len()..])
}
fn join_relative(src: &str, rel: &str) -> (String, String) {
    let (path, hash) = anchor(rel);
    let mut segments = src.split('/').collect::<Vec<_>>();
    segments.pop();
    let mut parts = path
        .split('/')
        .filter(|s| !matches!(*s, "" | "."))
        .peekable();
    while parts.next_if_eq(&"..").is_some() {
        segments.pop();
    }
    let base = segments.join("/");
    for part in parts {
        if part == ".." {
            segments.pop();
        } else {
            segments.push(part);
        }
    }
    (segments.join("/") + &hash, base)
}
pub fn transform_link(
    src: String,
    target: String,
    strategy: String,
    slugs: Vec<String>,
) -> Result<String, String> {
    transform_link_slice(&src, &target, &strategy, &slugs)
}
pub fn transform_link_slice<S: AsRef<str>>(
    src: &str,
    target: &str,
    strategy: &str,
    slugs: &[S],
) -> Result<String, String> {
    transform(src, target, strategy, slugs)
}

fn transform(
    src: &str,
    target: &str,
    strategy: &str,
    slugs: &(impl Lookup + ?Sized),
) -> Result<String, String> {
    let decoded = decode(target);
    let raw = decoded.as_deref().unwrap_or(target);
    let rel = internal(raw)?;
    let index = format!("{src}/index");
    let effective = if !ends(src, "index") && slugs.exact(&index).is_some() {
        index
    } else {
        src.to_owned()
    };
    let folder = is_folder_path(rel.clone())?;
    if strategy == "relative" || rel.starts_with("../") || raw.starts_with("./") {
        let fallback = match decoded.as_deref().and_then(|s| folder_note(src, s)) {
            Some(note) => internal(&note)?,
            None => rel.clone(),
        };
        if strategy != "shortest" {
            return Ok(fallback);
        }
        let (joined, base) = join_relative(&effective, &rel);
        let (slug, hash) = anchor(&joined);
        let slug = strip(slug);
        let ix = join_segments(vec![slug.into(), "index".into()])?;
        if slugs.exact(slug).is_none()
            && slugs.exact(&ix).is_none()
            && let Some(found) = shortest(&base, slug, folder, slugs)
        {
            return Ok(resolve_relative(effective, found.into())? + &hash);
        }
        return Ok(fallback);
    }
    let canonical = strip(rel.strip_prefix('.').unwrap_or(&rel));
    let (slug, hash) = anchor(canonical);
    let base = effective.rsplit_once('/').map_or("", |(p, _)| p);
    if strategy == "shortest"
        && !raw.starts_with('/')
        && let Some(found) = shortest(base, slug, folder, slugs)
    {
        return Ok(resolve_relative(effective, found.into())? + &hash);
    }
    let path = join_segments(vec![path_to_root(effective)?, canonical.into()])?;
    Ok(if folder { path + "/" } else { path })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_resolution_matches_slice_for_all_strategies() {
        let slugs = [
            "area/source",
            "area/current",
            "x/current",
            "rooted",
            "area/rooted",
            "area/partial/choice",
            "x/partial/choice",
            "area/group/index",
            "x/area/fallback",
            "other/guide/index",
            "area/note.svg",
            "area/index",
        ];
        let index = SlugIndex::new(slugs);
        for src in ["area/source", "area", "area/index", "index"] {
            for strategy in ["shortest", "relative", "absolute"] {
                for target in [
                    "rooted",
                    "current",
                    "current#Example heading",
                    "current#^Block",
                    "partial/choice",
                    "group/",
                    "other/guide/",
                    "./current",
                    "./index",
                    "../current",
                    "/current",
                    "./fallback",
                    "../missing",
                    "note.svg",
                    "area",
                ] {
                    assert_eq!(
                        index.transform_link(src, target, strategy),
                        transform_link_slice(src, target, strategy, &slugs),
                        "{src} {target} {strategy}"
                    );
                }
            }
        }
    }

    #[test]
    fn shortest_preserves_folder_precedence_and_utf16_ties() {
        let index = SlugIndex::new([
            "b/note",
            "a/note",
            "long/sub/note",
            "long/index",
            "x/group/index",
            "long/group/index",
            "z/group",
            "x/part/guide",
            "long/part/guide/index",
            "\u{e000}x/tie",
            "😀/tie",
        ]);
        assert_eq!(shortest("", "note", false, &index), Some("a/note"));
        assert_eq!(
            shortest("long", "note", false, &index),
            Some("long/sub/note")
        );
        assert_eq!(shortest("long", "group", true, &index), Some("z/group"));
        assert_eq!(
            shortest("long", "part/guide", true, &index),
            Some("long/part/guide/index")
        );
        assert_eq!(
            shortest("long", "part/guide", false, &index),
            Some("x/part/guide")
        );
        assert_eq!(shortest("", "tie", false, &index), Some("😀/tie"));
        assert!(index.has_folder("long/sub"));
        assert!(!index.has_folder("lon"));
        assert!(!index.has_suffix("ub/note"));
    }
}
