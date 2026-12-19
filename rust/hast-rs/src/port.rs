#![forbid(unsafe_code)]
pub use quartz_path_core::SlugIndex;
use serde_json::{Value as V, json};
use std::collections::{HashMap, HashSet};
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
        push_text(&mut out, &mut after, v, block_text(c, page));
    }
    out
}
/// Same walk as `text`, but raw HTML nodes are rewritten by `map` instead of being
/// copied verbatim. The build used to deep-clone the whole tree just to replace them.
pub fn text_value_with_raw(node: &V, map: &dyn Fn(&str) -> String) -> String {
    fn walk(n: &V, map: &dyn Fn(&str) -> String) -> String {
        let Some(children) = n["children"].as_array() else {
            let value = n.get("value");
            if n["type"] == "raw" {
                return value.and_then(V::as_str).map(map).unwrap_or_default();
            }
            // `text` with `page` reports a missing value as nothing, not "undefined".
            return value.map(|v| literal(Some(v))).unwrap_or_default();
        };
        let mut out = String::new();
        let mut after = false;
        for c in children {
            let v = walk(c, map);
            push_text(&mut out, &mut after, v, block_text(c, true));
        }
        out
    }
    walk(node, map)
}
fn block_text(c: &V, page: bool) -> bool {
    page && c["type"] == "element"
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
        )
}
fn push_text(out: &mut String, after: &mut bool, v: String, block: bool) {
    if (block || *after)
        && !v.is_empty()
        && !out.is_empty()
        && !out.ends_with(space)
        && !v.starts_with(space)
    {
        out.push('\n')
    }
    out.push_str(&v);
    if block || !v.is_empty() {
        *after = block
    }
}
enum Targets<'a> {
    List(Vec<&'a str>),
    Indexed(&'a SlugIndex),
}

impl Targets<'_> {
    fn transform_link(&self, src: &str, raw: &str, strategy: &str) -> Result<String, String> {
        match self {
            Self::List(values) => {
                quartz_path_core::transform_link_slice(src, raw, strategy, values)
            }
            Self::Indexed(index) => index.transform_link(src, raw, strategy),
        }
    }

    fn contains(&self, slug: &str) -> bool {
        match self {
            Self::List(values) => values.contains(&slug),
            Self::Indexed(index) => index.contains(slug),
        }
    }

    fn has_folder(&self, folder: &str) -> bool {
        match self {
            Self::List(values) => values.iter().any(|s| {
                s.strip_prefix(folder)
                    .is_some_and(|tail| tail.starts_with('/'))
            }),
            Self::Indexed(index) => index.has_folder(folder),
        }
    }
}

fn missing(slugs: &Targets<'_>, full: &str) -> bool {
    if matches!(full, "index" | "404") || full.starts_with("tags/") || full.starts_with("static/") {
        return false;
    }
    if slugs.contains(full)
        || full
            .strip_suffix("/index")
            .is_some_and(|p| slugs.has_folder(p))
    {
        return false;
    }
    let Some((_, ext)) = full.rsplit_once('.') else {
        return true;
    };
    !(1..=10).contains(&ext.len())||!ext.as_bytes()[0].is_ascii_alphabetic()||!ext.bytes().all(|b|b.is_ascii_alphanumeric())||"avif bmp gif jpeg jpg png svg webp flac m4a mp3 ogg wav 3gp mkv mov mp4 ogv webm pdf canvas base".split_whitespace().any(|x|x.eq_ignore_ascii_case(ext))
}
enum Redirects<'a> {
    Json(&'a serde_json::Map<String, V>),
    Site(&'a HashMap<String, String>),
}

impl Redirects<'_> {
    fn get(&self, slug: &str) -> Option<&str> {
        match self {
            Self::Json(map) => map.get(slug)?.as_str(),
            Self::Site(map) => map.get(slug).map(String::as_str),
        }
    }

    fn contains(&self, slug: &str) -> bool {
        match self {
            Self::Json(map) => map.contains_key(slug),
            Self::Site(map) => map.contains_key(slug),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Json(map) => map.is_empty(),
            Self::Site(map) => map.is_empty(),
        }
    }
}

pub struct ResolveCtx<'a> {
    pub file_slug: &'a str,
    pub path_slug: &'a str,
    pub strategy: &'a str,
    aliases: Redirects<'a>,
    permalinks: Redirects<'a>,
    pages: Targets<'a>,
    slugs: Targets<'a>,
}
impl<'a> ResolveCtx<'a> {
    pub fn new(ctx: &'a V) -> Option<Self> {
        let list = |key: &str| {
            let values = ctx[key]
                .as_array()?
                .iter()
                .map(V::as_str)
                .collect::<Option<Vec<_>>>()?;
            Some(Targets::List(values))
        };
        Some(Self {
            file_slug: ctx["fileSlug"].as_str()?,
            path_slug: ctx["pathSlug"].as_str()?,
            strategy: ctx["strategy"].as_str()?,
            aliases: Redirects::Json(ctx["aliases"].as_object()?),
            permalinks: Redirects::Json(ctx["permalinks"].as_object()?),
            pages: list("pages")?,
            slugs: list("slugs")?,
        })
    }

    pub fn indexed(
        file_slug: &'a str,
        path_slug: &'a str,
        strategy: &'a str,
        aliases: &'a HashMap<String, String>,
        permalinks: &'a HashMap<String, String>,
        pages: &'a SlugIndex,
        slugs: &'a SlugIndex,
    ) -> Self {
        Self {
            file_slug,
            path_slug,
            strategy,
            aliases: Redirects::Site(aliases),
            permalinks: Redirects::Site(permalinks),
            pages: Targets::Indexed(pages),
            slugs: Targets::Indexed(slugs),
        }
    }
    /// `[relative, full, simple]` for `raw`, matching `resolve` in `hast.ts`.
    pub fn resolve(&self, raw: &str) -> Option<(String, String, String)> {
        use quartz_path_core::{resolve_relative, simplify_slug};
        let (src, file, strategy) = (self.path_slug, self.file_slug, self.strategy);
        let mut rel = self.pages.transform_link(src, raw, strategy).ok()?;
        let mut target = canonical(&rel, src)?;
        if !self.aliases.contains(&target) && missing(&self.pages, &target) {
            rel = self.slugs.transform_link(src, raw, strategy).ok()?;
            target = canonical(&rel, src)?;
        }
        let alias = self.aliases.contains(&target);
        if alias || !self.permalinks.is_empty() || src != file {
            let page = if alias {
                self.aliases.get(&target)
            } else {
                self.permalinks.get(&target)
            }
            .unwrap_or(&target);
            let hash = rel.find('#').map_or("", |i| &rel[i..]);
            rel = resolve_relative(file.into(), page.into()).ok()? + hash;
        }
        let full = canonical(&rel, file)?;
        let simple = simplify_slug(full.clone()).ok()?;
        Some((rel, full, simple))
    }

    pub fn link_value(
        &self,
        node: &mut V,
        options: &V,
        external: bool,
        decoded: &str,
        resolved: &(String, String, String),
    ) -> Option<Vec<V>> {
        rewrite_link(
            node,
            options,
            external,
            decoded,
            &resolved.0,
            &resolved.1,
            &resolved.2,
            &self.slugs,
        )
    }
}
fn link(n: V, o: &V, x: &V) -> Option<V> {
    let known: Vec<&str> = x["known"]
        .as_array()?
        .iter()
        .map(V::as_str)
        .collect::<Option<_>>()?;
    let mut node = n;
    let outgoing = rewrite_link(
        &mut node,
        o,
        yes(&x["external"]),
        x["decoded"].as_str()?,
        x["rel"].as_str()?,
        x["full"].as_str()?,
        x["simple"].as_str()?,
        &Targets::List(known),
    )?;
    Some(json!([node, outgoing]))
}
/// `link`, rewriting the element in place. The resolved target fields are passed directly,
/// so a document no longer clones and re-serializes the known-slug list per link.
#[allow(clippy::too_many_arguments)]
pub fn link_value(
    n: &mut V,
    o: &V,
    external: bool,
    decoded: &str,
    rel: &str,
    full: &str,
    simple: &str,
    known: &[String],
) -> Option<Vec<V>> {
    rewrite_link(
        n,
        o,
        external,
        decoded,
        rel,
        full,
        simple,
        &Targets::List(known.iter().map(String::as_str).collect()),
    )
}

#[allow(clippy::too_many_arguments)]
fn rewrite_link(
    n: &mut V,
    o: &V,
    external: bool,
    decoded: &str,
    rel: &str,
    full: &str,
    simple: &str,
    known: &Targets<'_>,
) -> Option<Vec<V>> {
    let tag = s(&n["tagName"]).to_owned();
    n["properties"].as_object()?;
    n["children"].as_array()?;
    let attr = match tag.as_str() {
        "a" => "href",
        "object" => "data",
        _ => "src",
    };
    let raw = n["properties"][attr].as_str().map(str::to_owned);
    let alt_override = if tag == "img" && !external {
        let hash = raw.as_deref().is_some_and(|r| r.starts_with('#'));
        if let Some(r) = raw.as_deref()
            && s(&n["properties"]["alt"]).is_empty()
            && !hash
            && !full.is_empty()
            && !full.starts_with("static/")
            && !known.contains(full)
        {
            Some(
                percent_encoding::percent_decode_str(r.split('#').next().unwrap_or(""))
                    .decode_utf8()
                    .ok()?
                    .into_owned(),
            )
        } else {
            None
        }
    } else {
        None
    };
    let mut outgoing = vec![];
    let mut p = n["properties"].take();
    let mut ch = n["children"].take();
    if let Some(raw) = raw {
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
                if single && ch[0]["value"] != raw && ch[0]["value"] != decoded {
                    classes.push(json!("alias"))
                }
                p["className"] = json!(classes);
                if external && yes(&o["openLinksInNewTab"]) {
                    p["target"] = json!("_blank")
                }
                if !external && !hash {
                    p["href"] = json!(rel);
                    p["data-slug"] = json!(full);
                    outgoing.push(json!(simple));
                    if yes(&o["disableBrokenWikilinks"]) && missing(known, full) {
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
                    p[attr] = json!(rel);
                    if let Some(alt) = alt_override {
                        p["alt"] = json!(alt)
                    }
                }
            }
            "source" | "object" if !raw.is_empty() && !hash && !external => p[attr] = json!(rel),
            _ => {}
        }
    }
    n["properties"] = p;
    n["children"] = ch;
    Some(outgoing)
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
    apply_value(serde_json::from_str(raw).ok()?)
}
/// Same dispatch as `hast`, but takes the request as a value. The build calls this
/// per link, so avoiding a JSON round-trip removes the dominant cost there.
pub fn apply_value(mut a: V) -> Option<V> {
    if a.as_array()?.len() < 2 {
        return None;
    }
    let n = a[1].take();
    let arg = &a[2];
    let x = &a[3];
    match s(&a[0]) {
        "resolve" => Some(json!(ResolveCtx::new(arg)?.resolve(n.as_str()?)?)),
        "external" => Some(json!(external(n.as_str()?))),
        "mark" => {
            let mut props = n;
            let (marked, touched) = mark(
                &mut props,
                yes(&arg["live"]),
                &arg["reason"],
                yes(&arg["generated"]),
            )?;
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
        "missing" => Some(json!(missing(
            &Targets::List(n.as_array().into_iter().flatten().map(s).collect()),
            arg.as_str()?
        ))),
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
/// Value-based twin of `hast`. The build calls this instead of serializing a request
/// string and parsing the reply for every element it transforms.
pub fn hast_value(request: V) -> V {
    apply_value(request).unwrap_or(V::Null)
}
/// `text` for a HAST node, without the JSON round-trip.
pub fn text_value(node: &V) -> String {
    text(node, true, &mut vec![])
}
/// `external` for a URL, without the JSON round-trip.
pub fn external_value(value: &str) -> bool {
    external(value)
}
/// `toc`: assigns heading ids and rewrites TOC entry slugs in place. Returns the id
/// assigned to each heading in order, including existing IDs.
pub fn toc_value(headings: Vec<V>, toc: &mut V) -> Option<Vec<V>> {
    let synced = apply_value(json!(["toc", headings, *toc]))?;
    let ids = synced[0].as_array()?.clone();
    *toc = synced[1].clone();
    Some(ids)
}
/// Resolve heading IDs without requiring a table of contents.
pub fn heading_ids_value(headings: Vec<V>) -> Option<Vec<V>> {
    toc_value(headings, &mut V::Array(vec![]))
}
/// `mark`, applied in place to a link element's properties. Returns whether the element
/// was touched (the caller re-renders the page when so).
pub fn mark_value(
    props: &mut V,
    live: bool,
    reason: Option<&str>,
    generated: bool,
) -> Option<bool> {
    Some(mark(props, live, &json!(reason), generated)?.1)
}

fn mark(props: &mut V, live: bool, reason: &V, generated: bool) -> Option<(usize, bool)> {
    let target = props["data-slug"].as_str()?;
    let generated_target =
        target == "tags" || target.starts_with("tags/") || target.ends_with("/index");
    let attr = if live {
        None
    } else if !reason.is_null() {
        Some(("data-filtered", reason.clone()))
    } else if generated_target && generated {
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
    Some((marked, touched))
}
/// `missing`: whether a resolved slug points at a page that does not exist.
pub fn missing_value(known: &[String], full: &str) -> bool {
    missing(
        &Targets::List(known.iter().map(String::as_str).collect()),
        full,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_win_before_falling_back_to_aliases() {
        let value = json!({
            "fileSlug":"area/source", "pathSlug":"area/source", "strategy":"shortest",
            "aliases":{"area/topic":"redirect", "area/nickname":"redirect"},
            "permalinks":{}, "pages":["x/topic", "redirect"],
            "slugs":["x/topic", "redirect", "area/topic", "area/nickname"]
        });
        let legacy = ResolveCtx::new(&value).unwrap();
        let aliases = serde_json::from_value(value["aliases"].clone()).unwrap();
        let permalinks = HashMap::new();
        let pages = SlugIndex::new(["x/topic", "redirect"]);
        let all = SlugIndex::new(["x/topic", "redirect", "area/topic", "area/nickname"]);
        let indexed = ResolveCtx::indexed(
            "area/source",
            "area/source",
            "shortest",
            &aliases,
            &permalinks,
            &pages,
            &all,
        );
        for (raw, full) in [
            ("topic", "x/topic"),
            ("nickname", "redirect"),
            ("area/topic", "redirect"),
        ] {
            assert_eq!(indexed.resolve(raw), legacy.resolve(raw));
            assert_eq!(indexed.resolve(raw).unwrap().1, full);
        }
        assert!(!missing(&indexed.slugs, "x/index"));
        assert!(missing(&indexed.slugs, "unknown/index"));
    }
}
