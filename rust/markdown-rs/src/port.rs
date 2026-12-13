#![forbid(unsafe_code)]
use quartz_path_core::{anchor, heading, slugify_file_path, slugify_path};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

fn space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}
fn trim(s: &str) -> &str {
    s.trim_matches(space)
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => "[object Object]".into(),
        Value::Number(n) => n
            .as_f64()
            .map_or_else(String::new, |n| ryu_js::Buffer::new().format(n).into()),
        _ => v.to_string(),
    }
}
fn list(data: &Value, name: &str, single: &str) -> Option<Vec<String>> {
    let input = if data[name].is_null() {
        &data[single]
    } else {
        &data[name]
    };
    match input {
        Value::Null => None,
        Value::Array(items) => Some(
            items
                .iter()
                .filter(|x| x.is_string() || x.is_number())
                .map(text)
                .collect(),
        ),
        _ => Some(text(input).split(',').map(|s| trim(s).to_owned()).collect()),
    }
}
fn note_slug(path: &str) -> Result<String, String> {
    let fp = if path.ends_with(".md") {
        path.to_owned()
    } else {
        format!("{path}.md")
    };
    slugify_file_path(fp, false)
}
pub fn normalize_lists(raw: String) -> Result<String, String> {
    let data: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let mut out = json!({});
    if let Some(tags) = list(&data, "tags", "tag") {
        let mut seen = HashSet::new();
        let tags: Vec<_> = tags
            .iter()
            .map(|s| s.split('/').map(slugify_path).collect::<Vec<_>>().join("/"))
            .filter(|s| seen.insert(s.clone()))
            .collect();
        out["tags"] = json!(tags);
    }
    let mut slugs = Vec::new();
    if let Some(aliases) = list(&data, "aliases", "alias") {
        for alias in &aliases {
            slugs.push(note_slug(alias)?);
        }
        out["aliases"] = json!(aliases);
    }
    out["slugs"] = json!(slugs);
    Ok(out.to_string())
}

fn unescape(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            if let Some(c) = chars.next() {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}
fn ws(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\n', '\r'])
}
fn escaped(b: &[u8], i: usize) -> bool {
    b[i] == b'\\' && b.get(i + 1).is_some_and(u8::is_ascii_punctuation)
}
// Input starts immediately after ](. Delimiters are ASCII, so all slice boundaries
// are valid UTF-8 even when scanning byte offsets across a non-ASCII destination.
fn destination(input: &str) -> Option<String> {
    let s = ws(input);
    let b = s.as_bytes();
    let angle = s.starts_with('<');
    let mut i = usize::from(angle);
    let mut depth = 0;
    while i < b.len() {
        if escaped(b, i) {
            i += 2;
            continue;
        }
        if angle {
            if matches!(b[i], b'>' | b'<' | b'\n') {
                break;
            }
        } else {
            match b[i] {
                b' ' | b'\t' | b'\n' | b'\r' => break,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    if angle && b.get(i) != Some(&b'>') {
        return None;
    }
    let dest = unescape(&s[usize::from(angle)..i]);
    let rest = ws(&s[i + usize::from(angle)..]);
    if rest.starts_with(')') {
        return Some(dest);
    }
    if let Some(&open @ (b'\'' | b'"' | b'(')) = rest.as_bytes().first() {
        let end = if open == b'(' { b')' } else { open };
        let mut j = 1;
        while j < rest.len() && rest.as_bytes()[j] != end {
            j += if escaped(rest.as_bytes(), j) { 2 } else { 1 };
        }
        if j < rest.len() && ws(&rest[j + 1..]).starts_with(')') {
            return Some(dest);
        }
    }
    if angle {
        return None;
    }
    // Obsidian also accepts bare filenames with spaces.
    depth = 0;
    for (j, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(unescape(trim(&s[..j]))),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}
pub fn front_links(value: String) -> Result<Vec<String>, String> {
    static WIKI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[\[([^\]|]+)(?:\|[^\]]+)?\]\]").expect("wikilink pattern"));
    static START: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[[^\]]*\]\(").expect("link pattern"));
    let mut links = Vec::new();
    for pair in WIKI.captures_iter(&value) {
        let (file, hash) = anchor(&pair[1]);
        links.push(if file.is_empty() {
            hash
        } else {
            note_slug(file)? + &hash
        });
    }
    links.extend(
        START
            .find_iter(&value)
            .filter_map(|m| destination(&value[m.end()..]))
            .filter(|s| !s.is_empty()),
    );
    Ok(links)
}

pub fn callout(raw: String) -> Result<Vec<String>, String> {
    let (head, rest) = raw.split_once('|').unwrap_or((&raw, ""));
    let key = trim(head).to_lowercase();
    let canonical = match key.as_str() {
        "summary" | "tldr" => "abstract",
        "hint" | "important" => "tip",
        "check" | "done" => "success",
        "help" | "faq" => "question",
        "attention" | "caution" => "warning",
        "missing" | "fail" => "failure",
        "error" => "danger",
        "cite" => "quote",
        other => other,
    };
    Ok(vec![trim(head).into(), canonical.into(), trim(rest).into()])
}
pub fn wiki_parts(inner: String) -> Result<Vec<String>, String> {
    let (target, alias) = if inner.starts_with('|') {
        (inner.as_str(), None)
    } else {
        inner
            .split_once('|')
            .map_or((inner.as_str(), None), |(s, a)| (s, Some(a)))
    };
    let (path, head) = target
        .split_once('#')
        .map_or((target, None), |(s, h)| (s, Some(h)));
    Ok(vec![
        path.into(),
        head.unwrap_or_default().into(),
        alias.unwrap_or_default().into(),
        head.is_some().to_string(),
        alias.is_some().to_string(),
    ])
}
pub fn wiki_display(path: String, heading: String, alias: String) -> Result<Vec<String>, String> {
    Ok([path, heading, alias]
        .iter()
        .map(|s| trim(s).to_owned())
        .collect())
}
pub fn heading_ids(texts: Vec<String>) -> Result<Vec<String>, String> {
    let mut used = HashMap::new();
    let mut ids = Vec::with_capacity(texts.len());
    for s in texts {
        let base = heading(&s);
        let mut candidate = base.clone();
        while used.contains_key(&candidate) {
            let count = used.entry(base.clone()).or_insert(0usize);
            *count += 1;
            candidate = format!("{base}-{count}");
        }
        used.insert(candidate.clone(), 0);
        ids.push(candidate);
    }
    Ok(ids)
}
pub fn heading_alias(text: String) -> Result<String, String> {
    let normalized = text
        .split(|c| space(c) || matches!(c, ':' | '|' | '^' | '#' | '\\'))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Ok(heading(&normalized))
}
fn depth(s: &str) -> Option<u8> {
    match s.as_bytes() {
        [d @ b'1'..=b'6'] => Some(d - b'0'),
        _ => None,
    }
}
pub fn outline(
    texts: Vec<String>,
    depths: Vec<String>,
    max: String,
    min: String,
) -> Result<String, String> {
    let max = depth(&max).unwrap_or(3);
    let min = if min.len() <= 6 && min.bytes().all(|b| b.is_ascii_digit()) {
        min.parse().unwrap_or(1usize)
    } else {
        1
    };
    let mut indices = Vec::new();
    let mut rows = Vec::new();
    let mut top = max;
    for (i, id) in heading_ids(texts)?.into_iter().enumerate() {
        if let Some(d) = depths.get(i).and_then(|s| depth(s))
            && d <= max
        {
            indices.push(i);
            top = top.min(d);
            rows.push((d, id));
        }
    }
    let mut entries = Vec::new();
    if rows.len() > min {
        for (d, id) in rows {
            entries.push(json!({"depth":d-top,"slug":id}));
        }
    }
    Ok(json!({"indices":indices,"entries":entries}).to_string())
}
