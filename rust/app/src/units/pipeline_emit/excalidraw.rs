use super::super::pipeline_meta::ParsedDocMeta;
use super::*;
use obsidian_plugin_excalidraw_rs::port;
pub(super) const START: &str = "<glint-drawing ";
#[derive(Clone, Copy)]
pub(super) struct Options {
    pub limits: port::Limits,
    pub strict: bool,
    interaction: bool,
    fullscreen: bool,
    inline: Option<bool>,
}

pub(super) fn options(cfg: &PipelineConfig) -> io::Result<Option<Options>> {
    let Some(opts) = cfg.plugin_options("obsidian-plugin-excalidraw") else {
        return Ok(None);
    };
    fn check(value: &Value, path: &str, keys: &[&str]) -> io::Result<()> {
        let Some(map) = value.as_object() else {
            return Err(io::Error::other(format!(
                "obsidian-plugin-excalidraw{path} must be a mapping"
            )));
        };
        for key in map.keys() {
            if !keys.contains(&key.as_str()) {
                return Err(io::Error::other(format!(
                    "unknown obsidian-plugin-excalidraw{path}.{key:?}, expected {}",
                    keys.join(", ")
                )));
            }
        }
        Ok(())
    }
    if !opts.is_null() {
        check(
            opts,
            "",
            &["interaction", "fullscreen", "embed", "build", "limits"],
        )?;
    }
    for (key, keys) in [
        ("build", &["strict"][..]),
        ("embed", &["interaction"][..]),
        (
            "limits",
            &["maxSourceBytes", "maxDecodedBytes", "maxElements"][..],
        ),
    ] {
        if let Some(v) = opts.get(key) {
            check(v, &format!(".{key}"), keys)?;
        }
    }
    let boolean = |path: &str| {
        opts.pointer(path)
            .map(|v| {
                v.as_bool().ok_or_else(|| {
                    io::Error::other(format!("obsidian-plugin-excalidraw{path} must be boolean"))
                })
            })
            .transpose()
    };
    let size = |key: &str, max: usize| -> io::Result<usize> {
        let Some(value) = opts["limits"].get(key) else {
            return Ok(max);
        };
        value
            .as_u64()
            .filter(|v| (1..=max as u64).contains(v))
            .map(|v| v as usize)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "obsidian-plugin-excalidraw.limits.{key} must be an integer from 1 to {max}"
                ))
            })
    };
    let defaults = port::Limits::default();
    Ok(Some(Options {
        strict: boolean("/build/strict")?.unwrap_or(false),
        interaction: boolean("/interaction")?.unwrap_or(true),
        fullscreen: boolean("/fullscreen")?.unwrap_or(true),
        inline: boolean("/embed/interaction")?,
        limits: port::Limits {
            source: size("maxSourceBytes", defaults.source)?,
            decoded: size("maxDecodedBytes", defaults.decoded)?,
            elements: size("maxElements", defaults.elements)?,
        },
    }))
}

pub(super) fn inline_viewer(body: &str, alias: &str) -> String {
    // The page mode is already static when the administrator disables all controls.
    let interactive = match extract_attr(body, "data-inline").as_deref() {
        Some("off") => false,
        Some("on") => true,
        _ => match alias {
            "static" => false,
            "interactive" => true,
            _ => extract_attr(body, "data-prefer-static").as_deref() != Some("true"),
        },
    };
    let mode = if interactive { "inline" } else { "static" };
    body.replacen("data-mode=\"page\"", &format!("data-mode=\"{mode}\""), 1)
}
pub(super) fn drawing(meta: &ParsedDocMeta) -> bool {
    meta.relative_path.ends_with(".excalidraw")
        || meta.relative_path.ends_with(".excalidraw.md")
        || meta.raw_frontmatter.contains_key("excalidraw-plugin")
}
pub(super) fn preview(
    meta: &ParsedDocMeta,
    opts: Options,
    targets: &HashSet<String>,
    files: &HashSet<&str>,
    base: &str,
) -> io::Result<(String, String, Vec<String>)> {
    let mut links = Vec::new();
    let preferred = meta.raw_frontmatter.get("glint-excalidraw-interaction");
    if preferred.is_some_and(|v| !v.is_boolean()) {
        let message = format!(
            "{}: glint-excalidraw-interaction must be boolean",
            meta.relative_path
        );
        if opts.strict {
            return Err(io::Error::other(message));
        }
        eprintln!("Warning: {message}, using the site default");
    }
    let scene = port::parse(&meta.body, opts.limits).and_then(|mut s| {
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
        .map_err(str::to_owned)
    });
    let (svg, text) = match scene {
        Ok(v) => (v.svg, v.text),
        Err(e) => {
            let reason = format!("{}: {e}", meta.relative_path);
            if opts.strict {
                return Err(io::Error::other(reason));
            }
            links.clear();
            eprintln!("Warning: {reason}");
            ("<p>Drawing unavailable</p>".into(), String::new())
        }
    };
    let mode = if !opts.interaction { "static" } else { "page" };
    let full = opts.fullscreen;
    let inline = match opts.inline {
        Some(true) => "on",
        Some(false) => "off",
        None => "inherit",
    };
    let prefer_static = preferred == Some(&Value::Bool(false));
    Ok((
        format!(
            r#"{START}data-mode="{mode}" data-full="{full}" data-inline="{inline}" data-prefer-static="{prefer_static}" style="display:block;position:relative;overflow:hidden">{svg}</glint-drawing>"#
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

// Ordinary Markdown may be larger than the drawing budget. For such files
// inspect only a bounded frontmatter prefix before allowing the full read.
pub(super) fn read_source(root: &Path, rel: &str, limit: usize) -> io::Result<String> {
    use std::io::Read;
    let path = root.join(rel);
    if !path.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(io::Error::other("source outside content root"));
    }
    let mut file = fs::File::open(&path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular source file"));
    }
    let named = rel.ends_with(".excalidraw") || rel.ends_with(".excalidraw.md");
    let mut bytes = Vec::new();
    file.by_ref()
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        if named {
            return Err(io::Error::other(format!(
                "drawing exceeds maxSourceBytes ({limit})"
            )));
        }
        const PROBE: usize = 64 * 1024;
        if bytes.len() < PROBE {
            file.by_ref()
                .take((PROBE - bytes.len()) as u64)
                .read_to_end(&mut bytes)?;
        }
        let prefix = String::from_utf8_lossy(&bytes);
        let (fm, _) = super::super::pipeline_meta::split_frontmatter(&prefix);
        if fm.is_empty()
            && matches!(
                prefix
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .next()
                    .map(str::trim),
                Some("---" | "---yaml" | "---yml")
            )
        {
            return Err(io::Error::other(
                "cannot classify oversized Markdown with unterminated frontmatter",
            ));
        }
        if !fm.is_empty() {
            let json = metadata_rs::port::read_properties(fm.to_owned())
                .map_err(|_| io::Error::other("invalid frontmatter in oversized Markdown"))?;
            if serde_json::from_str::<Value>(&json)?
                .get("excalidraw-plugin")
                .is_some()
            {
                return Err(io::Error::other(format!(
                    "drawing exceeds maxSourceBytes ({limit})"
                )));
            }
        }
        file.read_to_end(&mut bytes)?;
    }
    let source = String::from_utf8(bytes).map_err(|_| io::Error::other("invalid UTF-8 source"))?;
    let (fm, _) = super::super::pipeline_meta::split_frontmatter(&source);
    if fm.is_empty()
        && source.trim_start_matches('\u{feff}').starts_with("---")
        && (named
            || source
                .lines()
                .any(|line| line.starts_with("excalidraw-plugin:")))
    {
        return Err(io::Error::other("unterminated drawing frontmatter"));
    }
    if (named || fm.contains("excalidraw-plugin")) && !fm.is_empty() {
        metadata_rs::port::read_properties(fm.to_owned())
            .map_err(|_| io::Error::other("invalid drawing frontmatter"))?;
    }
    Ok(source)
}
