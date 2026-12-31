#[cfg(test)]
use super::super::embedded;
use super::font_fallbacks::Fallbacks;
use super::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn minify_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    // License notices stay verbatim in the embedded and editable sources.
    let css = css.trim_start();
    let css = if css.starts_with("/*!") {
        css.split_once("*/").map_or(css, |(_, body)| body)
    } else {
        css
    };
    let b = css.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut pending_space = false;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == b'\\' && i + 1 < b.len() {
                out.push('\\');
                i += 1;
            } else if b[i] == q {
                quote = None;
            }
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if matches!(b[i], b'"' | b'\'') {
            if pending_space && !out.ends_with(['{', '}', ':', ';', ',', '(']) {
                out.push(' ');
            }
            pending_space = false;
            quote = Some(b[i]);
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        if b[i].is_ascii_whitespace() {
            pending_space = !out.is_empty() && !out.ends_with(['{', '}', ':', ';', ',', '(']);
            i += 1;
            continue;
        }
        if matches!(b[i], b'{' | b'}' | b':' | b';' | b',' | b')') {
            // `a :is(b)` selects descendants of `a`, unlike `a:is(b)`.
            if pending_space
                && b[i] == b':'
                && css[i..].find(['{', '}', ';']).map(|n| b[i + n]) == Some(b'{')
            {
                out.push(' ');
            }
            pending_space = false;
            if b[i] == b'}' && out.ends_with(';') {
                out.pop();
            }
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        let ch = css[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn accent(hex: &str) -> [String; 3] {
    let hex = hex.trim_start_matches('#');
    let rgb = if hex.len() == 6 {
        u32::from_str_radix(hex, 16).unwrap_or_default()
    } else {
        0
    };
    let [r, g, b] = [16, 8, 0].map(|shift| ((rgb >> shift) & 255u32) as f64 / 255.);
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let d = hi - lo;
    let l = (hi + lo) / 2.;
    let (h, s) = if d == 0. {
        (0., 0.)
    } else {
        let h = if hi == r {
            ((g - b) / d).rem_euclid(6.)
        } else if hi == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
        (h * 60., d / (1. - (2. * l - 1.).abs()))
    };
    [
        h.round().to_string(),
        format!("{}%", (100. * s).round()),
        format!("{}%", (100. * l).round()),
    ]
}

const LIGHT_COLOR_DEFAULTS: [(&str, &str); 9] = [
    ("light", "#faf8f8"),
    ("lightgray", "#e5e5e5"),
    ("gray", "#b8b8b8"),
    ("darkgray", "#4e4e4e"),
    ("dark", "#2b2b2b"),
    ("secondary", "#284b63"),
    ("tertiary", "#84a59d"),
    ("highlight", "#8f9fa926"),
    ("textHighlight", "#fff23688"),
];

const DARK_COLOR_DEFAULTS: [(&str, &str); 9] = [
    ("light", "#161618"),
    ("lightgray", "#393639"),
    ("gray", "#646464"),
    ("darkgray", "#d4d4d4"),
    ("dark", "#ebebec"),
    ("secondary", "#7b97aa"),
    ("tertiary", "#84a59d"),
    ("highlight", "#8f9fa926"),
    ("textHighlight", "#b3aa0288"),
];

fn resolve_theme_color<'a>(colors: &'a Value, key: &str, default: &'a str) -> io::Result<&'a str> {
    let Some(color) = colors[key].as_str() else {
        return Ok(default);
    };
    if color.is_empty()
        || !color
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "#(),. %/-+".contains(c))
        || color.contains("/*")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid theme color",
        ));
    }
    Ok(color)
}

fn write_palette_vars(
    out: &mut String,
    colors: &Value,
    defaults: [(&str, &str); 9],
) -> io::Result<String> {
    use std::fmt::Write;
    let mut secondary = defaults[5].1;
    for (idx, (key, default)) in defaults.into_iter().enumerate() {
        let val = match resolve_theme_color(colors, key, default)? {
            "rgba(143, 159, 169, 0.15)" => "#8f9fa926",
            val => val,
        };
        if key == "secondary" {
            secondary = val;
        }
        if idx > 0 {
            out.push(';');
        }
        let token = match key {
            "light" => "background",
            "lightgray" => "border",
            "gray" => "text-muted",
            "darkgray" => "text",
            "dark" => "heading",
            "secondary" => "accent",
            "tertiary" => "accent-hover",
            "highlight" => "highlight",
            "textHighlight" => "mark",
            _ => unreachable!("internal palette key"),
        };
        let _ = write!(out, "--color-{token}:{val}");
        if key == "secondary" {
            let _ = write!(out, ";--color-link:{val}");
        }
        if key == "lightgray" {
            let _ = write!(out, ";--color-surface:{val}");
        }
    }
    Ok(secondary.to_string())
}

fn write_obsidian_theme_vars(
    out: &mut String,
    selector: &str,
    iface_value: &str,
    [h, s, l]: [String; 3],
) {
    use std::fmt::Write;
    let _ = write!(
        out,
        "{selector}{{--background-primary:var(--color-background);--background-primary-alt:var(--color-background);\
--background-secondary:var(--color-border);--background-secondary-alt:var(--color-border);\
--background-modifier-border:var(--color-border);--background-modifier-border-hover:var(--color-text-muted);\
--background-modifier-border-focus:var(--color-accent);--text-normal:var(--color-text);\
--text-muted:var(--color-text-muted);--text-faint:var(--color-text-muted);--text-accent:var(--color-accent);\
--text-accent-hover:var(--color-accent-hover);--text-on-accent:var(--color-background);\
--text-on-accent-inverted:var(--color-heading);--text-highlight-bg:var(--color-mark);\
--interactive-normal:var(--color-background);--interactive-hover:var(--color-border);\
--interactive-accent:var(--color-accent);--interactive-accent-hover:var(--color-accent-hover);\
--color-base-00:var(--color-background);--color-base-05:var(--color-background);--color-base-10:var(--color-background);\
--color-base-20:var(--color-border);--color-base-25:var(--color-border);--color-base-30:var(--color-border);\
--color-base-35:var(--color-border);--color-base-40:var(--color-text-muted);--color-base-50:var(--color-text-muted);\
--color-base-60:var(--color-text-muted);--color-base-70:var(--color-text);--color-base-100:var(--color-heading);\
--font-text:var(--bodyFont);--font-monospace:var(--codeFont);--font-interface:{iface_value};\
--nav-item-color:var(--color-text);--nav-item-color-hover:var(--color-heading);\
--nav-item-color-active:var(--color-accent);--nav-item-background-hover:var(--color-border);\
--nav-item-background-active:var(--color-highlight);--tag-background:var(--color-highlight);\
--tag-color:var(--color-accent);--tag-background-hover:var(--color-border);\
--icon-color:var(--color-text);--icon-color-hover:var(--color-heading);--icon-color-active:var(--color-accent);\
--divider-color:var(--color-border);--link-color:var(--color-accent);\
--link-color-hover:var(--color-accent-hover);--accent-h:{h};--accent-s:{s};--accent-l:{l}}}"
    );
}

fn build_theme_tokens_css(config: &Value, fallbacks: &Fallbacks) -> io::Result<String> {
    use std::fmt::Write;
    const SANS_FALLBACK: &str = r#"system-ui, "Segoe UI", Roboto, Helvetica, Arial, sans-serif, "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol""#;
    const MONO_FALLBACK: &str = "ui-monospace, SFMono-Regular, SF Mono, Menlo, monospace";

    let theme = &config["configuration"]["theme"];
    let mut out = String::with_capacity(4326);
    out.push_str(":root{");
    let light_secondary = write_palette_vars(
        &mut out,
        &theme["colors"]["lightMode"],
        LIGHT_COLOR_DEFAULTS,
    )?;

    let header_raw = resolved_role_font_name(config, "header", "Inter");
    let title_raw = resolved_role_font_name(config, "title", header_raw);
    let body_raw = resolved_role_font_name(config, "body", "Inter");
    let code_raw = resolved_role_font_name(config, "code", "JetBrains Mono");
    let _ = write!(
        &mut out,
        ";--titleFont:{};--headerFont:{};--bodyFont:{};--codeFont:{}}}",
        fallbacks.stack(title_raw, quote_css_font(title_raw)?, Some(SANS_FALLBACK)),
        fallbacks.stack(header_raw, quote_css_font(header_raw)?, Some(SANS_FALLBACK)),
        fallbacks.stack(body_raw, quote_css_font(body_raw)?, Some(SANS_FALLBACK)),
        fallbacks.stack(code_raw, quote_css_font(code_raw)?, Some(MONO_FALLBACK)),
    );

    out.push_str(":root[saved-theme=dark]{");
    let dark_secondary =
        write_palette_vars(&mut out, &theme["colors"]["darkMode"], DARK_COLOR_DEFAULTS)?;
    out.push('}');

    let iface_value = match super::resolve_font_spec(config, "interface").and_then(super::font_name)
    {
        Some(iface) => fallbacks.stack(
            iface,
            quote_css_font(iface)?,
            Some("system-ui, -apple-system, sans-serif"),
        ),
        None => "var(--bodyFont)".to_string(),
    };
    write_obsidian_theme_vars(&mut out, ":root", &iface_value, accent(&light_secondary));
    write_obsidian_theme_vars(
        &mut out,
        ":root[saved-theme=dark]",
        &iface_value,
        accent(&dark_secondary),
    );
    Ok(out)
}

pub(super) fn stylesheet(config: &Value, fallbacks: &Fallbacks) -> io::Result<String> {
    let mut out =
        String::from("@layer reset, base, components, plugins, theme, overrides;@layer base{");
    if owner_enabled("core:popover", config) {
        out.push_str(&minify_css(include_str!(
            "../../../baseline/styles/popover.css"
        )));
    }
    if plugin_enabled(config, "syntax-highlighting") {
        out.push_str(&minify_css(include_str!(
            "../../../baseline/styles/syntax.css"
        )));
    }
    out.push_str(include_str!("../../../baseline/resources/callouts.css"));
    out.push_str(&minify_css(include_str!(
        "../../../baseline/styles/base.css"
    )));
    out.push_str(&build_theme_tokens_css(config, fallbacks)?);
    out.push('}');
    Ok(out)
}

pub(super) fn quote_css_font(name: &str) -> io::Result<String> {
    if name.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid font name",
        ));
    }
    serde_json::to_string(name).map_err(io::Error::other)
}

fn css_font_value(name: &str) -> io::Result<String> {
    let quoted = quote_css_font(name)?;
    if name.split(' ').all(|word| {
        word.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }) {
        Ok(name.to_string())
    } else {
        Ok(quoted)
    }
}

fn resolved_role_font_name<'a>(config: &'a Value, role: &str, fallback: &'a str) -> &'a str {
    super::resolve_font_spec(config, role)
        .and_then(super::font_name)
        .unwrap_or(fallback)
}

pub(super) fn fonts_layered_css(config: &Value, fallbacks: &Fallbacks) -> io::Result<String> {
    let stack =
        |name| -> io::Result<String> { Ok(fallbacks.stack(name, css_font_value(name)?, None)) };
    let header_raw = resolved_role_font_name(config, "header", "Inter");
    let body_raw = resolved_role_font_name(config, "body", "Inter");
    let code_raw = resolved_role_font_name(config, "code", "JetBrains Mono");
    let title_raw = resolved_role_font_name(config, "title", header_raw);

    let header = stack(header_raw)?;
    let body = stack(body_raw)?;
    let code = stack(code_raw)?;
    let title = stack(title_raw)?;
    let iface = match super::resolve_font_spec(config, "interface").and_then(super::font_name) {
        Some(name) => stack(name)?,
        None => r#"ui-sans-serif, -apple-system, BlinkMacSystemFont, system-ui, "Segoe UI", Roboto, "Inter", "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol", sans-serif"#.to_string(),
    };
    let mut heading_vars = String::new();
    for level in ["h1", "h2", "h3", "h4", "h5", "h6"] {
        let h_css = stack(resolved_role_font_name(config, level, header_raw))?;
        use std::fmt::Write;
        let _ = write!(&mut heading_vars, ";--{level}-font:{h_css}");
    }
    let faces = &fallbacks.css;
    Ok(format!(
        "@layer base{{:root{{--titleFont:{title};--bodyFont:{body};--headerFont:{header};--codeFont:{code};--font-text:{body};--font-interface:{iface};--font-monospace:{code}{heading_vars}}}}}{faces}"
    ))
}

pub(super) fn fonts_unlayered_css(config: &Value, fallbacks: &Fallbacks) -> io::Result<String> {
    let stack =
        |name| -> io::Result<String> { Ok(fallbacks.stack(name, css_font_value(name)?, None)) };
    let header_raw = resolved_role_font_name(config, "header", "Inter");
    let mut levels = Vec::with_capacity(6);
    for level in ["h1", "h2", "h3", "h4", "h5", "h6"] {
        let font = stack(resolved_role_font_name(config, level, header_raw))?;
        levels.push((level, font));
    }
    use std::fmt::Write;
    let mut out = String::new();
    if levels.iter().all(|(_, f)| f == &levels[0].1) {
        let _ = write!(out, "h1,h2,h3,h4,h5,h6{{font-family:{}}}", levels[0].1);
    } else {
        for (level, font) in levels {
            let _ = write!(out, "{level}{{font-family:{font}}}");
        }
    }
    if let Some(opts) = super::fonts_plugin_options(config) {
        let mut overrides = Vec::new();
        for (role, var) in [
            ("body", "text"),
            ("interface", "interface"),
            ("code", "monospace"),
        ] {
            if let Some(name) = super::font_name(&opts[role]) {
                overrides.push(format!("--font-{var}-override:{}", stack(name)?));
            }
        }
        if !overrides.is_empty() {
            let _ = write!(out, "html body{{{}}}", overrides.join(";"));
        }
    }
    Ok(out)
}

pub(in crate::units) fn plugin_enabled(config: &Value, name: &str) -> bool {
    config["plugins"].as_array().is_some_and(|plugins| {
        plugins
            .iter()
            .any(|p| super::is_community_plugin_source(&p["source"], name) && p["enabled"] == true)
    })
}

fn owner_enabled(owner: &str, config: &Value) -> bool {
    match owner {
        "core:popover" => config["configuration"]["enablePopovers"]
            .as_bool()
            .unwrap_or(true),
        "core:spa" => config["configuration"]["enableSPA"]
            .as_bool()
            .unwrap_or(true),
        "core:prefetch" => {
            let v = &config["configuration"]["prefetch"];
            *v != Value::Bool(false) && v.as_str() != Some("off")
        }
        "core:generated-short-permalinks" => false,
        "core:analytics" => {
            matches!(
                config["configuration"]["analytics"]["provider"].as_str(),
                Some("google" | "plausible")
            )
        }
        "plugin:latex" => super::super::latex_render::LatexConfig::from_config(config).enabled,
        "plugin:fonts" => super::fonts_enabled(config),
        rest if rest.starts_with("plugin:") => plugin_enabled(config, &rest["plugin:".len()..]),
        _ => true,
    }
}

fn patch_and_rehash_script(
    files: &mut HashMap<String, Vec<u8>>,
    old_path: &str,
    transform: impl FnOnce(String) -> io::Result<String>,
) -> io::Result<Option<(String, String)>> {
    let raw = std::str::from_utf8(
        files
            .get(old_path)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing packed script"))?,
    )
    .map_err(io::Error::other)?
    .to_string();
    let updated = transform(raw)?;
    let bytes = updated.into_bytes();
    let stem = old_path
        .rsplit_once('-')
        .map(|(prefix, _)| prefix)
        .unwrap_or("static/scripts/script");
    let new_path = format!("{stem}-{}.js", &sha256_hex(&bytes)[..8]);
    if new_path != old_path {
        files.remove(old_path);
        files.insert(new_path.clone(), bytes);
        Ok(Some((old_path.to_string(), new_path)))
    } else {
        files.insert(old_path.to_string(), bytes);
        Ok(None)
    }
}

// Search builds its index once per document. Reload on language changes so the
// localized index, HTML language, and direction all come from the destination.
fn multilingual_spa(mut js: String) -> io::Result<String> {
    let unsupported = || io::Error::other("Unsupported SPA script for multilingual sites");
    let parse = js.find(".parseFromString(").ok_or_else(unsupported)?;
    let (_, assignment) = js[..parse].rsplit_once("let ").ok_or_else(unsupported)?;
    let (document, _) = assignment.split_once('=').ok_or_else(unsupported)?;
    let insert = parse + js[parse..].find(';').ok_or_else(unsupported)? + 1;
    // The normalization call immediately after parsing receives the final URL,
    // including the static host's redirects and the original fragment.
    let call = js[insert..].split(';').next().ok_or_else(unsupported)?;
    let (_, url) = call
        .trim_end_matches(')')
        .split_once(',')
        .ok_or_else(unsupported)?;
    let identifier = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_$".contains(&b))
    };
    if !identifier(document) || !identifier(url) {
        return Err(unsupported());
    }
    let selector = r#"meta[name="glint-language"]"#;
    let selector = serde_json::to_string(selector)?;
    js.insert_str(insert, &format!(
        "if({document}.querySelector({selector})?.content!==window.document.querySelector({selector})?.content){{window.location.assign({url});return;}}"
    ));
    Ok(js)
}

/// The search preview marks matches with HTML spans, which the parser moves out of an
/// SVG. Mark drawing text with `tspan` instead.
pub(super) fn drawing_search(
    files: &mut HashMap<String, Vec<u8>>,
    res: &HashedResources,
) -> io::Result<()> {
    const SPAN: &str = r#"let p=r.createElement("span");p.className="highlight","#;
    const MARK: &str = r#"let s2="http://www.w3.org/2000/svg",p=o.parentNode?.namespaceURI===s2?r.createElementNS(s2,"tspan"):r.createElement("span");p.setAttribute("class","highlight"),"#;
    let Some(path) = files
        .iter()
        .find(|(path, bytes)| {
            path.starts_with("static/scripts/")
                && std::str::from_utf8(bytes).is_ok_and(|js| js.contains(SPAN))
        })
        .map(|(path, _)| path.clone())
    else {
        return Ok(());
    };
    if let Some((old, new)) =
        patch_and_rehash_script(files, &path, |js| Ok(js.replace(SPAN, MARK)))?
    {
        let post = files
            .get_mut(&res.postscript_js)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing postscript"))?;
        *post = std::str::from_utf8(post)
            .map_err(io::Error::other)?
            .replace(&old, &new)
            .into_bytes();
    }
    Ok(())
}

pub(super) fn multilingual_scripts(
    files: &mut HashMap<String, Vec<u8>>,
    res: &HashedResources,
) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "missing postscript");
    let mut post = String::from_utf8(files.get(&res.postscript_js).ok_or_else(invalid)?.clone())
        .map_err(io::Error::other)?;
    let mut scripts: Vec<_> = files
        .iter()
        .filter_map(|(path, bytes)| {
            if !path.starts_with("static/scripts/") || !post.contains(path) {
                return None;
            }
            let js = std::str::from_utf8(bytes).ok()?;
            let explorer = js.contains("explorer-content");
            let scoped =
                js.contains("await fetchData") && (js.contains("search-container") || explorer);
            let spa = js.contains("route-announcer") && js.contains(".parseFromString(");
            (scoped || spa).then(|| (path.clone(), spa, explorer))
        })
        .collect();
    scripts.sort();
    for (path, spa, explorer) in scripts {
        if let Some((old, new)) = patch_and_rehash_script(files, &path, |js| {
            if spa {
                multilingual_spa(js)
            } else {
                let data = if explorer {
                    "({content: await glintLocalizedData})"
                } else {
                    "await glintLocalizedData"
                };
                Ok(js.replace("await fetchData", data))
            }
        })? {
            post = post.replace(&old, &new);
        }
    }
    post.push_str(
        r#"
document.addEventListener("change", (event) => {
    const select = event.target;
    if (!(select instanceof HTMLSelectElement) || !select.matches(".language-switcher")) return;
    const destination = select.value;
    if (!destination) return;
    select.value = "";
    window.location.assign(destination);
});
"#,
    );
    files.insert(res.postscript_js.clone(), post.into_bytes());
    Ok(())
}

pub(super) fn scripts(
    files: &mut HashMap<String, Vec<u8>>,
    res: &mut HashedResources,
    config: &Value,
    manifest: &AssetsPackManifest,
) -> io::Result<()> {
    if !manifest.resource_after_owners.is_empty() {
        let mut removed = Vec::new();
        res.resource_after.retain(|item| {
            let keep = manifest
                .resource_after_owners
                .get(&item.path)
                .is_none_or(|owner| owner_enabled(owner, config));
            if !keep {
                removed.push(item.path.clone());
            }
            keep
        });
        for path in removed {
            files.remove(&path);
        }
    } else if !owner_enabled("plugin:latex", config) {
        let mut remove_after = Vec::new();
        res.resource_after.retain(|item| {
            let is_katex_css = files
                .get(&item.path)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .is_some_and(|js| js.contains("katex.min.css"));
            if is_katex_css {
                remove_after.push(item.path.clone());
                false
            } else {
                true
            }
        });
        for path in remove_after {
            files.remove(&path);
        }
    }

    if !manifest.resource_style_owners.is_empty() {
        let mut removed = Vec::new();
        res.resource_styles.retain(|path| {
            let keep = manifest
                .resource_style_owners
                .get(path)
                .is_none_or(|owner| owner_enabled(owner, config));
            if !keep {
                removed.push(path.clone());
            }
            keep
        });
        for path in removed {
            files.remove(&path);
        }
    }

    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported packed script layout",
        )
    };
    let (pre_first, pre_second) = match manifest.prescript_owners.as_slice() {
        [a, b] => (a.as_str(), b.as_str()),
        _ => ("plugin:darkmode", "plugin:reader-mode"),
    };
    let (keep_first, keep_second) = (
        owner_enabled(pre_first, config),
        owner_enabled(pre_second, config),
    );
    let pre = files.get_mut(&res.prescript_js).ok_or_else(invalid)?;
    if !keep_first || !keep_second {
        let (a, b) = std::str::from_utf8(pre)
            .map_err(io::Error::other)?
            .split_once(",(function()")
            .ok_or_else(invalid)?;
        if !a.contains("darkmode") || !b.contains("readermode") || b.contains(",(function()") {
            return Err(invalid());
        }
        *pre = if keep_first {
            format!("{a};\n")
        } else if keep_second {
            format!("(function(){b}")
        } else {
            String::new()
        }
        .into_bytes();
    }

    let enable_spa = owner_enabled("core:spa", config);
    let prefetch_mode = config["configuration"]["prefetch"]
        .as_str()
        .filter(|s| matches!(*s, "viewport" | "hover"));

    let mut omit = Vec::new();
    let mut spa_file: Option<String> = None;
    let mut prefetch_file: Option<String> = None;
    let mut analytics_file: Option<String> = None;

    if !manifest.script_owners.is_empty() {
        for (file, owner) in &manifest.script_owners {
            if !files.contains_key(file) {
                continue;
            }
            if owner == "core:spa" && !enable_spa {
                spa_file = Some(file.clone());
            } else if !owner_enabled(owner, config) {
                omit.push(file.clone());
            } else if owner == "core:prefetch" {
                prefetch_file = Some(file.clone());
            } else if owner == "core:analytics" {
                analytics_file = Some(file.clone());
            }
        }
    } else {
        let enable_popovers = owner_enabled("core:popover", config);
        let prefetch_off = !owner_enabled("core:prefetch", config);
        for (file, data) in files.iter() {
            if !file.starts_with("static/scripts/") {
                continue;
            }
            let js = std::str::from_utf8(data).map_err(io::Error::other)?;
            for (owner, marker) in [
                ("graph", "graph-container"),
                ("search", "search-container"),
                ("explorer", "explorer-content"),
                ("explorer", "explorer-list"),
            ] {
                if js.contains(marker) && !plugin_enabled(config, owner) {
                    omit.push(file.clone());
                }
            }
            if !enable_popovers && js.contains("active-popover") {
                omit.push(file.clone());
            }
            if js.contains("__quartzSpa") {
                if prefetch_off {
                    omit.push(file.clone());
                } else {
                    prefetch_file = Some(file.clone());
                }
            }
            if !enable_spa && js.contains("route-announcer") {
                spa_file = Some(file.clone());
            }
        }
    }

    let mut renames: Vec<(String, String)> = Vec::new();

    if let Some(old_pf) = prefetch_file
        && let Some(pair) = patch_and_rehash_script(files, &old_pf, |_| {
            Ok(include_str!("prefetch.js")
                .replace(
                    "__VIEWPORT__",
                    &(prefetch_mode == Some("viewport")).to_string(),
                )
                .replace("__SPA__", &enable_spa.to_string()))
        })?
    {
        renames.push(pair);
    }

    // Popovers run on mouseenter, before the intent timer fires. Wait for a
    // sustained hover and share the pending request with focus and navigation.
    if let Some((path, _)) = manifest
        .script_owners
        .iter()
        .find(|(_, owner)| *owner == "core:popover")
        && !omit.contains(path)
        && files.contains_key(path)
        && let Some(pair) = patch_and_rehash_script(files, path, |js| {
            Ok(js.replace(
                "let a=await window.quartzPrefetch?.load(r)",
                "await new Promise(resolve=>setTimeout(resolve,65));if(ut!==this||!n.isConnected||navigator.connection?.saveData)return;let a=await window.glintPrefetch?.preview(n,r)"
            ))
        })?
    {
        renames.push(pair);
    }

    let analytics = &config["configuration"]["analytics"];
    if let Some(old) = analytics_file.as_ref()
        && analytics["provider"] == "plausible"
    {
        let host = analytics["host"].as_str().unwrap_or("https://plausible.io");
        if !host.starts_with("https://") && !host.starts_with("http://") {
            return Err(io::Error::other("Invalid Plausible host"));
        }
        let quoted = serde_json::to_string(host)?.replace('<', r"\u003c");
        if let Some(pair) = patch_and_rehash_script(files, old, |_| {
            let script = include_str!("../../../baseline/resources/plausible.js")
                .replace(r#""https://plausible.io""#, &quoted);
            Ok(format!("{script}    "))
        })? {
            renames.push(pair);
        }
    } else if let Some(old) = analytics_file
        && let Some(tag_id) = analytics["tagId"].as_str()
        && let Some(pair) = patch_and_rehash_script(files, &old, |_| {
            let quoted = serde_json::to_string(tag_id)?.replace('<', r"<");
            let script = include_str!("../../../baseline/resources/google-analytics.js");
            Ok(format!(
                "{}    ",
                script.replace(r#""QUARTZ_TAG_ID""#, &quoted)
            ))
        })?
    {
        renames.push(pair);
    }

    if !omit.is_empty() || spa_file.is_some() || !renames.is_empty() {
        let post = files.get_mut(&res.postscript_js).ok_or_else(invalid)?;
        let js = std::str::from_utf8(post)
            .map_err(io::Error::other)?
            .to_string();
        if omit.iter().any(|file| !js.contains(file)) {
            return Err(invalid());
        }
        if let Some(ref spa) = spa_file
            && !js.contains(spa)
        {
            return Err(invalid());
        }
        let mut out = String::with_capacity(js.len());
        for line in js.split_inclusive('\n') {
            if omit.iter().any(|file| line.contains(file)) {
                continue;
            }
            if let Some(ref spa) = spa_file
                && line.contains(spa)
            {
                out.push_str(
                    "window.spaNavigate = (url, _) => window.location.assign(url);\n\
window.addCleanup = () => {};\n\
document.dispatchEvent(new CustomEvent(\"nav\", { detail: { url: document.body.dataset.slug } }));\n",
                );
                continue;
            }
            let mut next_line: Option<String> = None;
            for (old_path, new_path) in &renames {
                if line.contains(old_path) {
                    next_line = Some(line.replace(old_path, new_path));
                    break;
                }
            }
            out.push_str(next_line.as_deref().unwrap_or(line));
        }
        *post = out.into_bytes();
        for file in omit {
            files.remove(&file);
        }
        if let Some(spa) = spa_file {
            files.remove(&spa);
        }
    }
    Ok(())
}

// Insert after local overrides, which still address the original pack by path and byte offset.
pub(super) fn short_assets(
    files: &mut HashMap<String, Vec<u8>>,
    res: &HashedResources,
) -> io::Result<()> {
    let css = files
        .get_mut(&res.component_css)
        .ok_or(io::ErrorKind::InvalidData)?;
    let marker = b".canvas-page{";
    let at = css
        .windows(marker.len())
        .position(|s| s == marker)
        .unwrap_or(css.len());
    css.splice(
        at..at,
        include_bytes!("../../../baseline/resources/short-permalink.css")
            .iter()
            .copied(),
    );

    let post = String::from_utf8(
        files
            .remove(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?,
    )
    .map_err(io::Error::other)?;
    let code = include_bytes!("../../../baseline/resources/short-permalink.js");
    let mut output = String::new();
    let mut number = 0;
    let mut moved = Vec::new();
    let mut inserted = false;
    for line in post.split_inclusive('\n') {
        let path = line
            .trim()
            .strip_prefix(r#"import("./"#)
            .and_then(|s| s.split_once('"'))
            .map(|x| x.0);
        if !inserted
            && (path.is_some_and(|p| {
                p.starts_with("static/scripts/script-")
                    && !p.starts_with("static/scripts/script-0-")
            }) || line.starts_with("]);"))
        {
            let name = format!(
                "static/scripts/script-{number}-{}.js",
                &sha256_hex(code)[..8]
            );
            output.push_str(&format!("  import(\"./{name}\"),\n"));
            moved.push((name, code.to_vec()));
            inserted = true;
            number += 1;
        }
        if let Some(path) = path
            && path.starts_with("static/scripts/script-")
        {
            // Keep gaps left by disabled or ejected plugins. Shift only occupied slots.
            let (slot, hash) = path
                .trim_start_matches("static/scripts/script-")
                .split_once('-')
                .ok_or(io::ErrorKind::InvalidData)?;
            number = number.max(slot.parse::<usize>().map_err(io::Error::other)?);
            let name = format!("static/scripts/script-{number}-{hash}");
            let data = files.remove(path).ok_or(io::ErrorKind::InvalidData)?;
            moved.push((name.clone(), data));
            output.push_str(&line.replace(path, &name));
            number += 1;
        } else {
            output.push_str(line);
        }
    }
    if !inserted {
        return Err(io::Error::other(
            "Unsupported short-permalinks script layout",
        ));
    }
    files.extend(moved);
    files.insert(res.postscript_js.clone(), output.into_bytes());
    Ok(())
}

pub(super) fn optional_assets(
    files: &mut HashMap<String, Vec<u8>>,
    res: &mut HashedResources,
    config: &Value,
    manifest: &AssetsPackManifest,
    mut load_optional: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let mut style_owners: Vec<(&String, &String)> = manifest
        .optional_styles
        .iter()
        .filter(|(owner, _)| owner_enabled(owner, config))
        .collect();
    style_owners.sort_by(|a, b| a.0.cmp(b.0));
    let tag_list = plugin_enabled(config, "tag-list");
    if tag_list || !style_owners.is_empty() {
        let comp = files
            .get_mut(&res.component_css)
            .ok_or(io::ErrorKind::InvalidData)?;
        if tag_list {
            let source = include_str!("../../../baseline/components/tag-list/style.css");
            comp.extend_from_slice(minify_css(source).as_bytes());
        }
        for (_, rel) in style_owners {
            let bytes = load_optional(rel)?;
            comp.extend_from_slice(&bytes);
        }
    }

    let mut script_owners: Vec<(&String, &String)> = manifest
        .optional_scripts
        .iter()
        .filter(|(owner, _)| owner_enabled(owner, config))
        .collect();
    script_owners.sort_by(|a, b| a.0.cmp(b.0));
    if !script_owners.is_empty() {
        let mut imports = String::new();
        for (_, rel) in script_owners {
            let bytes = load_optional(rel)?;
            let name = Path::new(rel)
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(io::ErrorKind::InvalidData)?;
            let script_rel = format!("static/scripts/{name}");
            files.insert(script_rel.clone(), bytes);
            imports.push_str(&format!("  import(\"./{script_rel}\"),\n"));
        }
        let post = files
            .get_mut(&res.postscript_js)
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut post_js = std::str::from_utf8(post)
            .map_err(io::Error::other)?
            .to_string();
        if let Some(pos) = post_js.find("await Promise.all([\n") {
            let insert_at = pos + "await Promise.all([\n".len();
            post_js.insert_str(insert_at, &imports);
        } else {
            post_js.push('\n');
            post_js.push_str(&imports);
        }
        *post = post_js.into_bytes();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed_index_css() -> (&'static str, AssetsPackManifest) {
        let manifest: AssetsPackManifest = serde_json::from_slice(
            embedded::lookup(embedded::PACKED_ASSETS, "manifest.json").unwrap(),
        )
        .unwrap();
        let index_css_key = manifest.named.get("index.css").unwrap();
        let packed_css =
            std::str::from_utf8(embedded::lookup(embedded::PACKED_ASSETS, index_css_key).unwrap())
                .unwrap();
        (packed_css, manifest)
    }

    #[test]
    fn minify_keeps_the_descendant_space_before_a_pseudo_class() {
        assert_eq!(
            minify_css(".a :is(.b, .c) td { color : red; }\n.a:hover { top : 0 }"),
            ".a :is(.b,.c) td{color:red}.a:hover{top:0}"
        );
    }

    #[test]
    fn assembles_theme_and_native_sources() {
        let default_cfg = serde_json::json!({
            "configuration": {
                "theme": {
                    "colors": { "lightMode": {}, "darkMode": {} },
                    "typography": {}
                }
            }
        });
        let rebuilt = stylesheet(&default_cfg, &Fallbacks::default()).unwrap();
        assert!(rebuilt.contains("html{scroll-behavior:smooth"));
        assert!(rebuilt.contains(".callout"));
        assert!(rebuilt.contains("--color-accent:#284b63"));

        let custom_cfg = serde_json::json!({
            "configuration": {
                "theme": {
                    "colors": {
                        "lightMode": { "secondary": "#ff0000" },
                        "darkMode": {}
                    },
                    "typography": {
                        "header": "Space Grotesk"
                    }
                },
                "fonts": {"interface": "Plus Jakarta Sans"}
            }
        });
        let layered = stylesheet(&custom_cfg, &Fallbacks::default()).unwrap();
        assert!(layered.starts_with("@layer reset, base, components, plugins, theme, overrides;"));
        assert!(layered.contains("--color-accent:#ff0000;"));
        assert!(layered.contains("--headerFont:\"Space Grotesk\""));
        assert!(layered.contains("--titleFont:\"Space Grotesk\""));
        assert!(layered.contains("--font-interface:\"Plus Jakarta Sans\""));
    }

    #[test]
    fn manifest_v2_filters_scripts_styles_and_resource_after_by_owner() {
        let (_, manifest) = packed_index_css();
        assert!(!manifest.script_owners.is_empty());
        assert!(!manifest.resource_after_owners.is_empty());
        assert!(!manifest.resource_style_owners.is_empty());

        let mut res = super::resources(&manifest).unwrap();
        let mut files = HashMap::new();
        for rel in manifest.files.keys() {
            files.insert(
                rel.clone(),
                embedded::lookup(embedded::PACKED_ASSETS, rel)
                    .unwrap()
                    .to_vec(),
            );
        }

        let cfg = serde_json::json!({
            "configuration": {
                "enableSPA": false,
                "enablePopovers": false,
                "prefetch": false,
                "analytics": { "provider": "google", "tagId": "G-CUSTOM123" }
            },
            "plugins": [
                { "source": "@quartz-community/obsidian-flavored-markdown", "enabled": true },
                { "source": "@quartz-community/syntax-highlighting", "enabled": false },
                { "source": "@quartz-community/latex", "enabled": false },
                { "source": "@quartz-community/darkmode", "enabled": true },
                { "source": "@quartz-community/reader-mode", "enabled": false },
                { "source": "@quartz-community/comments", "enabled": false },
                { "source": "@quartz-community/note-properties", "enabled": false },
                { "source": "@quartz-community/canvas-page", "enabled": false },
                { "source": "@quartz-community/bases-page", "enabled": false },
                { "source": "@quartz-community/encrypted-pages", "enabled": false },
                { "source": "@quartz-community/table-of-contents", "enabled": false },
                { "source": "@quartz-community/backlinks", "enabled": false },
                { "source": "@quartz-community/explorer", "enabled": false },
                { "source": "@quartz-community/graph", "enabled": false },
                { "source": "@quartz-community/search", "enabled": false }
            ]
        });

        scripts(&mut files, &mut res, &cfg, &manifest).unwrap();
        let post = std::str::from_utf8(files.get(&res.postscript_js).unwrap()).unwrap();
        // Only core:analytics (rehashed with G-CUSTOM123) remains in Promise.all
        assert_eq!(post.matches("import(").count(), 1);
        assert!(post.contains("window.spaNavigate"));
        assert!(!post.contains("script-13-f2d4a697.js"));
        let ga_rel = res
            .file_count
            .checked_sub(0)
            .and_then(|_| {
                files
                    .keys()
                    .find(|k| k.starts_with("static/scripts/script-13-"))
            })
            .unwrap();
        let ga_js = std::str::from_utf8(&files[ga_rel]).unwrap();
        assert!(ga_js.contains("\"G-CUSTOM123\""));

        // Prescript keeps only darkmode
        let pre = std::str::from_utf8(&files[&res.prescript_js]).unwrap();
        assert!(pre.contains("darkmode"));
        assert!(!pre.contains("readermode"));

        // resourceAfter & resourceStyles exclude syntax-highlighting & latex, keep OFM & fonts
        assert_eq!(res.resource_after.len(), 3);
        assert_eq!(res.resource_styles.len(), 5);
    }

    #[test]
    fn optional_assets_injects_enabled_plugins_without_touching_defaults() {
        let (_, manifest) = packed_index_css();
        assert!(manifest.optional_styles.contains_key("plugin:recent-notes"));
        assert!(manifest.optional_scripts.is_empty());
        let load = |rel: &str| {
            embedded::lookup(embedded::PACKED_ASSETS, rel)
                .map(|b| b.to_vec())
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        };
        let mut files: HashMap<String, Vec<u8>> = manifest
            .files
            .keys()
            .map(|rel| (rel.clone(), load(rel).unwrap()))
            .collect();
        let mut res = super::resources(&manifest).unwrap();
        let orig_comp = files[&res.component_css].clone();
        let orig_post = files[&res.postscript_js].clone();

        // Disabled by default -> zero byte changes
        let disabled_cfg = serde_json::json!({ "plugins": [] });
        optional_assets(&mut files, &mut res, &disabled_cfg, &manifest, load).unwrap();
        assert_eq!(files[&res.component_css], orig_comp);
        assert_eq!(files[&res.postscript_js], orig_post);

        let enabled_cfg = serde_json::json!({"plugins":[
            {"source":"@quartz-community/recent-notes","enabled":true},
            {"source":"@quartz-community/tag-list","enabled":true}
        ]});
        optional_assets(&mut files, &mut res, &enabled_cfg, &manifest, load).unwrap();
        let comp_css = std::str::from_utf8(&files[&res.component_css]).unwrap();
        assert!(comp_css.contains(".recent-notes"));
        assert!(comp_css.contains("span.tag-link"));
        assert_eq!(files[&res.postscript_js], orig_post);
    }
}

pub(super) fn lazy_widgets(
    files: &mut HashMap<String, Vec<u8>>,
    res: &HashedResources,
    manifest: &AssetsPackManifest,
) -> io::Result<()> {
    let invalid = || io::Error::other("Missing widget initialization in browser pack");
    let mut post = String::from_utf8(files.remove(&res.postscript_js).ok_or_else(invalid)?)
        .map_err(io::Error::other)?;
    let mut loaders = String::new();
    for (path, owner) in &manifest.script_owners {
        if !matches!(owner.as_str(), "plugin:search" | "plugin:graph")
            || !post.contains(path)
            || !files.contains_key(path)
        {
            continue;
        }
        post = post
            .split_inclusive('\n')
            .filter(|line| !line.contains(path))
            .collect();
        let search = owner == "plugin:search";
        let mut module = path.clone();
        if search {
            // The first import happens after the initial navigation event.
            if let Some((_, new)) = patch_and_rehash_script(files, path, |js| {
                let hook = r#"document.addEventListener("nav",xu)"#;
                if !js.contains(hook) {
                    return Err(invalid());
                }
                Ok(js.replace(hook, &format!("xu();{hook}")))
            })? {
                module = new;
            }
        }
        let loader = include_str!("lazy-widget.js")
            .replace("__SEARCH__", &search.to_string())
            .replace("__MODULE__", &format!("./{module}"));
        if search {
            loaders.insert_str(0, &loader);
        } else {
            loaders.push_str(&loader);
        }
    }

    loaders.push_str(&post);
    files.insert(res.postscript_js.clone(), loaders.into_bytes());
    Ok(())
}
