use super::super::pipeline_md::{media_tag, percent_decode_str};
use super::{BrokenLink, PrivateLink, TranscludeSource, extract_attr, lookup_md_page};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

struct Reference {
    source: String,
    target: String,
    fragment: String,
    kind: Kind,
}

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
enum Kind {
    Link,
    Embed,
    Media,
}

#[derive(Default)]
pub(super) struct LinkCheck {
    references: Vec<Reference>,
    anchors: HashMap<String, HashSet<String>>,
}

impl LinkCheck {
    pub(super) fn scan(&mut self, slug: &str, tree: &Value, drawing: bool) {
        let mut ids = HashSet::new();
        self.visit(slug, tree, &mut ids);
        if !drawing {
            self.anchors.insert(slug.to_owned(), ids);
        }
    }

    fn push(&mut self, source: &str, target: &str, fragment: &str, kind: Kind) {
        self.references.push(Reference {
            source: source.to_owned(),
            target: target.to_owned(),
            fragment: percent_decode_str(fragment),
            kind,
        });
    }

    pub(super) fn link(&mut self, source: &str, target: &str) {
        self.push(source, target, "", Kind::Link);
    }

    fn visit(&mut self, slug: &str, node: &Value, ids: &mut HashSet<String>) {
        if node["type"] == "raw" {
            let raw = node["value"].as_str().unwrap_or_default();
            if raw.starts_with(r#"<div class="transclude "#) {
                if let Some(url) = extract_attr(raw, "data-url") {
                    let block = extract_attr(raw, "data-block").unwrap_or_default();
                    self.push(slug, &url, block.trim_start_matches('#'), Kind::Embed);
                }
            } else if raw.starts_with("<span ") && raw.contains("mod-empty-attachment") {
                if let Some(src) = extract_attr(raw, "src") {
                    self.push(slug, &src, "", Kind::Media);
                }
            } else {
                raw_anchors(raw, ids);
            }
        }
        if node["type"] == "element" {
            let props = &node["properties"];
            ids.extend(
                ["id", "name"]
                    .iter()
                    .filter_map(|key| props[*key].as_str())
                    .map(str::to_owned),
            );
            let tag = node["tagName"].as_str().unwrap_or_default();
            if tag == "a" {
                let href = props["href"].as_str().unwrap_or_default();
                let fragment = href.split_once('#').map_or("", |(_, fragment)| fragment);
                if let Some(target) = props["data-slug"].as_str() {
                    self.push(slug, target, fragment, Kind::Link);
                } else if href.starts_with('#') {
                    self.push(slug, slug, fragment, Kind::Link);
                }
            } else if matches!(tag, "img" | "audio" | "video" | "iframe")
                && let Some(target) = props["src"].as_str().and_then(|src| local_file(slug, src))
            {
                self.push(slug, &target, "", Kind::Media);
            }
        }
        for child in node["children"].as_array().into_iter().flatten() {
            self.visit(slug, child, ids);
        }
    }

    pub(super) fn finish(
        self,
        live: &HashSet<String>,
        removed: &HashMap<String, String>,
        files: &HashSet<String>,
        md_pages: &HashMap<String, TranscludeSource>,
        private: &HashMap<&str, &'static str>,
    ) -> (Vec<BrokenLink>, Vec<PrivateLink>) {
        let mut broken = Vec::new();
        let mut exposed = Vec::new();
        let mut seen = HashSet::new();
        let mut seen_private = HashSet::new();
        for link in self.references {
            let mut target = link.target;
            if link.kind == Kind::Embed
                && !live.contains(&target)
                && let Some((page, _)) = lookup_md_page(md_pages, &target)
            {
                target = page.to_owned();
            }
            let index = format!("{target}/index");
            let page = [&target, &index]
                .into_iter()
                .find(|slug| live.contains(*slug));
            if let Some(page) = page
                && let Some(reason) = private.get(page.as_str())
                && !private.contains_key(link.source.as_str())
                && seen_private.insert((link.source.clone(), page.clone()))
            {
                exposed.push(PrivateLink {
                    source_slug: link.source.clone(),
                    target_slug: page.clone(),
                    reason,
                });
            }
            let reason = removed.get(&target).cloned();
            let ok = if let Some(page) = page {
                let known = self.anchors.get(page).is_none_or(|ids| {
                    has_anchor(ids, &link.fragment)
                        // Embeds find blocks without regard to case. Browsers do not.
                        || (link.kind == Kind::Embed
                            && link.fragment.starts_with('^')
                            && ids.contains(&link.fragment.to_lowercase()))
                });
                if !known {
                    target = format!("{target}#{}", link.fragment);
                }
                known
            } else {
                files.contains(&target)
                    || match link.kind {
                        Kind::Media => target.starts_with("static/"),
                        _ => {
                            target == "tags"
                                || target.starts_with("tags/")
                                || target.ends_with("/index")
                        }
                    }
            };
            if !ok && seen.insert((link.source.clone(), target.clone())) {
                broken.push(BrokenLink {
                    source_slug: link.source,
                    target_slug: target,
                    reason,
                });
            }
        }
        (broken, exposed)
    }
}

fn has_anchor(ids: &HashSet<String>, fragment: &str) -> bool {
    fragment.is_empty()
        || fragment.eq_ignore_ascii_case("top")
        || fragment.starts_with(":~:")
        || ids.contains(fragment)
}

fn local_file(slug: &str, src: &str) -> Option<String> {
    let path = src.split(['#', '?']).next()?;
    if hast_rs::port::external_value(src) || path.starts_with('/') || media_tag(path).is_none() {
        return None;
    }
    let path = percent_decode_str(path);
    let mut parts: Vec<&str> = slug.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn raw_anchors(raw: &str, ids: &mut HashSet<String>) {
    for key in ["id", "name"] {
        for (at, _) in raw.match_indices(key) {
            if !raw[..at].ends_with(|c: char| c.is_ascii_whitespace()) {
                continue;
            }
            let Some(value) = raw[at + key.len()..].trim_start().strip_prefix('=') else {
                continue;
            };
            let value = value.trim_start();
            let id = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => value[1..].split(quote).next(),
                _ => value
                    .split(|c: char| c.is_ascii_whitespace() || c == '>')
                    .next(),
            };
            ids.extend(id.map(str::to_owned));
        }
    }
}
