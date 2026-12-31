use super::*;
use ring::rand::{SecureRandom, SystemRandom};

pub(super) const DEFAULT_INDEX: &str = "static/encryptedContentIndex.json";

pub(super) struct Encryption {
    field: String,
    iterations: u32,
    unlist: bool,
    path: String,
    // Secrets must never become component props, Bases properties or index fields.
    passwords: HashMap<String, String>,
}

fn random<const N: usize>() -> io::Result<String> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("random source unavailable"))?;
    Ok(hex::encode(bytes))
}

fn encrypt(text: &str, password: &str, iterations: u32) -> io::Result<String> {
    let salt = random::<16>()?;
    let key = call_json(publish(
        json!(["key",{"password":password,"salt":salt,"rounds":iterations}]).to_string(),
    ))?;
    let sealed = call_json(publish(
        json!(["seal",{"text":text,"key":key,"salt":salt,"iv":random::<12>()?}]).to_string(),
    ))?;
    sealed
        .as_str()
        .map(str::to_owned)
        .ok_or(io::ErrorKind::InvalidData.into())
}

impl Encryption {
    pub(super) fn load(cfg: &PipelineConfig) -> io::Result<Option<Self>> {
        let Some(opts) = cfg.plugin_options("encrypted-pages") else {
            return Ok(None);
        };
        let iterations = match opts.get("iterations") {
            None => 600000,
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=600000).contains(n))
                .ok_or(io::ErrorKind::InvalidInput)? as u32,
        };
        let path = opts["outputPath"]
            .as_str()
            .unwrap_or(DEFAULT_INDEX)
            .trim_start_matches('/');
        if path.contains(['\\', ':']) || path.split('/').any(|s| matches!(s, "" | "." | "..")) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Some(Self {
            field: opts["passwordField"].as_str().unwrap_or("password").into(),
            iterations,
            unlist: opts["unlistWhenEncrypted"] == true,
            path: path.into(),
            passwords: HashMap::new(),
        }))
    }

    pub(super) fn prepare(&mut self, meta: &mut ParsedDocMeta) -> io::Result<()> {
        let raw = meta.raw_frontmatter.remove(&self.field);
        let field = meta.frontmatter.remove(&self.field).or(raw);
        let password = match field {
            None | Some(Value::Null) => return Ok(()),
            Some(Value::String(s)) if s.is_empty() => return Ok(()),
            Some(Value::String(s)) => s,
            Some(Value::Number(n)) => n.to_string(),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid encrypted page password",
                ));
            }
        };
        if self.passwords.insert(meta.slug.clone(), password).is_some() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    pub(super) fn is_protected(&self, slug: &str) -> bool {
        self.passwords.contains_key(slug)
    }

    pub(super) fn is_unlisted(&self, frontmatter: &Map<String, Value>) -> io::Result<bool> {
        let state = call_json(publish(
            json!(["encrypted", frontmatter, self.unlist]).to_string(),
        ))?;
        Ok(state["unlisted"] == true)
    }

    pub(super) fn mark(&mut self, doc: &mut SiteDoc, refs: &[String]) -> io::Result<()> {
        if let Some(pw) = refs
            .iter()
            .filter_map(|s| self.passwords.get(s))
            .next()
            .cloned()
        {
            self.passwords.insert(doc.slug.clone(), pw);
        }
        if !self.passwords.contains_key(&doc.slug) {
            return Ok(());
        }
        doc.unlisted = self.is_unlisted(&doc.frontmatter)?;
        doc.encrypted = true;
        doc.page_text.clear();
        doc.description.clear();
        doc.frontmatter.remove("description");
        doc.bases_raw_props.remove("description");
        Ok(())
    }

    // Resolve title-only references without publishing redirects or exposing hidden pages.
    pub(super) fn add_title_fallbacks(
        &self,
        graph: &mut SlugGraph,
        docs: &[ParsedDocMeta],
        cfg: &PipelineConfig,
    ) {
        if self.unlist || self.passwords.is_empty() {
            return;
        }
        let mut taken: HashSet<_> = graph
            .all_slugs
            .iter()
            .map(|s| {
                let slug = s.strip_suffix("/index").unwrap_or(s);
                slug.rsplit('/').next().unwrap_or(slug).to_owned()
            })
            .collect();
        taken.extend(["index".into(), "404".into()]);
        let mut candidates = HashMap::new();
        for doc in docs {
            let Some(title) = doc.frontmatter.get("title").and_then(Value::as_str) else {
                continue;
            };
            let key = paths_rs::port::slugify_path(title.trim());
            if key.is_empty() || key.contains('/') || !taken.insert(key.clone()) {
                candidates.remove(&key);
                continue;
            }
            if self.passwords.contains_key(&doc.slug)
                && !unlisted(cfg, &doc.frontmatter)
                && doc.frontmatter.get("stealth") != Some(&Value::Bool(true))
            {
                candidates.insert(key, doc.slug.clone());
            }
        }
        graph.aliases.extend(candidates);
    }

    pub(super) fn can_embed(&self, owner: &str, target: &str) -> bool {
        self.passwords
            .get(target)
            .is_none_or(|pw| self.passwords.get(owner) == Some(pw))
    }

    pub(super) fn locked_html(
        &self,
        slug: &str,
        html: &str,
        standalone: bool,
    ) -> io::Result<String> {
        let pw = self.passwords.get(slug).ok_or(io::ErrorKind::InvalidData)?;
        let data = encrypt(html, pw, self.iterations)?;
        let class = if standalone {
            "encrypted-page popover-hint"
        } else {
            "encrypted-page"
        };
        Ok(format!(
            r#"<div class="{class}" data-encrypted="{data}" data-iterations="{}"></div>"#,
            self.iterations
        ))
    }

    pub(super) fn finish(
        self,
        cfg: &PipelineConfig,
        docs: &mut [SiteDoc],
        markdown_count: usize,
        output: &Path,
        mut preview: Option<&mut Preview>,
    ) -> io::Result<()> {
        let mut entries = Vec::new();
        // Expand public whole-note embeds only after their Bases views have been resolved.
        // An encrypted target must never be copied as plaintext to another page.
        let public: HashMap<_, _> = if self.passwords.is_empty() {
            HashMap::new()
        } else {
            docs[..markdown_count]
                .iter()
                .filter(|d| !d.encrypted)
                .map(|d| (d.slug.clone(), d.body_html.clone()))
                .collect()
        };
        for doc in docs.iter_mut().filter(|d| d.encrypted) {
            if let Some(state) = preview.as_deref_mut() {
                if state.summaries.contains_key(&doc.slug) && !state.dirty.contains(&doc.slug) {
                    if let Some(entry) = state.shadows.get(&doc.slug) {
                        entries.push(entry.clone());
                    }
                    doc.body_html.clear();
                    doc.hast = None;
                    continue;
                }
                state.shadows.remove(&doc.slug);
            }
            let pw = self
                .passwords
                .get(&doc.slug)
                .ok_or(io::ErrorKind::InvalidData)?;
            let iterations = self.iterations;
            if let Some(tree) = doc.hast.as_mut()
                && expand_public(tree, &public)
            {
                doc.body_html = format!(
                    r#"<div class="markdown-preview-view markdown-rendered">{}</div>"#,
                    hast_to_html(tree)
                );
            }
            if cfg.encrypted_toc && !doc.toc.is_empty() {
                doc.body_html.push_str(r#"<template data-private-toc>"#);
                doc.body_html.push_str(&toc_items(&doc.toc));
                doc.body_html.push_str("</template>");
            }
            let content = super::presentation_body(
                &doc.body_html,
                cfg.plugin_options("slides")
                    .and_then(|_| doc.frontmatter.get("slides")),
            );
            doc.body_html = self.locked_html(&doc.slug, &content, true)?;
            doc.hast = None;
            doc.bases_blocks.clear();
            if doc.unlisted && doc.frontmatter.get("stealth") != Some(&Value::Bool(true)) {
                let shadow=call_json(publish(json!(["shadow",{"slug":doc.slug,"frontmatter":doc.frontmatter,"relativePath":doc.relative_path,"links":doc.outgoing_links}]).to_string()))?;
                let ciphertext = encrypt(&shadow.to_string(), pw, iterations)?;
                let entry = json!({"ciphertext":ciphertext,"iterations":iterations});
                if let Some(state) = preview.as_deref_mut() {
                    state.shadows.insert(doc.slug.clone(), entry.clone());
                }
                entries.push(entry);
            }
        }
        write_slug_file(
            output,
            &self.path,
            &serde_json::to_vec(&json!({"version":1,"entries":entries}))?,
        )
    }
}

fn expand_public(tree: &mut Value, public: &HashMap<String, String>) -> bool {
    if tree["type"] == "raw"
        && let Some(raw) = tree["value"].as_str().filter(|s| {
            s.starts_with(r#"<div class="transclude "#) && !s.contains("markdown-embed-content")
        })
        && extract_attr(raw, "data-block").is_none_or(|s| s.is_empty())
        && let Some(url) = extract_attr(raw, "data-url")
        && let Some(body) = public.get(&url)
    {
        tree["value"] = json!(format!(
            r#"<div class="transclude internal-embed markdown-embed inline-embed is-loaded">{body}</div>"#
        ));
        return true;
    }
    let mut changed = false;
    for child in tree
        .get_mut("children")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        changed |= expand_public(child, public)
    }
    changed
}
