use super::bases_render::parse_bases_yaml;
use super::latex_render::{LatexConfig, render_katex_html};
use super::pipeline_meta::{ParsedDocMeta, SlugGraph};
use super::syntax_render::{
    SyntaxHighlightConfig, parse_inline_lang, render_code_block_html_with_options,
    render_inline_code_html_with_options,
};
use ast_rs::port::{
    block_id, block_shield, block_target, callout_frame_value, smart_value, to_hast_tree,
    wiki_value,
};
use hast_rs::port::{
    ResolveCtx, SlugIndex, external_value, text_value, text_value_with_raw, toc_value,
};
use markdown_rs::port::{callout, front_links, heading_ids, outline, wiki_display, wiki_parts};
use metadata_rs::port::describe;
use ofm_rs::port::parse_markdown_value_with_line_breaks;
use paths_rs::port::{path_to_root, resolve_relative, slugify_file_path, slugify_path};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TocEntry {
    pub depth: u64,
    pub text: String,
    pub slug: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct PropertyLink {
    pub href: String,
    pub slug: String,
    pub missing: bool,
}

/// Resolve the wikilinks in property values, keyed by the target as written.
fn property_links(
    props: &Map<String, Value>,
    ctx: &ResolveCtx<'_>,
    graph: &SlugGraph,
) -> HashMap<String, PropertyLink> {
    fn collect<'a>(value: &'a Value, targets: &mut Vec<&'a str>) {
        match value {
            Value::String(text) => targets.extend(
                text.split("[[")
                    .skip(1)
                    .filter_map(|part| part.split_once("]]"))
                    .map(|(inner, _)| inner.split('|').next().unwrap_or(inner)),
            ),
            Value::Array(items) => items.iter().for_each(|item| collect(item, targets)),
            _ => {}
        }
    }
    let mut targets = Vec::new();
    props
        .values()
        .for_each(|value| collect(value, &mut targets));
    targets
        .into_iter()
        .filter_map(|target| {
            let slug = front_links(format!("[[{target}]]")).ok()?.pop()?;
            let (href, slug, _) = resolve_wikilink(ctx, graph, &slug)?;
            let missing = !graph.slugs.contains(&slug);
            Some((
                target.to_owned(),
                PropertyLink {
                    href,
                    slug,
                    missing,
                },
            ))
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct TransformedDoc {
    pub slug: String,
    pub relative_path: String,
    pub frontmatter: Map<String, Value>,
    pub hast: Value,
    pub body_html: String,
    pub page_text: String,
    pub description: String,
    pub toc: Vec<TocEntry>,
    pub collapse_toc: bool,
    pub has_math: bool,
    pub outgoing_links: Vec<String>,
    pub tags: Vec<String>,
    pub bases_blocks: Vec<String>,
    pub(super) property_links: HashMap<String, PropertyLink>,
}

fn mdast_text(node: &Value) -> String {
    if let Some(v) = node.get("value").and_then(Value::as_str) {
        return v.to_string();
    }
    node.get("children")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().map(mdast_text).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
}

fn collect_headings(
    node: &Value,
    quoted: bool,
    labels: &mut Vec<String>,
    depths: &mut Vec<String>,
    paths: &mut Vec<Vec<usize>>,
    cur: &mut Vec<usize>,
) {
    let ty = node["type"].as_str().unwrap_or_default();
    if ty == "heading" {
        labels.push(mdast_text(node));
        depths.push(if quoted {
            String::new()
        } else {
            node["depth"].as_u64().unwrap_or(1).to_string()
        });
        paths.push(cur.clone());
        return;
    }
    let next_quoted = quoted || matches!(ty, "blockquote" | "callout");
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for (i, ch) in children.iter().enumerate() {
            cur.push(i);
            collect_headings(ch, next_quoted, labels, depths, paths, cur);
            cur.pop();
        }
    }
}

fn set_heading_toc_attr(node: &mut Value, path: &[usize], entry_idx: usize) {
    let mut cur = node;
    for &idx in path {
        let Some(next) = cur.get_mut("children").and_then(|c| c.get_mut(idx)) else {
            return;
        };
        cur = next;
    }
    if cur["data"].is_null() {
        cur["data"] = json!({});
    }
    if cur["data"]["hProperties"].is_null() {
        cur["data"]["hProperties"] = json!({});
    }
    cur["data"]["hProperties"]["dataTocEntry"] = json!(entry_idx.to_string());
}

/// The element that displays a file, following Obsidian's accepted formats.
pub(super) fn media_tag(path: &str) -> Option<&'static str> {
    let (_, ext) = path.rsplit('/').next()?.rsplit_once('.')?;
    Some(match ext.to_ascii_lowercase().as_str() {
        "avif" | "bmp" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "webp" => "img",
        "3gp" | "aac" | "flac" | "m4a" | "mp3" | "oga" | "ogg" | "wav" => "audio",
        "mkv" | "mov" | "mp4" | "ogv" | "webm" => "video",
        "pdf" => "iframe",
        _ => return None,
    })
}

/// Player or viewer for a media file. `None` for images and other files.
/// `size` holds the CSS declarations that the author asked for.
pub(super) fn media_element(src: &str, label: &str, size: &str) -> Option<Value> {
    let (path, fragment) = src.split_once('#').unwrap_or((src, ""));
    let tag = media_tag(path.split('?').next()?).filter(|tag| *tag != "img")?;
    let mut src = src.to_string();
    let mut size = size.to_string();
    let mut props = Map::new();
    if tag == "iframe" {
        // Obsidian sets the height of the viewer in the link. Browsers do not know this key.
        let (height, rest): (Vec<_>, Vec<_>) = fragment
            .split('&')
            .filter(|part| !part.is_empty())
            .partition(|part| part.starts_with("height="));
        if let Some(px) = height
            .first()
            .map(|part| &part[7..])
            .filter(|px| !px.is_empty() && px.bytes().all(|b| b.is_ascii_digit()))
        {
            size = format!("{size}height:{px}px;");
        }
        src = path.to_string();
        if !rest.is_empty() {
            src = format!("{path}#{}", rest.join("&"));
        }
        props.insert("className".into(), json!(["pdf"]));
        props.insert("title".into(), json!(label));
        props.insert("loading".into(), json!("lazy"));
    } else {
        props.insert("aria-label".into(), json!(label));
        props.insert("controls".into(), json!(true));
        props.insert("preload".into(), json!("metadata"));
    }
    props.insert("src".into(), json!(src));
    if !size.is_empty() && tag != "audio" {
        props.insert("style".into(), json!(size));
    }
    Some(json!({"type": "element", "tagName": tag, "properties": props, "children": []}))
}

fn apply_media_embeds(node: &mut Value) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    for ch in children {
        if ch["tagName"] != "img" {
            apply_media_embeds(ch);
            continue;
        }
        let props = &ch["properties"];
        let Some(src) = props["src"].as_str() else {
            continue;
        };
        let path = src.split(['#', '?']).next().unwrap_or(src);
        // Another site decides whether its documents may load in a frame.
        if media_tag(path) == Some("iframe") && external_value(src) {
            continue;
        }
        let label = props["alt"]
            .as_str()
            .filter(|alt| !alt.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| percent_decode_str(path.rsplit('/').next().unwrap_or(path)));
        let mut size = String::new();
        for key in ["width", "height"] {
            if let Some(px) = props[key].as_str() {
                let _ = write!(size, "{key}:{px}px;");
            }
        }
        if let Some(element) = media_element(src, &label, &size) {
            *ch = element;
        }
    }
}

fn has_attachment(url: &str, all_slugs: &SlugIndex) -> bool {
    if all_slugs.is_empty() {
        return true;
    }
    let target = url.strip_prefix("./").unwrap_or(url);
    if target.starts_with("../") {
        return true;
    }
    let slugified =
        slugify_file_path(target.to_string(), false).unwrap_or_else(|_| target.to_string());
    all_slugs.has_suffix(target) || all_slugs.has_suffix(&slugified)
}

fn html_escape_attr_simple(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

enum InlineTagLinks<'a> {
    Published,
    Existing(&'a HashSet<String>),
    Disabled,
}

impl InlineTagLinks<'_> {
    fn exists(&self, tag: &str) -> bool {
        match self {
            Self::Published => !tag.is_empty(),
            Self::Existing(tags) => tags.contains(tag),
            Self::Disabled => false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn transform_mdast(
    node: Value,
    base_url_prefix: &str,
    tag_links: &InlineTagLinks,
    all_slugs: &SlugIndex,
    collected_tags: &mut Vec<String>,
    has_math: &mut bool,
    latex_cfg: &LatexConfig,
    for_text: bool,
    owner_slug: &str,
    bases_blocks: &mut Vec<String>,
    syntax_cfg: &SyntaxHighlightConfig,
    gfm: bool,
) -> Option<Value> {
    let ty = node["type"].as_str().unwrap_or_default().to_string();
    match ty.as_str() {
        "comment" | "yaml" | "toml" => None,
        "highlight" => {
            let children = transform_children(
                &node["children"],
                base_url_prefix,
                tag_links,
                all_slugs,
                collected_tags,
                has_math,
                latex_cfg,
                for_text,
                owner_slug,
                bases_blocks,
                syntax_cfg,
                gfm,
            );
            Some(json!({
                "type": "emphasis",
                "data": {"hName": "mark", "hProperties": {"className": ["text-highlight"]}},
                "children": children
            }))
        }
        "callout" => {
            let raw_ty = node["calloutType"].as_str().unwrap_or("note");
            let parts = callout(raw_ty.to_string())
                .unwrap_or_else(|_| vec!["note".into(), "note".into(), String::new()]);
            let callout_type = parts.get(1).map(String::as_str).unwrap_or("note");
            let extra = node["calloutMetadata"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| parts.get(2).map(String::as_str))
                .unwrap_or("");
            let fold = match &node["collapsed"] {
                Value::Bool(true) => "-",
                Value::Bool(false) => "+",
                _ => "",
            };
            let has_title_node = node["children"]
                .as_array()
                .and_then(|a| a.first())
                .is_some_and(|c| c["type"] == "calloutTitle");
            let title_html = if has_title_node {
                let title_kids = transform_children(
                    &node["children"][0]["children"],
                    base_url_prefix,
                    tag_links,
                    all_slugs,
                    collected_tags,
                    has_math,
                    latex_cfg,
                    for_text,
                    owner_slug,
                    bases_blocks,
                    syntax_cfg,
                    gfm,
                );
                let title_mdast = json!({"type": "root", "children": [{"type": "paragraph", "children": title_kids}]});
                let mut h = to_hast_tree(&title_mdast);
                if gfm {
                    apply_smartypants_to_hast(&mut h);
                }
                h["children"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|p| p["children"].as_array())
                    .map(|arr| arr.iter().map(hast_to_html).collect::<String>())
                    .unwrap_or_else(|| mdast_text(&node["children"][0]))
            } else {
                let mut chars = raw_ty.trim().chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => "Note".to_string(),
                }
            };
            let skip_n = usize::from(has_title_node);
            let mut body_children = Vec::new();
            if let Some(arr) = node["children"].as_array() {
                for ch in arr.iter().skip(skip_n) {
                    if let Some(next) = transform_mdast(
                        ch.clone(),
                        base_url_prefix,
                        tag_links,
                        all_slugs,
                        collected_tags,
                        has_math,
                        latex_cfg,
                        for_text,
                        owner_slug,
                        bases_blocks,
                        syntax_cfg,
                        gfm,
                    ) {
                        body_children.push(next);
                    }
                }
            }
            let frame = callout_frame_value(
                callout_type,
                extra,
                &title_html,
                fold,
                !body_children.is_empty(),
            );
            let mut kids = frame[0].as_array().cloned().unwrap_or_default();
            if let Some(content_slot) = kids.get_mut(1) {
                content_slot["children"] = Value::Array(body_children);
            }
            Some(json!({"type": "callout", "children": kids, "data": frame[1]}))
        }
        "wikilink" => {
            let embedded = node["embedded"] == true;
            let raw_path = node["path"].as_str().unwrap_or("");
            let raw_head = node["heading"].as_str().unwrap_or("");
            let raw_alias = node["alias"].as_str().unwrap_or("");
            let target = if let Some(inner) = node.get("value").and_then(Value::as_str)
                && raw_path.is_empty()
                && raw_head.is_empty()
            {
                let wp = wiki_parts(inner.to_string()).unwrap_or_default();
                wiki_display(
                    wp.first().cloned().unwrap_or_default(),
                    wp.get(1).cloned().unwrap_or_default(),
                    wp.get(2).cloned().unwrap_or_default(),
                )
                .unwrap_or_default()
            } else {
                wiki_display(raw_path.into(), raw_head.into(), raw_alias.into()).unwrap_or_default()
            };
            let fp = target.first().cloned().unwrap_or_default();
            let anchor = target.get(1).cloned().unwrap_or_default();
            let alias_val = target.get(2).cloned().unwrap_or_default();
            let media = media_tag(&fp);
            let is_media = media.is_some();
            if embedded && is_media && !has_attachment(&fp, all_slugs) {
                let alt = if alias_val.is_empty() {
                    fp.as_str()
                } else {
                    alias_val.as_str()
                };
                let html = format!(
                    r#"<span class="internal-embed is-loaded file-embed mod-empty-attachment" src="{}" alt="{}">“{}” could not be found.</span>"#,
                    html_escape_attr_simple(&fp),
                    html_escape_attr_simple(alt),
                    html_escape_text(&fp),
                );
                Some(json!({"type": "html", "value": html}))
            } else if embedded && let Some(tag) = media {
                let (alt, size) = alias_val.rsplit_once('|').unwrap_or(("", &alias_val));
                let (width, height) = size.trim().split_once('x').unwrap_or((size.trim(), ""));
                let sized = !width.is_empty()
                    && width.bytes().all(|b| b.is_ascii_digit())
                    && height.bytes().all(|b| b.is_ascii_digit());
                let alt = if sized { alt } else { &alias_val };
                let alt = if alt.is_empty() { &fp } else { alt };
                let mut props = json!({"alt":alt});
                if sized {
                    props["width"] = json!(width);
                    if !height.is_empty() {
                        props["height"] = json!(height);
                    }
                }
                let mut wrapper = json!({"className":match tag {
                    "img" => ["internal-embed","media-embed","image-embed","is-loaded"],
                    "audio" => ["internal-embed","media-embed","audio-embed","is-loaded"],
                    "video" => ["internal-embed","media-embed","video-embed","is-loaded"],
                    _ => ["internal-embed","media-embed","pdf-embed","is-loaded"],
                },"src":fp});
                let url = if tag == "img" || anchor.is_empty() {
                    fp.clone()
                } else {
                    format!("{fp}#{anchor}")
                };
                wrapper.as_object_mut()?.extend(props.as_object()?.clone());
                Some(
                    json!({"type":"emphasis","data":{"hName":"span","hProperties":wrapper},
                "children":[{"type":"image","url":url,"alt":alt,"data":{"hProperties":props}}]}),
                )
            } else if embedded && !is_media {
                let label = if !alias_val.is_empty() {
                    alias_val
                } else if !fp.is_empty() {
                    fp.clone()
                } else {
                    anchor.clone()
                };
                wiki_value(&fp, &anchor, &label, true).ok()
            } else {
                wiki_value(&fp, &anchor, &alias_val, false).ok()
            }
        }
        "tag" => {
            let raw_val = node["value"].as_str().unwrap_or("");
            let tag_slug = raw_val
                .split('/')
                .map(|part| slugify_path(part).trim_matches('-').to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("/");
            let exists = tag_links.exists(&tag_slug);
            let res = hast_rs::port::hast_value(json!([
                "tag",
                node,
                base_url_prefix,
                {"slug": tag_slug, "exists": exists, "tags": collected_tags}
            ]));
            if res.is_array() {
                if let Some(arr) = res[1].as_array() {
                    *collected_tags = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                }
                return Some(res[0].clone());
            }
            Some(node)
        }
        "image" => {
            let res = hast_rs::port::hast_value(json!(["image", node]));
            if !res.is_null() {
                return Some(res);
            }
            Some(node)
        }
        "code" => {
            let lang = node["lang"].as_str().unwrap_or("");
            if lang.is_empty() {
                return Some(node);
            }
            if lang == "base" {
                let value = node["value"].as_str().unwrap_or("");
                if parse_bases_yaml(value).is_some() {
                    if for_text {
                        return Some(json!({"type":"paragraph","children":[]}));
                    }
                    let idx = bases_blocks.len();
                    bases_blocks.push(value.to_string());
                    return Some(json!({
                        "type": "paragraph",
                        "data": {
                            "hName": "div",
                            "hProperties": {
                                "data-qz-bases-codeblock": idx.to_string(),
                                "data-qz-bases-source": owner_slug
                            }
                        },
                        "children": []
                    }));
                }
            }
            if lang == "mermaid" {
                let res = hast_rs::port::hast_value(json!(["diagram", node, "pele"]));
                if !res.is_null() {
                    return Some(res);
                }
                return Some(node);
            }
            if !syntax_cfg.enabled {
                return Some(node);
            }
            let meta = node["meta"].as_str().unwrap_or("");
            let value = node["value"].as_str().unwrap_or("");
            let rendered = render_code_block_html_with_options(value, lang, meta, syntax_cfg);
            Some(json!({"type": "html", "value": rendered}))
        }
        "inlineCode" => {
            if !syntax_cfg.enabled {
                return Some(node);
            }
            let value = node["value"].as_str().unwrap_or("");
            if parse_inline_lang(value).is_some() {
                Some(
                    json!({"type": "html", "value": render_inline_code_html_with_options(value, syntax_cfg)}),
                )
            } else {
                Some(node)
            }
        }
        "math" => {
            if !latex_cfg.enabled {
                return Some(node);
            }
            *has_math = true;
            let raw = node["value"].as_str().unwrap_or("");
            if for_text {
                Some(node)
            } else {
                Some(
                    json!({"type": "html", "value": render_katex_html(raw, true, &latex_cfg.macros, latex_cfg.mathml)}),
                )
            }
        }
        "inlineMath" => {
            if !latex_cfg.enabled {
                return Some(node);
            }
            *has_math = true;
            let raw = node["value"].as_str().unwrap_or("");
            if for_text {
                Some(node)
            } else {
                Some(
                    json!({"type": "html", "value": render_katex_html(raw, false, &latex_cfg.macros, latex_cfg.mathml)}),
                )
            }
        }
        "blockId" => {
            let raw = node["value"].as_str().unwrap_or("");
            let id = block_target(raw.to_string()).unwrap_or_else(|_| format!("^{raw}"));
            Some(json!({"type": "html", "value": format!(r#"<span id="{id}"></span>"#)}))
        }
        _ => {
            let mut next = node;
            if next.get("children").is_some_and(Value::is_array) {
                next["children"] = Value::Array(transform_children(
                    &next["children"],
                    base_url_prefix,
                    tag_links,
                    all_slugs,
                    collected_tags,
                    has_math,
                    latex_cfg,
                    for_text,
                    owner_slug,
                    bases_blocks,
                    syntax_cfg,
                    gfm,
                ));
            }
            Some(next)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn transform_children(
    children: &Value,
    base_url_prefix: &str,
    tag_links: &InlineTagLinks,
    all_slugs: &SlugIndex,
    collected_tags: &mut Vec<String>,
    has_math: &mut bool,
    latex_cfg: &LatexConfig,
    for_text: bool,
    owner_slug: &str,
    bases_blocks: &mut Vec<String>,
    syntax_cfg: &SyntaxHighlightConfig,
    gfm: bool,
) -> Vec<Value> {
    children
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    transform_mdast(
                        c.clone(),
                        base_url_prefix,
                        tag_links,
                        all_slugs,
                        collected_tags,
                        has_math,
                        latex_cfg,
                        for_text,
                        owner_slug,
                        bases_blocks,
                        syntax_cfg,
                        gfm,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn collect_hast_headings(node: &Value, headings: &mut Vec<Value>) {
    if node["type"] == "element"
        && let Some(tag) = node["tagName"].as_str()
        && tag.len() == 2
        && tag.starts_with('h')
        && matches!(tag.as_bytes()[1], b'1'..=b'6')
        && node["properties"]["id"].as_str().is_none_or(str::is_empty)
    {
        headings.push(node.clone());
    }
    if let Some(arr) = node.get("children").and_then(Value::as_array) {
        for ch in arr {
            collect_hast_headings(ch, headings);
        }
    }
}

fn apply_heading_ids(node: &mut Value, ids: &[Value], idx: &mut usize) {
    if node["type"] == "element"
        && let Some(tag) = node["tagName"].as_str()
        && tag.len() == 2
        && tag.starts_with('h')
        && matches!(tag.as_bytes()[1], b'1'..=b'6')
    {
        let has_id = node["properties"]["id"]
            .as_str()
            .is_some_and(|s| !s.is_empty());
        if node["properties"].is_null() {
            node["properties"] = json!({});
        }
        if let Some(p) = node["properties"].as_object_mut() {
            p.remove("dataTocEntry");
            if !has_id && let Some(id_val) = ids.get(*idx).filter(|v| !v.is_null()) {
                p.insert("id".into(), id_val.clone());
            }
        }
        if !has_id {
            *idx += 1;
        }
    }
    if let Some(arr) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in arr {
            apply_heading_ids(ch, ids, idx);
        }
    }
}

fn push_unique_link(outgoing: &mut Vec<String>, link: String) {
    if !outgoing.contains(&link) {
        outgoing.push(link);
    }
}

pub(super) fn percent_decode_str(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn extract_raw_attr(raw: &str, name: &str) -> Option<String> {
    let needle = format!(r#"{name}=""#);
    let idx = raw.find(&needle)?;
    let rest = &raw[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(
        rest[..end]
            .replace("&quot;", "\"")
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">"),
    )
}

fn resolve_wikilink(
    ctx: &ResolveCtx<'_>,
    graph: &SlugGraph,
    raw: &str,
) -> Option<(String, String, String)> {
    let path = percent_decode_str(raw.split('#').next().unwrap_or(""));
    if !path.is_empty()
        && !path.contains('/')
        && let Some(languages) = &graph.language_links
        && let Some(notes) = languages.notes.get(languages.prefix(ctx.file_slug))
    {
        let localized = ResolveCtx::indexed(
            ctx.file_slug,
            ctx.path_slug,
            "shortest",
            &graph.aliases,
            &graph.permalinks,
            notes,
            notes,
        );
        if let Some(result) = localized.resolve(raw)
            && notes.contains(&result.1)
        {
            return Some(result);
        }
    }
    ctx.resolve(raw)
}

fn resolve_links_in_hast(
    node: &mut Value,
    ctx: &ResolveCtx<'_>,
    links: &Value,
    graph: &SlugGraph,
    outgoing: &mut Vec<String>,
) {
    if node["type"] == "raw"
        && let Some(raw) = node["value"].as_str()
        && raw.starts_with(r#"<div class="transclude "#)
        && let Some(url) = extract_raw_attr(raw, "data-url")
    {
        let block = extract_raw_attr(raw, "data-block").unwrap_or_default();
        let alias = extract_raw_attr(raw, "data-embed-alias").unwrap_or_default();
        let target_input = if url.is_empty() {
            format!("{}{}", ctx.file_slug, block)
        } else {
            format!("{url}{block}")
        };
        if let Some((rel, full, simple)) = resolve_wikilink(ctx, graph, &target_input) {
            if !url.is_empty() && !simple.is_empty() && !full.ends_with(".base") {
                push_unique_link(outgoing, simple);
            }
            let esc_full = html_escape_attr(&full);
            let esc_block = html_escape_attr(&block);
            let esc_alias = html_escape_attr(&alias);
            let esc_rel = html_escape_attr(&rel);
            let label = format!("Transclude of {esc_full}{esc_block}");
            node["value"] = json!(format!(
                r#"<div class="transclude internal-embed markdown-embed inline-embed is-loaded" data-url="{esc_full}" data-block="{esc_block}" data-embed-alias="{esc_alias}"><a href="{esc_rel}" data-slug="{esc_full}" class="internal internal-link transclude-inner">{label}</a></div>"#
            ));
        }
        return;
    }
    if node["type"] == "element" {
        let tag = node["tagName"].as_str().unwrap_or("").to_string();
        // The embed wrapper keeps the source as written. Only the nested image resolves its URL.
        if matches!(
            tag.as_str(),
            "a" | "img" | "video" | "audio" | "iframe" | "object" | "source"
        ) {
            let attr = if tag == "a" {
                "href"
            } else if tag == "object" {
                "data"
            } else {
                "src"
            };
            if let Some(raw_val) = node["properties"][attr].as_str().map(str::to_owned) {
                let external = external_value(&raw_val);
                let is_resource = matches!(tag.as_str(), "source" | "object");
                let should_resolve = !external
                    && (!is_resource || !raw_val.is_empty())
                    && (!(is_resource || tag == "a") || !raw_val.starts_with('#'));

                // Players and PDF viewers read `#t=10` and `#page=2` as written.
                let (raw_val, media_fragment) = match raw_val.split_once('#') {
                    Some((path, fragment))
                        if tag != "a" && media_tag(path).is_some_and(|kind| kind != "img") =>
                    {
                        (path.to_string(), format!("#{fragment}"))
                    }
                    _ => (raw_val, String::new()),
                };
                let mut resolved = should_resolve
                    .then(|| {
                        if tag == "a" && wiki_label(node) {
                            resolve_wikilink(ctx, graph, &raw_val)
                        } else {
                            ctx.resolve(&raw_val)
                        }
                    })
                    .flatten()
                    .unwrap_or_else(|| (raw_val.clone(), String::new(), String::new()));
                if !external && matches!(tag.as_str(), "audio" | "video" | "iframe") {
                    if media_tag(&resolved.1).is_some() {
                        push_unique_link(outgoing, resolved.2.clone());
                    }
                    resolved.0.push_str(&media_fragment);
                }
                let decoded_val = percent_decode_str(&raw_val);
                let options = json!({
                    "disableBrokenWikilinks": true,
                    "prettyLinks": true,
                    "externalLinkIcon": links["externalLinkIcon"] != false,
                    "openLinksInNewTab": links["openLinksInNewTab"] == true,
                    "lazyLoad": links["lazyLoad"] == true,
                    "markdownLinkResolution": ctx.strategy,
                });
                if let Some(outgoing_links) =
                    ctx.link_value(node, &options, external, &decoded_val, &resolved)
                {
                    if tag == "img"
                        && !external
                        && !raw_val.starts_with("//")
                        && let Some(target) = graph.image_variants.get(&resolved.1)
                        && let Ok(mut href) =
                            resolve_relative(ctx.file_slug.to_owned(), target.clone())
                    {
                        if let Some(fragment) = resolved.0.find('#') {
                            href.push_str(&resolved.0[fragment..]);
                        }
                        node["properties"]["src"] = json!(href);
                    }
                    if tag == "a"
                        && raw_val.starts_with('#')
                        && let Some(p) = node["properties"].as_object_mut()
                        && p.get("data-slug").and_then(Value::as_str) == Some("")
                    {
                        p.remove("data-slug");
                    }
                    for item in outgoing_links {
                        if let Some(s) = item.as_str() {
                            push_unique_link(outgoing, s.to_string());
                        }
                    }
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            resolve_links_in_hast(ch, ctx, links, graph, outgoing);
        }
    }
}

fn html_escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

fn html_escape_text(s: &str) -> String {
    html_escape_attr(s)
}

fn hast_prop_name(key: &str) -> String {
    match key {
        "className" => "class".into(),
        "htmlFor" => "for".into(),
        "frameBorder" => "frameborder".into(),
        "dataFootnoteRef" => "data-footnote-ref".into(),
        "dataFootnoteBackref" => "data-footnote-backref".into(),
        "ariaDescribedBy" => "aria-describedby".into(),
        "ariaLabel" => "aria-label".into(),
        "tabIndex" => "tabindex".into(),
        other if other.starts_with("data-") || other.starts_with("aria-") => other.to_string(),
        other => {
            let mut out = String::with_capacity(other.len());
            for ch in other.chars() {
                if ch.is_ascii_uppercase()
                    && (other.starts_with("data") || other.starts_with("aria"))
                {
                    out.push('-');
                    out.push(ch.to_ascii_lowercase());
                } else {
                    out.push(ch);
                }
            }
            out
        }
    }
}

// Pretty-code arrives as HTML instead of HAST. Apply the same Preact attribute rules.
fn serialize_pretty_code(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, tail)) = rest.split_once('<') {
        out.push_str(before);
        let Some((tag, after)) = tail.split_once('>') else {
            return raw.into();
        };
        out.push('<');
        let mut tag = tag.replace("=\"\"", "");
        if tag.starts_with("code ") && !tag.contains(" style=") && raw.starts_with("<figure") {
            tag.push_str(r#" style="display:grid;""#);
        }
        if let Some(pos) = tag.find("style=\"").map(|i| i + 7)
            && let Some(n) = tag[pos..].find('"')
            && !tag[pos..pos + n].ends_with(';')
        {
            tag.insert(pos + n, ';')
        }
        out.push_str(&tag);
        out.push('>');
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn hast_to_html(node: &Value) -> String {
    fn write_node(node: &Value, out: &mut String) {
        match node["type"].as_str().unwrap_or_default() {
            "root" => {
                for ch in node["children"].as_array().into_iter().flatten() {
                    write_node(ch, out);
                }
            }
            "text" => {
                if let Some(v) = node["value"].as_str() {
                    out.push_str(&html_escape_text(v));
                }
            }
            "raw" => {
                if let Some(v) = node["value"].as_str() {
                    if v.starts_with("<figure data-rehype-pretty-code-figure")
                        || v.starts_with("<span data-rehype-pretty-code-figure")
                    {
                        out.push_str(&serialize_pretty_code(v));
                    } else {
                        out.push_str(v);
                    }
                }
            }
            "comment" => {
                if let Some(v) = node["value"].as_str() {
                    let _ = write!(out, "<!--{v}-->");
                }
            }
            "element" => {
                let tag = node["tagName"].as_str().unwrap_or("div");
                out.push('<');
                out.push_str(tag);
                if let Some(props) = node["properties"].as_object() {
                    for (k, v) in props {
                        if matches!(k.as_str(), "dataWikilink" | "data-wikilink")
                            || v.is_null()
                            || *v == Value::Bool(false)
                        {
                            continue;
                        }
                        if k == "align"
                            && matches!(tag, "td" | "th")
                            && let Some(align) = v.as_str()
                        {
                            let _ =
                                write!(out, r#" style="text-align:{};""#, html_escape_attr(align));
                            continue;
                        }
                        let name = hast_prop_name(k);
                        if *v == Value::Bool(true) || v == "" {
                            let _ = write!(out, " {name}");
                        } else if let Some(arr) = v.as_array() {
                            let joined = arr
                                .iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ");
                            if !joined.is_empty() {
                                let _ = write!(out, r#" {name}="{}""#, html_escape_attr(&joined));
                            }
                        } else if let Some(s) = v.as_str() {
                            let end = if name == "style" && !s.ends_with(';') {
                                ";"
                            } else {
                                ""
                            };
                            let _ = write!(out, r#" {name}="{}{end}""#, html_escape_attr(s));
                        } else {
                            let _ = write!(out, r#" {name}="{v}""#);
                        }
                    }
                }
                if matches!(
                    tag,
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                ) {
                    out.push_str("/>");
                    return;
                }
                out.push('>');
                for ch in node["children"].as_array().into_iter().flatten() {
                    // The HTML parser discards formatting whitespace between table rows/cells.
                    if matches!(tag, "table" | "thead" | "tbody" | "tfoot" | "tr")
                        && ch["type"] == "text"
                        && ch["value"].as_str().is_some_and(|t| t.trim().is_empty())
                    {
                        continue;
                    }
                    write_node(ch, out);
                }
                let _ = write!(out, "</{tag}>");
            }
            _ => {}
        }
    }
    let mut out = String::new();
    write_node(node, &mut out);
    out
}

fn strip_inline_html_for_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_nl = false;
    let mut i = 0;
    let b = raw.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            if let Some(rel_end) = raw[i..].find('>') {
                let tag_inner = raw[i + 1..i + rel_end].trim().to_ascii_lowercase();
                if matches!(
                    tag_inner.as_str(),
                    "/figcaption"
                        | "/pre"
                        | "/div"
                        | "/p"
                        | "/li"
                        | "/tr"
                        | "/h1"
                        | "/h2"
                        | "/h3"
                        | "/h4"
                        | "/h5"
                        | "/h6"
                        | "br"
                        | "br/"
                        | "br /"
                ) && !out.is_empty()
                    && !out.ends_with(['\n', ' ', '\t'])
                {
                    pending_nl = true;
                }
                i += rel_end + 1;
                continue;
            }
            break;
        }
        if let Some(ch) = raw[i..].chars().next() {
            if pending_nl {
                if !matches!(ch, '\n' | '\r') {
                    out.push('\n');
                }
                pending_nl = false;
            }
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&#x27;", "'")
        .replace("&ldquo;", "“")
        .replace("&#8220;", "“")
        .replace("&rdquo;", "”")
        .replace("&#8221;", "”")
        .replace("&lsquo;", "‘")
        .replace("&#8216;", "‘")
        .replace("&rsquo;", "’")
        .replace("&#8217;", "’")
        .replace("&mdash;", "—")
        .replace("&hellip;", "…")
        .replace("&amp;", "&")
}

#[derive(Clone)]
struct SmartTok {
    kind: &'static str,
    text: String,
}

fn tokenize_smart(s: &str) -> Vec<SmartTok> {
    let mut toks = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        if let Some(ch) = s[i..].chars().next() {
            if ch.is_whitespace() {
                let start = i;
                while i < s.len() {
                    let Some(c) = s[i..].chars().next() else {
                        break;
                    };
                    if !c.is_whitespace() {
                        break;
                    }
                    i += c.len_utf8();
                }
                toks.push(SmartTok {
                    kind: "WhiteSpaceNode",
                    text: s[start..i].to_string(),
                });
            } else if ch.is_alphanumeric() {
                let start = i;
                while i < s.len() {
                    let Some(c) = s[i..].chars().next() else {
                        break;
                    };
                    if !c.is_alphanumeric() {
                        break;
                    }
                    i += c.len_utf8();
                }
                toks.push(SmartTok {
                    kind: "WordNode",
                    text: s[start..i].to_string(),
                });
            } else if s[i..].starts_with("``")
                || s[i..].starts_with("''")
                || s[i..].starts_with("--")
            {
                toks.push(SmartTok {
                    kind: "PunctuationNode",
                    text: s[i..i + 2].to_string(),
                });
                i += 2;
            } else if s[i..].starts_with("...") {
                let start = i;
                while i < b.len() && b[i] == b'.' {
                    i += 1;
                }
                toks.push(SmartTok {
                    kind: "PunctuationNode",
                    text: s[start..i].to_string(),
                });
            } else {
                let next_i = i + ch.len_utf8();
                toks.push(SmartTok {
                    kind: "PunctuationNode",
                    text: s[i..next_i].to_string(),
                });
                i = next_i;
            }
        }
    }
    toks
}

fn apply_smartypants_text(s: &str, prev_boundary: &str, next_boundary: &str) -> String {
    if !s.contains(['\'', '"', '`', '-']) && !s.contains("...") {
        return s.to_string();
    }
    let mut toks = tokenize_smart(s);
    if toks.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    for i in 0..toks.len() {
        let is_smart = matches!(toks[i].text.as_str(), "'" | "\"" | "``" | "''" | "--")
            || (toks[i].text.len() >= 3 && toks[i].text.bytes().all(|b| b == b'.'));
        if !is_smart {
            out.push_str(&toks[i].text);
            continue;
        }
        let prev = if i > 0 {
            toks[i - 1].kind.to_string()
        } else {
            prev_boundary.to_string()
        };
        let next = if i + 1 < toks.len() {
            toks[i + 1].kind.to_string()
        } else {
            next_boundary.to_string()
        };
        let word = if i + 1 < toks.len() {
            toks[i + 1].text.clone()
        } else {
            String::new()
        };
        let after = if i + 2 < toks.len() {
            toks[i + 2].kind.to_string()
        } else {
            String::new()
        };
        // A period closing a sentence remains part of the preceding word before a quote.
        if toks[i].text == "\""
            && i >= 2
            && toks[i - 1].text == "."
            && toks[i - 2].kind == "WordNode"
            && word == "("
        {
            out.push('”');
            continue;
        }
        if let Some(res) = smart_value(&toks[i].text, &prev, &next, word, &after)
            && let Some(rep) = res[0].as_str()
        {
            out.push_str(rep);
            if i + 1 < toks.len()
                && let Some(new_word) = res[1].as_str()
            {
                toks[i + 1].text = new_word.to_string();
            }
        } else {
            out.push_str(&toks[i].text);
        }
    }
    out
}

fn edge_char_kind(node: &Value, from_end: bool) -> &'static str {
    match node["type"].as_str().unwrap_or("") {
        "text" => {
            let s = node["value"].as_str().unwrap_or("");
            let ch = if from_end {
                s.chars().next_back()
            } else {
                s.chars().next()
            };
            match ch {
                Some(c) if c.is_whitespace() => "WhiteSpaceNode",
                Some(c) if c.is_alphanumeric() => "WordNode",
                Some(_) => "PunctuationNode",
                None => "",
            }
        }
        "element" => {
            let tag = node["tagName"].as_str().unwrap_or("");
            if matches!(tag, "code" | "pre" | "kbd" | "samp" | "var" | "math") {
                return "WordNode";
            }
            if let Some(arr) = node["children"].as_array() {
                let iter: Box<dyn Iterator<Item = &Value>> = if from_end {
                    Box::new(arr.iter().rev())
                } else {
                    Box::new(arr.iter())
                };
                for ch in iter {
                    let k = edge_char_kind(ch, from_end);
                    if !k.is_empty() {
                        return k;
                    }
                }
            }
            ""
        }
        _ => "",
    }
}

fn wiki_label(node: &Value) -> bool {
    node["properties"]["dataWikilink"] == true || node["properties"]["data-wikilink"] == true
}

fn apply_smartypants_to_hast(node: &mut Value) {
    // OFM expands wiki labels after SmartyPants, including aliases containing CLI flags.
    if wiki_label(node) {
        return;
    }
    if node["type"] == "element" {
        let tag = node["tagName"].as_str().unwrap_or("");
        if matches!(
            tag,
            "code" | "pre" | "kbd" | "samp" | "var" | "math" | "script" | "style" | "svg"
        ) || classes_vec(node)
            .iter()
            .any(|c| matches!(c.as_str(), "mermaid" | "mermaid-diagram"))
        {
            return;
        }
    }
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let len = children.len();
    for i in 0..len {
        if children[i]["type"] == "text" {
            // OFM removes wiki tokens from the surrounding prose before quote conversion.
            if i >= 2
                && wiki_label(&children[i - 1])
                && children[i - 2]["value"]
                    .as_str()
                    .is_some_and(|s| s.trim_end().ends_with(char::is_alphanumeric))
                && let Some(tail) = children[i]["value"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("'s"))
            {
                children[i]["value"] = json!(format!("‘s{tail}"));
            }
            let prev = if i > 0 {
                edge_char_kind(&children[i - 1], true)
            } else {
                ""
            };
            let next = if i + 1 < len {
                edge_char_kind(&children[i + 1], false)
            } else {
                ""
            };
            let s = children[i]["value"].as_str().unwrap_or("");
            let rep = apply_smartypants_text(s, prev, next);
            if rep != s {
                children[i]["value"] = json!(rep);
            }
        } else if children[i]["type"] == "element" {
            apply_smartypants_to_hast(&mut children[i]);
        }
    }
}

fn apply_block_id_prop(node: &mut Value, id: &str, blocks: &mut HashSet<String>) {
    let lower = id.to_ascii_lowercase();
    let target = block_target(id.to_string()).unwrap_or_else(|_| format!("^{lower}"));
    if node["properties"].is_null() {
        node["properties"] = json!({});
    }
    if let Some(p) = node["properties"].as_object_mut() {
        p.insert("id".into(), json!(target));
    }
    blocks.insert(lower);
}

fn is_shield_el(node: &Value) -> bool {
    let tag = node["tagName"].as_str().unwrap_or("").to_string();
    let wiki = node["properties"]
        .as_object()
        .is_some_and(|p| p.contains_key("dataWikilink") || p.contains_key("data-wikilink"));
    let classes: Vec<String> = node["properties"]["className"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    block_shield(tag, wiki, classes).unwrap_or(false)
}

fn strip_inline_block_ids(node: &mut Value, skip_tail_ptr: Option<usize>) -> Option<String> {
    let mut last: Option<String> = None;
    let children = node.get_mut("children").and_then(Value::as_array_mut)?;
    let len = children.len();
    let mut idx = 0;
    while idx < children.len() {
        let is_last_child = idx + 1 == len;
        let ch = &mut children[idx];
        if ch["type"] == "text" {
            if skip_tail_ptr != Some(idx) && is_last_child {
                let val = ch["value"].as_str().unwrap_or("").to_string();
                if let Ok(id) = block_id(val.clone())
                    && !id.is_empty()
                {
                    let suffix_len = 1 + id.len();
                    let new_val = val[..val.len().saturating_sub(suffix_len)]
                        .trim_end()
                        .to_string();
                    ch["value"] = json!(new_val);
                    last = Some(id);
                    if new_val.is_empty() {
                        children.remove(idx);
                        continue;
                    }
                }
            }
        } else if ch["type"] == "element" {
            let tag = ch["tagName"].as_str().unwrap_or("");
            let nested = matches!(
                tag,
                "p" | "ul"
                    | "ol"
                    | "li"
                    | "blockquote"
                    | "table"
                    | "div"
                    | "section"
                    | "pre"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            );
            if !nested
                && !is_shield_el(ch)
                && let Some(id) = strip_inline_block_ids(ch, None)
            {
                last = Some(id);
            }
        }
        idx += 1;
    }
    last
}

fn apply_block_refs_recursive(node: &mut Value, blocks: &mut HashSet<String>) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let mut i = 0;
    while i < children.len() {
        apply_block_refs_recursive(&mut children[i], blocks);
        let is_block = children[i]["type"] == "element"
            && (children[i]["tagName"] == "blockquote"
                || (children[i]["tagName"] == "div"
                    && children[i]["properties"]["className"]
                        .as_array()
                        .is_some_and(|c| c.iter().any(|v| v == "callout"))));
        if is_block {
            // rehype-obsidian inspects the first text node two siblings ahead.
            let j = i + 2;
            if let Some(sibling) = children.get(j)
                && sibling["tagName"] == "p"
                && sibling["children"][0]["type"] == "text"
                && let Some(text) = sibling["children"][0]["value"].as_str()
                && let Ok(id) = block_id(text.to_string())
                && !id.is_empty()
            {
                apply_block_id_prop(&mut children[i], &id, blocks);
                children.remove(j);
            }
            i += 1;
            continue;
        }
        let tag = children[i]["tagName"].as_str().unwrap_or("").to_string();
        if tag == "table" {
            fn walk_cells(el: &mut Value, last: &mut Option<String>) {
                if el["type"] == "element" {
                    let t = el["tagName"].as_str().unwrap_or("");
                    if matches!(t, "td" | "th")
                        && let Some(id) = strip_inline_block_ids(el, None)
                    {
                        *last = Some(id);
                        return;
                    }
                }
                if let Some(arr) = el.get_mut("children").and_then(Value::as_array_mut) {
                    for ch in arr {
                        walk_cells(ch, last);
                    }
                }
            }
            let mut last = None;
            walk_cells(&mut children[i], &mut last);
            if let Some(id) = last {
                apply_block_id_prop(&mut children[i], &id, blocks);
            }
            i += 1;
            continue;
        }
        if matches!(tag.as_str(), "p" | "li") {
            let tail_is_text = children[i]["children"]
                .as_array()
                .is_some_and(|a| a.last().is_some_and(|c| c["type"] == "text"));
            let skip_idx = tail_is_text
                .then(|| children[i]["children"].as_array().map(|a| a.len() - 1))
                .flatten();
            let inner = strip_inline_block_ids(&mut children[i], skip_idx);
            let mut handled = false;
            if tail_is_text && let Some(arr) = children[i]["children"].as_array_mut() {
                let arr_len = arr.len();
                if let Some(tail) = arr.last_mut() {
                    let val = tail["value"].as_str().unwrap_or("").to_string();
                    if let Ok(id) = block_id(val.clone())
                        && !id.is_empty()
                    {
                        handled = true;
                        let stripped = val[..val.len().saturating_sub(1 + id.len())]
                            .trim_end()
                            .to_string();
                        if stripped.is_empty() && arr_len > 1 {
                            arr.pop();
                            apply_block_id_prop(&mut children[i], &id, blocks);
                        } else if stripped.is_empty() {
                            arr.pop();
                            let prev_el = (0..i).rev().find(|&p| children[p]["type"] == "element");
                            if let Some(p) = prev_el {
                                apply_block_id_prop(&mut children[p], &id, blocks);
                                if tag == "p" {
                                    children.remove(i);
                                    continue;
                                }
                            } else {
                                apply_block_id_prop(&mut children[i], &id, blocks);
                            }
                        } else {
                            tail["value"] = json!(stripped);
                            apply_block_id_prop(&mut children[i], &id, blocks);
                        }
                    }
                }
            }
            if !handled && let Some(id) = inner {
                apply_block_id_prop(&mut children[i], &id, blocks);
            }
        }
        i += 1;
    }
}

fn resolve_block_links(node: &mut Value, blocks: &HashSet<String>) {
    if node["type"] == "element"
        && node["tagName"] == "a"
        && let Some(href) = node["properties"]["href"].as_str().map(str::to_string)
        && let Some(rest) = href.strip_prefix('#')
    {
        let decoded = percent_decode_str(rest);
        if let Some(raw_id) = decoded.strip_prefix('^') {
            let id = raw_id.to_ascii_lowercase();
            if blocks.contains(&id) {
                let target = block_target(id.clone()).unwrap_or_else(|_| format!("^{id}"));
                node["properties"]["href"] = json!(format!("#{target}"));
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            resolve_block_links(ch, blocks);
        }
    }
}

fn apply_block_references(hast: &mut Value) {
    let mut blocks = HashSet::new();
    apply_block_refs_recursive(hast, &mut blocks);
    resolve_block_links(hast, &blocks);
}

fn add_class(node: &mut Value, extra: &[&str]) {
    if node["properties"].is_null() {
        node["properties"] = json!({});
    }
    let Some(props) = node["properties"].as_object_mut() else {
        return;
    };
    let cls = props.entry("className").or_insert_with(|| json!([]));
    if let Some(arr) = cls.as_array_mut() {
        for &c in extra {
            if !arr.iter().any(|x| x.as_str() == Some(c)) {
                arr.push(json!(c));
            }
        }
    }
}

fn has_prop(node: &Value, camel: &str, kebab: &str) -> bool {
    node["properties"]
        .as_object()
        .is_some_and(|p| p.contains_key(camel) || p.contains_key(kebab))
}

fn trim_trailing_space_before_backref(parent: &mut Value) {
    let Some(children) = parent.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let mut i = 0;
    while i < children.len() {
        let is_backref = children[i]["type"] == "element"
            && children[i]["tagName"] == "a"
            && has_prop(&children[i], "dataFootnoteBackref", "data-footnote-backref");
        if is_backref {
            if i > 0 && children[i - 1]["type"] == "text" {
                let trimmed = children[i - 1]["value"]
                    .as_str()
                    .unwrap_or("")
                    .trim_end()
                    .to_string();
                if trimmed.is_empty() {
                    children.remove(i - 1);
                    continue;
                }
                children[i - 1]["value"] = json!(trimmed);
            }
        } else if children[i]["type"] == "element" && children[i]["tagName"] == "p" {
            trim_trailing_space_before_backref(&mut children[i]);
        }
        i += 1;
    }
}

fn apply_footnote_markup(node: &mut Value) {
    if node["type"] == "element" {
        let tag = node["tagName"].as_str().unwrap_or("").to_string();
        if tag == "sup"
            && node["children"].as_array().is_some_and(|children| {
                children.iter().any(|c| {
                    c["type"] == "element"
                        && c["tagName"] == "a"
                        && has_prop(c, "dataFootnoteRef", "data-footnote-ref")
                })
            })
        {
            add_class(node, &["footnote-ref"]);
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                for ch in children {
                    if ch["type"] == "element"
                        && ch["tagName"] == "a"
                        && has_prop(ch, "dataFootnoteRef", "data-footnote-ref")
                    {
                        add_class(ch, &["footnote-link"]);
                        if let Some(kids) = ch.get_mut("children").and_then(Value::as_array_mut)
                            && kids.len() == 1
                            && kids[0]["type"] == "text"
                        {
                            let s = kids[0]["value"].as_str().unwrap_or("");
                            if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                                kids[0]["value"] = json!(format!("[{s}]"));
                            }
                        }
                    }
                }
            }
            return;
        }
        if tag == "a" && has_prop(node, "dataFootnoteBackref", "data-footnote-backref") {
            add_class(node, &["footnote-backref", "footnote-link"]);
            if let Some(kids) = node.get_mut("children").and_then(Value::as_array_mut)
                && kids.len() == 1
                && kids[0]["type"] == "text"
                && kids[0]["value"].as_str() == Some("↩")
            {
                kids[0]["value"] = json!("↩︎");
            }
            return;
        }
        if tag == "section"
            && has_prop(node, "dataFootnotes", "data-footnotes")
            && let Some(children) = node.get_mut("children").and_then(Value::as_array_mut)
        {
            let h_pos = children
                .iter()
                .position(|c| c["type"] == "element" && c["tagName"] == "h2");
            if !children
                .iter()
                .any(|c| c["type"] == "element" && c["tagName"] == "hr")
            {
                let ins = h_pos.map_or(0, |p| p + 1);
                children.insert(
                    ins,
                    json!({"type": "element", "tagName": "hr", "properties": {}, "children": []}),
                );
            }
            for ch in children {
                if ch["type"] == "element"
                    && ch["tagName"] == "ol"
                    && let Some(items) = ch.get_mut("children").and_then(Value::as_array_mut)
                {
                    for item in items {
                        if item["type"] == "element" && item["tagName"] == "li" {
                            if let Some(id) = item["properties"]["id"].as_str().map(str::to_string)
                            {
                                item["properties"]["data-footnote-id"] = json!(id);
                            }
                            trim_trailing_space_before_backref(item);
                        }
                    }
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_footnote_markup(ch);
        }
    }
}

fn classes_vec(node: &Value) -> Vec<String> {
    match &node["properties"]["className"] {
        Value::Array(arr) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Value::String(s) => s.split_whitespace().map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

fn parse_youtube_embed_url(src: &str) -> Option<String> {
    let normalized = if src.starts_with("//") {
        format!("https:{src}")
    } else {
        src.to_string()
    };
    let after_scheme = normalized
        .strip_prefix("https://")
        .or_else(|| normalized.strip_prefix("http://"))?;
    let authority_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port
        .split(':')
        .next()
        .unwrap_or(host_port)
        .to_ascii_lowercase();
    let valid_host = host == "youtu.be"
        || matches!(
            host.as_str(),
            "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "music.youtube.com"
                | "youtube-nocookie.com"
                | "www.youtube-nocookie.com"
                | "m.youtube-nocookie.com"
                | "music.youtube-nocookie.com"
        );
    if !valid_host {
        return None;
    }

    let playlist_id = src
        .char_indices()
        .find_map(|(i, c)| {
            (c == '?' || c == '&')
                .then(|| src[i + 1..].strip_prefix("list="))
                .flatten()
                .map(|rest| {
                    let end = rest.find(['#', '?', '&']).unwrap_or(rest.len());
                    &rest[..end]
                })
                .filter(|id| !id.is_empty())
        })
        .map(str::to_string);

    // Match the rightmost `youtu.be/`, `v/`, `u/<word>/`, `embed/`, `watch?v=`, or `&v=`.
    let bytes = src.as_bytes();
    let mut video_after: Option<usize> = None;
    for i in 0..bytes.len() {
        let tail = &src[i..];
        let matched = ["youtu.be/", "v/", "embed/", "watch?v=", "&v="]
            .iter()
            .find_map(|p| tail.starts_with(p).then_some(i + p.len()))
            .or_else(|| {
                (tail.starts_with("u/")
                    && bytes
                        .get(i + 2)
                        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    && bytes.get(i + 3) == Some(&b'/'))
                .then_some(i + 4)
            });
        if let Some(pos) = matched {
            video_after = Some(pos);
        }
    }
    let video_id = video_after.and_then(|start| {
        let rest = &src[start..];
        let end = rest.find(['#', '&', '?']).unwrap_or(rest.len());
        let candidate = &rest[..end];
        (candidate.len() == 11).then(|| candidate.to_string())
    });

    match (video_id, playlist_id) {
        (Some(v), Some(p)) => Some(format!("https://www.youtube.com/embed/{v}?list={p}")),
        (Some(v), None) => Some(format!("https://www.youtube.com/embed/{v}")),
        (None, Some(p)) => Some(format!(
            "https://www.youtube.com/embed/videoseries?list={p}"
        )),
        (None, None) => None,
    }
}

fn apply_youtube_embeds(node: &mut Value) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    for ch in children.iter_mut() {
        if ch["type"] == "element"
            && ch["tagName"] == "img"
            && let Some(src) = ch["properties"]["src"].as_str()
            && let Some(iframe_src) = parse_youtube_embed_url(src)
        {
            *ch = json!({
                "type": "element",
                "tagName": "iframe",
                "properties": {
                    "className": ["external-embed", "youtube"],
                    "allow": "fullscreen",
                    "frameBorder": "0",
                    "width": "600px",
                    "src": iframe_src
                },
                "children": []
            });
        } else {
            apply_youtube_embeds(ch);
        }
    }
}

fn parse_tweet_url(src: &str) -> Option<(&str, &str)> {
    let rest = src.strip_prefix("https://")?;
    let mut parts = rest.split('/');
    let host = parts.next()?;
    if !matches!(host, "twitter.com" | "x.com" | "mobile.twitter.com") {
        return None;
    }
    let user = parts.next().filter(|u| !u.is_empty())?;
    if parts.next() != Some("status") {
        return None;
    }
    let status_id = parts
        .next()
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))?;
    if parts.next().is_some() {
        return None;
    }
    Some((user, status_id))
}

fn apply_tweet_embeds(node: &mut Value) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    for ch in children.iter_mut() {
        if ch["type"] == "element"
            && ch["tagName"] == "img"
            && let Some(src) = ch["properties"]["src"].as_str()
            && let Some((user, id)) = parse_tweet_url(src)
        {
            *ch = json!({
                "type": "element",
                "tagName": "glint-tweet",
                "properties": {"className": ["external-embed", "twitter"], "data-id": id},
                "children": [{
                    "type": "element",
                    "tagName": "a",
                    "properties": {"href": src},
                    "children": [{"type": "text", "value": format!("Tweet by @{user}")}]
                }]
            });
        } else {
            apply_tweet_embeds(ch);
        }
    }
}

fn apply_mermaid_expand(node: &mut Value) {
    let expand_btn = || {
        json!({
            "type": "element",
            "tagName": "button",
            "properties": {
                "className": ["expand-button"],
                "aria-label": "Expand mermaid diagram",
                "data-view-component": true,
                "disabled": true
            },
            "children": [{
                "type": "element",
                "tagName": "svg",
                "properties": {
                    "width": 16,
                    "height": 16,
                    "viewBox": "0 0 16 16",
                    "fill": "currentColor"
                },
                "children": [{
                    "type": "element",
                    "tagName": "path",
                    "properties": {
                        "d": "M3.72 3.72a.75.75 0 011.06 1.06L2.56 7h10.88l-2.22-2.22a.75.75 0 011.06-1.06l3.5 3.5a.75.75 0 010 1.06l-3.5 3.5a.75.75 0 11-1.06-1.06l2.22-2.22H2.56l2.22 2.22a.75.75 0 11-1.06 1.06l-3.5-3.5a.75.75 0 010-1.06l3.5-3.5z"
                    },
                    "children": []
                }]
            }]
        })
    };
    let popup_container = || {
        json!({
            "type": "element",
            "tagName": "div",
            "properties": {
                "id": "mermaid-container",
                "role": "dialog"
            },
            "children": [{
                "type": "element",
                "tagName": "div",
                "properties": {"id": "mermaid-space"},
                "children": [{
                    "type": "element",
                    "tagName": "div",
                    "properties": {"className": ["mermaid-content"]},
                    "children": []
                }]
            }]
        })
    };

    if node["type"] == "element" && classes_vec(node).iter().any(|c| c == "mermaid-diagram") {
        return;
    }
    let is_pre = node["type"] == "element" && node["tagName"] == "pre";
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    if is_pre
        && let Some(pos) = children.iter().position(|c| {
            c["type"] == "element"
                && c["tagName"] == "code"
                && classes_vec(c).iter().any(|k| k == "mermaid")
        })
    {
        let already = children
            .iter()
            .any(|c| c["type"] == "element" && classes_vec(c).iter().any(|k| k == "expand-button"));
        if !already {
            let code_node = children[pos].take();
            *children = vec![expand_btn(), code_node, popup_container()];
        }
        return;
    }
    for ch in children.iter_mut() {
        if ch["type"] == "element"
            && ch["tagName"] == "div"
            && classes_vec(ch).iter().any(|c| c == "mermaid")
        {
            let diagram = ch.take();
            *ch = json!({
                "type": "element",
                "tagName": "div",
                "properties": {"className": ["mermaid-diagram"]},
                "children": [expand_btn(), diagram, popup_container()]
            });
        } else {
            apply_mermaid_expand(ch);
        }
    }
}

fn apply_checkbox(node: &mut Value) {
    if node["type"] == "element" {
        let tag = node["tagName"].as_str().unwrap_or("");
        if tag == "input" && node["properties"]["type"] == "checkbox" {
            if let Some(p) = node["properties"].as_object_mut() {
                p.insert("disabled".into(), json!(false));
                p.insert(
                    "className".into(),
                    json!(["checkbox-toggle", "task-list-item-checkbox"]),
                );
            }
        } else if tag == "li" && classes_vec(node).iter().any(|c| c == "task-list-item") {
            let checked = node["children"]
                .as_array()
                .and_then(|arr| {
                    arr.iter().find(|c| {
                        c["type"] == "element"
                            && c["tagName"] == "input"
                            && c["properties"]["type"] == "checkbox"
                    })
                })
                .is_some_and(|cb| cb["properties"]["checked"] == true);
            let task_char = node["properties"]
                .get("dataTaskChar")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| if checked { "x".into() } else { String::new() });
            if checked {
                add_class(node, &["is-checked"]);
            }
            if let Some(p) = node["properties"].as_object_mut() {
                p.insert("data-task".into(), json!(task_char));
                p.remove("dataTaskChar");
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_checkbox(ch);
        }
    }
}

fn apply_list_bullets(node: &mut Value) {
    if node["type"] == "element" && node["tagName"] == "ul" {
        add_class(node, &["has-list-bullet"]);
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            for li in children {
                if li["type"] == "element" && li["tagName"] == "li" {
                    let already = li["children"]
                        .as_array()
                        .and_then(|arr| arr.iter().find(|c| c["type"] == "element"))
                        .is_some_and(|c| {
                            c["tagName"] == "span"
                                && classes_vec(c).iter().any(|k| k == "list-bullet")
                        });
                    if !already
                        && let Some(kids) = li.get_mut("children").and_then(Value::as_array_mut)
                    {
                        kids.insert(
                            0,
                            json!({
                                "type": "element",
                                "tagName": "span",
                                "properties": {"className": ["list-bullet"]},
                                "children": []
                            }),
                        );
                    }
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_list_bullets(ch);
        }
    }
}

fn collapse_indicator(kind: &str) -> Value {
    json!({
        "type": "element",
        "tagName": "span",
        "properties": {
            "className": [format!("{kind}-collapse-indicator"), "collapse-indicator", "collapse-icon"],
            "aria-hidden": "true"
        },
        "children": [{
            "type": "element",
            "tagName": "svg",
            "properties": {
                "xmlns": "http://www.w3.org/2000/svg",
                "width": "24",
                "height": "24",
                "viewBox": "0 0 24 24",
                "fill": "none",
                "stroke": "currentColor",
                "stroke-width": "2",
                "stroke-linecap": "round",
                "stroke-linejoin": "round",
                "className": ["svg-icon", "right-triangle"]
            },
            "children": [{
                "type": "element",
                "tagName": "path",
                "properties": {"d": "M3 8L12 17L21 8"},
                "children": []
            }]
        }]
    })
}

fn has_collapse_indicator(node: &Value) -> bool {
    node["children"].as_array().is_some_and(|arr| {
        arr.iter().any(|c| {
            c["type"] == "element" && classes_vec(c).iter().any(|k| k == "collapse-indicator")
        })
    })
}

fn apply_collapse_indicators_lists(node: &mut Value) {
    if node["type"] == "element"
        && node["tagName"] == "li"
        && node["children"].as_array().is_some_and(|arr| {
            arr.iter().any(|c| {
                c["type"] == "element" && matches!(c["tagName"].as_str(), Some("ul" | "ol"))
            })
        })
        && !has_collapse_indicator(node)
    {
        let insert_at = node["children"]
            .as_array()
            .and_then(|arr| {
                let first = arr.iter().position(|c| c["type"] == "element")?;
                let c = &arr[first];
                (c["tagName"] == "span" && classes_vec(c).iter().any(|k| k == "list-bullet"))
                    .then_some(first + 1)
            })
            .unwrap_or(0);
        if let Some(kids) = node.get_mut("children").and_then(Value::as_array_mut) {
            kids.insert(insert_at, collapse_indicator("list"));
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_collapse_indicators_lists(ch);
        }
    }
}

fn apply_collapse_indicators(root: &mut Value) {
    if let Some(children) = root.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            if ch["type"] == "element"
                && let Some(tag) = ch["tagName"].as_str()
                && tag.len() == 2
                && tag.starts_with('h')
                && matches!(tag.as_bytes()[1], b'1'..=b'6')
                && !has_collapse_indicator(ch)
                && let Some(hkids) = ch.get_mut("children").and_then(Value::as_array_mut)
            {
                hkids.insert(0, collapse_indicator("heading"));
            }
        }
    }
    apply_collapse_indicators_lists(root);
}

fn hast_plain_text(node: &Value) -> String {
    if node["type"] == "text" {
        return node["value"].as_str().unwrap_or("").to_string();
    }
    if let Some(arr) = node["children"].as_array() {
        return arr.iter().map(hast_plain_text).collect::<String>();
    }
    String::new()
}

fn apply_heading_data(node: &mut Value) {
    if node["type"] == "element"
        && let Some(tag) = node["tagName"].as_str()
        && tag.len() == 2
        && tag.starts_with('h')
        && matches!(tag.as_bytes()[1], b'1'..=b'6')
        && !has_prop(node, "dataHeading", "data-heading")
    {
        let txt = hast_plain_text(node).trim().to_string();
        if node["properties"].is_null() {
            node["properties"] = json!({});
        }
        if let Some(p) = node["properties"].as_object_mut() {
            let id = if p.contains_key("className") {
                None
            } else {
                p.shift_remove("id")
            };
            p.insert("data-heading".into(), json!(txt));
            if let Some(id) = id {
                p.insert("id".into(), id);
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_heading_data(ch);
        }
    }
}

fn apply_coloured_highlights(node: &mut Value) {
    if node["type"] == "element"
        && node["tagName"] == "mark"
        && let Some(children) = node.get_mut("children").and_then(Value::as_array_mut)
        && let Some(first) = children.first_mut()
        && first["type"] == "text"
    {
        let s = first["value"].as_str().unwrap_or("");
        if let Some(cp) = s.chars().next() {
            let colour = match cp as u32 {
                0x1f534 | 0x1f7e5 => Some("red"),
                0x1f7e0 | 0x1f7e7 => Some("orange"),
                0x1f7e1 | 0x1f7e8 => Some("yellow"),
                0x1f7e2 | 0x1f7e9 => Some("green"),
                0x1f535 | 0x1f7e6 => Some("blue"),
                0x1f7e3 | 0x1f7ea => Some("purple"),
                _ => None,
            };
            if let Some(c) = colour {
                first["value"] = json!(&s[cp.len_utf8()..]);
                if node["properties"].is_null() {
                    node["properties"] = json!({});
                }
                if let Some(p) = node["properties"].as_object_mut() {
                    p.insert("data-highlight".into(), json!(c));
                }
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_coloured_highlights(ch);
        }
    }
}

fn has_math_code(el: &Value) -> bool {
    if el["properties"]["dataLanguage"] == "math" || el["properties"]["data-language"] == "math" {
        return true;
    }
    el["children"].as_array().is_some_and(|arr| {
        arr.iter().any(|c| {
            c["type"] == "element"
                && (classes_vec(c)
                    .iter()
                    .any(|k| matches!(k.as_str(), "math-display" | "language-math"))
                    || c["properties"]["dataLanguage"] == "math"
                    || c["properties"]["data-language"] == "math"
                    || (c["tagName"] == "pre" && has_math_code(c)))
        })
    })
}

fn block_wrapper_name(el: &Value) -> String {
    if el["properties"].get("data-qz-bases-codeblock").is_some() {
        return "pre".into();
    }
    let classes = classes_vec(el);
    if classes
        .iter()
        .any(|c| matches!(c.as_str(), "mermaid-diagram" | "mermaid"))
    {
        return "pre".into();
    }
    if classes
        .iter()
        .any(|c| matches!(c.as_str(), "math-display" | "katex-display"))
    {
        return "div".into();
    }
    let tag = el["tagName"].as_str().unwrap_or("");
    if matches!(tag, "pre" | "figure") && has_math_code(el) {
        return "div".into();
    }
    if tag == "figure"
        && (has_prop(
            el,
            "dataRehypePrettyCodeFigure",
            "data-rehype-pretty-code-figure",
        ) || el["children"].as_array().is_some_and(|arr| {
            arr.iter()
                .any(|c| c["type"] == "element" && c["tagName"] == "pre")
        }))
    {
        return "pre".into();
    }
    if tag == "div" && classes.iter().any(|c| c == "transclude") {
        return "p".into();
    }
    if el["type"] == "raw" {
        let raw = el["value"].as_str().unwrap_or("").trim_start();
        if raw.starts_with("<iframe ") || raw.starts_with("<iframe>") {
            return "iframe".into();
        }
        if raw.starts_with("<figure") && raw.contains("data-rehype-pretty-code-figure") {
            return if raw.contains(r#"data-language="math""#) {
                "div".into()
            } else {
                "pre".into()
            };
        }
        if raw.starts_with("<blockquote") {
            return "blockquote".into();
        }
        if raw.starts_with(r#"<div class="callout"#)
            || raw.starts_with(r#"<span class="katex-display"#)
            || raw.starts_with(r#"<div class="transclude"#)
        {
            return if raw.starts_with(r#"<div class="transclude"#) {
                "p".into()
            } else {
                "div".into()
            };
        }
    }
    if tag.is_empty() {
        "div".into()
    } else {
        tag.to_ascii_lowercase()
    }
}

fn apply_block_wrappers(root: &mut Value) {
    let Some(children) = root.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let elements: Vec<&Value> = children.iter().filter(|c| c["type"] == "element").collect();
    if !elements.is_empty()
        && elements.iter().all(|el| {
            el["tagName"] == "div"
                && classes_vec(el).iter().any(|c| {
                    c.starts_with("el-")
                        && c.len() > 3
                        && c[3..].bytes().all(|b| b.is_ascii_alphanumeric())
                })
        })
    {
        return;
    }
    let old = std::mem::take(children);
    let mut out = Vec::with_capacity(old.len());
    for node in old {
        if node["type"] == "element" {
            let name = block_wrapper_name(&node);
            out.push(json!({
                "type": "element",
                "tagName": "div",
                "properties": {"className": [format!("el-{name}")]},
                "children": [node]
            }));
        } else if node["type"] == "raw" {
            let raw = node["value"].as_str().unwrap_or("").trim();
            if raw.is_empty() || raw.starts_with("<!--") {
                out.push(node);
            } else {
                let name = block_wrapper_name(&node);
                out.push(json!({
                    "type": "element",
                    "tagName": "div",
                    "properties": {"className": [format!("el-{name}")]},
                    "children": [node]
                }));
            }
        } else {
            out.push(node);
        }
    }
    *children = out;
}

fn apply_autolink_headings(node: &mut Value) {
    if node["type"] == "element"
        && let Some(tag) = node["tagName"].as_str()
        && tag.len() == 2
        && tag.starts_with('h')
        && matches!(tag.as_bytes()[1], b'1'..=b'6')
        && let Some(id) = node["properties"]["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        && let Some(children) = node.get_mut("children").and_then(Value::as_array_mut)
    {
        let already = children.iter().any(|c| {
            c["type"] == "element" && c["tagName"] == "a" && c["properties"]["role"] == "anchor"
        });
        if !already {
            children.push(json!({
                "type": "element",
                "tagName": "a",
                "properties": {
                    "role": "anchor",
                    "aria-hidden": "true",
                    "tabIndex": -1,
                    "data-no-popover": "true",
                    "href": format!("#{id}")
                },
                "children": [{
                    "type": "element",
                    "tagName": "svg",
                    "properties": {
                        "width": 18,
                        "height": 18,
                        "viewBox": "0 0 24 24",
                        "fill": "none",
                        "stroke": "currentColor",
                        "stroke-width": "2",
                        "stroke-linecap": "round",
                        "stroke-linejoin": "round"
                    },
                    "children": [
                        {
                            "type": "element",
                            "tagName": "path",
                            "properties": {"d": "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"},
                            "children": []
                        },
                        {
                            "type": "element",
                            "tagName": "path",
                            "properties": {"d": "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"},
                            "children": []
                        }
                    ]
                }]
            }));
        }
        return;
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            apply_autolink_headings(ch);
        }
    }
}

fn wrap_table_containers(node: &mut Value) {
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children.iter_mut() {
            wrap_table_containers(ch);
            if ch["type"] == "element" && ch["tagName"] == "table" {
                let tbl = ch.take();
                *ch = json!({
                    "type": "element",
                    "tagName": "div",
                    "properties": {"className": ["table-container"]},
                    "children": [tbl]
                });
            }
        }
    }
}

fn heading_aliases(tree: &mut Value) {
    fn collect(n: &Value, ids: &mut HashSet<String>) {
        if let Some(id) = n["properties"]["id"].as_str() {
            ids.insert(id.to_owned());
        }
        for child in n["children"].as_array().into_iter().flatten() {
            collect(child, ids)
        }
    }
    fn visit(n: &mut Value, ids: &mut HashSet<String>) {
        if let Some(text) = n["properties"]["data-heading"].as_str() {
            let anchor = text
                .replace([':', '|', '^', '#', '\\'], " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if text != anchor
                && let Ok(mut aliases) = heading_ids(vec![anchor])
                && let Some(alias) = aliases.pop()
                && !alias.is_empty()
                && ids.insert(alias.clone())
                && let Some(kids) = n["children"].as_array_mut()
            {
                kids.insert(0,json!({"type":"element","tagName":"span","properties":{"id":alias,"className":["heading-alias"]},"children":[]}));
            }
        }
        for child in n
            .get_mut("children")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            visit(child, ids)
        }
    }
    let mut ids = HashSet::new();
    collect(tree, &mut ids);
    visit(tree, &mut ids);
}

fn apply_obsidian_and_gfm_hast(
    hast: &mut Value,
    resolve_ctx: &ResolveCtx<'_>,
    links: &Value,
    ofm: bool,
    gfm: bool,
    graph: &SlugGraph,
    outgoing: &mut Vec<String>,
) {
    if ofm {
        apply_block_references(hast);
        apply_media_embeds(hast);
        apply_youtube_embeds(hast);
        apply_tweet_embeds(hast);
        apply_checkbox(hast);
        apply_mermaid_expand(hast);
        apply_footnote_markup(hast);
        apply_list_bullets(hast);
        apply_collapse_indicators(hast);
        apply_coloured_highlights(hast);
    }
    if gfm {
        apply_smartypants_to_hast(hast);
    }
    apply_heading_data(hast);
    heading_aliases(hast);
    apply_block_wrappers(hast);
    wrap_table_containers(hast);
    if gfm {
        apply_autolink_headings(hast);
    }
    resolve_links_in_hast(hast, resolve_ctx, links, graph, outgoing);
}

pub fn transform_markdown_document(
    doc: &ParsedDocMeta,
    slug_graph: &SlugGraph,
    known_tags: &HashSet<String>,
    base_url_prefix: &str,
    macros: &HashMap<String, String>,
) -> io::Result<TransformedDoc> {
    transform_markdown_document_with_syntax(
        doc,
        slug_graph,
        known_tags,
        base_url_prefix,
        macros,
        &SyntaxHighlightConfig::default(),
    )
}

pub fn transform_markdown_document_with_syntax(
    doc: &ParsedDocMeta,
    slug_graph: &SlugGraph,
    known_tags: &HashSet<String>,
    _base_url_prefix: &str,
    macros: &HashMap<String, String>,
    syntax_cfg: &SyntaxHighlightConfig,
) -> io::Result<TransformedDoc> {
    let latex_cfg = LatexConfig {
        mathml: false,
        enabled: true,
        macros: macros.clone(),
    };
    transform_markdown_document_with_options(
        doc,
        slug_graph,
        known_tags,
        &Value::Null,
        &Value::Null,
        syntax_cfg,
        &latex_cfg,
        false,
        None,
    )
}

fn apply_hard_line_breaks(node: &mut Value) {
    let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    for mut child in std::mem::take(children) {
        if child["type"] == "text"
            && let Some(text) = child["value"].as_str()
            && text.contains(['\r', '\n'])
        {
            let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
            for (index, line) in normalized.split('\n').enumerate() {
                if index != 0 {
                    children.push(json!({"type": "break"}));
                }
                if !line.is_empty() {
                    children.push(json!({"type": "text", "value": line}));
                }
            }
        } else {
            apply_hard_line_breaks(&mut child);
            children.push(child);
        }
    }
}

// Keep drawing selectors out of Markdown heading normalization, which
// removes "=" and lowercases case-sensitive element IDs.
fn preserve_drawing_selectors(node: &mut Value) {
    if node["type"] == "wikilink"
        && node["embedded"] == true
        && node["path"]
            .as_str()
            .is_some_and(|p| p.ends_with(".excalidraw") || p.ends_with(".excalidraw.md"))
        && let Some(heading) = node["heading"].as_str()
        && !heading.is_empty()
        && !heading.starts_with('^')
    {
        node["heading"] = json!(format!("^{heading}"));
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            preserve_drawing_selectors(child);
        }
    }
}

pub fn transform_markdown_document_with_options(
    doc: &ParsedDocMeta,
    slug_graph: &SlugGraph,
    known_tags: &HashSet<String>,
    toc: &Value,
    config: &Value,
    syntax_cfg: &SyntaxHighlightConfig,
    latex_cfg: &LatexConfig,
    publishes_inline_tags: bool,
    hooks: Option<(
        &super::build_hooks::BuildHooks,
        &super::build_hooks::HookPage<'_>,
    )>,
) -> io::Result<TransformedDoc> {
    let mut base_url_prefix = path_to_root(doc.slug.clone()).unwrap_or_else(|_| ".".into());
    let known_tags = if let Some(languages) = &slug_graph.language_links {
        let prefix = languages.prefix(&doc.slug);
        if !prefix.is_empty() {
            base_url_prefix.push('/');
            base_url_prefix.push_str(prefix);
        }
        languages.tags.get(prefix).unwrap_or(known_tags)
    } else {
        known_tags
    };
    let entries = config["plugins"].as_array();
    let enabled_plugin = |name: &str| {
        entries.and_then(|entries| {
            let source = format!("@quartz-community/{name}");
            entries
                .iter()
                .find(|p| p["source"] == source && p["enabled"] != false)
        })
    };
    let active = |name| entries.is_none() || enabled_plugin(name).is_some();
    let tag_links = match (active("tag-page"), publishes_inline_tags) {
        (true, true) => InlineTagLinks::Published,
        (true, false) => InlineTagLinks::Existing(known_tags),
        (false, _) => InlineTagLinks::Disabled,
    };
    let ofm_plugin = enabled_plugin("obsidian-flavored-markdown");
    let ofm = entries.is_none() || ofm_plugin.is_some();
    let gfm = active("github-flavored-markdown");
    let hard_line_breaks = enabled_plugin("hard-line-breaks").is_some();
    let strict_line_breaks = !hard_line_breaks
        && ofm_plugin.is_some_and(|plugin| plugin["options"]["strictLineBreaks"] == true);
    let links = &config["configuration"]["links"];
    let markdown = match hooks {
        Some((runner, page)) => runner.pre_markdown(page, &doc.body)?,
        None => std::borrow::Cow::Borrowed(doc.body.as_str()),
    };
    let mut mdast = parse_markdown_value_with_line_breaks(
        &markdown,
        latex_cfg.enabled,
        ofm,
        gfm,
        strict_line_breaks,
    )
    .map_err(io::Error::other)?;
    if let Some((runner, page)) = hooks {
        mdast = runner.markdown_ast(page, mdast)?;
    }
    if active("slides")
        && doc.frontmatter.get("slides").is_some_and(Value::is_boolean)
        && let Some(blocks) = mdast["children"].as_array_mut()
    {
        let lines: Vec<_> = markdown.lines().collect();
        for block in blocks {
            if block["type"] != "thematicBreak" {
                continue;
            }
            if let Some(line) = block["position"]["start"]["line"].as_u64()
                && let Some([before, "---", after]) =
                    lines.get((line as usize).saturating_sub(2)..=line as usize)
                && before.trim().is_empty()
                && after.trim().is_empty()
            {
                block["data"]["hProperties"]["data-slide-break"] = json!("true");
            }
        }
    }
    if enabled_plugin("obsidian-plugin-excalidraw").is_some() {
        preserve_drawing_selectors(&mut mdast);
    }
    let mut labels = Vec::new();
    let mut depths = Vec::new();
    let mut paths = Vec::new();
    collect_headings(
        &mdast,
        false,
        &mut labels,
        &mut depths,
        &mut paths,
        &mut vec![],
    );

    let min_depth = toc["minDepth"].as_u64().unwrap_or(1);
    let max_depth = toc["maxDepth"].as_u64().unwrap_or(3);
    if !(1..=6).contains(&max_depth) || !(1..=max_depth).contains(&min_depth) {
        return Err(io::Error::other(
            "Expected 1 <= minDepth <= maxDepth <= 6 for table-of-contents",
        ));
    }
    // Keep excluded headings in the slug sequence so duplicate IDs still match.
    if min_depth > 1 {
        for depth in &mut depths {
            if depth.parse::<u64>().is_ok_and(|n| n < min_depth) {
                depth.clear();
            }
        }
    }
    let min_entries = toc["minEntries"].as_u64().unwrap_or(1);
    let toc_raw = outline(
        labels.clone(),
        depths,
        max_depth.to_string(),
        min_entries.to_string(),
    )
    .map_err(io::Error::other)?;
    let toc_json: Value = serde_json::from_str(&toc_raw)?;
    let mut toc_entries = Vec::new();
    let show_toc = doc
        .frontmatter
        .get("enableToc")
        .and_then(Value::as_bool)
        .or_else(|| toc["showByDefault"].as_bool())
        .unwrap_or(true);
    if show_toc
        && let (Some(indices), Some(entries)) = (
            toc_json["indices"].as_array(),
            toc_json["entries"].as_array(),
        )
    {
        let emit_toc = !entries.is_empty();
        for (entry_i, (idx_val, ent)) in indices.iter().zip(entries.iter()).enumerate() {
            let pos_opt = idx_val.as_u64().and_then(|v| usize::try_from(v).ok());
            if emit_toc
                && let Some(pos) = pos_opt
                && let Some(path) = paths.get(pos)
            {
                set_heading_toc_attr(&mut mdast, path, entry_i);
            }
            let raw_label = pos_opt
                .and_then(|pos| labels.get(pos))
                .cloned()
                .unwrap_or_else(|| ent["slug"].as_str().unwrap_or("").to_string());
            let text_label = if gfm {
                apply_smartypants_text(&raw_label, "", "")
            } else {
                raw_label
            };
            toc_entries.push(TocEntry {
                depth: ent["depth"].as_u64().unwrap_or(1),
                text: text_label,
                slug: ent["slug"].as_str().unwrap_or("").to_string(),
            });
        }
    }

    let mut collected_tags: Vec<String> = doc
        .frontmatter
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut has_math = false;
    let mut bases_blocks = Vec::new();
    if hard_line_breaks {
        apply_hard_line_breaks(&mut mdast);
    }
    // Build a pre-math MDAST clone so Description (`order: 70`) extracts clean text tokens
    // without KaTeX HTML spans (`order: 80`).
    let mdast_before_math = mdast.clone();
    let transformed_mdast = transform_mdast(
        mdast,
        &base_url_prefix,
        &tag_links,
        &slug_graph.slugs,
        &mut collected_tags,
        &mut has_math,
        latex_cfg,
        false,
        &doc.slug,
        &mut bases_blocks,
        syntax_cfg,
        gfm,
    )
    .unwrap_or_else(|| json!({"type": "root", "children": []}));

    let mut dummy_tags = collected_tags.clone();
    let mut dummy_math = false;
    let mut dummy_bases = Vec::new();
    let transformed_for_text = transform_mdast(
        mdast_before_math,
        &base_url_prefix,
        &tag_links,
        &slug_graph.slugs,
        &mut dummy_tags,
        &mut dummy_math,
        latex_cfg,
        true,
        &doc.slug,
        &mut dummy_bases,
        syntax_cfg,
        gfm,
    );
    let mut hast_for_text = transformed_for_text.map(|m| to_hast_tree(&m));

    let mut hast: Value = to_hast_tree(&transformed_mdast);

    let mut headings = Vec::new();
    collect_hast_headings(&hast, &mut headings);
    if !headings.is_empty() {
        let heading_texts: Vec<String> = headings.iter().map(text_value).collect();
        let assigned_ids = heading_ids(heading_texts).unwrap_or_default();
        for (h, id) in headings.iter_mut().zip(assigned_ids.iter()) {
            if h["properties"].is_null() {
                h["properties"] = json!({});
            }
            h["properties"]["id"] = json!(id);
        }
    }

    let mut toc_sync = Value::Array(
        toc_entries
            .iter()
            .map(|t| json!({"depth": t.depth, "text": t.text, "slug": t.slug}))
            .collect(),
    );
    if let Some(ids) = toc_value(headings, &mut toc_sync) {
        let mut cursor = 0;
        apply_heading_ids(&mut hast, &ids, &mut cursor);
        if let Some(entries) = toc_sync.as_array() {
            for (dst, src) in toc_entries.iter_mut().zip(entries.iter()) {
                if let Some(s) = src["slug"].as_str() {
                    dst.slug = s.to_string();
                }
            }
        }
    }

    let resolve_ctx = ResolveCtx::indexed(
        &doc.slug,
        &doc.path_slug,
        links["markdownLinkResolution"]
            .as_str()
            .unwrap_or("shortest"),
        &slug_graph.aliases,
        &slug_graph.permalinks,
        &slug_graph.pages,
        &slug_graph.slugs,
    );
    let mut outgoing: Vec<String> = Vec::new();
    let apply_hast = |tree: &mut Value, outgoing: &mut Vec<String>| {
        apply_obsidian_and_gfm_hast(tree, &resolve_ctx, links, ofm, gfm, slug_graph, outgoing);
    };
    apply_hast(&mut hast, &mut outgoing);
    for fm_link in &doc.front_links {
        if external_value(fm_link) {
            continue;
        }
        let target_raw = fm_link.split('#').next().unwrap_or("");
        if target_raw.is_empty() {
            continue;
        }
        if let Some((_, _, simple)) = resolve_ctx.resolve(target_raw)
            && !simple.is_empty()
        {
            push_unique_link(&mut outgoing, simple);
        }
    }
    let outgoing_links = outgoing;

    if let Some(h_txt) = hast_for_text.as_mut() {
        apply_hast(h_txt, &mut Vec::new());
    }
    let text_source = hast_for_text.as_ref().unwrap_or(&hast);
    let raw_page_text = text_value_with_raw(text_source, &|raw: &str| {
        if raw.starts_with(r#"<div class="transclude "#)
            && extract_raw_attr(raw, "data-url").is_some_and(|url| url.ends_with(".base"))
        {
            String::new()
        } else {
            strip_inline_html_for_text(raw)
        }
    });

    let fm_desc = doc
        .frontmatter
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let desc_raw = describe(
        raw_page_text.clone(),
        fm_desc.to_string(),
        json!({"descriptionLength": 150, "maxDescriptionLength": 300}).to_string(),
    )
    .map_err(io::Error::other)?;
    let desc_val: Value = serde_json::from_str(&desc_raw)?;
    let description = if active("description") {
        desc_val["description"].as_str().unwrap_or("")
    } else {
        fm_desc
    }
    .to_string();
    let page_text = desc_val["text"]
        .as_str()
        .unwrap_or(&raw_page_text)
        .to_string();

    let body_inner = hast_to_html(&hast);
    let body_html =
        format!(r#"<div class="markdown-preview-view markdown-rendered">{body_inner}</div>"#);

    let mut frontmatter = doc.frontmatter.clone();
    if !collected_tags.is_empty() {
        frontmatter.insert("tags".into(), json!(collected_tags));
    }

    Ok(TransformedDoc {
        slug: doc.slug.clone(),
        relative_path: doc.relative_path.clone(),
        frontmatter,
        hast,
        body_html,
        page_text,
        description,
        toc: toc_entries,
        collapse_toc: false,
        has_math,
        outgoing_links,
        tags: collected_tags,
        bases_blocks,
        property_links: property_links(&doc.frontmatter, &resolve_ctx, slug_graph),
    })
}

#[cfg(test)]
mod tests {
    use super::super::dates::{DateSource, GitRepoCache};
    use super::super::pipeline_meta::{build_slug_graph, parse_doc_metadata};
    use super::*;
    use std::path::Path;

    #[test]
    fn native_heading_ids_preserve_fragments_and_disambiguate_duplicates() {
        let heading = json!({"type":"element","tagName":"h2","properties":{},
            "children":[{"type":"text","value":"Example"}]});
        let mut explicit = heading.clone();
        explicit["properties"]["id"] = json!("custom");
        let ids =
            hast_rs::port::heading_ids_value(vec![explicit, heading.clone(), heading]).unwrap();
        assert_eq!(ids, ["custom", "example", "example-1"]);
    }

    #[test]
    fn wiki_labels_preserve_cli_flags() {
        let mut tree = json!({"type":"root","children":[
            {"type":"text","value":"With "},
            {"type":"element","tagName":"a","properties":{"dataWikilink":true},"children":[{"type":"text","value":"install --latest"}]},
            {"type":"text","value":"'s default -- option"}
        ]});
        apply_smartypants_to_hast(&mut tree);
        assert_eq!(
            hast_to_html(&tree),
            "With <a>install --latest</a>‘s default — option"
        );
    }

    #[test]
    fn preserve_diagram_punctuation() {
        let mut node = json!({"type":"element","tagName":"div","properties":{"className":["mermaid"]},"children":[{"type":"text","value":"A-->B..."}]});
        apply_smartypants_to_hast(&mut node);
        assert_eq!(node["children"][0]["value"], "A-->B...");
    }

    #[test]
    fn transforms_docs_latex_and_syntax_end_to_end_in_pure_rust() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let docs_dir = repo.join("fixtures/site/content");
        let mut cache = GitRepoCache::default();
        let priority = [
            DateSource::Frontmatter,
            DateSource::Git,
            DateSource::Filesystem,
        ];
        let files = vec![
            "features/Latex.md".to_string(),
            "features/syntax highlighting.md".to_string(),
            "features/Mermaid diagrams.md".to_string(),
            "features/Obsidian compatibility.md".to_string(),
        ];
        let mut docs: Vec<ParsedDocMeta> = files
            .iter()
            .map(|f| {
                parse_doc_metadata(
                    &docs_dir,
                    f,
                    &priority,
                    "modified",
                    1_797_117_927_000,
                    &mut cache,
                )
                .unwrap()
            })
            .collect();
        let graph = build_slug_graph(&files, &mut docs).unwrap();
        let tags = HashSet::from(["feature/transformer".to_string()]);
        let macros = HashMap::from([("\\R".to_string(), "\\mathbb{R}".to_string())]);

        let latex_doc =
            transform_markdown_document(&docs[0], &graph, &tags, "..", &macros).unwrap();
        assert!(latex_doc.has_math);
        assert!(latex_doc.body_html.contains(r#"class="katex""#));
        assert!(latex_doc.body_html.contains("math-block is-loaded"));
        assert!(latex_doc.body_html.contains("math-inline is-loaded"));
        assert!(!latex_doc.description.is_empty());

        let syntax_doc =
            transform_markdown_document(&docs[1], &graph, &tags, "..", &macros).unwrap();
        assert!(
            syntax_doc
                .body_html
                .contains("<figure data-rehype-pretty-code-figure>")
        );
        assert!(
            syntax_doc
                .body_html
                .contains(r#"data-token-type="keyword""#)
        );
        assert!(syntax_doc.body_html.contains("src/example.ts"));
        assert!(!syntax_doc.toc.is_empty());

        let mermaid_doc =
            transform_markdown_document(&docs[2], &graph, &tags, "..", &macros).unwrap();
        assert!(
            mermaid_doc
                .body_html
                .contains(r#"<div class="el-pre"><div class="mermaid-diagram">"#)
        );
        assert!(mermaid_doc.body_html.contains(
            r#"<button class="expand-button" aria-label="Expand mermaid diagram" data-view-component disabled>"#
        ));
        assert!(
            mermaid_doc
                .body_html
                .contains(r#"<div id="mermaid-container" role="dialog"><div id="mermaid-space"><div class="mermaid-content"></div></div></div>"#)
        );

        let compat_doc =
            transform_markdown_document(&docs[3], &graph, &tags, "..", &macros).unwrap();
        assert!(compat_doc.body_html.contains(
            r#"<iframe class="external-embed youtube" allow="fullscreen" frameborder="0" width="600px" src="https://www.youtube.com/embed/v5LGaczJaf0"></iframe>"#
        ));
        let tweet =
            r#"<glint-tweet class="external-embed twitter" data-id="1234567890123456789"><a "#;
        assert!(compat_doc.body_html.contains(tweet));
        assert!(
            compat_doc
                .body_html
                .contains(r#"href="https://x.com/example/status/1234567890123456789""#)
        );
        assert!(compat_doc.body_html.contains("Tweet by @example"));
    }

    #[test]
    fn youtube_and_tweet_embed_edge_cases() {
        assert_eq!(
            parse_youtube_embed_url("https://youtu.be/dQw4w9WgXcQ").as_deref(),
            Some("https://www.youtube.com/embed/dQw4w9WgXcQ")
        );
        assert_eq!(
            parse_youtube_embed_url("//www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123").as_deref(),
            Some("https://www.youtube.com/embed/dQw4w9WgXcQ?list=PL123")
        );
        assert_eq!(
            parse_youtube_embed_url("https://www.youtube.com/playlist?list=PL123").as_deref(),
            Some("https://www.youtube.com/embed/videoseries?list=PL123")
        );
        assert_eq!(
            parse_youtube_embed_url("https://pub-0123.r2.dev/Sisifo.webp"),
            None
        );
        assert_eq!(
            parse_youtube_embed_url("https://www.youtube.com/watch?v=short"),
            None
        );
        assert_eq!(
            parse_tweet_url("https://x.com/example/status/1234567890123456789"),
            Some(("example", "1234567890123456789"))
        );
        assert_eq!(
            parse_tweet_url("https://twitter.com/user/status/12345"),
            Some(("user", "12345"))
        );
        assert_eq!(parse_tweet_url("https://example.com/user/status/123"), None);
    }
}
