use super::locales::{counted, label};
mod encrypted;
mod excalidraw;
mod image_assets;
mod parallel;
mod preview;
pub(crate) use preview::Preview;
pub(crate) mod cache;
mod short;
mod standalone;
mod translations;
use super::assets::{
    emit_component_resources_portable, emit_content_assets, emit_favicon_portable,
    emit_pele_assets_portable, emit_static_with_defaults,
};
use super::bases_render::{
    BasesFileRecord, BasesRenderContext, parse_bases_yaml, render_bases_inline_html,
};
use super::build_hooks::HookPage;
use super::dates::{DateSource, GitRepoCache};
use super::latex_render::LatexConfig;
use super::metadata::cname::write as write_cname;
use super::metadata::discovery::discover;
use super::multilingual::{Multilingual, route};
pub(crate) use super::og_render::OgCache;
use super::og_render::{OgCardInput, OgFontBank, OgImageFormat, Template};
use super::pipeline::PipelineConfig;
use super::pipeline_md::{TocEntry, hast_to_html, transform_markdown_document_with_options};
use super::pipeline_meta::{
    LanguageLinks, ParsedDocMeta, SlugGraph, build_slug_graph_with_languages, parse_doc_metadata,
};
use super::syntax_render::SyntaxHighlightConfig;
use chrono::{DateTime, Datelike, Timelike};
use layout_rs::port::layout;
use navigation_rs::port::navigation;
use og_rs::port::og;
use paths_rs::port::{
    is_relative_url, join_segments, path_to_root, resolve_relative, simplify_slug,
    slugify_file_path,
};
use publish_rs::port::publish;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use translations::Translations;

#[derive(Clone, Debug)]
pub struct ProjectSpec {
    pub base_url_override: Option<(String, &'static str)>,
    pub preview_base_path: Option<String>,
    pub jobs: Option<usize>,
    pub no_og: bool,
    pub check_links: bool,
    pub fixed_now_ms: Option<i64>,
    pub config_path: PathBuf,
    pub content_dir: PathBuf,
    pub overrides_dir: Option<PathBuf>,
    pub pack_dir: Option<PathBuf>,
    pub static_dir: Option<PathBuf>,
    pub icon_path: Option<PathBuf>,
    pub pele_dir: Option<PathBuf>,
    pub repo_root: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SiteDoc {
    pub slug: String,
    pub relative_path: Option<String>,
    pub frontmatter: Map<String, Value>,
    pub hast: Option<Value>,
    pub body_html: String,
    #[serde(default)]
    standalone_map: bool,
    short_link: Option<String>,
    pub page_text: String,
    pub description: String,
    pub toc: Vec<TocEntry>,
    pub has_math: bool,
    pub outgoing_links: Vec<String>,
    pub tags: Vec<String>,
    pub unlisted: bool,
    pub encrypted: bool,
    pub created_ms: i64,
    pub modified_ms: i64,
    pub published_ms: i64,
    #[serde(deserialize_with = "super::dates::deserialize_fallback_dates")]
    pub fallback_dates: Vec<&'static str>,
    pub default_date_type: String,
    pub is_folder_or_tag_virtual: bool,
    pub bases_blocks: Vec<String>,
    pub bases_raw_props: Map<String, Value>,
    pub bases_file_tags: Vec<String>,
    pub bases_embeds: Vec<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenLink {
    pub source_slug: String,
    pub target_slug: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BuildStats {
    pub parsed_markdown: usize,
    pub filtered_out: usize,
    pub emitted_files: usize,
    pub broken_links: Vec<BrokenLink>,
}

fn format_short_date(ms: i64, locale: &str) -> (String, String) {
    let dt_utc = DateTime::from_timestamp_millis(ms).unwrap_or_default();
    let dt_local = dt_utc.with_timezone(&chrono::Local);
    let display = super::locales::date(locale, dt_local.date_naive());
    let iso = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt_utc.year(),
        dt_utc.month(),
        dt_utc.day(),
        dt_utc.hour(),
        dt_utc.minute(),
        dt_utc.second(),
        dt_utc.timestamp_subsec_millis()
    );
    (iso, display)
}

fn call_json(raw: Result<String, String>) -> io::Result<Value> {
    let s = raw.map_err(io::Error::other)?;
    serde_json::from_str(&s).map_err(io::Error::other)
}

fn write_slug_file(output_dir: &Path, rel: &str, bytes: &[u8]) -> io::Result<()> {
    let dst = output_dir.join(rel);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, bytes)
}

fn excluded_by(
    cfg: &PipelineConfig,
    fm: &Map<String, Value>,
    rel: &str,
    refs: &[String],
) -> io::Result<Option<&'static str>> {
    if cfg.plugin_options("explicit-publish").is_some()
        && call_json(publish(
            json!(["explicit",{"frontmatter":fm,"relativePath":rel,"referencedBy":refs}])
                .to_string(),
        ))? != true
    {
        return Ok(Some("ExplicitPublish"));
    }
    if cfg.hide_drafts
        && call_json(publish(json!(["draft",{"frontmatter":fm}]).to_string()))? == true
    {
        return Ok(Some("RemoveDraft"));
    }
    Ok(None)
}

fn unlisted(cfg: &PipelineConfig, fm: &Map<String, Value>) -> bool {
    cfg.plugin_options("unlisted-pages").is_some() && fm.get("unlisted") == Some(&Value::Bool(true))
}

// Collect targets before dropping source trees. A transclusion may itself contain embeds.
fn scan_embeds(node: &Value, urls: &mut HashSet<String>) -> bool {
    let mut found =
        node["type"] == "element" && node["properties"]["data-qz-bases-codeblock"].is_string();
    if node["type"] == "raw"
        && let Some(raw) = node["value"].as_str()
        && raw.contains("transclude")
        && let Some(url) = extract_attr(raw, "data-url")
    {
        urls.insert(url);
        found = true;
    }
    if let Some(children) = node["children"].as_array() {
        for child in children {
            found |= scan_embeds(child, urls);
        }
    }
    found
}

fn mark_links_recursive(
    node: &mut Value,
    live: &HashSet<String>,
    removed: &HashMap<String, String>,
    mut broken: Option<&mut Vec<(String, Option<String>)>>,
) -> bool {
    let mut dirty = false;
    if node["type"] == "element" && node["tagName"] == "a" && node["properties"].is_object() {
        let slug = node["properties"]["data-slug"].as_str().map(str::to_string);
        if let Some(target) = slug {
            let attachment = super::pipeline_md::media_tag(&target).is_some();
            let is_live = live.contains(&target) || live.contains(&format!("{target}/index"));
            let reason = removed.get(&target).cloned();
            let generated =
                target == "tags" || target.starts_with("tags/") || target.ends_with("/index");
            if !attachment
                && !is_live
                && !generated
                && let Some(out) = broken.as_deref_mut()
            {
                out.push((target.clone(), reason.clone()));
            }
            if let Some(true) = hast_rs::port::mark_value(
                &mut node["properties"],
                is_live,
                reason.as_deref(),
                generated,
            ) {
                dirty = true;
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            dirty |= mark_links_recursive(ch, live, removed, broken.as_deref_mut());
        }
    }
    dirty
}

fn extract_attr(raw: &str, name: &str) -> Option<String> {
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

fn lookup_page<'a, V>(map: &'a HashMap<String, V>, url: &str) -> Option<(&'a str, &'a V)> {
    let clean = url.trim_start_matches("./");
    if let Some((k, v)) = map.get_key_value(clean) {
        return Some((k.as_str(), v));
    }
    if !clean.contains('/') {
        let suffix = format!("/{clean}");
        let mut matches = map.iter().filter(|(k, _)| k.ends_with(&suffix));
        if let (Some((k, v)), None) = (matches.next(), matches.next()) {
            return Some((k.as_str(), v));
        }
    }
    None
}

struct TranscludeSource {
    title: String,
    hast: Value,
    encrypted: bool,
}

struct EmbedEnv<'a> {
    drawings: Option<&'a excalidraw::Catalog>,
    glint: bool,
    blocks_by_slug: &'a HashMap<String, Vec<String>>,
    base_pages: &'a HashMap<String, standalone::BasePage>,
    canvas_pages: &'a HashMap<String, (String, String)>,
    md_pages: &'a HashMap<String, TranscludeSource>,
    encryption: Option<&'a encrypted::Encryption>,
    files: &'a [BasesFileRecord],
    content_slugs: &'a [String],
    locale: &'a str,
    cfg: &'a PipelineConfig,
    link_resolution: &'a str,
    open_links_in_new_tab: bool,
    external_link_icon: bool,
    lazy_load: bool,
    now_ms: i64,
}

/// Resolves the notes and bases that drawings left for this pass. The host page
/// owns links and IDs, and `visited` carries its ancestors.
fn fill_drawing(
    html: &str,
    page_slug: &str,
    env: &EmbedEnv<'_>,
    counter: &mut usize,
    visited: &mut HashSet<String>,
    id_counts: &mut HashMap<String, usize>,
) -> io::Result<String> {
    const END: &str = "></glint-embed>";
    let mut parts = html.split(excalidraw::EMBED);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let Some((attributes, rest)) = part.split_once(END) else {
            continue;
        };
        // Repeated embeds multiply with every level, so bound the whole page.
        let used = id_counts.entry(String::new()).or_default();
        *used += 1;
        let mut node = json!({"type": "raw", "value": format!(r#"<div class="transclude" {attributes}></div>"#)});
        if *used <= 4096
            && replace_bases_in_hast(&mut node, page_slug, env, counter, visited, id_counts)?
        {
            let filled = node["value"].as_str().unwrap_or_default();
            match env.drawings {
                Some(catalog) => out.push_str(&catalog.safe_html(filled)),
                None => out.push_str(filled),
            }
        } else {
            out.push_str("Unavailable");
        }
        out.push_str(rest);
    }
    Ok(out)
}

fn lookup_md_page<'a>(
    md_pages: &'a HashMap<String, TranscludeSource>,
    url: &str,
) -> Option<(&'a str, &'a TranscludeSource)> {
    let clean = url.trim_start_matches("./");
    if let Some(hit) = lookup_page(md_pages, clean) {
        return Some(hit);
    }
    if let Some((stem, ext)) = clean.rsplit_once('.')
        && !ext.is_empty()
        && !stem.ends_with('/')
    {
        return lookup_page(md_pages, stem);
    }
    None
}

fn rebase_hast_attr(node: &mut Value, attr: &str, root_rel: &str, target_dir: &str) {
    let Some(val) = node["properties"][attr].as_str().map(str::to_string) else {
        return;
    };
    let (path_part, suffix) = match val.find(['#', '?']) {
        Some(idx) => (&val[..idx], &val[idx..]),
        None => (val.as_str(), ""),
    };
    if !is_relative_url(path_part.to_string()).unwrap_or(false) {
        return;
    }
    let trailing_slash = path_part.ends_with('/') && path_part != ".";
    let mut parts: Vec<&str> = target_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in path_part.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined_target = parts.join("/");
    if let Ok(mut rebased) = join_segments(vec![root_rel.to_string(), joined_target]) {
        if trailing_slash && !rebased.ends_with('/') {
            rebased.push('/');
        }
        rebased.push_str(suffix);
        node["properties"][attr] = json!(rebased);
    }
}

fn normalize_hast_element(node: &mut Value, cur_base: &str, new_base: &str) {
    if node["type"] != "element" {
        return;
    }
    let root_rel = path_to_root(cur_base.to_string()).unwrap_or_else(|_| ".".into());
    let target_dir = new_base.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    rebase_hast_attr(node, "src", &root_rel, target_dir);
    rebase_hast_attr(node, "href", &root_rel, target_dir);
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            normalize_hast_element(ch, cur_base, new_base);
        }
    }
}

fn block_of_hast(node: &Value) -> &Value {
    if node["type"] == "element"
        && node["tagName"] == "div"
        && node["properties"]["className"]
            .as_array()
            .is_some_and(|arr| {
                arr.iter().any(|c| {
                    c.as_str().is_some_and(|s| {
                        s.starts_with("el-")
                            && s.len() > 3
                            && s[3..].bytes().all(|b| b.is_ascii_alphanumeric())
                    })
                })
            })
        && let Some(first_el) = node["children"]
            .as_array()
            .and_then(|arr| arr.iter().find(|c| c["type"] == "element"))
    {
        return first_el;
    }
    node
}

fn heading_has_id(el: &Value, target_id: &str) -> bool {
    if el["properties"]["id"]
        .as_str()
        .is_some_and(|id| id == target_id)
    {
        return true;
    }
    el["children"].as_array().is_some_and(|arr| {
        arr.iter().any(|c| {
            c["type"] == "element"
                && c["tagName"] == "span"
                && c["properties"]["id"]
                    .as_str()
                    .is_some_and(|id| id == target_id)
        })
    })
}

fn slice_heading_section(children: &[Value], target_id: &str) -> Option<Vec<Value>> {
    let mut start_idx: Option<usize> = None;
    let mut start_depth: Option<u8> = None;
    let mut end_idx = children.len();
    for (i, ch) in children.iter().enumerate() {
        let el = block_of_hast(ch);
        let tag = el["tagName"].as_str().unwrap_or("");
        if el["type"] != "element"
            || tag.len() != 2
            || !tag.starts_with('h')
            || !matches!(tag.as_bytes()[1], b'1'..=b'6')
        {
            continue;
        }
        let depth = tag.as_bytes()[1] - b'0';
        match (start_idx, start_depth) {
            (None, _) => {
                if heading_has_id(el, target_id) {
                    start_idx = Some(i);
                    start_depth = Some(depth);
                }
            }
            (Some(_), Some(sd)) if depth <= sd => {
                end_idx = i;
                break;
            }
            _ => {}
        }
    }
    let s_idx = start_idx?;
    Some(children[s_idx..end_idx].to_vec())
}

fn find_block_node(node: &Value, target_id: &str) -> Option<Value> {
    if node["type"] == "element"
        && node["properties"]["id"]
            .as_str()
            .is_some_and(|id| id.eq_ignore_ascii_case(target_id))
    {
        if node["tagName"] == "li" {
            return Some(json!({
                "type": "element",
                "tagName": "ul",
                "properties": {},
                "children": [node.clone()]
            }));
        }
        return Some(node.clone());
    }
    if let Some(children) = node["children"].as_array() {
        for ch in children {
            if let Some(found) = find_block_node(ch, target_id) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_hast_ids(node: &Value, ids: &mut HashSet<String>) {
    if node["type"] == "element" {
        if let Some(id) = node["properties"]["id"].as_str().filter(|s| !s.is_empty()) {
            ids.insert(id.to_string());
        }
        if matches!(node["tagName"].as_str(), Some("svg" | "math")) {
            return;
        }
    }
    for ch in node["children"].as_array().into_iter().flatten() {
        collect_hast_ids(ch, ids);
    }
}

fn rewrite_scoped_ids(node: &mut Value, ids: &HashSet<String>, prefix: &str, page_href: &str) {
    if node["type"] == "element" {
        if let Some(props) = node.get_mut("properties").and_then(Value::as_object_mut) {
            if let Some(id) = props.get("id").and_then(Value::as_str).map(str::to_string)
                && ids.contains(&id)
            {
                props.insert("id".into(), json!(format!("{prefix}{id}")));
            }
            if let Some(href) = props
                .get("href")
                .and_then(Value::as_str)
                .map(str::to_string)
                && let Some(raw_frag) = href.strip_prefix('#').filter(|s| !s.is_empty())
            {
                let decoded = raw_frag;
                if ids.contains(decoded) {
                    props.insert("href".into(), json!(format!("#{prefix}{decoded}")));
                } else if !page_href.is_empty() {
                    props.insert("href".into(), json!(format!("{page_href}{href}")));
                }
            }
            for attr in [
                "ariaDescribedBy",
                "aria-describedby",
                "ariaLabelledBy",
                "aria-labelledby",
                "ariaControls",
                "aria-controls",
                "ariaOwns",
                "aria-owns",
                "ariaDetails",
                "aria-details",
                "ariaFlowTo",
                "aria-flowto",
                "htmlFor",
                "for",
                "headers",
            ] {
                if let Some(val) = props.get(attr).cloned() {
                    let next = match val {
                        Value::Array(arr) => Some(Value::Array(
                            arr.into_iter()
                                .map(|v| {
                                    let s = v.as_str().unwrap_or_default();
                                    if ids.contains(s) {
                                        json!(format!("{prefix}{s}"))
                                    } else {
                                        json!(s)
                                    }
                                })
                                .collect(),
                        )),
                        Value::String(s) => Some(Value::String(
                            s.split_whitespace()
                                .map(|t| {
                                    if ids.contains(t) {
                                        format!("{prefix}{t}")
                                    } else {
                                        t.to_string()
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(" "),
                        )),
                        _ => None,
                    };
                    if let Some(v) = next {
                        props.insert(attr.into(), v);
                    }
                }
            }
        }
        if matches!(node["tagName"].as_str(), Some("svg" | "math")) {
            return;
        }
    }
    for ch in node
        .get_mut("children")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        rewrite_scoped_ids(ch, ids, prefix, page_href);
    }
}

fn next_scope_prefix(target_slug: &str, counts: &mut HashMap<String, usize>) -> String {
    let tail = target_slug.rsplit('/').next().unwrap_or(target_slug);
    let mut base = String::new();
    let mut prev_dash = false;
    for ch in tail.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '-' {
            base.push(lower);
            prev_dash = false;
        } else if !prev_dash && !base.is_empty() {
            base.push('-');
            prev_dash = true;
        }
    }
    let clean = base.trim_matches('-');
    let key = if clean.is_empty() {
        "transclude".to_string()
    } else {
        clean.to_string()
    };
    let count = counts.entry(key.clone()).or_insert(0);
    *count += 1;
    if *count == 1 {
        format!("{key}--")
    } else {
        format!("{key}-{count}--")
    }
}

fn obsidian_embed_html(
    target_slug: &str,
    block: &str,
    alias: &str,
    title: &str,
    inner_html: &str,
    href: &str,
    locale: &str,
) -> String {
    let link_to_original = label(locale, "original");
    let esc_href = html_escape(href);
    format!(
        r#"<div class="transclude internal-embed markdown-embed inline-embed is-loaded" data-url="{}" data-block="{}" data-embed-alias="{}"><div class="embed-title markdown-embed-title">{}</div><div class="markdown-embed-content"><div class="markdown-preview-view markdown-rendered">{inner_html}</div></div><a href="{esc_href}" class="internal internal-link transclude-src">{link_to_original}</a><a href="{esc_href}" class="markdown-embed-link" aria-label="{link_to_original}" data-no-popover="true"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="svg-icon lucide-maximize-2"><path d="M15 3h6v6"></path><path d="m21 3-7 7"></path><path d="m3 21 7-7"></path><path d="M9 21H3v-6"></path></svg></a></div>"#,
        html_escape(target_slug),
        html_escape(block),
        html_escape(alias),
        html_escape(title),
    )
}

fn replace_bases_in_hast(
    node: &mut Value,
    page_slug: &str,
    env: &EmbedEnv<'_>,
    counter: &mut usize,
    visited: &mut HashSet<String>,
    id_counts: &mut HashMap<String, usize>,
) -> io::Result<bool> {
    if node["type"] == "element"
        && let Some(idx_str) = node["properties"]["data-qz-bases-codeblock"].as_str()
        && let Ok(block_idx) = idx_str.parse::<usize>()
    {
        let owner_slug = node["properties"]["data-qz-bases-source"]
            .as_str()
            .unwrap_or(page_slug);
        if let Some(raw_yaml) = env
            .blocks_by_slug
            .get(owner_slug)
            .and_then(|v| v.get(block_idx))
            && let Some(data) = parse_bases_yaml(raw_yaml)
        {
            let prefix = if owner_slug != page_slug {
                format!("bases-embed-{block_idx}")
            } else {
                format!("bases-{block_idx}")
            };
            let ctx = BasesRenderContext {
                glint: env.glint,
                files: env.files,
                all_slugs: env.content_slugs,
                content_slugs: env.content_slugs,
                page_slug,
                owner_slug,
                locale: env.locale,
                link_resolution: env.link_resolution,
                tag_pages: true,
                open_links_in_new_tab: env.open_links_in_new_tab,
                external_link_icon: env.external_link_icon,
                lazy_load: env.lazy_load,
                now_ms: env.now_ms,
            };
            let html = render_bases_inline_html(&data, &ctx, None, false, &prefix);
            node["tagName"] = json!("div");
            node["properties"] = json!({"className": ["bases-page", "bases-inline"]});
            node["children"] = json!([{"type": "raw", "value": html}]);
            *counter += 1;
            return Ok(true);
        }
    }
    if node["type"] == "raw"
        && let Some(raw) = node["value"].as_str()
        && raw.contains("transclude")
        && let Some(url) = extract_attr(raw, "data-url")
    {
        if let Some((target_slug, page)) = lookup_page(env.base_pages, &url)
            && env
                .encryption
                .is_none_or(|e| e.can_embed(page_slug, target_slug))
        {
            let block = extract_attr(raw, "data-block").unwrap_or_default();
            let view_name = (!block.is_empty()).then(|| block.trim_start_matches('#').to_string());
            let idx = *counter;
            *counter += 1;
            let ctx = BasesRenderContext {
                glint: env.glint,
                files: env.files,
                all_slugs: env.content_slugs,
                content_slugs: env.content_slugs,
                page_slug,
                owner_slug: page_slug,
                locale: env.locale,
                link_resolution: env.link_resolution,
                tag_pages: true,
                open_links_in_new_tab: env.open_links_in_new_tab,
                external_link_icon: env.external_link_icon,
                lazy_load: env.lazy_load,
                now_ms: env.now_ms,
            };
            let inner = render_bases_inline_html(
                &page.data,
                &ctx,
                view_name.as_deref(),
                false,
                &format!("bases-{idx}"),
            );
            node["value"] = json!(format!(
                r#"<div class="bases-page bases-inline">{inner}</div>"#
            ));
            return Ok(true);
        }
        if let Some((target_slug, (title, body_html))) = lookup_page(env.canvas_pages, &url)
            && env
                .encryption
                .is_none_or(|e| e.can_embed(page_slug, target_slug))
        {
            let block = extract_attr(raw, "data-block").unwrap_or_default();
            let alias = extract_attr(raw, "data-embed-alias").unwrap_or_default();
            let href = resolve_relative(page_slug.to_string(), target_slug.to_string())
                .unwrap_or_else(|_| target_slug.to_string());
            let prefix = next_scope_prefix(target_slug, id_counts);
            let base = href.rsplit_once('/').map_or("", |(dir, _)| dir);
            if body_html.starts_with(excalidraw::START) {
                let Some(catalog) = env.drawings else {
                    return Ok(false);
                };
                let selected = catalog.partial(target_slug, &block, body_html, visited)?;
                if selected == "Unavailable" {
                    node["value"] = json!("Unavailable");
                    return Ok(true);
                }
                visited.insert(target_slug.to_owned());
                let selected =
                    fill_drawing(&selected, page_slug, env, counter, visited, id_counts)?;
                visited.remove(target_slug);
                let viewer = excalidraw::inline_viewer(&selected, &alias);
                node["value"] = json!(format!(
                    r#"{viewer}<a class="internal" href="{}">{}</a>"#,
                    html_escape(&href),
                    excalidraw::label(
                        ListingScope::new(Some(env.cfg), page_slug, env.locale).locale,
                        "Open drawing"
                    )
                ));
                return Ok(true);
            }
            let body = standalone::scoped_html(body_html, &prefix, base);
            let nested = visited.insert(target_slug.to_owned());
            let body = fill_drawing(&body, page_slug, env, counter, visited, id_counts)?;
            if nested {
                visited.remove(target_slug);
            }
            node["value"] = json!(obsidian_embed_html(
                target_slug,
                &block,
                &alias,
                title,
                &format!(
                    r#"<article class="canvas-page" data-glint-plugin="canvas-page" data-glint-component="CanvasPage">{body}</article>"#
                ),
                &href,
                env.locale
            ));
            return Ok(true);
        }
        if let Some((target_slug, source)) = lookup_md_page(env.md_pages, &url)
            && (!source.encrypted || env.encryption.is_some())
        {
            let block = extract_attr(raw, "data-block").unwrap_or_default();
            let alias = extract_attr(raw, "data-embed-alias").unwrap_or_default();
            if !visited.insert(target_slug.to_string()) {
                node["value"] = json!(format!(
                    r#"<div class="transclude internal-embed markdown-embed inline-embed is-loaded" data-url="{}" data-block="{}" data-embed-alias="{}"><p style="color: var(--secondary);">Circular transclusion detected: {}</p></div>"#,
                    html_escape(target_slug),
                    html_escape(&block),
                    html_escape(&alias),
                    html_escape(target_slug),
                ));
                return Ok(true);
            }
            let extracted: Option<(String, Vec<Value>)> =
                if let Some(ref_id) = block.strip_prefix("#^") {
                    find_block_node(&source.hast, &format!("^{ref_id}"))
                        .map(|b| (String::new(), vec![b]))
                } else if let Some(head_id) = block.strip_prefix('#') {
                    source.hast["children"]
                        .as_array()
                        .and_then(|kids| slice_heading_section(kids, head_id))
                        .map(|slice| (String::new(), slice))
                } else {
                    Some((
                        source.title.clone(),
                        source.hast["children"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default(),
                    ))
                };
            let Some((embed_title, mut items)) = extracted else {
                visited.remove(target_slug);
                return Ok(false);
            };
            for item in &mut items {
                normalize_hast_element(item, page_slug, target_slug);
                replace_bases_in_hast(item, page_slug, env, counter, visited, id_counts)?;
            }
            visited.remove(target_slug);

            let simple_target =
                simplify_slug(target_slug.to_string()).unwrap_or_else(|_| target_slug.to_string());
            let page_href = resolve_relative(page_slug.to_string(), simple_target)
                .unwrap_or_else(|_| target_slug.to_string());
            let full_href = format!("{page_href}{block}");
            let mut ids = HashSet::new();
            for item in &items {
                collect_hast_ids(item, &mut ids);
            }
            if !ids.is_empty() {
                let prefix = next_scope_prefix(target_slug, id_counts);
                for item in &mut items {
                    rewrite_scoped_ids(item, &ids, &prefix, &page_href);
                }
            }
            let mut inner_html = items.iter().map(hast_to_html).collect::<String>();
            let mut embed_title = embed_title;
            if source.encrypted {
                let enc = env.encryption.ok_or(io::ErrorKind::InvalidData)?;
                if !enc.can_embed(page_slug, target_slug) {
                    // The host owns the preview root. Keep the payload and title behind the lock.
                    inner_html = enc.locked_html(target_slug, &inner_html, false)?;
                    embed_title.clear();
                }
            }
            node["value"] = json!(obsidian_embed_html(
                target_slug,
                &block,
                &alias,
                &embed_title,
                &inner_html,
                &full_href,
                env.locale,
            ));
            return Ok(true);
        }
    }
    let mut dirty = false;
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for ch in children {
            dirty |= replace_bases_in_hast(ch, page_slug, env, counter, visited, id_counts)?;
        }
    }
    Ok(dirty)
}

/// Published media files as Bases records.
fn bases_attachments(
    cfg: &PipelineConfig,
    content_dir: &Path,
    all_files: &[String],
    docs: &[SiteDoc],
    files: &mut Vec<BasesFileRecord>,
) -> io::Result<()> {
    // Do not reveal the names of files that only a protected or unlisted note shows.
    let mut hidden = HashSet::new();
    for doc in docs.iter().filter(|doc| doc.encrypted || doc.unlisted) {
        hidden.extend(doc.outgoing_links.iter().cloned());
        for embed in &doc.bases_embeds {
            let target = embed.trim_matches(['[', ']']);
            let target = target.split('#').next().unwrap_or(target);
            hidden.insert(
                slugify_file_path(target.trim_start_matches(['.', '/']).into(), false)
                    .map_err(io::Error::other)?,
            );
        }
    }
    for rel in all_files {
        if super::pipeline_md::media_tag(rel).is_none()
            || excluded_by(cfg, &Map::new(), rel, &[])?.is_some()
        {
            continue;
        }
        let slug = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
        if hidden
            .iter()
            .any(|h| slug == *h || slug.ends_with(&format!("/{h}")))
        {
            continue;
        }
        let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
        let (basename, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
        let data = fs::metadata(content_dir.join(rel))?;
        let ms = |time: io::Result<std::time::SystemTime>| {
            let age = time.ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
            i64::try_from(age.as_millis()).ok()
        };
        files.push(BasesFileRecord {
            slug,
            title: name.clone(),
            basename: basename.into(),
            ext: ext.into(),
            fullname: name.clone(),
            path: rel.clone(),
            folder: rel.rsplit_once('/').map_or("/", |(dir, _)| dir).into(),
            tags: Vec::new(),
            links: Vec::new(),
            embeds: Vec::new(),
            backlinks: Vec::new(),
            created_ms: ms(data.created()).or_else(|| ms(data.modified())),
            modified_ms: ms(data.modified()),
            size: Some(data.len()),
            raw_properties: Map::new(),
            unlisted: false,
            is_base_file: false,
            is_attachment: true,
            name,
        });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn resolve_bases_blocks_in_docs(
    content_dir: &Path,
    all_files: &[String],
    drawings: Option<&excalidraw::Catalog>,
    cfg: &PipelineConfig,
    docs: &mut [SiteDoc],
    graph_all_slugs: &[String],
    base_pages: &HashMap<String, standalone::BasePage>,
    md_pages: &HashMap<String, TranscludeSource>,
    encryption: Option<&encrypted::Encryption>,
    now_ms: i64,
) -> io::Result<()> {
    let mut backlinks: HashMap<String, Vec<String>> = HashMap::new();
    for doc in docs.iter() {
        if doc.unlisted || doc.slug.ends_with(".base") {
            continue;
        }
        let mut seen = HashSet::new();
        for target in &doc.outgoing_links {
            if seen.insert(target.clone()) {
                backlinks
                    .entry(target.clone())
                    .or_default()
                    .push(doc.slug.clone());
            }
        }
    }

    let mut files: Vec<BasesFileRecord> = Vec::new();
    let mut blocks_by_slug: HashMap<String, Vec<String>> = HashMap::new();
    for doc in docs.iter_mut() {
        if !doc.bases_blocks.is_empty() {
            blocks_by_slug.insert(doc.slug.clone(), std::mem::take(&mut doc.bases_blocks));
        }
        let Some(rel) = doc.relative_path.as_ref() else {
            continue;
        };
        let filename = rel.rsplit('/').next().unwrap_or(rel);
        let (basename, ext) = match filename.rsplit_once('.') {
            Some((b, e)) if !b.is_empty() => (b.to_string(), e.to_string()),
            _ => (filename.to_string(), String::new()),
        };
        let name = if ext == "md" {
            basename.clone()
        } else {
            filename.to_string()
        };
        let folder = rel
            .rsplit_once('/')
            .map(|(f, _)| f.to_string())
            .unwrap_or_else(|| "/".into());
        let tag_pages_set: HashSet<String> = doc
            .bases_file_tags
            .iter()
            .filter_map(|t| {
                let trimmed = t.trim_start_matches('#');
                slugify_file_path(format!("{trimmed}.md"), false)
                    .ok()
                    .map(|s| format!("tags/{s}"))
            })
            .collect();
        let links: Vec<String> = doc
            .outgoing_links
            .iter()
            .filter(|l| !tag_pages_set.contains(*l))
            .cloned()
            .collect();
        let title = doc
            .frontmatter
            .get("title")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| basename.clone());

        let base = base_pages.get(&doc.slug);
        let field = |key: &str, fallback: String| {
            base.and_then(|b| b.file[key].as_str())
                .map(str::to_owned)
                .unwrap_or(fallback)
        };
        files.push(BasesFileRecord {
            slug: doc.slug.clone(),
            title,
            name: field("name", name),
            basename: field("basename", basename),
            fullname: field("fullname", filename.to_string()),
            path: field("path", rel.clone()),
            folder: field("folder", folder),
            ext: field("ext", ext),
            tags: std::mem::take(&mut doc.bases_file_tags),
            links,
            embeds: if doc.encrypted {
                Vec::new()
            } else {
                doc.bases_embeds.clone()
            },
            backlinks: backlinks.get(&doc.slug).cloned().unwrap_or_default(),
            created_ms: Some(doc.created_ms),
            modified_ms: Some(doc.modified_ms),
            size: doc.size_bytes,
            raw_properties: std::mem::take(&mut doc.bases_raw_props),
            unlisted: doc.unlisted,
            is_base_file: base.is_some(),
            is_attachment: false,
        });
    }
    if !base_pages.is_empty() || !blocks_by_slug.is_empty() {
        bases_attachments(cfg, content_dir, all_files, docs, &mut files)?;
    }

    let mut content_slugs: Vec<String> = docs.iter().map(|d| d.slug.clone()).collect();
    let mut seen: HashSet<&str> = docs.iter().map(|d| d.slug.as_str()).collect();
    for s in graph_all_slugs {
        if !s.ends_with(".base") && seen.insert(s) {
            content_slugs.push(s.clone());
        }
    }

    let links_cfg = &cfg.raw_config["configuration"]["links"];
    let link_resolution = links_cfg["markdownLinkResolution"]
        .as_str()
        .unwrap_or("shortest");
    let open_links_in_new_tab = links_cfg["openLinksInNewTab"] == Value::Bool(true);
    let external_link_icon = links_cfg["externalLinkIcon"] != Value::Bool(false);
    let lazy_load = links_cfg["lazyLoad"] == Value::Bool(true);

    let mut canvas_pages: HashMap<String, (String, String)> = HashMap::new();
    for doc in docs.iter() {
        if (doc.slug.ends_with(".canvas")
            || (!doc.unlisted && doc.body_html.starts_with(excalidraw::START)))
            && !doc.encrypted
            && !doc.body_html.is_empty()
        {
            let title = doc
                .frontmatter
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Canvas")
                .to_string();
            canvas_pages.insert(doc.slug.clone(), (title, doc.body_html.clone()));
        }
    }

    let env = EmbedEnv {
        drawings,
        glint: super::pipeline::glint_design(&cfg.raw_config),
        blocks_by_slug: &blocks_by_slug,
        base_pages,
        canvas_pages: &canvas_pages,
        md_pages,
        encryption,
        files: &files,
        content_slugs: &content_slugs,
        locale: &cfg.locale,
        cfg,
        link_resolution,
        open_links_in_new_tab,
        external_link_icon,
        lazy_load,
        now_ms,
    };

    for doc in docs.iter_mut() {
        if let Some(page) = base_pages.get(&doc.slug) {
            let data = &page.data;
            doc.standalone_map = env.glint
                && !doc.encrypted
                && data.views.iter().any(|view| view.view_type == "map");
            let ctx = BasesRenderContext {
                glint: env.glint,
                files: &files,
                all_slugs: &content_slugs,
                content_slugs: &content_slugs,
                page_slug: &doc.slug,
                owner_slug: &doc.slug,
                locale: &cfg.locale,
                link_resolution,
                tag_pages: true,
                open_links_in_new_tab,
                external_link_icon,
                lazy_load,
                now_ms,
            };
            doc.body_html =
                super::bases_render::render_bases_page(data, &ctx, &mut doc.outgoing_links);
            continue;
        }
        let mut counter = 0usize;
        let mut visited = HashSet::from([doc.slug.clone()]);
        let mut id_counts = HashMap::new();
        if let Some(hast) = doc.hast.as_mut()
            && replace_bases_in_hast(
                hast,
                &doc.slug,
                &env,
                &mut counter,
                &mut visited,
                &mut id_counts,
            )?
        {
            doc.body_html = format!(
                r#"<div class="markdown-preview-view markdown-rendered">{}</div>"#,
                hast_to_html(hast)
            );
        }
        if drawings.is_some() && doc.body_html.contains(excalidraw::EMBED) {
            doc.body_html = fill_drawing(
                &doc.body_html,
                &doc.slug,
                &env,
                &mut counter,
                &mut visited,
                &mut id_counts,
            )?;
        }
        if doc.body_html.contains(excalidraw::START) {
            // Drawings can bring formulas into pages that have none of their own.
            doc.has_math |= doc.body_html.contains(r#"class="katex"#);
        }
    }

    Ok(())
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

struct ListingScope<'a> {
    settings: Option<&'a Multilingual>,
    prefix: &'a str,
    locale: &'a str,
}

impl<'a> ListingScope<'a> {
    fn new(cfg: Option<&'a PipelineConfig>, slug: &str, fallback: &'a str) -> Self {
        let settings = cfg.and_then(|cfg| cfg.multilingual.as_ref());
        let Some(settings) = settings else {
            return Self {
                settings,
                prefix: "",
                locale: fallback,
            };
        };
        let language = settings.for_path(slug);
        Self {
            settings: Some(settings),
            prefix: settings.prefix(language),
            locale: &language.locale,
        }
    }

    fn includes(&self, slug: &str) -> bool {
        self.settings
            .is_none_or(|settings| settings.prefix(settings.for_path(slug)) == self.prefix)
    }

    fn local_slug<'s>(&self, slug: &'s str) -> &'s str {
        if self.prefix.is_empty() {
            return slug;
        }
        slug.strip_prefix(self.prefix)
            .and_then(|path| path.strip_prefix('/'))
            .unwrap_or(slug)
    }
}

fn markdown_page_type(cfg: &PipelineConfig, slug: &str) -> &'static str {
    let scope = ListingScope::new(Some(cfg), slug, &cfg.locale);
    let local_slug = scope.local_slug(slug);
    if is_tag_route(local_slug) {
        "tag"
    } else if local_slug.ends_with("/index") && cfg.plugin_options("folder-page").is_some() {
        "folder"
    } else {
        "content"
    }
}

fn is_tag_route(slug: &str) -> bool {
    slug == "tags" || slug.starts_with("tags/")
}

fn page_list_tags_html(current_slug: &str, tags: &[String], prefix: &str) -> String {
    let mut out = String::from(r#"<ul class="tags">"#);
    for tag in tags {
        let target = route(prefix, &format!("tags/{tag}"));
        let href = resolve_relative(current_slug.to_string(), target.clone()).unwrap_or(target);
        let _ = write!(
            out,
            r#"<li><a class="internal tag-link" href="{href}">{}</a></li>"#,
            html_escape(tag)
        );
    }
    out.push_str("</ul>");
    out
}

struct DocSummary<'a> {
    slug: &'a str,
    title: Option<&'a str>,
    is_virtual_listing: bool,
}

mod widgets;

fn tag_page_for<'a>(index: &RenderIndex<'a>, tag: &str, prefix: &str) -> Option<&'a str> {
    let slug = route(prefix, &format!("tags/{tag}"));
    index
        .page(&slug)
        .or_else(|| index.page(&format!("{slug}/index")))
        .map(|p| p.slug)
}

fn tag_covers(parent: &str, tag: &str) -> bool {
    tag.strip_prefix(parent)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

struct RenderIndex<'a> {
    translations: Translations<'a>,
    listings: HashMap<&'a str, String>,
    recent: Option<widgets::Recent<'a>>,
    pages: Vec<DocSummary<'a>>,
    by_slug: HashMap<&'a str, usize>,
    backlinks: HashMap<&'a str, Vec<usize>>,
}

impl<'a> RenderIndex<'a> {
    fn page(&self, slug: &str) -> Option<&DocSummary<'a>> {
        self.by_slug.get(slug).map(|&idx| &self.pages[idx])
    }

    fn breadcrumb_title(&self, slug: &str) -> Option<&'a str> {
        self.page(slug)
            .filter(|p| !p.is_virtual_listing)
            .and_then(|p| p.title)
    }

    fn has_page(&self, slug: &str) -> bool {
        self.by_slug.contains_key(slug)
    }

    // Quartz's navigation trie only contains a tags folder for authored pages.
    fn tag_index_crumb(&self, doc: &SiteDoc, scope: &ListingScope<'_>) -> bool {
        doc.is_folder_or_tag_virtual
            && scope.local_slug(&doc.slug) == "tags/index"
            && self
                .listings
                .keys()
                .any(|slug| scope.includes(slug) && scope.local_slug(slug).starts_with("tags/"))
    }

    fn new(docs: &'a [SiteDoc], config: Option<&PipelineConfig>) -> Self {
        let recent = config.and_then(|c| c.plugin_options("recent-notes"));
        let mut listings = HashMap::new();
        let mut pages = Vec::with_capacity(docs.len());
        let mut by_slug = HashMap::with_capacity(docs.len());
        let mut backlinks: HashMap<&str, Vec<usize>> = HashMap::new();
        for (idx, d) in docs.iter().enumerate() {
            if !d.is_folder_or_tag_virtual
                && !d.encrypted
                && let Some(cfg) = config
            {
                let dates = cfg.plugin_options("created-modified-date").is_some();
                let scope = ListingScope::new(Some(cfg), &d.slug, &cfg.locale);
                let tag = is_tag_route(scope.local_slug(&d.slug));
                if tag && cfg.plugin_options("tag-page").is_some() {
                    listings.insert(
                        d.slug.as_str(),
                        tag_page_list_html(&d.slug, docs, &scope, dates),
                    );
                } else if !tag
                    && scope.local_slug(&d.slug) != "index"
                    && d.slug.ends_with("/index")
                    && cfg.plugin_options("folder-page").is_some()
                {
                    listings.insert(
                        d.slug.as_str(),
                        folder_page_list_html(&d.slug, docs, &scope, dates),
                    );
                }
            }
            by_slug.entry(d.slug.as_str()).or_insert(idx);
            pages.push(DocSummary {
                slug: &d.slug,
                title: d.frontmatter.get("title").and_then(Value::as_str),
                is_virtual_listing: d.is_folder_or_tag_virtual,
            });
            if !d.unlisted {
                for link in &d.outgoing_links {
                    let sources = backlinks.entry(link).or_default();
                    if sources.last() != Some(&idx) {
                        sources.push(idx);
                    }
                }
            }
        }
        Self {
            translations: Translations::default(),
            pages,
            by_slug,
            backlinks,
            listings,
            recent: recent.map(|opts| widgets::Recent::new(docs, opts)),
        }
    }
}

fn note_properties_vnode(
    doc: &SiteDoc,
    index: &RenderIndex<'_>,
    glint_design: bool,
    prefix: &str,
    heading_label: &str,
) -> Option<Value> {
    if doc.is_folder_or_tag_virtual || doc.relative_path.is_none() {
        return None;
    }
    let show_override = doc
        .frontmatter
        .get("quartz-properties")
        .or_else(|| doc.frontmatter.get("quartzProperties"))
        .and_then(|v| match v {
            Value::Bool(b) => Some(*b),
            Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
            Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        });
    if show_override == Some(false) {
        return None;
    }
    let collapsed = doc
        .frontmatter
        .get("quartz-properties-collapse")
        .or_else(|| doc.frontmatter.get("quartzPropertiesCollapse"))
        .and_then(|v| match v {
            Value::Bool(b) => Some(*b),
            Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
            Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        })
        .unwrap_or(false);

    let included = ["description", "tags", "aliases"];
    let entries: Vec<(&str, &Value)> = included
        .iter()
        .filter_map(|&k| doc.frontmatter.get(k).map(|v| (k, v)))
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut rows_html = String::new();
    for (key, value) in &entries {
        let ptype = match *key {
            "tags" => "tags",
            "aliases" => "aliases",
            _ if value.is_array() => "multitext",
            _ if value.is_boolean() => "checkbox",
            _ if value.is_number() => "number",
            _ => "text",
        };
        let (icon_name, icon_svg) = match ptype {
            "tags" => (
                "tags",
                r#"<path d='M13.172 2a2 2 0 0 1 1.414.586l6.71 6.71a2.4 2.4 0 0 1 0 3.408l-4.592 4.592a2.4 2.4 0 0 1-3.408 0l-6.71-6.71A2 2 0 0 1 6 9.172V3a1 1 0 0 1 1-1z'/><path d='M2 7v6.172a2 2 0 0 0 .586 1.414l6.71 6.71a2.4 2.4 0 0 0 3.191.193'/><circle cx='10.5' cy='6.5' r='.5' fill='currentColor'/>"#,
            ),
            "aliases" => (
                "forward",
                r#"<path d='m15 17 5-5-5-5'/><path d='M4 18v-2a4 4 0 0 1 4-4h12'/>"#,
            ),
            _ => (
                "text",
                r#"<path d='M21 5H3'/><path d='M15 12H3'/><path d='M17 19H3'/>"#,
            ),
        };

        let val_html = if value.is_null() || value.as_array().is_some_and(Vec::is_empty) {
            r#"<div class="metadata-input-longtext"><span class="note-properties-empty">—</span></div>"#.to_string()
        } else if ptype == "tags" {
            let items: Vec<String> = match value {
                Value::Array(arr) => arr
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .collect(),
                Value::String(s) => vec![s.clone()],
                other => vec![other.to_string()],
            };
            let mut pills =
                String::from(r#"<div class="multi-select-container note-properties-list">"#);
            for tag in items {
                let page_slug = tag_page_for(index, &tag, prefix);
                let esc = html_escape(&tag);
                if let Some(target) = page_slug {
                    let href = resolve_relative(
                        doc.slug.clone(),
                        simplify_slug(target.to_string()).unwrap_or_else(|_| target.to_string()),
                    )
                    .unwrap_or_else(|_| target.to_string());
                    let _ = write!(
                        pills,
                        r#"<div class="multi-select-pill"><div class="multi-select-pill-content"><a href="{href}" class="internal tag-link note-properties-tag">{esc}</a></div></div>"#
                    );
                } else {
                    let _ = write!(
                        pills,
                        r#"<div class="multi-select-pill"><div class="multi-select-pill-content"><span class="tag-link note-properties-tag">{esc}</span></div></div>"#
                    );
                }
            }
            pills.push_str("</div>");
            pills
        } else if ptype == "aliases" || ptype == "multitext" {
            let items: Vec<&Value> = match value {
                Value::Array(arr) => arr.iter().collect(),
                other => vec![other],
            };
            let mut pills =
                String::from(r#"<div class="multi-select-container note-properties-list">"#);
            for item in items {
                let inner = match item {
                    Value::String(s) => format!(
                        r#"<span class="note-properties-text">{}</span>"#,
                        html_escape(s)
                    ),
                    Value::Number(n) => {
                        format!(r#"<span class="note-properties-number">{n}</span>"#)
                    }
                    Value::Bool(b) => format!(r#"<span class="note-properties-text">{b}</span>"#),
                    _ => format!(
                        r#"<span class="note-properties-text">{}</span>"#,
                        html_escape(&item.to_string())
                    ),
                };
                let _ = write!(
                    pills,
                    r#"<div class="multi-select-pill"><div class="multi-select-pill-content">{inner}</div></div>"#
                );
            }
            pills.push_str("</div>");
            pills
        } else {
            let s = value
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string());
            format!(
                r#"<div class="metadata-input-longtext"><span class="note-properties-text">{}</span></div>"#,
                html_escape(&s)
            )
        };

        let _ = write!(
            rows_html,
            r#"<div class="note-properties-row metadata-property" data-property-key="{key}"><div class="note-properties-key metadata-property-key"><span class="metadata-property-icon" aria-hidden="true"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="svg-icon lucide-{icon_name}">{icon_svg}</svg></span><span class="metadata-property-key-input">{key}</span></div><div class="note-properties-value metadata-property-value" data-property-type="{ptype}">{val_html}</div></div>"#
        );
    }

    let cls = if collapsed {
        "note-properties metadata-container is-collapsed"
    } else {
        "note-properties metadata-container"
    };
    let count = entries.len();
    let heading_label = html_escape(heading_label);
    let heading = if glint_design {
        format!(
            r#"<div class="note-properties-title metadata-properties-title">{heading_label} <span class="note-properties-count">({count})</span></div>"#
        )
    } else {
        format!(
            r#"<div class="note-properties-title metadata-properties-title">{heading_label}</div><span class="note-properties-count">{count}</span>"#
        )
    };
    let inner = format!(
        r#"<summary class="note-properties-header metadata-properties-heading"><div class="collapse-indicator collapse-icon"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="0" stroke-linecap="round" stroke-linejoin="round" class="svg-icon right-triangle" aria-hidden="true"><path d="M3 8L12 17L21 8"></path></svg></div>{heading}</summary><div class="metadata-content"><div class="metadata-properties">{rows_html}</div></div>"#
    );
    let mut props = Map::new();
    props.insert("className".into(), json!(cls));
    if !collapsed {
        props.insert("open".into(), json!(true));
    }
    props.insert(
        "data-collapsed".into(),
        json!(if collapsed { "true" } else { "false" }),
    );
    props.insert("data-property-count".into(), json!(count.to_string()));
    props.insert("dangerouslySetInnerHTML".into(), json!({"__html": inner}));
    Some(with_attr(
        json!({"t": "details", "p": Value::Object(props)}),
        "note-properties",
        "NotePropertiesComponent",
    ))
}

fn doc_title(doc: &SiteDoc) -> &str {
    doc.frontmatter
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(&doc.slug)
}

fn sort_docs_folder_first(docs: &mut [&SiteDoc]) {
    docs.sort_by(|a, b| {
        let a_folder = a.slug.ends_with("/index");
        let b_folder = b.slug.ends_with("/index");
        b_folder
            .cmp(&a_folder)
            .then_with(|| b.modified_ms.cmp(&a.modified_ms))
    });
}

fn list_time(ms: i64, locale: &str, dates: bool) -> String {
    if !dates {
        return String::new();
    }
    let (iso, display) = format_short_date(ms, locale);
    format!(r#"<time datetime="{iso}">{display}</time>"#)
}

fn folder_page_list_html(
    current_slug: &str,
    docs: &[SiteDoc],
    scope: &ListingScope<'_>,
    dates: bool,
) -> String {
    let prefix = current_slug.strip_suffix("index").unwrap_or(current_slug);
    let mut children: Vec<(&str, String, i64, Vec<String>, bool)> = Vec::new();
    let mut subfolders: BTreeMap<String, Vec<&SiteDoc>> = BTreeMap::new();

    for d in docs
        .iter()
        .filter(|d| !d.unlisted && !d.is_folder_or_tag_virtual && scope.includes(&d.slug))
    {
        let file_slug = d
            .relative_path
            .as_deref()
            .and_then(|r| slugify_file_path(r.to_string(), false).ok())
            .unwrap_or_else(|| d.slug.clone());
        if !file_slug.starts_with(prefix) || file_slug == current_slug {
            continue;
        }
        let rest = &file_slug[prefix.len()..];
        let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if segs.len() == 1 {
            children.push((
                d.slug.as_str(),
                doc_title(d).to_string(),
                d.modified_ms,
                d.tags.clone(),
                d.slug.ends_with("/index"),
            ));
        } else if segs.len() >= 2 {
            subfolders.entry(segs[0].to_string()).or_default().push(d);
        }
    }

    for (sub_name, sub_docs) in &subfolders {
        let sub_idx_slug = format!("{prefix}{sub_name}/index");
        if let Some(real_idx) = sub_docs.iter().find(|d| d.slug == sub_idx_slug) {
            children.push((
                real_idx.slug.as_str(),
                doc_title(real_idx).to_string(),
                real_idx.modified_ms,
                real_idx.tags.clone(),
                true,
            ));
        } else if let Some(virtual_doc) = docs.iter().find(|d| d.slug == sub_idx_slug) {
            let max_mod = sub_docs.iter().map(|d| d.modified_ms).max().unwrap_or(0);
            children.push((
                virtual_doc.slug.as_str(),
                doc_title(virtual_doc).to_string(),
                max_mod,
                Vec::new(),
                true,
            ));
        }
    }

    children.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| b.2.cmp(&a.2)));

    let count = children.len();
    let mut list_items = String::new();
    for (slug, title, modified_ms, tags, _) in children {
        let target = resolve_relative(
            current_slug.to_string(),
            simplify_slug(slug.to_string()).unwrap_or_else(|_| slug.to_string()),
        )
        .unwrap_or_else(|_| slug.to_string());
        let time = list_time(modified_ms, scope.locale, dates);
        let tags_ul = page_list_tags_html(current_slug, &tags, scope.prefix);
        let _ = write!(
            list_items,
            r#"<li class="section-li"><div class="section"><p class="meta">{time}</p><div class="desc"><h2><a href="{target}" class="internal">{title}</a></h2></div>{tags_ul}</div></li>"#,
            title = html_escape(&title)
        );
    }
    let count_msg = counted(scope.locale, "underFolder", count);
    format!(
        r#"<div class="page-listing"><p>{count_msg}</p><div><ul class="section-ul">{list_items}</ul></div></div>"#
    )
}

fn tag_page_list_html(
    current_slug: &str,
    docs: &[SiteDoc],
    scope: &ListingScope<'_>,
    dates: bool,
) -> String {
    let local_slug = scope.local_slug(current_slug);
    let is_tag_index = matches!(local_slug, "tags/index" | "tags");
    if is_tag_index {
        let mut tag_set: HashSet<String> = HashSet::new();
        for d in docs
            .iter()
            .filter(|d| !d.unlisted && !d.is_folder_or_tag_virtual && scope.includes(&d.slug))
        {
            for tag in &d.tags {
                let mut acc = String::new();
                for (i, part) in tag.split('/').enumerate() {
                    if i > 0 {
                        acc.push('/');
                    }
                    acc.push_str(part);
                    tag_set.insert(acc.clone());
                }
            }
        }
        let mut tags: Vec<String> = tag_set.into_iter().collect();
        tags.sort();
        let mut sections = String::new();
        for t in &tags {
            let mut pages: Vec<&SiteDoc> = docs
                .iter()
                .filter(|d| !d.unlisted && !d.is_folder_or_tag_virtual && scope.includes(&d.slug))
                .filter(|d| d.tags.iter().any(|x| tag_covers(t, x)))
                .collect();
            sort_docs_folder_first(&mut pages);
            let has_child = tags.iter().any(|other| other != t && tag_covers(t, other));
            let target_slug = if has_child {
                format!("tags/{t}/index")
            } else {
                format!("tags/{t}")
            };
            let href =
                resolve_relative(current_slug.to_string(), route(scope.prefix, &target_slug))
                    .unwrap_or_else(|_| t.to_string());
            let mut list_items = String::new();
            for page in pages.iter().take(10) {
                let title = page
                    .frontmatter
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or(&page.slug);
                let page_href = resolve_relative(
                    current_slug.to_string(),
                    simplify_slug(page.slug.clone()).unwrap_or_else(|_| page.slug.clone()),
                )
                .unwrap_or_else(|_| page.slug.clone());
                let time = list_time(page.modified_ms, scope.locale, dates);
                let tags_ul = page_list_tags_html(current_slug, &page.tags, scope.prefix);
                let _ = write!(
                    list_items,
                    r#"<li class="section-li"><div class="section"><p class="meta">{time}</p><div class="desc"><h3><a href="{page_href}" class="internal">{title}</a></h3></div>{tags_ul}</div></li>"#,
                    title = html_escape(title)
                );
            }
            let intro = docs
                .iter()
                .find(|d| {
                    !d.unlisted
                        && !d.encrypted
                        && !d.is_folder_or_tag_virtual
                        && scope.includes(&d.slug)
                        && scope
                            .local_slug(&d.slug)
                            .strip_prefix("tags/")
                            .is_some_and(|slug| {
                                slug == t || slug.strip_suffix("/index") == Some(t.as_str())
                            })
                })
                .map(|d| {
                    d.body_html
                        .strip_prefix(r#"<div class="markdown-preview-view markdown-rendered">"#)
                        .and_then(|v| v.strip_suffix("</div>"))
                        .unwrap_or(&d.body_html)
                })
                .filter(|s| !s.is_empty())
                .map(|s| format!("<p>{s}</p>"))
                .unwrap_or_default();
            let count = pages.len();
            let mut count_msg = counted(scope.locale, "underTag", count);
            if count > 10 {
                let _ = write!(count_msg, " <span>{}</span>", label(scope.locale, "first"));
            }
            let _ = write!(
                sections,
                r#"<div><h2><a class="internal tag-link" href="{href}">{t}</a></h2>{intro}<div class="page-listing"><p>{count_msg}</p><ul class="section-ul">{list_items}</ul></div></div>"#,
                t = html_escape(t)
            );
        }
        let total_msg = counted(scope.locale, "total", tags.len());
        return format!(r#"<p>{total_msg}</p><div>{sections}</div>"#);
    }

    let tag_name = local_slug
        .strip_prefix("tags/")
        .unwrap_or("")
        .strip_suffix("/index")
        .unwrap_or(local_slug.strip_prefix("tags/").unwrap_or(""));

    let mut matched: Vec<&SiteDoc> = docs
        .iter()
        .filter(|d| !d.unlisted && !d.is_folder_or_tag_virtual && scope.includes(&d.slug))
        .filter(|d| d.tags.iter().any(|t| tag_covers(tag_name, t)))
        .collect();
    sort_docs_folder_first(&mut matched);

    let count = matched.len();
    let mut list_items = String::new();
    for page in &matched {
        let title = page
            .frontmatter
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&page.slug);
        let target = resolve_relative(
            current_slug.to_string(),
            simplify_slug(page.slug.clone()).unwrap_or_else(|_| page.slug.clone()),
        )
        .unwrap_or_else(|_| page.slug.clone());
        let time = list_time(page.modified_ms, scope.locale, dates);
        let tags_ul = page_list_tags_html(current_slug, &page.tags, scope.prefix);
        let _ = write!(
            list_items,
            r#"<li class="section-li"><div class="section"><p class="meta">{time}</p><div class="desc"><h2><a href="{target}" class="internal">{title}</a></h2></div>{tags_ul}</div></li>"#,
            title = html_escape(title)
        );
    }
    let summary = counted(scope.locale, "underTag", count);
    format!(
        r#"<div class="page-listing"><p>{summary}</p><div><ul class="section-ul">{list_items}</ul></div></div>"#
    )
}

pub fn generate_virtual_pages(
    docs: &mut Vec<SiteDoc>,
    locale: &str,
    now_ms: i64,
) -> io::Result<()> {
    generate_lists(docs, locale, now_ms, None, None)
}
fn generate_lists(
    docs: &mut Vec<SiteDoc>,
    locale: &str,
    now_ms: i64,
    session: Option<&Preview>,
    cfg: Option<&PipelineConfig>,
) -> io::Result<()> {
    let dates = cfg.is_none_or(|c| c.plugin_options("created-modified-date").is_some());
    let base_count = docs.len();
    let files_json: Vec<Value> = docs
        .iter()
        .map(|d| {
            json!({
                "slug": d.slug,
                "relativePath": d.relative_path,
                "unlisted": d.unlisted,
                "frontmatter": d.frontmatter,
            })
        })
        .collect();

    let folder_label = label(locale, "folder");

    let folders_res = call_json(layout(
        json!(["folders", {"files": files_json, "count": base_count, "prefix": false, "folderLabel": folder_label}]).to_string(),
    ))?;
    let mut virtual_folder_indices = Vec::new();
    if cfg.is_none_or(|c| c.plugin_options("folder-page").is_some())
        && let Some(folder_pages) = folders_res[0].as_array()
    {
        for p in folder_pages {
            let slug = p["slug"].as_str().unwrap_or("").to_string();
            if cfg.and_then(|cfg| cfg.multilingual.as_ref()).is_some()
                && is_tag_route(ListingScope::new(cfg, &slug, locale).local_slug(&slug))
            {
                continue;
            }
            let title = p["title"].as_str().unwrap_or("").to_string();
            let mut fm = Map::new();
            fm.insert("title".into(), json!(title));
            virtual_folder_indices.push(docs.len());
            docs.push(SiteDoc {
                body_html: String::new(),
                standalone_map: false,
                slug,
                relative_path: None,
                frontmatter: fm,
                hast: None,
                page_text: String::new(),
                description: String::new(),
                toc: Vec::new(),
                has_math: false,
                outgoing_links: Vec::new(),
                tags: Vec::new(),
                unlisted: false,
                encrypted: false,
                created_ms: now_ms,
                modified_ms: now_ms,
                published_ms: now_ms,
                fallback_dates: vec!["created", "modified", "published"],
                default_date_type: "modified".into(),
                is_folder_or_tag_virtual: true,
                short_link: None,
                bases_blocks: Vec::new(),
                bases_raw_props: Map::new(),
                bases_file_tags: Vec::new(),
                bases_embeds: Vec::new(),
                size_bytes: None,
            });
        }
    }
    drop(files_json);
    for idx in virtual_folder_indices {
        if session.is_some_and(|s| s.reuse_list(&docs[idx].slug)) {
            continue;
        }
        let scope = ListingScope::new(cfg, &docs[idx].slug, locale);
        docs[idx].body_html = folder_page_list_html(&docs[idx].slug, docs, &scope, dates);
    }

    if cfg.is_some_and(|c| c.plugin_options("tag-page").is_none()) {
        return Ok(());
    }
    if let Some(settings) = cfg.and_then(|cfg| cfg.multilingual.as_ref()) {
        for language in settings.languages() {
            let scope = ListingScope {
                settings: Some(settings),
                prefix: settings.prefix(language),
                locale: &language.locale,
            };
            generate_tag_lists(docs, base_count, &scope, now_ms, session, dates)?;
        }
    } else {
        generate_tag_lists(
            docs,
            base_count,
            &ListingScope::new(None, "", locale),
            now_ms,
            session,
            dates,
        )?;
    }
    Ok(())
}

fn generate_tag_lists(
    docs: &mut Vec<SiteDoc>,
    base_count: usize,
    scope: &ListingScope<'_>,
    now_ms: i64,
    session: Option<&Preview>,
    dates: bool,
) -> io::Result<()> {
    let tag_label = label(scope.locale, "tag");
    let index_label = label(scope.locale, "tagIndex");
    let tags_input: Vec<Value> = docs
        .iter()
        .take(if scope.settings.is_some() {
            base_count
        } else {
            docs.len()
        })
        .filter(|d| scope.includes(&d.slug))
        .map(|d| {
            json!({
                "slug": scope.local_slug(&d.slug),
                "relativePath": d.relative_path.as_deref().map(|path| scope.local_slug(path)),
                "unlisted": d.unlisted,
                "frontmatter": d.frontmatter,
            })
        })
        .collect();
    let base_count = if scope.settings.is_some() {
        tags_input.len()
    } else {
        base_count
    };
    let tags_res = call_json(layout(
        json!(["tags", {"files": tags_input, "count": base_count, "prefix": false, "tagLabel": tag_label, "indexLabel": index_label}]).to_string(),
    ))?;
    if let Some(tag_pages) = tags_res.as_array() {
        for p in tag_pages {
            if !p["note"].is_null() {
                continue;
            }
            let local_slug = p["slug"].as_str().unwrap_or("");
            let slug = route(scope.prefix, local_slug);
            let title = p["title"].as_str().unwrap_or("").to_string();
            let mut fm = Map::new();
            fm.insert("title".into(), json!(title));
            docs.push(SiteDoc {
                standalone_map: false,
                body_html: if matches!(local_slug, "tags" | "tags/index")
                    || session.is_some_and(|s| s.reuse_list(&slug))
                {
                    String::new()
                } else {
                    tag_page_list_html(&slug, docs, scope, dates)
                },
                slug,
                relative_path: None,
                frontmatter: fm,
                hast: None,
                page_text: String::new(),
                description: String::new(),
                toc: Vec::new(),
                has_math: false,
                outgoing_links: Vec::new(),
                tags: Vec::new(),
                unlisted: false,
                encrypted: false,
                created_ms: now_ms,
                modified_ms: now_ms,
                published_ms: now_ms,
                fallback_dates: vec!["created", "modified", "published"],
                default_date_type: "modified".into(),
                is_folder_or_tag_virtual: true,
                short_link: None,
                bases_blocks: Vec::new(),
                bases_raw_props: Map::new(),
                bases_file_tags: Vec::new(),
                bases_embeds: Vec::new(),
                size_bytes: None,
            });
        }
    }

    Ok(())
}

fn with_attr(mut node: Value, plugin: &str, component: &str) -> Value {
    if let Some(obj) = node.get_mut("p").and_then(Value::as_object_mut) {
        obj.insert("data-glint-plugin".into(), json!(plugin));
        obj.insert("data-glint-component".into(), json!(component));
    } else if node.is_object() {
        node["p"] = json!({"data-glint-plugin": plugin, "data-glint-component": component});
    }
    node
}

fn panel_vnode(
    cfg: &PipelineConfig,
    kind: &str,
    component: &str,
    locale: &str,
    id: usize,
    list: usize,
) -> io::Result<Value> {
    let arr = call_json(navigation(
        json!(["panel", {"kind": kind, "locale": locale, "id": id, "list": list, "displayClass": "", "labels": cfg.markup.labels}]).to_string(),
    ))?;
    let mut props = arr[0].clone();
    let raw_html = arr[1].as_str().unwrap_or("");
    if let Some(obj) = props.as_object_mut() {
        obj.insert(
            "dangerouslySetInnerHTML".into(),
            json!({"__html": raw_html}),
        );
    }
    Ok(with_attr(json!({"t": "div", "p": props}), kind, component))
}

fn widget_vnode(plugin: &str, component: &str, payload: Value) -> io::Result<Value> {
    let arr = call_json(layout(json!(["widget", payload]).to_string()))?;
    if arr.is_null() {
        return Ok(Value::Null);
    }
    let tag = arr[0].as_str().unwrap_or("div");
    let mut props = arr[1].clone();
    let raw = arr[2].as_str().unwrap_or("");
    if let Some(obj) = props.as_object_mut() {
        obj.insert("dangerouslySetInnerHTML".into(), json!({"__html": raw}));
    }
    Ok(with_attr(json!({"t": tag, "p": props}), plugin, component))
}

fn toc_items(entries: &[TocEntry]) -> String {
    let mut html = String::new();
    for entry in entries {
        let slug = html_escape(&entry.slug);
        let _ = write!(
            html,
            r##"<li class="depth-{}"><a href="#{slug}" data-for="{slug}">{}</a></li>"##,
            entry.depth,
            html_escape(&entry.text)
        );
    }
    html.push_str(r#"<li class="overflow-end"></li>"#);
    html
}

fn render_site_doc_html(
    cfg: &PipelineConfig,
    doc: &SiteDoc,
    index: &RenderIndex<'_>,
    all_files: &[String],
    page_idx: usize,
) -> io::Result<String> {
    let scope = ListingScope::new(Some(cfg), &doc.slug, &cfg.locale);
    let locale = scope.locale;
    let language = cfg
        .multilingual
        .as_ref()
        .map(|settings| settings.for_path(&doc.slug));
    let lang = language.map_or(cfg.lang.as_str(), |language| language.locale.as_str());
    let dir = language.map_or(cfg.dir.as_str(), |_| label(locale, "dir"));
    let local_slug = scope.local_slug(&doc.slug);
    let home = route(scope.prefix, "index");
    let raw_title = doc
        .frontmatter
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled");
    let title = format!("{raw_title}{}", cfg.page_title_suffix);
    let fm_val = Value::Object(doc.frontmatter.clone());
    let description = og(json!([
        "description",
        {
            "fileData": {"frontmatter": fm_val, "description": doc.description},
            "opts": {"useGeneratedDescription": true}
        }
    ])
    .to_string())
    .ok()
    .and_then(|s| serde_json::from_str::<String>(&s).ok())
    .unwrap_or_else(|| doc.description.clone());

    let is_article = !doc.is_folder_or_tag_virtual
        && doc.relative_path.is_some()
        && doc.slug != "index"
        && !doc.slug.ends_with("/index")
        && !local_slug.starts_with("tags/");

    let dates = cfg.plugin_options("created-modified-date").is_some();
    let pub_iso = (dates && is_article && !doc.fallback_dates.contains(&"published"))
        .then(|| format_short_date(doc.published_ms, locale).0);
    let mod_iso = (dates && is_article && !doc.fallback_dates.contains(&"modified"))
        .then(|| format_short_date(doc.modified_ms, locale).0);

    let mut head = cfg.build_head_vnode(
        &doc.slug,
        &title,
        &description,
        is_article,
        pub_iso.as_deref(),
        mod_iso.as_deref(),
        doc.has_math,
        doc.relative_path.is_some(),
        doc.relative_path.as_deref(),
        Some(&fm_val),
        all_files,
    )?;
    let scripts = cfg.build_after_scripts(&doc.slug)?;
    let switcher = index.translations.render(cfg, doc, &mut head)?;

    let dark_label = cfg.markup.label(locale, "dark");
    let light_label = cfg.markup.label(locale, "light");
    let reader_label = cfg.markup.label(locale, "reader");

    let ext = doc
        .relative_path
        .as_deref()
        .and_then(|p| p.rsplit_once('.'))
        .map(|(_, ext)| ext);
    let canvas = ext == Some("canvas") || doc.body_html.starts_with(excalidraw::START);
    let bases = ext == Some("base");
    let map = bases && doc.standalone_map;
    let frame = if canvas || map { "canvas" } else { "default" };
    let listing = index.listings.get(doc.slug.as_str());
    let is_folder_or_tag = doc.is_folder_or_tag_virtual || listing.is_some();
    let is_not_index = local_slug != "index";
    let is_tag_page = is_tag_route(local_slug);
    let page_type = if bases {
        "bases"
    } else if canvas {
        "canvas"
    } else if is_tag_page {
        "tag"
    } else if is_folder_or_tag {
        "folder"
    } else {
        "content"
    };
    let state = cfg.markup.state(json!({
        "title": raw_title,
        "siteTitle": cfg.page_title,
        "slug": doc.slug,
        "locale": locale,
        "lang": lang,
        "dir": dir,
        "base": cfg.site_base_path,
        "pageType": page_type,
        "homeHref": cfg.asset_href(&doc.slug, "")?,
        "frameKind": frame,
    }));
    let page_layout = &cfg.raw_config["layout"];
    let page_type_layout = &page_layout["byPageType"][page_type];

    let placement = super::page_layout::PageLayout::new(cfg, page_type).left_only(map);
    let toc_layout = cfg.plugin_layout("table-of-contents");
    let show_toc = !doc.toc.is_empty()
        && cfg.plugin_options("table-of-contents").is_some()
        && placement.shows("table-of-contents", !is_not_index);
    let mobile_toc = show_toc
        && cfg
            .plugin_options("table-of-contents")
            .is_some_and(|options| options["mobile"] == true)
        && toc_layout["display"] != "desktop-only"
        && placement.shows("mobile-toc-toggle", !is_not_index)
        && placement.shows("mobile-toc-panel", !is_not_index);

    let mut nodes = Vec::new();
    if cfg.plugin_options("page-title").is_some() {
        let mut title_widget = widget_vnode(
            "page-title",
            "PageTitle",
            json!({"kind": "page-title", "title": cfg.page_title, "slug": doc.slug, "displayClass": ""}),
        )?;
        if !scope.prefix.is_empty() && index.has_page(&home) {
            let href =
                resolve_relative(doc.slug.clone(), home.clone()).map_err(io::Error::other)?;
            title_widget["p"]["dangerouslySetInnerHTML"]["__html"] = json!(format!(
                r#"<a href="{}">{}</a>"#,
                html_escape(&href),
                html_escape(&cfg.page_title)
            ));
        }
        nodes.push(("page-title", title_widget));
    }
    for (name, kind, title, light) in [
        ("spacer", "Spacer", "", ""),
        ("darkmode", "Darkmode", dark_label, light_label),
        ("reader-mode", "ReaderMode", reader_label, ""),
    ] {
        if cfg.plugin_options(name).is_some() {
            nodes.push((
                name,
                widget_vnode(
                    name,
                    kind,
                    json!({
                        "kind": name, "title": title, "light": light, "slug": doc.slug
                    }),
                )?,
            ));
        }
    }
    for (name, kind) in [
        ("search", "Search"),
        ("explorer", "Explorer"),
        ("graph", "Graph"),
    ] {
        if cfg.plugin_options(name).is_some() {
            nodes.push((name, panel_vnode(cfg, name, kind, locale, page_idx, 0)?));
        }
    }
    if let Some(switcher) = switcher {
        nodes.push(("language-switcher", switcher));
    }
    if mobile_toc {
        nodes.push((
            "mobile-toc-toggle",
            json!({
                "t": "button",
                "p": {
                    "type": "button",
                    "className": "mobile-toc-toggle",
                    "aria-label": cfg.markup.label(locale, "toc"),
                    "aria-controls": "mobile-toc-panel",
                    "aria-expanded": "false",
                    "hidden": doc.encrypted,
                },
                "c": {"t": "span", "p": {"className": "mobile-toc-icon", "aria-hidden": "true"}}
            }),
        ));
    }
    if cfg.plugin_options("backlinks").is_some() {
        let simple_cur = simplify_slug(doc.slug.clone()).unwrap_or_else(|_| doc.slug.clone());
        if let Some(arr) = index.backlinks.get(simple_cur.as_str()) {
            let bl_title = cfg.markup.label(locale, "backlinks");
            let mut bl_html = String::new();
            for &idx in arr {
                let src_doc = &index.pages[idx];
                let simple_src = simplify_slug(src_doc.slug.to_owned())
                    .unwrap_or_else(|_| src_doc.slug.to_owned());
                let href = resolve_relative(doc.slug.clone(), simple_src)
                    .unwrap_or_else(|_| src_doc.slug.to_owned());
                let label = src_doc.title.unwrap_or(src_doc.slug);
                let _ = write!(
                    bl_html,
                    r#"<li><a href="{href}" class="internal">{}</a></li>"#,
                    html_escape(label)
                );
            }
            bl_html.push_str(r#"<li class="overflow-end"></li>"#);
            nodes.push(("backlinks", with_attr(
                    json!({
                        "t": "div",
                        "p": {"className": "backlinks"},
                        "c": [
                            {"t": "h3", "c": bl_title},
                            {"t": "ul", "p": {"id": "backlinks-list-0", "className": "overflow", "dangerouslySetInnerHTML": {"__html": bl_html}}}
                        ]
                    }),
                    "backlinks",
                    "Backlinks",
                )));
        }
    }
    let toc_html = if show_toc && !doc.encrypted {
        toc_items(&doc.toc)
    } else {
        String::new()
    };
    let tag_index_crumb = index.tag_index_crumb(doc, &scope);
    if (!is_tag_page || listing.is_some() || tag_index_crumb)
        && let Some(crumb_opts) = cfg.plugin_options("breadcrumbs")
    {
        let localized_root = !scope.prefix.is_empty() && index.has_page(&home);
        let root_name = if localized_root {
            index.breadcrumb_title(&home).unwrap_or("Home")
        } else {
            crumb_opts["rootName"].as_str().unwrap_or("Home")
        };
        let resolve_fm_title = crumb_opts["resolveFrontmatterTitle"]
            .as_bool()
            .unwrap_or(true);
        let show_current_page = crumb_opts["showCurrentPage"].as_bool().unwrap_or(true);
        let spacer_symbol = crumb_opts["spacerSymbol"].as_str().unwrap_or("❯");
        let spacer_text = format!(" {spacer_symbol} ");
        let mut segs: Vec<&str> = (if localized_root {
            local_slug
        } else {
            &doc.slug
        })
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
        if segs.len() > 1 && segs.last() == Some(&"index") {
            segs.pop();
        }
        let mut path_nodes = vec![
            json!({"slug": if localized_root { &home } else { "index" }, "isFolder": true, "fileName": root_name, "displayName": root_name}),
        ];
        for i in 0..segs.len() {
            let sub = route(
                if localized_root { scope.prefix } else { "" },
                &segs[..=i].join("/"),
            );
            let is_last = i + 1 == segs.len();
            let is_dir_node = !is_last || doc.slug.ends_with("/index");
            let node_slug = if is_dir_node {
                format!("{sub}/index")
            } else {
                doc.slug.clone()
            };
            let label = if is_last && tag_index_crumb {
                segs[i]
            } else if is_last {
                raw_title
            } else if resolve_fm_title {
                index.breadcrumb_title(&node_slug).unwrap_or(segs[i])
            } else {
                segs[i]
            };
            path_nodes.push(json!({
                "slug": node_slug,
                "isFolder": is_dir_node,
                "fileName": segs[i],
                "displayName": label,
            }));
        }
        if let Ok(crumbs) = call_json(layout(
            json!(["crumbs", {
                "slug": doc.slug,
                "pathNodes": path_nodes,
                "options": {
                    "rootName": root_name,
                    "resolveFrontmatterTitle": resolve_fm_title,
                    "showCurrentPage": show_current_page
                }
            }])
            .to_string(),
        )) && let Some(arr) = crumbs.as_array()
            && !arr.is_empty()
        {
            let mut crumb_items = Vec::new();
            for (idx, c) in arr.iter().enumerate() {
                let text = c["displayName"].as_str().unwrap_or("");
                let path = c["path"].as_str().unwrap_or("");
                let mut el_children = vec![json!({"t": "a", "p": {"href": path}, "c": text})];
                if idx + 1 < arr.len() {
                    el_children.push(json!({"t": "p", "c": &spacer_text}));
                }
                crumb_items.push(
                    json!({"t": "div", "p": {"className": "breadcrumb-element"}, "c": el_children}),
                );
            }
            nodes.push(("breadcrumbs", with_attr(
                json!({"t": "nav", "p": {"className": "breadcrumb-container", "aria-label": "breadcrumbs"}, "c": crumb_items}),
                "breadcrumbs",
                "Breadcrumbs",
            )));
        }
    }
    if cfg.plugin_options("article-title").is_some() {
        let article_w = widget_vnode(
            "article-title",
            "ArticleTitle",
            json!({"kind": "article-title", "title": raw_title, "slug": doc.slug, "displayClass": ""}),
        )?;
        if !article_w.is_null() {
            nodes.push(("article-title", article_w));
        }
    }
    if mobile_toc {
        nodes.push((
            "mobile-toc-panel",
            json!({
                "t": "nav",
                "p": {
                    "id": "mobile-toc-panel",
                    "aria-label": cfg.markup.label(locale, "toc"),
                    "hidden": doc.encrypted,
                    "className": if toc_layout["display"] == "mobile-only" {
                        "mobile-toc-panel mobile-toc-phone-only"
                    } else {
                        "mobile-toc-panel"
                    },
                },
                "c": [
                    {"t": "h3", "c": cfg.markup.label(locale, "toc")},
                    {"t": "ul", "p": {
                        "className": "toc-content overflow",
                        "dangerouslySetInnerHTML": {"__html": toc_html}
                    }}
                ],
            }),
        ));
    }
    if !is_folder_or_tag
        && !bases
        && !canvas
        && cfg.plugin_options("note-properties").is_some()
        && let Some(props_node) = note_properties_vnode(
            doc,
            index,
            super::pipeline::glint_design(&cfg.raw_config),
            scope.prefix,
            cfg.markup.labels["properties"]
                .as_str()
                .unwrap_or("Properties"),
        )
    {
        nodes.push(("note-properties", props_node));
    }
    if !doc.page_text.is_empty() && cfg.plugin_options("content-meta").is_some() {
        let mins: usize = call_json(layout(json!(["time", {"text": doc.page_text}]).to_string()))?
            .as_u64()
            .and_then(|u| usize::try_from(u).ok())
            .unwrap_or(1);
        let (iso, date_str) = format_short_date(doc.modified_ms, locale);
        let min_label = counted(locale, "minutes", mins);
        nodes.push((
            "content-meta",
            with_attr(
                json!({
                    "t": "p",
                    "p": {"show-comma": "true", "className": "content-meta"},
                    "c": [
                        dates.then(||json!({"t": "time", "p": {"datetime": iso}, "c": date_str})),
                        {"t": "span", "c": min_label}
                    ]
                }),
                "content-meta",
                "ContentMeta",
            ),
        ));
    }

    if let Some(slug) = &doc.short_link {
        nodes.push((
            "short-permalinks",
            short::button(cfg, doc, slug, &mut head)?,
        ));
    }
    if cfg.plugin_options("tag-list").is_some() && !doc.tags.is_empty() {
        nodes.push(("tag-list", widgets::tag_list(doc, index, scope.prefix)));
    }
    if let Some(comment_opts) = cfg.plugin_options("comments") {
        let giscus = &comment_opts["options"];
        let opt_in = comment_opts["optIn"].as_bool().unwrap_or(false);
        let show_comments = call_json(layout(
            json!(["comments", {"optIn": opt_in, "commentsOverride": doc.frontmatter.get("comments")}])
                .to_string(),
        ))? == true;
        if show_comments
            && let (Some(repo), Some(repo_id), Some(cat), Some(cat_id)) = (
                giscus["repo"].as_str().filter(|s| !s.is_empty()),
                giscus["repoId"].as_str().filter(|s| !s.is_empty()),
                giscus["category"].as_str().filter(|s| !s.is_empty()),
                giscus["categoryId"].as_str().filter(|s| !s.is_empty()),
            )
        {
            nodes.push(("comments", with_attr(
                json!({
                    "t": "div",
                    "p": {
                        "className": "giscus",
                        "data-repo": repo,
                        "data-repo-id": repo_id,
                        "data-category": cat,
                        "data-category-id": cat_id,
                        "data-mapping": giscus["mapping"].as_str().unwrap_or("url"),
                        "data-strict": if giscus["strict"].as_bool() == Some(false) { "0" } else { "1" },
                        "data-reactions-enabled": if giscus["reactionsEnabled"].as_bool() == Some(false) { "0" } else { "1" },
                        "data-input-position": giscus["inputPosition"].as_str().unwrap_or("bottom"),
                        "data-light-theme": giscus["lightTheme"].as_str().unwrap_or("light"),
                        "data-dark-theme": giscus["darkTheme"].as_str().unwrap_or("dark"),
                        "data-theme-url": format!("{}/static/giscus", cfg.public_url()),
                        "data-lang": giscus["lang"].as_str().unwrap_or(lang)
                    }
                }),
                "comments",
                "Comments",
            )));
        }
    }

    if let Some(recent) = &index.recent
        && let Some(opts) = cfg.plugin_options("recent-notes")
    {
        nodes.push(("recent-notes", recent.node(&doc.slug, opts, locale, dates)));
    }
    let mut article = String::new();
    let mut listing_html = "";
    let body_vnode = if canvas || bases {
        let (tag, class, plugin, component) = if canvas {
            (
                "article",
                if doc.encrypted {
                    "canvas-page"
                } else {
                    "canvas-page popover-hint"
                },
                "canvas-page",
                "CanvasBody",
            )
        } else {
            ("div", "bases-page", "bases-page", "BasesBody")
        };
        let mut vnode = json!({"t":tag,"p":{"className":class,"dangerouslySetInnerHTML":{"__html":doc.body_html}}});
        if bases {
            vnode["p"]["data-initial-view"] = json!(0);
            if map {
                vnode["p"]["data-glint-base-map"] = json!("true");
            }
        }
        with_attr(vnode, plugin, component)
    } else if is_folder_or_tag {
        if let Some(items) = listing {
            article = format!("<article class>{}</article>", doc.body_html);
            listing_html = items;
        } else {
            let intro = if matches!(local_slug, "tags/index" | "tags") {
                "<p></p>"
            } else {
                ""
            };
            article = format!(
                r#"<article class><div class="markdown-preview-view markdown-rendered">{intro}</div></article>"#
            );
            listing_html = &doc.body_html;
        }
        let body = format!("{article}{listing_html}");
        let (plugin, comp) = if is_tag_page {
            ("tag-page", "TagPage")
        } else {
            ("folder-page", "FolderPage")
        };
        with_attr(
            json!({"t": "div", "p": {"className": "popover-hint", "dangerouslySetInnerHTML": {"__html": body}}}),
            plugin,
            comp,
        )
    } else {
        // Search clones each preview root. The encrypted payload already owns one.
        let mut classes = Vec::new();
        if !doc.encrypted {
            classes.push("popover-hint".to_string());
        }
        if let Some(arr) = doc.frontmatter.get("cssclasses").and_then(Value::as_array) {
            for c in arr {
                if let Some(s) = c.as_str()
                    && !s.is_empty()
                    && !(doc.encrypted && s == "popover-hint")
                {
                    classes.push(s.to_string());
                }
            }
        }
        with_attr(
            json!({"t": "article", "p": {"className": classes.join(" "), "dangerouslySetInnerHTML": {"__html": doc.body_html}}}),
            "content-page",
            "ContentPage",
        )
    };

    nodes.extend(
        cfg.footer_nodes(footer_year())
            .into_iter()
            .map(|node| ("footer", node)),
    );
    let sidebar = |side: &str| {
        page_type_layout["sidebars"][side]
            .as_str()
            .or_else(|| page_layout["sidebars"][side].as_str())
            .filter(|mode| matches!(*mode, "fit" | "scroll" | "static"))
            .unwrap_or("fit")
    };

    if show_toc {
        let toc_title = cfg.markup.label(locale, "toc");
        let btn_inner = format!(
            r#"<h3>{}</h3><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="fold"><polyline points="6 9 12 15 18 9"></polyline></svg>"#,
            html_escape(toc_title)
        );
        let mut node = with_attr(
            json!({
                "t": "div",
                "p": {"className": if mobile_toc { "toc mobile-toc-replaced" } else { "toc" }},
                "c": [
                    {"t": "button", "p": {"type": "button", "className": "toc-header", "aria-controls": "toc-list-0", "aria-expanded": "true", "dangerouslySetInnerHTML": {"__html": btn_inner}}},
                    {"t": "ul", "p": {"className": "toc-content overflow", "id": "toc-list-0", "dangerouslySetInnerHTML": {"__html": toc_html}}}
                ]
            }),
            "table-of-contents",
            "TableOfContents",
        );
        if doc.encrypted {
            node = json!({"t":"template","p":{"data-locked-toc":"true"},"c":node});
        }
        nodes.push(("table-of-contents", node));
    }
    let body_name = body_vnode["p"]["data-glint-plugin"]
        .as_str()
        .unwrap_or("content-page")
        .to_owned();
    let body = cfg.markup.component(
        &body_name,
        body_vnode,
        &state,
        &[("article", &article), ("listing", listing_html)],
    )?;
    for (name, node) in &mut nodes {
        if placement.shows(name, !is_not_index) {
            *node = cfg.markup.component(name, node.take(), &state, &[])?;
        }
    }
    nodes.extend(cfg.markup.widget_nodes(&placement, &state, !is_not_index));
    let regions = placement.render(nodes, !is_not_index);
    let page = json!({
            "lang": lang,
            "dir": dir,
            "slug": doc.slug,
            "base": cfg.site_base_path,
            "frame": frame,
            "head": head,
            "header": regions["header"],
            "left": regions["left"],
            "right": regions["right"],
            "beforeBody": regions["beforeBody"],
            "body": body,
            "afterBody": regions["afterBody"],
            "footer": regions["footer"],
            "scripts": scripts,
            "sidebars": {"left": sidebar("left"), "right": sidebar("right")}
    });
    cfg.markup.page(page, &state)
}

pub fn build_site_end_to_end(
    repo_root: &Path,
    content_dir: &Path,
    output_dir: &Path,
    reload_script: Option<String>,
) -> io::Result<BuildStats> {
    build_project_end_to_end(
        &fixture_spec(repo_root, content_dir),
        output_dir,
        reload_script,
    )
}

fn fixture_spec(repo_root: &Path, content_dir: &Path) -> ProjectSpec {
    let fixture_dir = repo_root.join("fixtures/site");
    ProjectSpec {
        base_url_override: None,
        preview_base_path: None,
        jobs: None,
        no_og: false,
        check_links: false,
        fixed_now_ms: None,
        config_path: fixture_dir.join("glint.config.yaml"),
        content_dir: content_dir.to_path_buf(),
        overrides_dir: Some(fixture_dir.join("overrides")),
        pack_dir: Some(repo_root.join("rust/app/baseline/pack")),
        static_dir: None,
        icon_path: None,
        pele_dir: Some(repo_root.join("rust/app/baseline/pele")),
        repo_root: Some(repo_root.to_path_buf()),
    }
}

fn prepare_clean_output_dir(spec: &ProjectSpec, output_dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(output_dir) {
        Ok(meta) => {
            if !meta.is_dir() {
                return Err(io::Error::other(
                    "Output must be a directory, not a file or symlink",
                ));
            }
            super::assets::local::protect_output(&spec.config_path, output_dir)?;
            let out_canon = output_dir.canonicalize()?;
            if out_canon.parent().is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Refusing to clean filesystem root as output directory",
                ));
            }
            if let Ok(cwd) = std::env::current_dir().and_then(|d| d.canonicalize())
                && out_canon == cwd
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Refusing to clean current working directory as output: {}",
                        output_dir.display()
                    ),
                ));
            }
            let content_canon = spec.content_dir.canonicalize()?;
            let config_canon = spec.config_path.canonicalize()?;
            let overrides_canon = spec
                .overrides_dir
                .as_ref()
                .and_then(|d| d.canonicalize().ok());
            let overlaps = out_canon.starts_with(&content_canon)
                || content_canon.starts_with(&out_canon)
                || config_canon.starts_with(&out_canon)
                || overrides_canon
                    .as_ref()
                    .is_some_and(|o| o.starts_with(&out_canon));
            if overlaps {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Refusing to clean output directory overlapping project files: {}",
                        output_dir.display()
                    ),
                ));
            }
            for entry in fs::read_dir(output_dir)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(path)?;
                } else {
                    fs::remove_file(path)?;
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(output_dir)?;
            super::assets::local::protect_output(&spec.config_path, output_dir)?;
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

pub fn build_project_end_to_end(
    spec: &ProjectSpec,
    output_dir: &Path,
    reload_script: Option<String>,
) -> io::Result<BuildStats> {
    build_with_phases(spec, output_dir, reload_script, &|_| {}, None, None)
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
struct TrimHeap;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
impl Drop for TrimHeap {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: glibc accepts any padding and manages its own arena locks.
        unsafe {
            malloc_trim(0);
        }
    }
}

fn footer_year() -> i32 {
    std::env::var("GLINT_FIXED_NOW")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(DateTime::from_timestamp_millis)
        .map(|dt| dt.with_timezone(&chrono::Local).year())
        .unwrap_or_else(|| chrono::Local::now().year())
}

fn resolve_now_ms() -> i64 {
    std::env::var("GLINT_FIXED_NOW")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        })
}

pub(crate) fn build_with_phases(
    spec: &ProjectSpec,
    output_dir: &Path,
    reload_script: Option<String>,
    phase: &dyn Fn(&'static str),
    mut cache: Option<&mut OgCache>,
    mut session: Option<&mut Preview>,
) -> io::Result<BuildStats> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _trim = TrimHeap;
    let jobs = spec
        .jobs
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    let mut cfg = PipelineConfig::load_for_build(
        &spec.config_path,
        spec.pack_dir.as_deref(),
        spec.repo_root.as_deref(),
        spec.base_url_override.as_ref(),
        spec.preview_base_path.as_deref(),
    )?;
    let drawing_opts = excalidraw::options(&cfg)?;
    cfg.reload_script = reload_script;
    if cfg.multilingual.is_some() {
        // Build each preview into a clean staging directory. Translation groups
        // and language indexes can change when any source is added or removed.
        session = None;
    }
    if !cfg.build_hooks.is_empty() {
        // A Node.js plugin may read inputs outside Glint's dependency graph.
        session = None;
    }
    let content_dir = &spec.content_dir;
    let now_ms = spec.fixed_now_ms.unwrap_or_else(resolve_now_ms);
    let priority = [
        DateSource::Frontmatter,
        DateSource::Git,
        DateSource::Filesystem,
    ];

    let mut emitted_count = 0usize;

    let project = spec
        .config_path
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?;
    let static_defaults = super::embedded::GLINT_STATIC_ASSETS;
    let local_icon = super::assets::local::icon(project)?;
    let icon_path = local_icon.as_deref().or(spec.icon_path.as_deref());
    let overrides_static = spec
        .overrides_dir
        .as_ref()
        .map(|d| d.join("static"))
        .filter(|d| d.is_dir());

    cfg.generate_og &= !spec.no_og;
    let og_assets = if !cfg.generate_og {
        None
    } else {
        let mut font_bank = OgFontBank::from_embedded();
        let mut icon_png = overrides_static
            .as_ref()
            .map(|d| d.join("icon.png"))
            .filter(|p| p.is_file())
            .and_then(|p| fs::read(p).ok())
            .or_else(|| icon_path.and_then(|p| fs::read(p).ok()))
            .or_else(|| super::embedded::lookup(static_defaults, "icon.png").map(|b| b.to_vec()));
        let path = super::assets::local::og_path(project, &cfg.raw_config)?;
        let template = Template::load(&path, &cfg.raw_config)?;
        template.apply(path.parent().unwrap(), &mut font_bank, &mut icon_png)?;
        Some((template, font_bank, icon_png))
    };
    prepare_clean_output_dir(spec, output_dir)?;
    phase("Preparing assets");
    // 1. Static assets + component resources + favicon + CNAME
    if let Some(state) = session.as_deref_mut()
        && state.changes.overrides.is_empty()
        && let Some(resources) = &state.resources
    {
        cfg.resources = resources.clone();
        state.keep.extend(state.assets.iter().cloned());
        emitted_count += state.assets.len();
    } else {
        emitted_count += emit_static_with_defaults(
            spec.static_dir.as_deref(),
            overrides_static.as_deref(),
            &[],
            output_dir,
            static_defaults,
        )?
        .len();
        emitted_count += emit_pele_assets_portable(spec.pele_dir.as_deref(), output_dir)?.len();
        let custom_icon = overrides_static
            .as_ref()
            .is_some_and(|dir| dir.join("icon.png").is_file());
        if !custom_icon && let Some(icon) = &local_icon {
            fs::copy(icon, output_dir.join("static/icon.png"))?;
        }
        if cfg.plugin_options("favicon").is_some() {
            let emitted_icon = output_dir.join("static/icon.png");
            let _ = emit_favicon_portable(
                overrides_static.as_deref(),
                icon_path.or(Some(&emitted_icon)),
                output_dir,
            )?;
            emitted_count += 1;
        }
        cfg.resources = emit_component_resources_portable(
            spec.pack_dir.as_deref(),
            &spec.config_path,
            spec.overrides_dir.as_deref(),
            output_dir,
        )?;
        emitted_count += cfg.resources.file_count;
        if cfg.plugin_options("cname").is_some() {
            write_cname(
                output_dir.to_str().ok_or(io::ErrorKind::InvalidData)?,
                &cfg.base_url,
            )?;
            emitted_count += 1;
        }

        if let Some(state) = session.as_deref_mut() {
            state.assets.clear();
            super::serve::collect(output_dir, Path::new(""), &mut state.assets)?;
            state.resources = Some(cfg.resources.clone());
        }
    }
    phase("Parsing Markdown");
    // 2. Discover & parse content files
    let all_files: Vec<String> = if let Some(state) = session.as_deref_mut()
        && let Some(files) = state.changes.files.take()
    {
        files
    } else {
        serde_json::from_value(discover(content_dir, &cfg.raw_config)?["all"].take())?
    };
    if let Some(state) = session.as_deref().filter(|state| state.persistent) {
        let mut destinations = HashSet::new();
        for rel in all_files.iter().filter(|rel| {
            ![".md", ".canvas", ".base"]
                .iter()
                .any(|ext| rel.ends_with(ext))
        }) {
            let target = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
            // A retained file cannot stand in for two emitters with the same destination.
            if target.ends_with(".html")
                || target.ends_with("-og-image.webp")
                || state.assets.contains(Path::new(&target))
                || !destinations.insert(target)
            {
                return Err(io::Error::other(cache::CleanBuildRequired(
                    "overlapping output paths require a clean build",
                )));
            }
        }
    }
    let raw_drawing = |rel: &str| {
        drawing_opts.is_some() && !rel.ends_with(".md") && excalidraw::drawing_file(rel)
    };
    let all_files = if let Some(opts) = drawing_opts {
        // Obsidian can export `A.excalidraw` beside `A.excalidraw.md`. The Markdown
        // file keeps the route. Anything else on the same route is a mistake.
        let mut routes: HashMap<String, &String> = HashMap::new();
        let mut exports = HashSet::new();
        let sources = |raw: bool| {
            all_files
                .iter()
                .filter(move |rel| raw_drawing(rel) == raw && (raw || rel.ends_with(".md")))
        };
        for rel in sources(false).chain(sources(true)) {
            let slug = slugify_file_path(rel.clone(), false).map_err(io::Error::other)?;
            if let Some(first) = routes.get(&slug) {
                if !raw_drawing(rel) {
                    // Ordinary notes keep the behavior they have without this plugin.
                    continue;
                }
                if !first.ends_with(".md")
                    || !excalidraw::equivalent(content_dir, first, rel, opts.limits)
                {
                    return Err(io::Error::other(format!(
                        "{rel}: conflicting drawing paths, {first} has the same route and different content"
                    )));
                }
                exports.insert(rel.clone());
            } else {
                routes.insert(slug, rel);
            }
        }
        drop(routes);
        all_files
            .into_iter()
            .filter(|rel| !exports.contains(rel))
            .collect()
    } else {
        all_files
    };
    let mut copy = Vec::new();
    for rel in &all_files {
        if raw_drawing(rel)
            || rel.ends_with(".md")
            || rel.ends_with(".canvas")
            || rel.ends_with(".base")
        {
            continue;
        }
        if let Some(state) = session.as_deref_mut()
            && !state.files.is_empty()
            && !state.changes.content.contains(rel)
        {
            state.keep.insert(
                slugify_file_path(rel.clone(), false)
                    .map_err(io::Error::other)?
                    .into(),
            );
            emitted_count += 1;
        } else {
            copy.push(rel.clone());
        }
    }
    emitted_count +=
        emit_content_assets(content_dir, &copy, &[".base", ".canvas"], output_dir)?.len();
    let image_variants = if cfg.raw_config["configuration"]["assets"]["webp"] == true {
        image_assets::emit(content_dir, &all_files, output_dir, session.as_deref_mut())?
    } else {
        HashMap::new()
    };
    emitted_count += image_variants.len();
    if let Some(state) = session.as_deref_mut() {
        state
            .metadata
            .retain(|k, _| all_files.binary_search(k).is_ok());
        state.files = all_files.clone();
    }

    let md_files: Vec<String> = all_files
        .iter()
        .filter(|f| f.ends_with(".md") || raw_drawing(f))
        .cloned()
        .collect();
    let mut git_cache = GitRepoCache::default();
    let mut parsed_metas = Vec::with_capacity(md_files.len());
    let summary_slugs: HashMap<_, _> = session
        .as_deref()
        .filter(|state| state.persistent)
        .into_iter()
        .flat_map(|state| state.summaries.values())
        .filter_map(|doc| Some((doc.relative_path.clone()?, doc.slug.clone())))
        .collect();
    for rel in &md_files {
        if let Some(state) = session.as_deref()
            && !state.changes.content.contains(rel)
            && let Some(meta) = state.metadata.get(rel)
            && !(drawing_opts.is_some() && excalidraw::drawing(meta))
        {
            let mut meta = meta.clone();
            if state.persistent {
                let dates = super::dates::resolve_file_dates(
                    &meta.file_path,
                    Some(&Value::Object(meta.frontmatter.clone())),
                    &priority,
                    "modified",
                    now_ms,
                    &mut git_cache,
                );
                if meta.dates != dates {
                    meta.dates = dates;
                    if let Some(state) = session.as_deref_mut() {
                        state.refresh_dates(&meta, summary_slugs.get(rel));
                    }
                }
            }
            parsed_metas.push(meta);
            continue;
        }
        let meta = if let Some(opts) = drawing_opts {
            let source = match excalidraw::read_source(content_dir, rel, opts.limits.source) {
                Ok(source) => source,
                Err(err) => {
                    let message = format!("{rel}: {err}");
                    if opts.strict
                        || !matches!(
                            err.kind(),
                            io::ErrorKind::Other | io::ErrorKind::InvalidData
                        )
                    {
                        return Err(io::Error::new(err.kind(), message));
                    }
                    eprintln!("Warning: {message}, skipping source");
                    continue;
                }
            };
            let mut meta = super::pipeline_meta::metadata_from_source(
                &content_dir.join(rel),
                rel,
                &priority,
                "modified",
                now_ms,
                &mut git_cache,
                &source,
            )?;
            // `A.excalidraw.md` and `A.excalidraw` are both called A.
            if meta.frontmatter["title"].as_str()
                == Path::new(rel).file_stem().and_then(|stem| stem.to_str())
                && let Some(title) = meta.frontmatter["title"]
                    .as_str()
                    .and_then(|title| title.strip_suffix(".excalidraw"))
                    .filter(|title| !title.is_empty())
                    .map(str::to_owned)
            {
                meta.frontmatter["title"] = json!(title);
            }
            meta
        } else {
            parse_doc_metadata(
                content_dir,
                rel,
                &priority,
                "modified",
                now_ms,
                &mut git_cache,
            )?
        };
        if let Some(state) = session.as_deref_mut() {
            state.remember(&meta);
        }
        parsed_metas.push(meta);
    }
    drop(md_files);
    drop(git_cache);
    let short_links = short::assign(&cfg, &mut parsed_metas)?;
    let mut graph: SlugGraph =
        build_slug_graph_with_languages(&all_files, &mut parsed_metas, cfg.multilingual.as_ref())?;
    graph.image_variants = image_variants;
    let parsed_markdown = parsed_metas.len();

    // Apply publication filters before transforming Markdown.
    let mut encryption = encrypted::Encryption::load(&cfg)?;
    let mut kept_metas = Vec::new();
    let mut removed: HashMap<String, String> = HashMap::new();
    for mut meta in parsed_metas {
        if let Some(reason) = excluded_by(&cfg, &meta.frontmatter, &meta.relative_path, &[])? {
            removed.insert(meta.slug.clone(), reason.into());
            continue;
        }
        if let Some(enc) = &mut encryption {
            enc.prepare(&mut meta)?;
        }
        kept_metas.push(meta);
    }

    if let Some(enc) = &encryption {
        enc.add_title_fallbacks(&mut graph, &kept_metas, &cfg);
    }
    if let Some(settings) = &cfg.multilingual {
        let mut language_links = LanguageLinks::default();
        for language in settings.languages() {
            let prefix = settings.prefix(language);
            if !prefix.is_empty() {
                language_links.prefixes.insert(prefix.to_owned());
            }
            let notes: Vec<_> = kept_metas
                .iter()
                .filter(|doc| settings.for_path(&doc.slug).code == language.code)
                .collect();
            let note_slugs = notes.iter().flat_map(|doc| {
                std::iter::once(doc.slug.as_str()).chain(
                    doc.alias_slugs
                        .iter()
                        .filter(|alias| graph.aliases.get(*alias) == Some(&doc.slug))
                        .map(String::as_str),
                )
            });
            language_links.notes.insert(
                prefix.to_owned(),
                std::sync::Arc::new(hast_rs::port::SlugIndex::new(note_slugs)),
            );
            let tags = notes
                .iter()
                .filter(|doc| !unlisted(&cfg, &doc.frontmatter))
                .flat_map(|doc| {
                    doc.frontmatter
                        .get("tags")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                })
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            language_links.tags.insert(prefix.to_owned(), tags);
        }
        graph.language_links = Some(language_links);
    }
    let known_tags: HashSet<String> = kept_metas
        .iter()
        .filter(|d| !unlisted(&cfg, &d.frontmatter))
        .flat_map(|d| {
            d.frontmatter
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();

    if let Some(state) = session.as_deref_mut() {
        state.plan(&kept_metas, &graph, &known_tags, &removed);
    }
    let toc = cfg
        .plugin_options("table-of-contents")
        .unwrap_or(&Value::Null);
    let syntax_cfg = SyntaxHighlightConfig::from_config(&cfg.raw_config);
    let latex_cfg = LatexConfig::from_config(&cfg.raw_config);
    let mut docs = Vec::with_capacity(kept_metas.len());
    phase("Transforming Markdown");
    let mut redirects = Vec::with_capacity(kept_metas.len());
    let mut trees = Vec::with_capacity(kept_metas.len());
    let mut embed_urls = HashSet::new();
    let mut base_refs: HashMap<String, Vec<String>> = HashMap::new();
    let mut drawings = drawing_opts
        .filter(|_| kept_metas.iter().any(excalidraw::drawing))
        .map(|opts| {
            excalidraw::Catalog::new(
                opts,
                content_dir,
                &cfg,
                &all_files,
                &mut kept_metas,
                encryption.as_ref(),
                graph.language_links.as_ref().map(|links| &links.prefixes),
            )
        })
        .transpose()?;
    let had_drawings = session
        .as_deref_mut()
        .is_some_and(|state| std::mem::replace(&mut state.drawings, drawings.is_some()));
    let reuse = drawings.is_none() && !had_drawings;
    let transformed = parallel::map(
        kept_metas,
        if cfg.build_hooks.is_empty() { jobs } else { 1 },
        || (),
        |_, _, mut meta| {
            let redirect = (meta.path_slug.clone(), meta.alias_slugs.clone());
            if let Some(state) = session.as_deref()
                && reuse
                && !state.dirty.contains(&meta.slug)
                && let Some(doc) = state.summaries.get(&meta.slug)
            {
                return Ok((
                    doc.clone(),
                    redirect,
                    (std::sync::Arc::<Vec<u8>>::default(), false),
                    HashSet::new(),
                    Vec::new(),
                ));
            }
            if meta.body.is_empty()
                && session.is_some()
                && !(drawing_opts.is_some() && excalidraw::drawing(&meta))
            {
                meta.body =
                    super::pipeline_meta::split_frontmatter(&fs::read_to_string(&meta.file_path)?)
                        .1
                        .to_owned();
            }
            let page = HookPage {
                slug: &meta.slug,
                relative_path: &meta.relative_path,
                page_type: markdown_page_type(&cfg, &meta.slug),
                frontmatter: &meta.frontmatter,
            };
            let protected = encryption
                .as_ref()
                .filter(|enc| enc.is_protected(&meta.slug));
            let hooks = (!cfg.build_hooks.is_empty() && protected.is_none())
                .then_some((&cfg.build_hooks, &page));
            // Listed posts contribute their inline tags to the generated tag pages.
            let listed = match protected {
                Some(enc) => !enc.is_unlisted(&meta.frontmatter)?,
                None => !unlisted(&cfg, &meta.frontmatter),
            };
            let tr = transform_markdown_document_with_options(
                &meta,
                &graph,
                &known_tags,
                toc,
                &cfg.raw_config,
                &syntax_cfg,
                &latex_cfg,
                listed,
                hooks,
            )?;
            let names = if session.is_some() {
                preview::references(&meta, &tr.hast)
            } else {
                Vec::new()
            };
            let unlisted = unlisted(&cfg, &tr.frontmatter);
            let size_bytes = fs::metadata(&meta.file_path).ok().map(|m| m.len());
            let mut raw_props = meta.raw_frontmatter;
            if let Some(nt) = &meta.bases_note_tags {
                raw_props.insert("tags".into(), json!(nt));
            } else {
                raw_props.remove("tags");
            }
            let mut urls = HashSet::new();
            let tree = (
                std::sync::Arc::new(serde_json::to_vec(&tr.hast)?),
                scan_embeds(&tr.hast, &mut urls),
            );
            let doc = SiteDoc {
                short_link: short_links.get(&tr.relative_path).cloned(),
                slug: tr.slug,
                relative_path: Some(tr.relative_path),
                frontmatter: tr.frontmatter,
                hast: None,
                body_html: tr.body_html,
                standalone_map: false,
                page_text: tr.page_text,
                description: tr.description,
                toc: tr.toc,
                has_math: tr.has_math,
                outgoing_links: tr.outgoing_links,
                tags: tr.tags,
                unlisted,
                encrypted: false,
                created_ms: meta.dates.created_ms,
                modified_ms: meta.dates.modified_ms,
                published_ms: meta.dates.published_ms,
                fallback_dates: meta.dates.fallback_dates,
                default_date_type: meta.dates.default_date_type,
                is_folder_or_tag_virtual: false,
                bases_blocks: tr.bases_blocks,
                bases_raw_props: raw_props,
                bases_file_tags: meta.bases_file_tags,
                bases_embeds: meta.bases_embeds,
                size_bytes,
            };
            Ok((doc, redirect, tree, urls, names))
        },
    )?;
    if let Some(catalog) = &mut drawings {
        let mut protected = HashSet::new();
        for (doc, _, tree, _, _) in &transformed {
            if encryption
                .as_ref()
                .is_some_and(|enc| enc.is_protected(&doc.slug))
            {
                protected.extend(doc.outgoing_links.iter().cloned());
            }
            catalog.note(doc, &tree.0);
        }
        catalog.canvases(content_dir, &all_files, &cfg, &protected)?;
    }
    for (mut doc, redirect, tree, urls, names) in transformed {
        if let Some(catalog) = &drawings {
            catalog.render_doc(&mut doc)?;
            for part in doc.body_html.split(excalidraw::EMBED).skip(1) {
                embed_urls.extend(extract_attr(&format!("<i {part}"), "data-url"));
            }
        }
        if let Some(enc) = &mut encryption {
            enc.mark(&mut doc, &[])?;
        }
        if !tree.0.is_empty()
            && let Some(state) = session.as_deref_mut()
        {
            state.store(&doc, urls.clone(), names);
        }
        // Inline Bases count for publication but do not create search graph edges.
        let targets = session
            .as_deref()
            .and_then(|s| s.embeds.get(&doc.slug))
            .unwrap_or(&urls);
        for target in targets.iter().filter(|t| t.ends_with(".base")) {
            base_refs
                .entry(target.clone())
                .or_default()
                .push(doc.slug.clone());
        }
        docs.push(doc);
        redirects.push(redirect);
        trees.push(tree);
        embed_urls.extend(urls);
    }
    let base_pages = standalone::append(
        drawings.as_ref(),
        base_refs,
        content_dir,
        &all_files,
        &cfg,
        &mut docs,
        &graph,
        &known_tags,
        &mut encryption,
        now_ms,
        session.as_deref_mut(),
    )?;
    for d in &docs[redirects.len()..] {
        redirects.push((d.slug.clone(), Vec::new()));
    }
    if let Some(state) = session.as_deref_mut() {
        state.index(&docs)?;
    }

    let filtered_out = removed.len();

    // 3. Virtual pages & broken link marking
    generate_lists(
        &mut docs,
        &cfg.locale,
        now_ms,
        session.as_deref(),
        Some(&cfg),
    )?;
    let live: HashSet<String> = docs.iter().map(|d| d.slug.clone()).collect();
    // Markdown documents precede standalone and virtual pages in the original input order.
    let mut md_pages: HashMap<String, TranscludeSource> = HashMap::new();
    for doc in &docs[..trees.len()] {
        if !doc.is_folder_or_tag_virtual
            && !doc.slug.ends_with(".canvas")
            && !doc.slug.ends_with(".base")
        {
            let title = doc
                .frontmatter
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Transclude of {}", doc.slug));
            md_pages.insert(
                doc.slug.clone(),
                TranscludeSource {
                    title,
                    hast: Value::Null,
                    encrypted: doc.encrypted,
                },
            );
        }
    }

    // Keep all slug keys for ambiguous short-link resolution, but only retain referenced trees.
    let mut targets = HashSet::new();
    let mut pending: Vec<_> = embed_urls.into_iter().collect();
    while let Some(url) = pending.pop() {
        if let Some((slug, _)) = lookup_md_page(&md_pages, &url)
            && targets.insert(slug.to_owned())
            && let Some(urls) = session.as_deref().and_then(|s| s.embeds.get(slug))
        {
            pending.extend(urls.iter().cloned());
        }
    }
    let markdown_count = trees.len();
    let has_protected = docs.iter().any(|doc| doc.encrypted);
    let mut broken_links: Vec<BrokenLink> = Vec::new();
    for (doc, (bytes, embeds)) in docs.iter_mut().zip(trees) {
        let mut tree: Value = if bytes.is_empty() {
            if !targets.contains(&doc.slug) {
                continue;
            }
            let state = session.as_deref().ok_or(io::ErrorKind::InvalidData)?;
            let meta = state.source(doc)?;
            let tr = transform_markdown_document_with_options(
                &meta,
                &graph,
                &known_tags,
                toc,
                &cfg.raw_config,
                &syntax_cfg,
                &latex_cfg,
                !doc.unlisted,
                None,
            )?;
            // Encrypted whole-note embeds also need the public target's rendered HTML.
            if has_protected && !doc.encrypted {
                doc.body_html = state.article(&doc.slug)?;
            }
            let mut tree = tr.hast;
            mark_links_recursive(&mut tree, &live, &removed, None);
            if let Some(source) = md_pages.get_mut(&doc.slug) {
                source.hast = tree;
            }
            continue;
        } else {
            serde_json::from_slice(&bytes)?
        };
        let mut page_broken = spec.check_links.then(Vec::new);
        if mark_links_recursive(&mut tree, &live, &removed, page_broken.as_mut()) {
            doc.body_html = format!(
                r#"<div class="markdown-preview-view markdown-rendered">{}</div>"#,
                hast_to_html(&tree)
            );
        }
        if let Some(list) = page_broken {
            for (target_slug, reason) in list {
                let entry = BrokenLink {
                    source_slug: doc.slug.clone(),
                    target_slug,
                    reason,
                };
                if !broken_links.contains(&entry) {
                    broken_links.push(entry);
                }
            }
        }
        if targets.contains(&doc.slug)
            && let Some(source) = md_pages.get_mut(&doc.slug)
        {
            if embeds || doc.encrypted {
                source.hast = tree.clone();
            } else {
                source.hast = tree;
                continue;
            }
        }
        if embeds || doc.encrypted {
            doc.hast = Some(tree);
        }
    }
    if let Some(cache) = cache.as_deref_mut() {
        cache.retain_pages(&live);
    }
    if let Some(state) = session.as_deref_mut() {
        state.prune(&live);
    }
    drop((live, removed, targets, known_tags));
    resolve_bases_blocks_in_docs(
        content_dir,
        &all_files,
        drawings.as_ref(),
        &cfg,
        &mut docs,
        &graph.all_slugs,
        &base_pages,
        &md_pages,
        encryption.as_ref(),
        now_ms,
    )?;
    drop((base_pages, md_pages, graph, drawings));
    for doc in &mut docs {
        if !doc.encrypted {
            doc.hast = None;
        }
    }
    cfg.encrypted_toc = cfg.plugin_options("table-of-contents").is_some()
        && docs.iter().any(|d| d.encrypted && !d.toc.is_empty());
    if let Some(enc) = encryption {
        enc.finish(
            cfg.encrypted_toc,
            &mut docs,
            markdown_count,
            output_dir,
            session.as_deref_mut(),
        )?;
        emitted_count += 1;
    }
    if !cfg.build_hooks.is_empty() {
        for doc in docs
            .iter_mut()
            .take(markdown_count)
            .filter(|doc| !doc.encrypted)
        {
            let page = HookPage {
                slug: &doc.slug,
                relative_path: doc
                    .relative_path
                    .as_deref()
                    .ok_or(io::ErrorKind::InvalidData)?,
                page_type: markdown_page_type(&cfg, &doc.slug),
                frontmatter: &doc.frontmatter,
            };
            doc.body_html = cfg
                .build_hooks
                .post_markdown(&page, std::mem::take(&mut doc.body_html))?;
        }
    }
    // Tag descriptions need the final article, after resolving embeds.
    if cfg.plugin_options("tag-page").is_some() {
        for d in docs.iter_mut().filter(|d| {
            !d.is_folder_or_tag_virtual
                && ListingScope::new(Some(&cfg), &d.slug, &cfg.locale)
                    .local_slug(&d.slug)
                    .starts_with("tags/")
                && !d.encrypted
                && !d.unlisted
        }) {
            if d.body_html.is_empty()
                && let Some(state) = session.as_deref()
                && state.summaries.contains_key(&d.slug)
            {
                d.body_html = state.article(&d.slug)?;
            }
        }
        for i in 0..docs.len() {
            let scope = ListingScope::new(Some(&cfg), &docs[i].slug, &cfg.locale);
            if docs[i].is_folder_or_tag_virtual
                && matches!(scope.local_slug(&docs[i].slug), "tags" | "tags/index")
            {
                docs[i].body_html = tag_page_list_html(
                    &docs[i].slug,
                    &docs,
                    &scope,
                    cfg.plugin_options("created-modified-date").is_some(),
                );
                if cfg.multilingual.is_none() {
                    break;
                }
            }
        }
    }
    phase("Rendering HTML");
    // 4. Emit HTML pages + 404.html
    debug_assert!(docs.iter().all(|d| d.hast.is_none()));
    let mut index = RenderIndex::new(&docs, Some(&cfg));
    index.translations = Translations::new(&docs, &cfg, &index.listings)?;
    // Preserve last-write order when two pages claim the same destination.
    let unique_slugs = docs
        .iter()
        .map(|d| Path::new(&d.slug))
        .collect::<HashSet<_>>()
        .len()
        == docs.len();
    let writers = if unique_slugs { jobs } else { 1 };
    if let Some(state) = session.as_deref().filter(|state| state.persistent)
        && (!unique_slugs
            || docs.iter().any(|doc| {
                state
                    .assets
                    .contains(Path::new(&format!("{}.html", doc.slug)))
                    || state
                        .assets
                        .contains(Path::new(&format!("{}-og-image.webp", doc.slug)))
            }))
    {
        return Err(io::Error::other(cache::CleanBuildRequired(
            "overlapping output paths require a clean build",
        )));
    }
    if !unique_slugs {
        let mut published: HashMap<&str, &str> = HashMap::new();
        for doc in docs.iter().rev() {
            let Some(path) = doc.relative_path.as_deref() else {
                continue;
            };
            if let Some(winner) = published.get(doc.slug.as_str()) {
                crate::terminal::warning(format_args!(
                    "{path} and {winner} share the route /{}. Only {winner} is published",
                    doc.slug
                ));
            } else {
                published.insert(&doc.slug, path);
            }
        }
    }
    let content_enabled = cfg.plugin_options("content-page").is_some();
    let pages = parallel::map(
        docs.iter().collect(),
        writers,
        || (),
        |_, idx, doc| {
            if !content_enabled
                && idx < markdown_count
                && !index.listings.contains_key(doc.slug.as_str())
            {
                return Ok(None);
            }
            if let Some(state) = session.as_deref() {
                return state.render(idx, doc, &index, &cfg, &all_files, output_dir);
            }
            let html = render_site_doc_html(&cfg, doc, &index, &all_files, idx)?;
            write_slug_file(output_dir, &format!("{}.html", doc.slug), html.as_bytes())?;
            Ok(None)
        },
    )?;
    if let Some(state) = session.as_deref_mut() {
        for (idx, (doc, page)) in docs.iter().zip(pages).enumerate() {
            if content_enabled
                || idx >= markdown_count
                || index.listings.contains_key(doc.slug.as_str())
            {
                state.rendered(&doc.slug, page);
            }
        }
    }
    emitted_count += docs.len()
        - if content_enabled {
            0
        } else {
            docs[..markdown_count]
                .iter()
                .filter(|d| !index.listings.contains_key(d.slug.as_str()))
                .count()
        };
    drop(index);
    // Published raster files by address, for drawings that show them.
    let mut pictures = HashMap::new();
    if drawing_opts.is_some() && og_assets.is_some() {
        for rel in all_files
            .iter()
            .filter(|rel| matches!(super::pipeline_md::media_tag(rel), Some("img")))
        {
            pictures.insert(
                format!(
                    "{}/{}",
                    cfg.site_base_path.trim_end_matches('/'),
                    slugify_file_path(rel.clone(), false).map_err(io::Error::other)?
                ),
                content_dir.join(rel),
            );
        }
    }
    let picture = |href: &str| {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let path = pictures.get(href)?;
        let kind = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "jpg" => "jpeg".to_owned(),
            other => other.to_owned(),
        };
        if fs::metadata(path).ok()?.len() > 4 * 1024 * 1024 {
            return None;
        }
        Some(format!(
            "data:image/{kind};base64,{}",
            STANDARD.encode(fs::read(path).ok()?)
        ))
    };
    // An encrypted page no longer holds a drawing here.
    let thumbnails: Vec<_> = docs
        .iter()
        .map(|doc| {
            (og_assets.is_some() && !doc.encrypted && doc.body_html.starts_with(excalidraw::START))
                .then(|| super::og_render::thumbnail(&doc.body_html, picture))
                .flatten()
        })
        .collect();
    drop(pictures);
    drop(all_files);
    for doc in &mut docs {
        doc.body_html = String::new();
        doc.toc = Vec::new();
    }
    let html_404 = cfg.render_not_found_html()?;
    write_slug_file(output_dir, "404.html", html_404.as_bytes())?;
    emitted_count += 1;

    // 4b. Emit AliasRedirects (scoped to published docs only)
    let published_pages: HashSet<String> = docs.iter().map(|d| d.slug.clone()).collect();
    let mut alias_targets: BTreeMap<String, String> = BTreeMap::new();
    if cfg.plugin_options("alias-redirects").is_none() {
        redirects.clear();
    }
    for (meta, (_, aliases)) in docs.iter().zip(&redirects) {
        for alias in aliases {
            if alias == &meta.slug
                || published_pages.contains(alias)
                || alias_targets.contains_key(alias)
            {
                continue;
            }
            alias_targets.insert(alias.clone(), meta.slug.clone());
        }
    }
    // On case-insensitive filesystems a redirect may name the same file as a page.
    let ignores_case = output_dir.join("404.HTML").exists();
    let mut occupied: HashSet<String> = if ignores_case {
        docs.iter().map(|d| d.slug.to_lowercase()).collect()
    } else {
        HashSet::new()
    };
    let mut collides = |slug: &str| ignores_case && !occupied.insert(slug.to_lowercase());
    let old_redirects = session
        .as_deref_mut()
        .map(|s| std::mem::take(&mut s.redirects))
        .unwrap_or_default();
    let mut reuse_redirect = |slug: &str, target: &str| {
        let Some(state) = session.as_deref_mut() else {
            return false;
        };
        let path = PathBuf::from(format!("{slug}.html"));
        state.redirects.insert(slug.to_owned(), target.to_owned());
        if old_redirects.get(slug).is_some_and(|t| t == target) && state.root.join(&path).is_file()
        {
            state.keep.insert(path);
            return true;
        }
        false
    };
    for (alias_slug, target_slug) in &alias_targets {
        let check = call_json(layout(
            json!(["alias", {"slug": target_slug, "alias": alias_slug}]).to_string(),
        ))?;
        if check[1] == true || check[2] == true || collides(alias_slug) {
            continue;
        }
        if reuse_redirect(alias_slug, target_slug) {
            emitted_count += 1;
            continue;
        }
        let target_url = resolve_relative(
            alias_slug.clone(),
            simplify_slug(target_slug.clone()).unwrap_or_else(|_| target_slug.clone()),
        )
        .unwrap_or_else(|_| target_slug.clone());
        let html = call_json(layout(
            json!(["redirect", {"title": target_slug, "url": target_url}]).to_string(),
        ))?;
        if let Some(body) = html.as_str() {
            write_slug_file(output_dir, &format!("{alias_slug}.html"), body.as_bytes())?;
            emitted_count += 1;
        }
    }
    drop(published_pages);
    drop(alias_targets);
    for (meta, (path_slug, _)) in docs.iter().zip(redirects) {
        let preserved = call_json(layout(
            json!(["case", {"path": meta.relative_path}]).to_string(),
        ))?;
        if let Some(cap_slug) = preserved.as_str()
            && cap_slug != path_slug
            && !collides(cap_slug)
        {
            if reuse_redirect(cap_slug, &meta.slug) {
                emitted_count += 1;
                continue;
            }
            let target_url = resolve_relative(
                cap_slug.to_string(),
                simplify_slug(meta.slug.clone()).unwrap_or_else(|_| meta.slug.clone()),
            )
            .unwrap_or_else(|_| meta.slug.clone());
            let html = call_json(layout(
                json!(["redirect", {"title": meta.slug, "url": target_url}]).to_string(),
            ))?;
            if let Some(body) = html.as_str() {
                write_slug_file(output_dir, &format!("{cap_slug}.html"), body.as_bytes())?;
                emitted_count += 1;
            }
        }
    }

    phase("Writing indexes");
    // 5. Emit ContentIndex (json, sitemap, rss)
    let mut index_rows = Vec::new();
    for (idx, doc) in docs.iter().enumerate() {
        if doc.unlisted {
            continue;
        }
        let simple = doc.slug.clone();
        let (iso, _) = format_short_date(doc.modified_ms, &cfg.locale);
        let fallback_date = doc.is_folder_or_tag_virtual
            || doc.slug.ends_with(".canvas")
            || doc.slug.ends_with(".base")
            || cfg.plugin_options("created-modified-date").is_none();
        let date_from_fm = !fallback_date
            && doc
                .frontmatter
                .get(&doc.default_date_type)
                .is_some_and(|v| !v.is_null());
        let rel_fp = doc
            .relative_path
            .clone()
            .unwrap_or_else(|| format!("{}.md", doc.slug));
        let mut row = call_json(publish(
            json!([
                "entry",
                {
                    "slug": simple,
                    "frontmatter": doc.frontmatter,
                    "relativePath": rel_fp,
                    "links": doc.outgoing_links,
                    "text": doc.page_text,
                    "description": doc.description,
                    "date": iso
                },
                {"rssLimit": 10}
            ])
            .to_string(),
        ))?;
        if !row.is_null() {
            if let Some(short) = &doc.short_link {
                row["shortPermalink"] = json!(short);
            }
            index_rows.push(json!([row, fallback_date, date_from_fm, idx]));
        }
    }
    let content_idx_json = call_json(publish(
        json!(["json", {"baseUrl": cfg.base_url, "rows": index_rows}]).to_string(),
    ))?;
    write_slug_file(
        output_dir,
        "static/contentIndex.json",
        content_idx_json.as_str().unwrap_or("{}").as_bytes(),
    )?;
    emitted_count += 1;

    let options = &cfg.raw_config["configuration"]["contentIndex"];
    if options["enableSiteMap"] != false {
        let sitemap_xml = call_json(publish(
            json!(["site", {"baseUrl": cfg.base_url, "scheme": cfg.url_scheme, "rows": index_rows}]).to_string(),
        ))?;
        write_slug_file(
            output_dir,
            "sitemap.xml",
            sitemap_xml.as_str().unwrap_or("").as_bytes(),
        )?;
        emitted_count += 1;
    }
    if options["enableRSS"] != false {
        let rss_label = label(&cfg.locale, "rss");
        let rss_xml = call_json(publish(
            json!(["rss", {
                "baseUrl": cfg.base_url, "scheme": cfg.url_scheme, "pageTitle": cfg.page_title,
                "locale": rss_label, "limit": 10, "rows": index_rows
            }])
            .to_string(),
        ))?;
        write_slug_file(
            output_dir,
            "index.xml",
            rss_xml.as_str().unwrap_or("").as_bytes(),
        )?;
        emitted_count += 1;
    }
    for row in &mut index_rows {
        if let Some(entry) = row[0].as_object_mut() {
            entry.shift_remove("content");
            entry.shift_remove("richContent");
        }
    }
    let page_index = call_json(publish(
        json!(["json", {"baseUrl": cfg.base_url, "rows": index_rows}]).to_string(),
    ))?;
    write_slug_file(
        output_dir,
        "static/pageIndex.json",
        page_index.as_str().unwrap_or("{}").as_bytes(),
    )?;
    emitted_count += 1;
    drop((index_rows, content_idx_json));
    if let Some((template, font_bank, icon_png)) = og_assets {
        phase("Generating OG images");
        // 6. Emit OG Images natively via resvg + cosmic-text + image-webp
        let cards = parallel::map(
            docs,
            writers,
            || (None, icon_png.clone()),
            |(worker, icon), idx, doc| {
                let has_user_img = doc
                    .frontmatter
                    .get("socialImage")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty());
                if has_user_img {
                    return Ok(None);
                }
                let rel = format!("{}-og-image.webp", doc.slug);
                let drawing = thumbnails[idx].clone();
                // Its pictures can change while the page stays the same.
                if drawing.is_none()
                    && cache.is_some()
                    && session.as_deref().is_some_and(|state| {
                        state.resources.is_some()
                            && !state.changes.config
                            && state.changes.overrides.is_empty()
                            && state
                                .keep
                                .contains(Path::new(&format!("{}.html", doc.slug)))
                            && state.root.join(&rel).is_file()
                    })
                {
                    return Ok(Some((rel, None)));
                }
                let date_text = (template.show_date
                    && cfg.plugin_options("created-modified-date").is_some()
                    && !doc.is_folder_or_tag_virtual)
                    .then(|| format_short_date(doc.modified_ms, &cfg.locale).1);
                let mins = call_json(layout(json!(["time", {"text": doc.page_text}]).to_string()))?
                    .as_u64()
                    .unwrap_or(1);
                let raw_title = doc
                    .frontmatter
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled");
                let desc = if doc.description.is_empty() {
                    label(&cfg.locale, "desc").to_owned()
                } else {
                    doc.description
                };
                let card = OgCardInput {
                    base_url: cfg.base_url.clone(),
                    title: format!("{raw_title}{}", cfg.page_title_suffix),
                    description: desc,
                    date_text,
                    reading_time_text: format!("{mins} min read"),
                    tags: if template.show_tags { doc.tags } else { vec![] },
                    icon_png: icon.take(),
                    width: 1200,
                    height: 630,
                    format: OgImageFormat::Webp,
                    webp_preset: cfg.og_webp_preset,
                    template: template.clone(),
                    drawing,
                };
                let (webp, entry) = match cache.as_deref() {
                    Some(cache) => cache.render(&rel, &card, &font_bank, worker)?,
                    None => (
                        worker
                            .get_or_insert_with(|| font_bank.worker())
                            .render_card(&card)?,
                        None,
                    ),
                };
                *icon = card.icon_png;
                if session.is_none() || entry.is_some() || cache.is_none() {
                    write_slug_file(output_dir, &rel, &webp)?;
                }
                Ok(Some((rel, entry)))
            },
        )?;
        for (rel, entry) in cards.into_iter().flatten() {
            if entry.is_none()
                && cache.is_some()
                && let Some(state) = session.as_deref_mut()
            {
                state.keep.insert(rel.clone().into());
            }
            if let Some(cache) = cache.as_deref_mut() {
                cache.record(rel, entry);
            }
            emitted_count += 1;
        }
    }

    Ok(BuildStats {
        parsed_markdown,
        filtered_out,
        emitted_files: emitted_count,
        broken_links,
    })
}

#[cfg(test)]
fn publication_spec(repo: &Path, root: &Path, explicit: bool) -> ProjectSpec {
    let mut spec = fixture_spec(repo, &root.join("content"));
    let mut cfg: Value =
        serde_yaml::from_str(&fs::read_to_string(&spec.config_path).unwrap()).unwrap();
    for p in cfg["plugins"].as_array_mut().unwrap() {
        match p["source"].as_str().unwrap_or_default() {
            "@quartz-community/explicit-publish" => p["enabled"] = json!(explicit),
            "@quartz-community/unlisted-pages" => p["enabled"] = json!(true),
            _ => {}
        }
    }
    spec.config_path = root.join("glint.config.yaml");
    fs::write(&spec.config_path, serde_yaml::to_string(&cfg).unwrap()).unwrap();
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_index_keeps_unique_listed_backlinks_in_source_order() {
        let docs: Vec<_> = [false, true, false]
            .into_iter()
            .enumerate()
            .map(|(i, unlisted)| SiteDoc {
                slug: format!("source-{i}"),
                unlisted,
                frontmatter: Map::from_iter([("title".to_owned(), json!("Example"))]),
                outgoing_links: vec!["target".into(), "other".into(), "target".into()],
                ..Default::default()
            })
            .collect();
        let index = RenderIndex::new(&docs, None);
        assert_eq!(index.pages[2].title, Some("Example"));
        assert_eq!(index.pages[2].slug, "source-2");
        assert_eq!(index.backlinks["target"], [0, 2]);
        let files: Vec<_> = docs
            .iter()
            .enumerate()
            .map(|(i, d)| json!({"index":i,"unlisted":d.unlisted,"links":d.outgoing_links}))
            .collect();
        let original = call_json(layout(
            json!(["backlinks",{"files":files,"slug":"target"}]).to_string(),
        ))
        .unwrap();
        assert_eq!(original, json!(index.backlinks["target"]));
    }

    #[test]
    fn builds_temp_docs_site_end_to_end_in_pure_rust() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tmp = std::env::temp_dir().join(format!("quartz-e2e-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let content = tmp.join("content");
        let out = tmp.join("public");
        fs::create_dir_all(content.join("features")).unwrap();

        fs::write(
            content.join("index.md"),
            "---\ntitle: Home\npublish: true\ntags:\n  - docs\n---\n\nWelcome to [[features/Latex]]. #intro\n",
        )
        .unwrap();
        let latex_src =
            fs::read_to_string(repo.join("fixtures/site/content/features/Latex.md")).unwrap();
        let latex_pub = latex_src.replacen("---\n", "---\npublish: true\n", 1);
        fs::write(content.join("features/Latex.md"), latex_pub).unwrap();
        fs::write(
            content.join("features/draft-note.md"),
            "---\ntitle: Hidden\npublish: true\ndraft: true\n---\nSecret",
        )
        .unwrap();
        fs::write(
            content.join("features/private-note.md"),
            "---\ntitle: Private\n---\nNot published",
        )
        .unwrap();

        let stats =
            build_project_end_to_end(&publication_spec(&repo, &tmp, true), &out, None).unwrap();
        assert_eq!(stats.parsed_markdown, 4);
        assert_eq!(stats.filtered_out, 2);
        assert!(stats.emitted_files > 40);

        assert!(out.join("index.html").is_file());
        assert!(out.join("features/latex.html").is_file());
        assert!(!out.join("features/draft-note.html").exists());
        assert!(!out.join("features/private-note.html").exists());
        assert!(out.join("404.html").is_file());
        assert!(out.join("CNAME").is_file());
        assert!(out.join("favicon.ico").is_file());
        assert!(out.join("sitemap.xml").is_file());
        assert!(out.join("index.xml").is_file());
        assert!(out.join("static/contentIndex.json").is_file());
        assert!(out.join("index-og-image.webp").is_file());
        assert!(out.join("features/latex-og-image.webp").is_file());

        let latex_html = fs::read_to_string(out.join("features/latex.html")).unwrap();
        assert!(latex_html.contains(r#"class="katex""#));
        assert!(latex_html.contains("<figure data-rehype-pretty-code-figure>"));
        assert!(latex_html.contains(r#"class="breadcrumb-container""#));

        let mut no_crumbs_spec = publication_spec(&repo, &tmp, true);
        let mut no_crumbs_cfg: Value =
            serde_yaml::from_str(&fs::read_to_string(&no_crumbs_spec.config_path).unwrap())
                .unwrap();
        for p in no_crumbs_cfg["plugins"].as_array_mut().unwrap() {
            if matches!(
                p["source"].as_str(),
                Some(
                    "@quartz-community/breadcrumbs"
                        | "@quartz-community/comments"
                        | "@quartz-community/latex"
                )
            ) {
                p["enabled"] = json!(false);
            }
        }
        let no_crumbs_yaml = tmp.join("no-crumbs.yaml");
        fs::write(
            &no_crumbs_yaml,
            serde_yaml::to_string(&no_crumbs_cfg).unwrap(),
        )
        .unwrap();
        no_crumbs_spec.config_path = no_crumbs_yaml;
        let out2 = tmp.join("public-no-crumbs");
        fs::create_dir_all(out2.join("stale-dir")).unwrap();
        fs::write(out2.join("features"), "blocking-file").unwrap();
        fs::write(out2.join("stale.html"), "old").unwrap();
        build_project_end_to_end(&no_crumbs_spec, &out2, None).unwrap();
        assert!(!out2.join("stale-dir").exists());
        assert!(!out2.join("stale.html").exists());
        assert!(out2.join("features").is_dir());
        let no_crumbs_html = fs::read_to_string(out2.join("features/latex.html")).unwrap();
        assert!(!no_crumbs_html.contains("breadcrumb-container"));
        assert!(!no_crumbs_html.contains("class=\"giscus\""));
        assert!(!no_crumbs_html.contains(r#"class="katex""#));
        assert!(!no_crumbs_html.contains("katex.min.css"));
        assert!(!no_crumbs_html.contains("copy-tex.min.js"));
        assert!(!no_crumbs_html.contains("resource-after-4d17ca64.js"));
        assert!(!out2.join("static/resource-after-4d17ca64.js").exists());
        assert!(
            !fs::read_to_string(out2.join("index.html"))
                .unwrap()
                .contains("katex.min.css")
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn markdown_transcludes_resolve_relative_links_and_inline_content() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tmp =
            std::env::temp_dir().join(format!("quartz-transclude-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let content = tmp.join("content");
        let out = tmp.join("public");
        fs::create_dir_all(content.join("02. Reference Notes/Topics")).unwrap();
        fs::create_dir_all(content.join("clippings")).unwrap();

        fs::write(
            content.join("index.md"),
            "---\ntitle: Home\npublish: true\n---\n\nHome\n",
        )
        .unwrap();
        fs::write(
            content.join("clippings/other.md"),
            "---\ntitle: Other\npublish: true\n---\n\nOther content\n",
        )
        .unwrap();
        fs::write(
            content.join("clippings/Customizing builds with release profiles - The Rust Programming Language.md"),
            "---\ntitle: Release Profiles\npublish: true\n---\n\nIntro paragraph with [[other]].\n\n## Section\n\nSection body ^my-block\n\n## Next\n\nAfter section\n",
        )
        .unwrap();
        fs::write(
            content.join("02. Reference Notes/Topics/Hari 222 Belajar Rust.md"),
            "---\ntitle: Hari 222\npublish: true\n---\n\n![[clippings/Customizing builds with release profiles - The Rust Programming Language]]\n\n![[clippings/Customizing builds with release profiles - The Rust Programming Language#Section]]\n\n![[clippings/Customizing builds with release profiles - The Rust Programming Language#^my-block]]\n\n![[clippings/Unpublished Note]]\n",
        )
        .unwrap();

        build_project_end_to_end(&publication_spec(&repo, &tmp, true), &out, None).unwrap();
        let html =
            fs::read_to_string(out.join("02.-reference-notes/topics/hari-222-belajar-rust.html"))
                .unwrap();
        let expected_target = "../../clippings/customizing-builds-with-release-profiles---the-rust-programming-language";
        assert!(
            html.contains(r#"class="embed-title markdown-embed-title">Release Profiles</div>"#)
        );
        assert!(html.contains("Intro paragraph with"));
        assert!(html.contains(r#"href="../../clippings/other""#));
        assert!(html.contains(&format!(
            r#"href="{expected_target}" class="internal internal-link transclude-src""#
        )));
        assert!(html.contains(&format!(r#"href="{expected_target}#section""#)));
        assert!(html.contains(&format!(r#"href="{expected_target}#^my-block""#)));
        assert!(html.contains("Section body"));
        assert!(html.contains("After section"));
        assert!(html.contains(r#"href="../../clippings/unpublished-note""#));
        assert!(!html.contains("topics/clippings/"));

        let _ = fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod integration;
