#![forbid(unsafe_code)]
use quartz_path_core::{is_relative_url, path_to_root, resolve_relative, simplify_slug};
use regex::Regex;
use serde_json::{Value as V, json};
use std::sync::LazyLock;

static ASSETS: LazyLock<V> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../baseline.json")).expect("invalid layout assets")
});
fn s(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn js(v: &V) -> String {
    match v {
        V::String(t) => t.clone(),
        V::Array(a) => a
            .iter()
            .map(|item| {
                if item.is_null() {
                    String::new()
                } else {
                    js(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        V::Object(_) => "[object Object]".into(),
        V::Number(n) if n.is_f64() => n.as_f64().unwrap_or_default().to_string(),
        _ => v.to_string(),
    }
}
fn escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}
fn space(c: char) -> bool {
    c == '\u{feff}' || c.is_whitespace() && c != '\u{85}'
}
fn strip(p: &str) -> &str {
    let p = p.strip_prefix('/').unwrap_or(p);
    p.strip_suffix('/').unwrap_or(p)
}
fn norm(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut parts = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|q| *q != "..") => {
                parts.pop();
            }
            ".." if abs => {}
            _ => parts.push(part),
        }
    }
    if parts.is_empty() && abs {
        return "/".into();
    }
    let mut out = if abs { "/".to_string() } else { String::new() };
    if parts.is_empty() {
        out.push('.')
    } else {
        out.push_str(&parts.join("/"))
    }
    if p.ends_with('/') {
        out.push('/')
    }
    out
}
fn preserve(path: &str) -> String {
    let p = strip(path);
    let (stem, ext) = p
        .rsplit_once('.')
        .filter(|(_, ext)| !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map_or((p, ""), |(stem, _)| (stem, &p[stem.len()..]));
    let mut name = stem
        .replace(space, "-")
        .replace('&', "-and-")
        .replace('%', "-percent")
        .replace(['?', '#'], "");
    if name.ends_with('/') {
        name.pop();
    }
    if name == "_index" || name.ends_with("/_index") {
        name.replace_range(name.len() - 6.., "index")
    }
    if let Some((base, leaf)) = name.rsplit_once('/')
        && base.rsplit('/').next() == Some(leaf)
    {
        name = format!("{base}/index")
    }
    if !matches!(ext, ".md" | ".html") {
        name.push_str(ext)
    }
    name
}
fn minutes(text: &str) -> usize {
    let bound = |b: u16| matches!(b, 9 | 10 | 13 | 32);
    let cjk = |b: u16| matches!(b,12352..=12447|19968..=40959|44032..=55203);
    let punct = |b: u16| matches!(b,33..=47|58..=64|91..=96|123..=126|12288..=12351|65280..=65519);
    let units: Vec<_> = text.encode_utf16().chain([10]).collect();
    let mut i = 0;
    let mut words = 0usize;
    while i + 1 < units.len() {
        let b = units[i];
        let next = units[i + 1];
        if cjk(b) || !bound(b) && (bound(next) || cjk(next)) {
            words += 1
        }
        if cjk(b) {
            while i + 1 < units.len() && (bound(units[i + 1]) || punct(units[i + 1])) {
                i += 1
            }
        }
        i += 1
    }
    words.div_ceil(200)
}
fn kebab(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-')
        }
        out.push(ch.to_ascii_lowercase())
    }
    out
}
fn css(v: &V) -> String {
    let mut out = String::new();
    for (k, v) in v.as_object().into_iter().flatten() {
        if v.is_null() || v == "" {
            continue;
        }
        let name = if k.starts_with('-') {
            k.clone()
        } else {
            kebab(k)
        };
        out.push_str(&name);
        out.push(':');
        out.push_str(&js(v));
        if v.is_number()&&!name.starts_with("--")&&!"animation-iteration-count border-image-outset border-image-slice border-image-width box-flex box-flex-group box-ordinal-group column-count fill-opacity flex flex-grow flex-negative flex-order flex-positive flex-shrink flood-opacity font-weight grid-column grid-row line-clamp line-height opacity order orphans stop-opacity stroke-dasharray stroke-dashoffset stroke-miterlimit stroke-opacity stroke-width tab-size widows z-index zoom".split_whitespace().any(|k|k==name){out.push_str("px")}
        out.push(';')
    }
    out
}
fn unsafe_name(k: &str) -> bool {
    k.is_empty() || k.contains(space) || k.contains(['\\', '/', '=', '\'', '"', '\0', '<', '>'])
}
fn attr(out: &mut String, name: &str, value: &str) {
    out.push(' ');
    out.push_str(name);
    if !value.is_empty() {
        out.push_str("=\"");
        out.push_str(&escape(value));
        out.push('"')
    }
}
fn attrs(out: &mut String, p: &V, svg: bool) {
    static LOWER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("^(?:accessK|auto[A-Z]|cell|ch|col|cont|cross|dateT|encT|form[A-Z]|frame|hrefL|inputM|maxL|minL|noV|playsI|popoverT|readO|rowS|src[A-Z]|tabI|useM|item[A-Z])").unwrap()
    });
    static SVG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("^ac|^ali|arabic|basel|cap|clipPath$|clipRule$|color|dominant|enable|fill|flood|font|glyph[^R]|horiz|image|letter|lighting|marker[^WUH]|overline|panose|pointe|paint|rendering|shape|stop|strikethrough|stroke|text[^L]|transform|underline|unicode|units|^v[^i]|^w|^xH").unwrap()
    });
    for (key, v) in p.as_object().into_iter().flatten() {
        let k = key.as_str();
        if v.is_null()
            || unsafe_name(k)
            || k.starts_with("on")
            || matches!(
                k,
                "children" | "key" | "ref" | "__self" | "__source" | "dangerouslySetInnerHTML"
            )
        {
            continue;
        }
        let enumerated =
            k.as_bytes().get(4) == Some(&b'-') || matches!(k, "draggable" | "spellcheck");
        if v == false && !enumerated {
            continue;
        }
        let ns = ["xmlns", "xlink", "xml"].into_iter().find(|n| {
            k.strip_prefix(n)
                .and_then(|x| x.as_bytes().first())
                .is_some_and(u8::is_ascii_uppercase)
        });
        let name = match k {
            "className" if p.get("class").is_some() => continue,
            "className" => "class".into(),
            "htmlFor" if p.get("for").is_some() => continue,
            "htmlFor" => "for".into(),
            "defaultChecked" => "checked".into(),
            "defaultSelected" => "selected".into(),
            "defaultValue" => "value".into(),
            "acceptCharset" => "accept-charset".into(),
            "httpEquiv" => "http-equiv".into(),
            "style" if v.is_object() => {
                let style = css(v);
                if !style.is_empty() {
                    attr(out, k, &style)
                }
                continue;
            }
            _ if let Some(n) = ns => format!("{n}:{}", k[n.len()..].to_ascii_lowercase()),
            _ if svg && SVG.is_match(k) && !enumerated => kebab(k),
            _ if !svg && LOWER.is_match(k) => k.to_ascii_lowercase(),
            _ => k.to_owned(),
        };
        let value = if v == true && !enumerated {
            String::new()
        } else {
            js(v)
        };
        attr(out, &name, &value)
    }
}
fn render(out: &mut String, node: &V, svg: bool) -> Option<()> {
    match node {
        V::Null | V::Bool(_) => {}
        V::Array(a) => {
            for child in a {
                render(out, child, svg)?
            }
        }
        V::Object(_) => {
            if let Some(html) = node["glintRenderedHtml"].as_str() {
                out.push_str(html);
                return Some(());
            }
            let t = node["t"].as_str()?;
            if unsafe_name(t) {
                return None;
            }
            let p = &node["p"];
            out.push('<');
            out.push_str(t);
            attrs(out, p, svg);
            out.push('>');
            let start = out.len();
            if let Some(raw) = p["dangerouslySetInnerHTML"]["__html"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                out.push_str(raw)
            } else {
                render(out, &node["c"], t == "svg" || svg && t != "foreignObject")?
            }
            if start == out.len()
                && matches!(
                    t,
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "command"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "keygen"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                )
            {
                out.pop();
                out.push_str("/>")
            } else {
                out.push_str("</");
                out.push_str(t);
                out.push('>')
            }
        }
        _ => out.push_str(&escape(&js(node))),
    }
    Some(())
}
pub fn render_fragment(node: &V) -> Option<String> {
    let mut out = String::new();
    render(&mut out, node, false)?;
    Some(out)
}

pub fn render_page(d: &V) -> Option<String> {
    for key in [
        "header",
        "left",
        "right",
        "beforeBody",
        "afterBody",
        "footer",
    ] {
        d[key].as_array()?;
    }
    let mut out = String::from("<!DOCTYPE html>\n<html");
    for k in ["lang", "dir"] {
        if let Some(v) = d[k].as_str() {
            attr(&mut out, k, v)
        }
    }
    out.push('>');
    render(&mut out, &d["head"], false)?;
    out.push_str("<body");
    for (k, key) in [("data-slug", "slug"), ("data-basepath", "base")] {
        if let Some(v) = d[key].as_str() {
            attr(&mut out, k, v)
        }
    }
    out.push('>');
    out.push_str(&render_frame(d)?);
    out.push_str("</body>");
    render(&mut out, &d["scripts"], false)?;
    out.push_str("</html>");
    Some(out)
}

pub fn render_frame(d: &V) -> Option<String> {
    let mut out = String::new();
    let frame = match s(&d["frame"]) {
        "canvas" => "canvas",
        "minimal" => "minimal",
        "full-width" => "full-width",
        _ => "default",
    };
    if frame == "canvas" {
        out.push_str("<style>");
        out.push_str(
            &ASSETS["canvasCss"]
                .as_str()?
                .replace("#quartz-body", "#glint-body"),
        );
        out.push_str("</style>");
    }
    out.push_str(&format!(
        r#"<div id="glint-root" class="page" data-frame="{frame}"><div id="glint-body">"#
    ));
    let aside = |out: &mut String, key: &str| -> Option<()> {
        out.push_str(&format!("<aside class=\"{key} sidebar\""));
        attr(
            out,
            "data-sidebar-mode",
            d["sidebars"][key].as_str().unwrap_or("fit"),
        );
        out.push('>');
        render(out, &d[key], false)?;
        out.push_str("</aside>");
        Some(())
    };
    if frame == "canvas" {
        out.push_str(r#"<div class="center canvas-frame">"#);
        out.push_str(ASSETS["canvasToggle"].as_str()?);
        out.push_str(r#"<aside class="canvas-sidebar">"#);
        render(&mut out, &d["left"], false)?;
        out.push_str(r#"</aside><div class="canvas-stage">"#);
        render(&mut out, &d["body"], false)?;
        out.push_str("</div></div>");
    } else if frame == "minimal" {
        out.push_str(r#"<main class="center minimal">"#);
        render(&mut out, &d["body"], false)?;
        out.push_str("</main>");
    } else {
        if frame == "default" {
            aside(&mut out, "left")?;
        }
        out.push_str(if frame == "default" {
            r#"<main class="center"><div class="page-header">"#
        } else {
            r#"<main class="center full-width"><div class="page-header">"#
        });
        if !d["header"].as_array()?.is_empty() {
            out.push_str("<header>");
            render(&mut out, &d["header"], false)?;
            out.push_str("</header>")
        }
        out.push_str(r#"<div class="popover-hint">"#);
        render(&mut out, &d["beforeBody"], false)?;
        out.push_str("</div></div>");
        render(&mut out, &d["body"], false)?;
        out.push_str(r#"<hr/><div class="page-footer">"#);
        render(&mut out, &d["afterBody"], false)?;
        out.push_str("</div></main>");
        if frame == "default" {
            aside(&mut out, "right")?;
        }
    }
    if frame != "canvas" {
        render(&mut out, &d["footer"], false)?;
    }
    out.push_str("</div></div>");
    Some(out)
}

fn widget(d: &V) -> Option<V> {
    let cls = |name: &str| {
        [s(&d["displayClass"]), name]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let title = s(&d["title"]);
    match s(&d["kind"]) {
        "spacer" => Some(json!(["div",{"class":"spacer"},""])),
        "page-title" => {
            let url = path_to_root(d["slug"].as_str()?.into()).ok()?;
            Some(
                json!(["h2",{"class":cls("page-title")},format!("<a href=\"{url}\">{}</a>",escape(title))]),
            )
        }
        "article-title" if !title.is_empty() => {
            Some(json!(["h1",{"class":cls("article-title inline-title")},escape(title)]))
        }
        kind @ ("darkmode" | "reader-mode") => {
            let mut content = String::new();
            for (i, icon) in ASSETS["icons"][kind].as_array()?.iter().enumerate() {
                content.push_str(&s(icon).replace(
                    "@@label@@",
                    &escape(if i == 0 { title } else { s(&d["light"]) }),
                ))
            }
            Some(json!(["button",{"class":cls(&kind.replace('-',"")),"aria-label":title},content]))
        }
        _ => None,
    }
}
use std::collections::{HashMap, HashSet};
fn virtual_pages(d: &V, folder: bool) -> Option<V> {
    let files = d["files"].as_array()?;
    let n = d["count"].as_f64()?;
    if n.fract() != 0.0 || n < 0.0 || n > files.len() as f64 {
        return None;
    }
    let count = n as usize;
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    let mut names = HashMap::new();
    let mut existing = HashSet::new();
    let mut pages = vec![];
    for (i, f) in files.iter().enumerate() {
        let slug = f["slug"].as_str()?;
        let rel = s(&f["relativePath"]);
        if slug.starts_with('/')
            || slug.split('/').any(|seg| seg == "..")
            || rel.starts_with('/')
            || rel.split(['/', '\\']).any(|seg| seg == "..")
        {
            return None;
        }
        if folder && i >= count && (slug == "tags" || slug.starts_with("tags/") || slug.is_empty())
        {
            continue;
        }
        if folder || i < count {
            existing.insert(slug);
        }
        if f["unlisted"] == true {
            continue;
        }
        if folder {
            if slug.is_empty() {
                continue;
            }
            let position = if rel.is_empty() {
                slug.into()
            } else {
                quartz_path_core::slugify_file_path(rel.into(), false).ok()?
            };
            let mut current = position.as_str();
            while let Some((parent, _)) = current.rsplit_once('/') {
                if !parent.is_empty()
                    && parent != "."
                    && parent != "tags"
                    && !parent.starts_with("tags/")
                    && seen.insert(parent.to_owned())
                {
                    order.push(parent.to_owned())
                }
                current = parent;
            }
            let mut dir = String::new();
            for (part, label) in position
                .rsplit_once('/')
                .map_or("", |p| p.0)
                .split('/')
                .filter(|v| *v != ".")
                .zip(
                    rel.rsplit_once('/')
                        .map_or("", |p| p.0)
                        .split('/')
                        .filter(|v| *v != "."),
                )
            {
                if !dir.is_empty() {
                    dir.push('/')
                }
                dir.push_str(part);
                if !label.is_empty() {
                    names.entry(dir.clone()).or_insert(label);
                }
            }
        } else {
            for tag in f["frontmatter"]["tags"].as_array().into_iter().flatten() {
                let Some(tag_str) = tag.as_str() else {
                    continue;
                };
                let mut prefix = String::new();
                for (j, part) in tag_str.split('/').enumerate() {
                    if j > 0 {
                        prefix.push('/')
                    }
                    prefix.push_str(part);
                    if seen.insert(prefix.clone()) {
                        order.push(prefix.clone())
                    }
                }
            }
        }
    }
    if !folder && seen.insert("index".to_string()) {
        order.push("index".to_string())
    }
    let title = |p: &str| {
        let label = if folder {
            names
                .get(p)
                .copied()
                .unwrap_or_else(|| p.rsplit('/').next().unwrap_or_default())
        } else {
            p
        };
        if !folder && p == "index" {
            return d["indexLabel"].clone();
        }
        if d["prefix"] == true {
            let k = if folder { "folderLabel" } else { "tagLabel" };
            json!(format!("{}: {label}", d[k].as_str().unwrap_or("undefined")))
        } else {
            json!(label)
        }
    };
    for p in order {
        let base = if folder {
            p.clone()
        } else {
            quartz_path_core::join_segments(vec!["tags".into(), p.clone()]).ok()?
        };
        let ix = quartz_path_core::join_segments(vec![base.clone(), "index".into()]).ok()?;
        let slug = if folder || p != "index" && seen.iter().any(|v| v.starts_with(&format!("{p}/")))
        {
            &ix
        } else {
            &base
        };
        if existing.contains(slug.as_str()) {
            continue;
        }
        let note = if !folder && p != "index" {
            [&base, &ix]
                .into_iter()
                .find(|s| existing.contains(s.as_str()))
        } else {
            None
        };
        let mut page = json!({"slug":slug,"title":title(&p)});
        if let Some(note) = note {
            page["note"] = json!(note)
        } else {
            page["data"] = json!({})
        }
        pages.push(page);
    }
    if !folder {
        return Some(V::Array(pages));
    }
    let titles = files[..count]
        .iter()
        .map(|f| {
            let fm = &f["frontmatter"];
            let old = &fm["title"];
            if fm.is_object()
                && (old.is_null() || old == "" || old == "index")
                && let Some(dir) = s(&f["slug"]).strip_suffix("/index")
            {
                return title(dir);
            }
            old.clone()
        })
        .collect::<Vec<_>>();
    Some(json!([pages, titles]))
}
fn apply(raw: &str) -> Option<V> {
    let a: V = serde_json::from_str(raw).ok()?;
    let d = &a[1];
    d.as_object()?;
    let slug = s(&d["slug"]);
    match a[0].as_str()? {
        "favicon" if d["hash"] == ASSETS["hash"] => Some(ASSETS["png"].clone()),
        "case" => Some(json!(preserve(d["path"].as_str()?))),
        "normalize" => {
            let path = norm(&d["slug"].as_str()?.replace('\\', "/"));
            let name = strip(&path);
            Some(json!(if matches!(name, "." | "index") {
                ""
            } else {
                name.strip_suffix("/index").unwrap_or(name)
            }))
        }
        "alias" => {
            let alias = d["alias"].as_str()?;
            let target = if is_relative_url(alias.into()).ok()? {
                norm(
                    &[d["slug"].as_str()?, "..", alias]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("/"),
                )
            } else {
                alias.into()
            };
            let check = norm(target.replace('\\', "/").trim_start_matches('/'));
            let mut parts = target.rsplit('/');
            let long = parts.next()?.len() + 5 > 255 || parts.any(|p| p.len() > 255);
            Some(json!([
                target,
                check == ".." || check.starts_with("../"),
                long
            ]))
        }
        "redirect" => {
            let title = d.get("title").map(js).unwrap_or_else(|| "undefined".into());
            let url = d["url"].as_str()?;
            let script = d["url"].to_string().replace('<', "\\u003c");
            Some(json!(format!(
                r#"<!DOCTYPE html>
<html lang="en-us">
<head>
<title>{title}</title>
<link rel="canonical" href="{url}">
<meta name="robots" content="noindex">
<meta charset="utf-8">
<script>location.replace({script} + location.hash)</script>
<meta http-equiv="refresh" content="0; url={url}">
</head>
</html>
"#
            )))
        }
        "match" => {
            let slug = d["slug"].as_str()?;
            let tag = slug == "tags" || slug.starts_with("tags/");
            Some(json!([true, !tag && slug.ends_with("/index"), tag]))
        }
        "time" => Some(json!(minutes(d["text"].as_str()?))),
        "comments" => {
            let v = &d["commentsOverride"];
            Some(json!(if d["optIn"] == true {
                v == true || v == "true"
            } else {
                v != false && v != "false"
            }))
        }
        "properties" => {
            let n = &d["noteProps"];
            if n["showProperties"] == false
                || n["showProperties"] != true && n["hideView"] == true
                || n["properties"].as_object()?.is_empty()
            {
                return None;
            }
            Some(if n["collapseProperties"].is_null() {
                d["collapsed"].clone()
            } else {
                n["collapseProperties"].clone()
            })
        }
        "backlinks" => Some(V::Array(
            d["files"]
                .as_array()?
                .iter()
                .filter(|v| {
                    v["unlisted"] != true
                        && v["links"]
                            .as_array()
                            .is_some_and(|l| l.contains(&d["slug"]))
                })
                .map(|v| match v["index"].as_f64() {
                    Some(n) if n.fract() == 0.0 => json!(n as i64),
                    _ => v["index"].clone(),
                })
                .collect(),
        )),
        "crumbs" => {
            let nodes = d["pathNodes"].as_array()?;
            let o = d.get("options")?;
            o.as_object()?;
            d["slug"].as_str()?;
            let mut crumbs = vec![];
            for (i, node) in nodes.iter().enumerate() {
                node["slug"].as_str()?;
                let name = if i == 0 {
                    o.get("rootName")
                } else if node["isFolder"] == true && o["resolveFrontmatterTitle"] != true {
                    node.get("fileName")
                } else {
                    node.get("displayName")
                };
                let path = if i + 1 == nodes.len() {
                    String::new()
                } else {
                    resolve_relative(
                        slug.into(),
                        simplify_slug(node["slug"].as_str()?.into()).ok()?,
                    )
                    .ok()?
                };
                crumbs.push(if let Some(name) = name {
                    json!({"displayName":name,"path":path})
                } else {
                    json!({"path":path})
                })
            }
            if o["showCurrentPage"] != true {
                crumbs.pop();
            }
            Some(V::Array(crumbs))
        }
        "widget" => widget(d),
        "folders" => virtual_pages(d, true),
        "tags" => virtual_pages(d, false),
        "page" => render_page(d).map(V::String),
        _ => None,
    }
}
pub fn layout(raw: String) -> Result<String, String> {
    Ok(apply(&raw).unwrap_or(V::Null).to_string())
}
