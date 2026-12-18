//! The Rust port of `og.ts`.

#![forbid(unsafe_code)]

use quartz_path_core::slugify_file_path;
use serde_json::{Map, Value as V, json};
use std::collections::{HashMap, HashSet};

fn image_mime_type(path: &str) -> &'static str {
    let before_query = path.split(['?', '#']).next().unwrap_or(path);
    let ext = before_query
        .rsplit_once('.')
        .and_then(|(_, e)| (!e.contains('/')).then(|| e.to_ascii_lowercase()));
    match ext.as_deref() {
        Some("jpg" | "jpeg" | "jfif") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("bmp") => "image/bmp",
        _ => "image/png",
    }
}

fn user_social_image(frontmatter: Option<&Map<String, V>>) -> Option<&str> {
    let image = frontmatter?.get("socialImage")?.as_str()?;
    (!image.trim().is_empty()).then_some(image)
}

fn og_image_ext(format: Option<&str>) -> &'static str {
    if format == Some("jpeg") {
        ".jpg"
    } else {
        ".webp"
    }
}

fn is_absolute_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

fn decode_uri_js(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let mut seq = Vec::new();
        let start = i;
        while i + 2 < bytes.len() && bytes[i] == b'%' {
            let Some(hi) = (bytes[i + 1] as char).to_digit(16) else {
                return input.to_string();
            };
            let Some(lo) = (bytes[i + 2] as char).to_digit(16) else {
                return input.to_string();
            };
            seq.push(((hi << 4) | lo) as u8);
            i += 3;
            if seq.len() == 1 && seq[0] < 0x80 {
                break;
            }
        }
        if seq.is_empty() || std::str::from_utf8(&seq).is_err() {
            return input.to_string();
        }
        if seq.len() == 1 && b";/?:@&=+$,#".contains(&seq[0]) {
            out.extend_from_slice(&bytes[start..i]);
        } else {
            out.extend_from_slice(&seq);
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn posix_dirname(p: &str) -> &str {
    if p.is_empty() {
        return ".";
    }
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/";
    }
    match trimmed.rfind('/') {
        Some(0) => "/",
        Some(idx) => &trimmed[..idx],
        None => ".",
    }
}

fn posix_basename(p: &str) -> &str {
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() {
        return "";
    }
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

fn posix_normalize(p: &str) -> String {
    if p.is_empty() {
        return ".".to_string();
    }
    let abs = p.starts_with('/');
    let trailing = p.ends_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|&s| s != "..") {
                    parts.pop();
                } else if !abs {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let mut res = parts.join("/");
    if trailing && !res.is_empty() {
        res.push('/');
    }
    if abs {
        format!("/{res}")
    } else if res.is_empty() {
        ".".to_string()
    } else {
        res
    }
}

fn resolve_content_image(
    value: &str,
    note_path: Option<&str>,
    all_files: &[String],
) -> Option<String> {
    if all_files.is_empty() {
        return None;
    }
    let mut target = value.trim().to_string();
    if let Some(inner) = target
        .strip_prefix("![[")
        .or_else(|| target.strip_prefix("[["))
        .and_then(|s| s.strip_suffix("]]"))
    {
        let head = inner.split(['#', '|']).next().unwrap_or("");
        if !head.is_empty() && !head.contains(']') {
            target = head.trim().to_string();
        }
    }
    target = decode_uri_js(&target);
    if target.is_empty() {
        return None;
    }
    let files: HashSet<&str> = all_files.iter().map(String::as_str).collect();
    let note_dir = note_path.map_or(".", posix_dirname);
    let candidates: Vec<String> = if target.starts_with("./") || target.starts_with("../") {
        vec![format!("{note_dir}/{target}")]
    } else if let Some(rest) = target.strip_prefix('/') {
        vec![rest.to_string()]
    } else {
        vec![target.clone(), format!("{note_dir}/{target}")]
    };
    for cand in candidates {
        let norm = posix_normalize(&cand);
        if !norm.starts_with("../") && files.contains(norm.as_str()) {
            return Some(norm);
        }
    }
    if target.contains('/') {
        return None;
    }
    let mut same: Vec<&str> = all_files
        .iter()
        .map(String::as_str)
        .filter(|f| posix_basename(f) == target)
        .collect();
    if let Some(&in_dir) = same.iter().find(|f| posix_dirname(f) == note_dir) {
        return Some(in_dir.to_string());
    }
    same.sort_by(|a, b| {
        a.encode_utf16()
            .count()
            .cmp(&b.encode_utf16().count())
            .then_with(|| a.cmp(b))
    });
    same.first().map(|s| (*s).to_string())
}

fn unescape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let repl = if let Some(r) = after.strip_prefix("&amp;") {
            ("&", r)
        } else if let Some(r) = after.strip_prefix("&lt;") {
            ("<", r)
        } else if let Some(r) = after.strip_prefix("&gt;") {
            (">", r)
        } else if let Some(r) = after.strip_prefix("&quot;") {
            ("\"", r)
        } else if let Some(r) = after.strip_prefix("&#039;") {
            ("'", r)
        } else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        out.push_str(repl.0);
        rest = repl.1;
    }
    out.push_str(rest);
    out
}

fn resolve_description(file_data: &Map<String, V>, opts: &Map<String, V>) -> Option<V> {
    if let Some(fm) = file_data.get("frontmatter").and_then(V::as_object) {
        if let Some(v) = fm.get("socialDescription").filter(|v| !v.is_null()) {
            return Some(v.clone());
        }
        if let Some(v) = fm.get("description").filter(|v| !v.is_null()) {
            return Some(v.clone());
        }
    }
    let generated = if opts.get("useGeneratedDescription").and_then(V::as_bool) == Some(false) {
        None
    } else {
        match file_data.get("description") {
            Some(V::String(s)) => {
                let t = s.trim();
                (!t.is_empty()).then_some(t)
            }
            Some(V::Null) | None => None,
            Some(_) => return None,
        }
    };
    let raw = match generated {
        Some(s) => s,
        None => match opts.get("defaultDescription") {
            Some(V::String(s)) if !s.is_empty() => s.as_str(),
            _ => "",
        },
    };
    Some(json!(unescape_html(raw)))
}

fn emoji_lookup(map: &Map<String, V>, code: &str) -> Option<V> {
    let cp_map = map.get("codePointToName")?.as_object()?;
    let b64_map = map.get("nameToBase64")?.as_object()?;
    let norm = |s: &str| -> String {
        s.split('-')
            .filter(|p| !p.is_empty())
            .map(|p| format!("{:0>4}", p.to_ascii_uppercase()))
            .filter(|p| p != "FE0E" && p != "FE0F")
            .collect::<Vec<_>>()
            .join("-")
    };
    let name = cp_map
        .get(&code.to_ascii_uppercase())
        .and_then(V::as_str)
        .or_else(|| {
            let target = norm(code);
            let mut idx = HashMap::new();
            for (k, v) in cp_map {
                if let Some(s) = v.as_str() {
                    idx.entry(norm(k)).or_insert(s);
                }
            }
            idx.get(&target).copied()
        })?;
    b64_map.get(name).cloned()
}

fn evaluate(op: &str, d: &Map<String, V>) -> Option<V> {
    match op {
        "mime" => Some(json!(image_mime_type(d.get("path")?.as_str()?))),
        "userImage" => {
            let fm = match d.get("frontmatter") {
                Some(V::Object(m)) => Some(m),
                Some(V::Null) | None => None,
                Some(_) => return None,
            };
            Some(user_social_image(fm).map_or(V::Null, |s| json!(s)))
        }
        "ext" => Some(json!(og_image_ext(d.get("format").and_then(V::as_str)))),
        "resolveImage" => {
            let val = d.get("value")?.as_str()?;
            let note_path = d.get("notePath").and_then(V::as_str);
            let files: Vec<String> = d
                .get("allFiles")
                .and_then(V::as_array)
                .map(|a| a.iter().filter_map(V::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            Some(resolve_content_image(val, note_path, &files).map_or(V::Null, |s| json!(s)))
        }
        "description" => {
            let fd = d
                .get("fileData")
                .and_then(V::as_object)
                .cloned()
                .unwrap_or_default();
            let opts = d
                .get("opts")
                .and_then(V::as_object)
                .cloned()
                .unwrap_or_default();
            resolve_description(&fd, &opts)
        }
        "meta" => {
            let base_url = d.get("baseUrl")?.as_str()?;
            let scheme = d.get("scheme").and_then(V::as_str).unwrap_or("https");
            let is_real = d.get("isRealFile").and_then(V::as_bool) == Some(true);
            let fm = d.get("frontmatter").and_then(V::as_object);
            let rel_path = d.get("relativePath").and_then(V::as_str);
            let files: Vec<String> = d
                .get("allFiles")
                .and_then(V::as_array)
                .map(|a| a.iter().filter_map(V::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            let mut user_img = user_social_image(fm).map(str::to_owned);
            if let Some(ref img) = user_img
                && !is_absolute_url(img)
            {
                user_img = Some(
                    if let Some(ci) = resolve_content_image(img, rel_path, &files) {
                        format!(
                            "{scheme}://{base_url}/{}",
                            slugify_file_path(ci, false).ok()?
                        )
                    } else {
                        format!("{scheme}://{base_url}/static/{img}")
                    },
                );
            }
            let ext = og_image_ext(d.get("imageFormat").and_then(V::as_str));
            let gen_img = is_real.then(|| {
                let slug = d.get("slug").and_then(V::as_str).unwrap_or("undefined");
                format!("{scheme}://{base_url}/{slug}-og-image{ext}")
            });
            let og_path = user_img
                .as_deref()
                .or(gen_img.as_deref())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{scheme}://{base_url}/static/og-image.png"));
            Some(json!({
                "ogImagePath": og_path,
                "ogImageMimeType": image_mime_type(&og_path),
                "includeDimensions": user_img.is_none(),
            }))
        }
        "emoji" => {
            let map = d.get("map")?.as_object()?;
            let code = d.get("code")?.as_str()?;
            Some(emoji_lookup(map, code).unwrap_or(V::Null))
        }
        "fontName" => {
            let spec = d.get("spec").filter(|v| !v.is_null())?;
            Some(match spec {
                V::String(s) => json!(s),
                V::Object(m) => m.get("name").cloned().unwrap_or(V::Null),
                _ => V::Null,
            })
        }
        _ => None,
    }
}

/// Port of `og` (`og.ts`).
pub fn og(raw: String) -> Result<String, String> {
    let Ok(V::Array(items)) = serde_json::from_str::<V>(&raw) else {
        return Ok("null".into());
    };
    let (Some(op), Some(d)) = (
        items.first().and_then(V::as_str),
        items.get(1).and_then(V::as_object),
    ) else {
        return Ok("null".into());
    };
    let out = evaluate(op, d).unwrap_or(V::Null);
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
