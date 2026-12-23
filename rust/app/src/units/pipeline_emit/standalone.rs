use super::super::pipeline_md::media_element;
use super::*;
use encrypted::Encryption;

pub(super) struct BasePage {
    pub data: super::super::bases_render::BasesData,
    pub file: Value,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append(
    drawings: Option<&excalidraw::Catalog>,
    mut refs: HashMap<String, Vec<String>>,
    content: &Path,
    files: &[String],
    cfg: &PipelineConfig,
    docs: &mut Vec<SiteDoc>,
    graph: &SlugGraph,
    tags: &HashSet<String>,
    encryption: &mut Option<Encryption>,
    now: i64,
    mut preview: Option<&mut Preview>,
) -> io::Result<HashMap<String, BasePage>> {
    let mut bases = HashMap::new();
    for doc in docs.iter() {
        for link in &doc.outgoing_links {
            refs.entry(link.clone()).or_default().push(doc.slug.clone());
        }
    }
    // Quartz emits Canvas pages before Bases, including in the sitemap.
    for rel in files
        .iter()
        .filter(|p| p.ends_with(".canvas"))
        .chain(files.iter().filter(|p| p.ends_with(".base")))
    {
        let Some((_, ext @ ("canvas" | "base"))) = rel.rsplit_once('.') else {
            continue;
        };
        let plugin = if ext == "canvas" {
            "canvas-page"
        } else {
            "bases-page"
        };
        if cfg.plugin_options(plugin).is_none() {
            continue;
        }
        let page = call_json(navigation(
            json!(["virtual",{"path":rel,"dir":content}]).to_string(),
        ))?;
        let slug = page[0]
            .as_str()
            .ok_or(io::ErrorKind::InvalidData)?
            .to_string();
        let mut by = refs.remove(&slug).unwrap_or_default();
        by.sort();
        by.dedup();
        let fm = json!({"title":page[1],"tags":[]});
        let fm = fm.as_object().unwrap();
        if excluded_by(cfg, fm, rel, &by)?.is_some() {
            continue;
        }
        let path = content.join(rel);
        let raw = fs::read_to_string(&path)?;
        let mut doc = SiteDoc {
            slug,
            relative_path: Some(rel.clone()),
            frontmatter: fm.clone(),
            unlisted: unlisted(cfg, fm),
            created_ms: now,
            modified_ms: now,
            published_ms: now,
            fallback_dates: vec!["created", "modified", "published"],
            default_date_type: "modified".into(),
            size_bytes: Some(raw.len() as u64),
            ..Default::default()
        };
        if ext == "canvas" {
            if let Some(state) = preview.as_deref()
                && state.boards.contains_key(&doc.slug)
                && !state.dirty.contains(&doc.slug)
                && by.is_empty()
            {
                doc.body_html = state.article(&doc.slug)?;
                if let Some(catalog) = drawings {
                    doc.outgoing_links = drawing_links(catalog, &raw);
                }
                docs.push(doc);
                continue;
            }
            let Ok(board) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let mut meta = ParsedDocMeta {
                relative_path: rel.clone(),
                file_path: path,
                body: String::new(),
                frontmatter: doc.frontmatter.clone(),
                raw_frontmatter: Map::new(),
                bases_file_tags: vec![],
                bases_embeds: vec![],
                bases_note_tags: None,
                path_slug: doc.slug.clone(),
                slug: doc.slug.clone(),
                alias_slugs: vec![],
                front_links: vec![],
                dates: super::super::dates::FileDates {
                    created_ms: now,
                    modified_ms: now,
                    published_ms: now,
                    fallback_dates: doc.fallback_dates.clone(),
                    default_date_type: "modified".into(),
                },
            };
            if let Some(state) = preview.as_deref_mut() {
                let files = board["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|n| slugify_file_path(n["file"].as_str()?.into(), false).ok())
                    .collect();
                state.boards.insert(doc.slug.clone(), files);
            }
            doc.body_html = canvas(
                drawings,
                &board,
                &mut meta,
                graph,
                tags,
                docs,
                cfg,
                preview.as_deref(),
            )?;
        } else {
            let Some(data) = parse_bases_yaml(&raw) else {
                continue;
            };
            bases.insert(
                doc.slug.clone(),
                BasePage {
                    data,
                    file: page[3]["file"].clone(),
                },
            );
        }
        if let Some(catalog) = drawings {
            // A board that shows a drawing appears in its backlinks and graph.
            if ext == "canvas" {
                doc.outgoing_links = drawing_links(catalog, &raw);
            }
        }
        if let Some(enc) = encryption {
            enc.mark(&mut doc, &by)?;
        }
        docs.push(doc);
    }
    Ok(bases)
}

fn drawing_links(catalog: &excalidraw::Catalog, raw: &str) -> Vec<String> {
    let board: Value = serde_json::from_str(raw).unwrap_or_default();
    let mut links = Vec::new();
    for node in board["nodes"].as_array().into_iter().flatten() {
        if let Some(file) = node["file"].as_str()
            && let Ok(slug) = slugify_file_path(file.into(), false)
            && catalog.is_drawing(&slug)
            && !links.contains(&slug)
        {
            links.push(slug);
        }
    }
    links
}

fn color(v: &Value) -> Option<&str> {
    let s = v["color"].as_str()?;
    match s {
        "1" => Some("#fb464c"),
        "2" => Some("#e9973f"),
        "3" => Some("#e0de71"),
        "4" => Some("#44cf6e"),
        "5" => Some("#53dfdd"),
        "6" => Some("#a882ff"),
        _ if s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()) => Some(s),
        _ => None,
    }
}

// Canvas file nodes contain serialized articles. Scope fragment targets per
// instance and resolve dot-relative URLs against the source document.
pub(super) fn scoped_html(html: &str, prefix: &str, base: &str) -> String {
    let mut out = html.to_owned();
    for attr in ["id", "href", "src"] {
        let needle = format!(" {attr}=\"");
        let mut buf = String::with_capacity(out.len());
        let mut parts = out.split(&needle);
        buf.push_str(parts.next().unwrap_or_default());
        for part in parts {
            buf.push_str(&needle);
            if attr == "id" {
                buf.push_str(prefix);
            } else if let Some(fragment) = part.strip_prefix('#') {
                buf.push('#');
                buf.push_str(prefix);
                buf.push_str(fragment);
                continue;
            } else if !base.is_empty() && (part.starts_with("./") || part.starts_with("../")) {
                buf.push_str(base);
                buf.push('/');
            }
            buf.push_str(part);
        }
        out = buf;
    }
    // SVG references must follow the scoped IDs on embedded elements.
    for reference in [
        r#" marker-start="url(#"#,
        r#" marker-end="url(#"#,
        r#" fill="url(#"#,
    ] {
        if out.contains(reference) {
            out = out.replace(reference, &format!("{reference}{prefix}"));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn canvas(
    drawings: Option<&excalidraw::Catalog>,
    board: &Value,
    meta: &mut ParsedDocMeta,
    graph: &SlugGraph,
    tags: &HashSet<String>,
    docs: &[SiteDoc],
    cfg: &PipelineConfig,
    preview: Option<&Preview>,
) -> io::Result<String> {
    let raw_config = &cfg.raw_config;
    let movable = super::super::pipeline::glint_design(raw_config);
    let syntax_cfg = SyntaxHighlightConfig::from_config(raw_config);
    let latex_cfg = LatexConfig::from_config(raw_config);
    let mut nodes = HashMap::new();
    let mut html = String::new();
    let mut bounds = None;
    for n in board["nodes"].as_array().into_iter().flatten() {
        let Some(id) = n["id"].as_str() else { continue };
        let [Some(x), Some(y), Some(w), Some(h)] =
            ["x", "y", "width", "height"].map(|k| n[k].as_f64())
        else {
            continue;
        };
        let (left, top, right, bottom) = bounds.unwrap_or((x, y, x + w, y + h));
        bounds = Some((
            x.min(left),
            y.min(top),
            (x + w).max(right),
            (y + h).max(bottom),
        ));
        nodes.insert(id, n);
        let id = html_escape(id);
        let Some(kind @ ("text" | "group" | "file" | "link")) = n["type"].as_str() else {
            continue;
        };
        let tint = color(n)
            .map(|c| format!(";--canvas-node-color:{c}"))
            .unwrap_or_default();
        let focus = if movable && kind != "group" {
            let label = match kind {
                "text" => n["text"].as_str().and_then(|text| text.lines().next()),
                "file" => n["file"].as_str().and_then(|file| file.rsplit('/').next()),
                _ => n["url"].as_str().and_then(|url| url.split('/').nth(2)),
            }
            .filter(|label| !label.trim().is_empty())
            .map(|label| label.chars().take(80).collect::<String>())
            .unwrap_or_else(|| format!("Canvas {kind} node"));
            format!(
                r#" tabindex="-1" role="group" aria-label="{}""#,
                html_escape(&label)
            )
        } else {
            String::new()
        };
        let _ = write!(
            html,
            r#"<div class="canvas-node canvas-node-{kind}" data-node-id="{id}" style="left:{x}px;top:{y}px;width:{w}px;height:{h}px{tint}"{focus}>"#
        );
        match kind {
            "text" => {
                meta.body = n["text"].as_str().unwrap_or("").to_owned();
                let tr = transform_markdown_document_with_options(
                    meta,
                    graph,
                    tags,
                    &Value::Null,
                    raw_config,
                    &syntax_cfg,
                    &latex_cfg,
                    false,
                    None,
                )?;
                let body = scoped_html(&hast_to_html(&tr.hast), &format!("node-{id}--"), "");
                let _ = write!(html, r#"<div class="canvas-node-content">{body}</div>"#);
            }
            "group" => {
                if movable {
                    let label = n["label"]
                        .as_str()
                        .filter(|label| !label.trim().is_empty())
                        .unwrap_or("Untitled group");
                    let _ = write!(
                        html,
                        r#"<button type="button" class="canvas-group-label glint-canvas-group-title" disabled>{}</button>"#,
                        html_escape(label)
                    );
                } else if let Some(label) = n["label"].as_str() {
                    let _ = write!(
                        html,
                        r#"<div class="canvas-group-label">{}</div>"#,
                        html_escape(label)
                    );
                }
            }
            "file" => {
                if let Some(file) = n["file"].as_str() {
                    let slug = slugify_file_path(file.into(), false).map_err(io::Error::other)?;
                    let url = resolve_relative(meta.slug.clone(), slug.clone())
                        .map_err(io::Error::other)?;
                    let href = html_escape(&url);
                    let name = file.rsplit('/').next().unwrap_or(file);
                    let label = html_escape(name.trim_end_matches(".md"));
                    if file.rsplit_once('.').is_some_and(|(_, ext)| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "png"
                                | "jpg"
                                | "jpeg"
                                | "gif"
                                | "svg"
                                | "webp"
                                | "avif"
                                | "bmp"
                                | "ico"
                        )
                    }) {
                        let _ = write!(html, r#"<img src="{href}" alt="{label}" loading="lazy"/>"#);
                    } else {
                        let link = format!(
                            r#"<a href="{href}" class="canvas-file-link internal internal-link">{label}</a>"#
                        );
                        let media = media_element(
                            &format!("{url}{}", n["subpath"].as_str().unwrap_or("")),
                            name,
                            "",
                        );
                        let body = if let Some(media) = &media {
                            hast_to_html(media)
                        } else if let Some(d) = docs
                            .iter()
                            .find(|d| d.slug == slug && !d.encrypted && !d.unlisted)
                        {
                            let restored;
                            let body = if d.body_html.is_empty()
                                && let Some(state) = preview
                                && state.summaries.contains_key(&slug)
                            {
                                restored = transform_markdown_document_with_options(
                                    &state.source(d)?,
                                    graph,
                                    tags,
                                    &Value::Null,
                                    raw_config,
                                    &syntax_cfg,
                                    &latex_cfg,
                                    !d.unlisted,
                                    None,
                                )?
                                .body_html;
                                &restored
                            } else {
                                &d.body_html
                            };
                            let drawing;
                            let body = if body.starts_with(excalidraw::START)
                                && let Some(catalog) = drawings
                            {
                                let selected = catalog.partial(
                                    &slug,
                                    n["subpath"].as_str().unwrap_or(""),
                                    body,
                                    &HashSet::from([meta.slug.clone()]),
                                )?;
                                drawing = excalidraw::inline_viewer(&selected, "");
                                &drawing
                            } else if let Some(catalog) = drawings {
                                drawing = catalog.queue(body);
                                &drawing
                            } else {
                                body
                            };
                            let base = href.rsplit_once('/').map_or("", |(dir, _)| dir);
                            let body = scoped_html(body, &format!("node-{id}--"), base);
                            format!(r#"<div class="canvas-embed-content">{body}</div>"#)
                        } else {
                            link.clone()
                        };
                        let _ = write!(
                            html,
                            r#"<div class="canvas-file-label">{link}</div><div class="canvas-node-content">{body}</div>"#
                        );
                    }
                }
            }
            "link" => {
                if let Some(url) = n["url"]
                    .as_str()
                    .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
                {
                    let label = html_escape(url.split('/').nth(2).unwrap_or(url));
                    let url = html_escape(url);
                    let _ = write!(
                        html,
                        r#"<div class="canvas-link-label"><a href="{url}" class="canvas-link external external-link" target="_blank" rel="noopener noreferrer">{label}</a></div><div class="canvas-node-content canvas-iframe-wrapper"><iframe src="{url}" title="{label}" sandbox="allow-scripts allow-same-origin allow-popups" loading="lazy" referrerpolicy="no-referrer"></iframe><div class="canvas-iframe-fallback"><a href="{url}" target="_blank" rel="noopener noreferrer">Open {label} in new tab</a></div></div>"#
                    );
                }
            }
            _ => unreachable!(),
        }
        html.push_str("</div>");
    }
    let (x, y, r, b) = bounds.unwrap_or((0., 0., 100., 100.));
    let (w, h) = (r - x + 100., b - y + 100.);
    let mut edges = String::new();
    for edge in board["edges"].as_array().into_iter().flatten() {
        let endpoint = |key: &str| nodes.get(edge[key].as_str()?).copied();
        let (Some(from), Some(to)) = (endpoint("fromNode"), endpoint("toNode")) else {
            continue;
        };
        let geo=call_json(navigation(json!(["edge",{"from":from,"to":to,"fromSide":edge["fromSide"],"toSide":edge["toSide"]}]).to_string()))?;
        let path = geo["d"].as_str().ok_or(io::ErrorKind::InvalidData)?;
        let id = html_escape(edge["id"].as_str().unwrap_or_default());
        let stroke = color(edge).unwrap_or("var(--gray)");
        let _ = write!(edges, r#"<g class="canvas-edge" data-edge-id="{id}""#);
        if movable {
            for (attribute, key) in [
                ("from", "fromNode"),
                ("to", "toNode"),
                ("from-side", "fromSide"),
                ("to-side", "toSide"),
            ] {
                if let Some(value) = edge[key].as_str() {
                    let value = html_escape(value);
                    let _ = write!(edges, r#" data-{attribute}="{value}""#);
                }
            }
        }
        edges.push_str("><defs>");
        let mut markers = String::new();
        for (side, prefix, show) in [
            (
                "end",
                "arrow",
                edge["toEnd"].as_str().unwrap_or("arrow") == "arrow",
            ),
            ("start", "arrow-start", edge["fromEnd"] == "arrow"),
        ] {
            if show {
                let _ = write!(
                    edges,
                    r#"<marker id="{prefix}-{id}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 0 L 10 5 L 0 10 z" fill="{stroke}"/></marker>"#
                );
                let _ = write!(markers, r#" marker-{side}="url(#{prefix}-{id})""#);
            }
        }
        let _ = write!(
            edges,
            r#"</defs><path d="{path}" fill="none" stroke="{stroke}" stroke-width="2"{markers}/>"#
        );
        if let Some(label) = edge["label"].as_str().filter(|s| !s.is_empty()) {
            let width = label.encode_utf16().count() as f64 * 7. + 8.;
            let mx = geo["mid"]["x"].as_f64().ok_or(io::ErrorKind::InvalidData)?;
            let my = geo["mid"]["y"].as_f64().ok_or(io::ErrorKind::InvalidData)?;
            let _ = write!(
                edges,
                r#"<g class="canvas-edge-label-group"><rect x="{}" y="{}" width="{width}" height="16" rx="3" class="canvas-edge-label-bg"/><text x="{mx}" y="{my}" class="canvas-edge-label" text-anchor="middle" dy="-8">{}</text></g>"#,
                mx - width / 2.,
                my - 20.,
                html_escape(label)
            );
        }
        edges.push_str("</g>");
    }
    // Static controls rendered from the installed CanvasBody with an empty public board.
    let state = cfg.markup.state(json!({
        "title": meta.frontmatter["title"], "siteTitle": cfg.page_title,
        "slug": meta.slug, "locale": cfg.locale, "lang": cfg.lang, "dir": cfg.dir,
        "base": cfg.site_base_path, "pageType": "canvas", "frameKind": "canvas",
        "homeHref": cfg.asset_href(&meta.slug, "")?,
    }));
    let controls = cfg
        .markup
        .canvas_controls(include_str!("canvas-controls.html"), &state)?;
    let move_attribute = if movable {
        r#" data-glint-canvas-move="true""#
    } else {
        ""
    };
    Ok(format!(
        r#"<div class="canvas-container"{move_attribute} data-enable-interaction="true" data-initial-zoom="1" data-min-zoom="0.1" data-max-zoom="5" data-wheel-behavior="pan">{controls}<div class="canvas-viewport" style="width:{w}px;height:{h}px"><div class="canvas-nodes" style="transform:translate({}px,{}px)">{html}</div><svg class="canvas-edges" width="{w}" height="{h}" viewBox="{} {} {w} {h}">{edges}</svg></div></div>"#,
        50. - x,
        50. - y,
        x - 50.,
        y - 50.
    ))
}
