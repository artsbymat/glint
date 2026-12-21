use super::super::pipeline_meta::ParsedDocMeta;
use super::*;
use obsidian_plugin_excalidraw_rs::port;
pub(super) const START: &str = "<glint-drawing ";
pub(super) fn options(cfg: &PipelineConfig) -> io::Result<Option<&Value>> {
    let Some(opts) = cfg.plugin_options("obsidian-plugin-excalidraw") else {
        return Ok(None);
    };
    if opts.get("build").is_some_and(|v| !v.is_object()) {
        return Err(io::Error::other(
            "obsidian-plugin-excalidraw.build must be a mapping",
        ));
    }
    for key in ["/build/strict", "/interaction", "/fullscreen"] {
        if opts.pointer(key).is_some_and(|v| !v.is_boolean()) {
            return Err(io::Error::other(format!(
                "obsidian-plugin-excalidraw{key} must be boolean"
            )));
        }
    }
    Ok(Some(opts))
}
pub(super) fn drawing(meta: &ParsedDocMeta) -> bool {
    meta.relative_path.ends_with(".excalidraw")
        || meta.relative_path.ends_with(".excalidraw.md")
        || meta.raw_frontmatter.contains_key("excalidraw-plugin")
}
pub(super) fn preview(
    meta: &ParsedDocMeta,
    opts: &Value,
    targets: &HashSet<String>,
    files: &HashSet<&str>,
    base: &str,
) -> io::Result<(String, String, Vec<String>)> {
    let mut links = Vec::new();
    let scene = port::parse(&meta.body).and_then(|mut s| {
        let mut stored = s["files"].take();
        let mut images = Map::new();
        if let Some(entries) = stored.as_object_mut() {
            for (id, entry) in entries {
                images.insert(
                    id.clone(),
                    json!({"dataURL":entry.get_mut("dataURL").map(Value::take)}),
                );
            }
        }
        s["files"] = Value::Object(images);
        resolve_images(&mut s, meta, files, base);
        port::render(&s, |raw| {
            let mut name = raw.trim();
            let converted;
            if let Ok(url) = url::Url::parse(name) {
                match url.scheme() {
                    "http" | "https" => return Some(url.into()),
                    "obsidian" if url.host_str() == Some("open") => {
                        converted = url.query_pairs().find(|(k, _)| k == "file")?.1.into_owned();
                        name = &converted;
                    }
                    _ => return None,
                }
            }
            let name = name
                .strip_prefix("[[")
                .and_then(|v| v.strip_suffix("]]"))
                .unwrap_or(name)
                .split('|')
                .next()?;
            let (file, hash) = name.split_once('#').unwrap_or((name, ""));
            let slug = if file.is_empty() {
                meta.slug.clone()
            } else {
                slugify_file_path(format!("{}.md", file.trim_end_matches(".md")), false).ok()?
            };
            let local = meta
                .slug
                .rsplit_once('/')
                .map(|(p, _)| format!("{p}/{slug}"));
            let slug = local.filter(|s| targets.contains(s)).unwrap_or(slug);
            if !targets.contains(&slug) || slug.starts_with('/') || slug.contains('\\') {
                return None;
            }
            if !links.contains(&slug) {
                links.push(slug.clone());
            }
            let fragment = if hash.is_empty() {
                String::new()
            } else {
                format!("#{hash}")
            };
            Some(format!("{}/{slug}{fragment}", base.trim_end_matches('/')))
        })
    });
    let (svg, text) = match scene {
        Ok(v) => (v.svg, v.text),
        Err(e) => {
            let reason = format!("{}: {e}", meta.relative_path);
            if opts["build"]["strict"] == true {
                return Err(io::Error::other(reason));
            }
            eprintln!("Warning: {reason}");
            ("<p>Drawing unavailable</p>".into(), String::new())
        }
    };
    let mode = if opts["interaction"] == false {
        "static"
    } else {
        "page"
    };
    let full = opts["fullscreen"] != false;
    Ok((
        format!(
            r#"{START}data-mode="{mode}" data-full="{full}" style="display:block;position:relative;overflow:hidden">{svg}</glint-drawing>"#
        ),
        text,
        links,
    ))
}

// Only resolve raster attachments already accepted by the site asset pipeline.
// Never open arbitrary paths supplied by the drawing.
pub(super) fn attachments(files: &[String]) -> HashSet<&str> {
    files
        .iter()
        .map(String::as_str)
        .filter(|p| {
            matches!(
                p.rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif"
            )
        })
        .collect()
}

fn resolve_images(scene: &mut Value, meta: &ParsedDocMeta, files: &HashSet<&str>, base: &str) {
    let mut section = false;
    for line in meta.body.lines().map(str::trim) {
        if line.starts_with('#') || line == "%%" {
            section = matches!(line, "## Embedded Files" | "# Embedded Files");
            continue;
        }
        if !section {
            continue;
        }
        let Some((id, link)) = line.split_once(':') else {
            continue;
        };
        let Some(path) = link
            .trim()
            .strip_prefix("[[")
            .and_then(|s| s.strip_suffix("]]"))
            .and_then(|s| s.split('|').next())
        else {
            continue;
        };
        if id.is_empty()
            || path.is_empty()
            || path.contains(['\\', ':'])
            || path.split('/').any(|p| matches!(p, ".." | ""))
        {
            continue;
        }
        let local = meta
            .relative_path
            .rsplit_once('/')
            .map(|(dir, _)| format!("{dir}/{path}"));
        let target = local
            .as_deref()
            .filter(|p| files.contains(*p))
            .or_else(|| files.get(path).copied())
            .or_else(|| {
                let mut matches = files
                    .iter()
                    .copied()
                    .filter(|p| p.rsplit('/').next() == Some(path));
                let first = matches.next()?;
                matches.next().is_none().then_some(first)
            });
        if let Some(target) = target
            && let Ok(slug) = slugify_file_path(target.to_owned(), false)
            && !slug.starts_with('/')
        {
            scene["files"][id]["resolved"] =
                json!(format!("{}/{slug}", base.trim_end_matches('/')));
        }
    }
}
