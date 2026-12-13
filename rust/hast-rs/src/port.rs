#![forbid(unsafe_code)]
use serde_json::{Value as V, json};
use std::collections::HashSet;
fn s(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn yes(v: &V) -> bool {
    v == true
}
fn space(c: char) -> bool {
    c == '\u{feff}' || c.is_whitespace() && c != '\u{85}'
}
fn literal(value: Option<&V>) -> String {
    match value {
        None => "undefined".into(),
        Some(V::String(v)) => v.clone(),
        Some(V::Object(_)) => "[object Object]".into(),
        Some(V::Array(a)) => a
            .iter()
            .map(|v| {
                if v.is_null() {
                    String::new()
                } else {
                    literal(Some(v))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(v) => v.to_string(),
    }
}
fn text(n: &V, page: bool, r: &mut Vec<V>) -> String {
    let Some(children) = n["children"].as_array() else {
        let value = n.get("value");
        if page {
            return value.map(|v| literal(Some(v))).unwrap_or_default();
        }
        if n["type"] != "text" {
            return String::new();
        }
        if let Some(i) = r.iter().position(|pair| pair.get(0) == value) {
            return literal(r.remove(i).get(1));
        }
        return literal(value);
    };
    let mut out = String::new();
    let mut after = false;
    for c in children {
        let v = text(c, page, r);
        let block = page
            && c["type"] == "element"
            && matches!(
                s(&c["tagName"]),
                "address"
                    | "article"
                    | "aside"
                    | "blockquote"
                    | "br"
                    | "caption"
                    | "dd"
                    | "details"
                    | "div"
                    | "dl"
                    | "dt"
                    | "figcaption"
                    | "figure"
                    | "footer"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "header"
                    | "hr"
                    | "li"
                    | "main"
                    | "nav"
                    | "ol"
                    | "p"
                    | "pre"
                    | "section"
                    | "summary"
                    | "table"
                    | "tbody"
                    | "td"
                    | "tfoot"
                    | "th"
                    | "thead"
                    | "tr"
                    | "ul"
            );
        if (block || after)
            && !v.is_empty()
            && !out.is_empty()
            && !out.ends_with(space)
            && !v.starts_with(space)
        {
            out.push('\n')
        }
        out.push_str(&v);
        if block || !v.is_empty() {
            after = block
        }
    }
    out
}
fn missing(slugs: &V, full: &str) -> bool {
    if matches!(full, "index" | "404") || full.starts_with("tags/") || full.starts_with("static/") {
        return false;
    }
    let dir = full.strip_suffix("/index").map(|p| format!("{p}/"));
    if slugs
        .as_array()
        .into_iter()
        .flatten()
        .any(|v| v == full || dir.as_ref().is_some_and(|p| s(v).starts_with(p)))
    {
        return false;
    }
    let Some((_, ext)) = full.rsplit_once('.') else {
        return true;
    };
    !(1..=10).contains(&ext.len())||!ext.as_bytes()[0].is_ascii_alphabetic()||!ext.bytes().all(|b|b.is_ascii_alphanumeric())||"avif bmp gif jpeg jpg png svg webp flac m4a mp3 ogg wav 3gp mkv mov mp4 ogv webm pdf canvas base".split_whitespace().any(|x|x.eq_ignore_ascii_case(ext))
}
fn link(mut n: V, o: &V, x: &V) -> Option<V> {
    let mut outgoing = vec![];
    let tag = s(&n["tagName"]).to_owned();
    let external = yes(&x["external"]);
    n["properties"].as_object()?;
    n["children"].as_array()?;
    x["known"].as_array()?;
    for key in ["rel", "simple", "full", "decoded"] {
        x[key].as_str()?;
    }
    let mut p = n["properties"].take();
    let mut ch = n["children"].take();
    let attr = match tag.as_str() {
        "a" => "href",
        "object" => "data",
        _ => "src",
    };
    if let Some(raw) = p[attr].as_str().map(str::to_owned) {
        let hash = raw.starts_with('#');
        match tag.as_str() {
            "a" => {
                let mut classes = p["className"].as_array().cloned().unwrap_or_default();
                if external {
                    classes.extend([json!("external"), json!("external-link")])
                } else {
                    classes.push(json!("internal"));
                    if p.get("dataFootnoteRef").is_none() && p.get("dataFootnoteBackref").is_none()
                    {
                        classes.push(json!("internal-link"))
                    }
                }
                if external && yes(&o["externalLinkIcon"]) {
                    ch.as_array_mut()?.push(json!({"type":"element","tagName":"svg","properties":{"aria-hidden":"true","class":"external-icon","style":"max-width:0.8em;max-height:0.8em","viewBox":"0 0 512 512"},"children":[{"type":"element","tagName":"path","properties":{"d":"M320 0H288V64h32 82.7L201.4 265.4 178.7 288 224 333.3l22.6-22.6L448 109.3V192v32h64V192 32 0H480 320zM32 32H0V64 480v32H32 456h32V480 352 320H424v32 96H64V96h96 32V32H160 32z"},"children":[]}]}))
                }
                let single = ch.as_array()?.len() == 1 && ch[0]["type"] == "text";
                if single && ch[0]["value"] != raw && ch[0]["value"] != x["decoded"] {
                    classes.push(json!("alias"))
                }
                p["className"] = json!(classes);
                if external && yes(&o["openLinksInNewTab"]) {
                    p["target"] = json!("_blank")
                }
                if !external && !hash {
                    p["href"] = x["rel"].clone();
                    p["data-slug"] = x["full"].clone();
                    outgoing.push(&x["simple"]);
                    if yes(&o["disableBrokenWikilinks"]) && missing(&x["known"], s(&x["full"])) {
                        p["className"].as_array_mut()?.push(json!("broken"))
                    }
                    if single
                        && yes(&o["prettyLinks"])
                        && !classes.iter().any(|c| c == "alias")
                        && !s(&ch[0]["value"]).starts_with('#')
                    {
                        ch[0]["value"] =
                            json!(s(&ch[0]["value"]).trim_end_matches('/').rsplit('/').next())
                    }
                }
            }
            "img" | "audio" | "video" | "iframe" => {
                if yes(&o["lazyLoad"]) {
                    p["loading"] = json!("lazy")
                }
                if !external {
                    p[attr] = x["rel"].clone();
                    let full = s(&x["full"]);
                    if tag == "img"
                        && s(&p["alt"]).is_empty()
                        && !hash
                        && !full.is_empty()
                        && !full.starts_with("static/")
                        && !x["known"].as_array()?.contains(&x["full"])
                    {
                        p["alt"] = json!(
                            percent_encoding::percent_decode_str(raw.split('#').next()?)
                                .decode_utf8()
                                .ok()?
                        )
                    }
                }
            }
            "source" | "object" if !raw.is_empty() && !hash && !external => {
                p[attr] = x["rel"].clone()
            }
            _ => {}
        }
    }
    n["properties"] = p;
    n["children"] = ch;
    Some(json!([n, outgoing]))
}
fn canonical(dest: &str, slug: &str) -> Option<String> {
    let simple = quartz_path_core::simplify_slug(slug.to_owned()).ok()?;
    let base = url::Url::parse(&format!(
        "https://base.com/{}",
        simple.strip_prefix('/').unwrap_or(&simple)
    ))
    .ok()?;
    let url = base.join(dest).ok()?;
    let path = url.path();
    let mut full = percent_encoding::percent_decode_str(path.strip_prefix('/').unwrap_or(path))
        .decode_utf8()
        .ok()?
        .into_owned();
    if path.ends_with('/') {
        full.push_str("index")
    }
    Some(full)
}
fn resolve(raw: &str, ctx: &V) -> Option<V> {
    use quartz_path_core::{resolve_relative, simplify_slug, transform_link};
    let src = ctx["pathSlug"].as_str()?;
    let file = ctx["fileSlug"].as_str()?;
    let strategy = ctx["strategy"].as_str()?;
    let aliases = ctx["aliases"].as_object()?;
    let targets = ctx["permalinks"].as_object()?;
    let slugs = |key: &str| {
        ctx[key]
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    };
    let all = slugs("slugs")?;
    let mut rel = transform_link(src.into(), raw.into(), strategy.into(), slugs("pages")?).ok()?;
    let mut target = canonical(&rel, src)?;
    if !aliases.contains_key(&target) && missing(&ctx["pages"], &target) {
        rel = transform_link(src.into(), raw.into(), strategy.into(), all).ok()?;
        target = canonical(&rel, src)?;
    }
    let alias = aliases.get(&target);
    if alias.is_some() || !targets.is_empty() || src != file {
        let page = alias
            .or_else(|| targets.get(&target))
            .and_then(V::as_str)
            .unwrap_or(&target);
        let hash = rel.find('#').map_or("", |i| &rel[i..]);
        rel = resolve_relative(file.into(), page.into()).ok()? + hash;
    }
    let full = canonical(&rel, file)?;
    let simple = simplify_slug(full.clone()).ok()?;
    Some(json!([rel, full, simple]))
}
fn external(value: &str) -> bool {
    let scheme = value.split_once(':').is_some_and(|(scheme, rest)| {
        let mut chars = scheme.bytes();
        chars.next().is_some_and(|b| b.is_ascii_alphabetic())
            && !(scheme.len() == 1 && rest.starts_with('\\'))
            && chars.all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    scheme || !quartz_path_core::link_path_decodes(value.into()).unwrap_or(false)
}
fn apply(raw: &str) -> Option<V> {
    let mut a: V = serde_json::from_str(raw).ok()?;
    if a.as_array()?.len() < 2 {
        return None;
    }
    let n = a[1].take();
    let arg = &a[2];
    let x = &a[3];
    match s(&a[0]) {
        "resolve" => resolve(n.as_str()?, arg),
        "external" => Some(json!(external(n.as_str()?))),
        "mark" => {
            let mut props = n;
            let target = props["data-slug"].as_str()?;
            let generated =
                target == "tags" || target.starts_with("tags/") || target.ends_with("/index");
            let attr = if yes(&arg["live"]) {
                None
            } else if !arg["reason"].is_null() {
                Some(("data-filtered", arg["reason"].clone()))
            } else if generated && yes(&arg["generated"]) {
                Some(("data-missing", json!("")))
            } else {
                None
            };
            let mut touched = false;
            for key in ["data-filtered", "data-missing"] {
                if attr.as_ref().is_none_or(|(k, _)| *k != key)
                    && props.as_object_mut()?.shift_remove(key).is_some()
                {
                    touched = true
                }
            }
            let marked = usize::from(attr.is_some());
            if let Some((key, value)) = attr {
                touched |= props[key] != value;
                let classes = props["className"].as_array_mut()?;
                if !classes.iter().any(|v| v == "broken") {
                    classes.push(json!("broken"));
                    touched = true
                }
                props[key] = value;
            } else if touched {
                props["className"].as_array_mut()?.retain(|v| v != "broken")
            }
            Some(json!([props, marked, touched]))
        }
        "anchor" => {
            let href = n.as_str()?;
            let Some(raw) = href.strip_prefix('#').filter(|v| !v.is_empty()) else {
                return Some(n);
            };
            let ids = arg.as_array()?;
            let decoded = if quartz_path_core::link_path_decodes(raw.into()).ok()? {
                percent_encoding::percent_decode_str(raw)
                    .decode_utf8()
                    .ok()?
                    .into_owned()
            } else {
                raw.into()
            };
            if ids.iter().any(|id| id == raw || id == &decoded) {
                return Some(n);
            }
            if let Some(block) = decoded.strip_prefix('^') {
                return Some(json!(format!("#^{}", block.to_lowercase())));
            }
            let slug = quartz_path_core::heading(&decoded);
            if ids.iter().any(|id| id == &slug) {
                Some(json!(format!("#{slug}")))
            } else {
                Some(n)
            }
        }
        "foot" => {
            let id = format!(
                "inline-footnote-{}",
                arg.as_f64().filter(|v| v.fract() == 0.0)? + 1.0
            );
            let mut reference = json!({"type":"footnoteReference","identifier":id,"label":id});
            if let Some(pos) = n.get("position") {
                reference["position"] = pos.clone()
            }
            Some(
                json!([reference,{"type":"footnoteDefinition","identifier":id,"label":id,"children":[{"type":"paragraph","children":n["children"].as_array()?}]}]),
            )
        }
        "image" => {
            let mut el = n;
            let alt = el["alt"].as_str()?;
            if let Some((title, size)) = alt.rsplit_once('|') {
                let (w, h) = size
                    .trim_matches(space)
                    .split_once('x')
                    .map_or((size.trim_matches(space), None), |(w, h)| (w, Some(h)));
                let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
                if digits(w)
                    && h.is_none_or(digits)
                    && !title.contains(['\r', '\n', '\u{2028}', '\u{2029}'])
                {
                    let (title, w, h) = (json!(title.trim_matches(space)), json!(w), json!(h));
                    el["alt"] = title;
                    el["data"]["hProperties"]["width"] = w;
                    if !h.is_null() {
                        el["data"]["hProperties"]["height"] = h
                    }
                }
            }
            Some(el)
        }
        "diagram" => {
            let mut el = n;
            let value = el["value"].as_str()?;
            if el["lang"] != "mermaid" {
                return Some(el);
            }
            let props = json!({"className":["mermaid"],"data-clipboard":json!(value).to_string()});
            if arg == "pele" {
                Some(
                    json!({"type":"mermaidDiagram","data":{"hName":"div","hProperties":props,"hChildren":[{"type":"text","value":value}]}}),
                )
            } else {
                el["data"] = json!({"hProperties":props});
                Some(el)
            }
        }
        "text" => Some(json!(text(&n, true, &mut vec![]))),
        "heading" => Some(json!(text(&n, false, &mut arg.as_array()?.clone()))),
        "missing" => Some(json!(missing(&n, arg.as_str()?))),
        "link" => link(n, arg, x),
        "tag" => {
            let value = s(&n["value"]);
            let tag = &x["slug"];
            tag.as_str()?;
            let mut tags = x["tags"].as_array()?.clone();
            if !value.is_empty() && value.bytes().all(|b| b == b'/' || b.is_ascii_digit()) {
                return Some(json!([{"type":"text","value":format!("#{value}")},tags]));
            }
            tags.push(tag.clone());
            let mut seen = HashSet::new();
            tags.retain(|v| seen.insert(v.clone()));
            let props = json!({"className":["tag-link","tag"]});
            let node = if yes(&x["exists"]) {
                json!({"type":"link","url":format!("{}/tags/{}",s(arg),s(tag)),"data":{"hProperties":props},"children":[{"type":"text","value":tag}]})
            } else {
                json!({"type":"text","value":tag,"data":{"hName":"span","hProperties":props}})
            };
            Some(json!([node, tags]))
        }
        "toc" => {
            let mut toc = arg.clone();
            let mut used = HashSet::new();
            let mut ids = vec![];
            for el in n.as_array()? {
                let p = el.get("properties")?;
                let mut id = p["id"].clone();
                if toc.is_array() && matches!(s(&el["tagName"]).as_bytes(), [b'h', b'1'..=b'6']) {
                    if s(&id).is_empty() {
                        let base = quartz_path_core::heading(&text(el, false, &mut vec![]));
                        let mut next = base.clone();
                        let mut i = 0;
                        while !used.insert(next.clone()) {
                            i += 1;
                            next = format!("{base}-{i}")
                        }
                        id = json!(next);
                    }
                    // Number(null) and Number("") are zero. An absent property is skipped.
                    let index = p.get("dataTocEntry").and_then(|v| match v {
                        V::Null => Some(0),
                        V::Bool(b) => Some(u64::from(*b)),
                        V::String(key) if key.trim_matches(space).is_empty() => Some(0),
                        V::String(key) => key.trim_matches(space).parse().ok(),
                        _ => v.as_u64(),
                    });
                    if let Some(i) = index
                        && let Some(entry) = toc.get_mut(i as usize)
                        && entry.is_object()
                    {
                        entry["slug"] = id.clone()
                    }
                }
                ids.push(id)
            }
            Some(json!([ids, toc]))
        }
        _ => None,
    }
}
pub fn hast(raw: String) -> Result<String, String> {
    Ok(apply(&raw).unwrap_or(V::Null).to_string())
}
