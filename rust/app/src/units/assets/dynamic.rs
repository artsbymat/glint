use super::super::embedded;
use super::font_fallbacks::Fallbacks;
use super::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn strip_scss_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b = src.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut paren_url = false;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == b'\\' && i + 1 < b.len() {
                out.push('\\');
                i += 1;
            } else if b[i] == q {
                quote = None;
            }
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if matches!(b[i], b'"' | b'\'') {
            quote = Some(b[i]);
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        if src[i..].starts_with("url(") {
            paren_url = true;
        } else if paren_url && b[i] == b')' {
            paren_url = false;
        }
        if !paren_url && i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        if !paren_url && i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn load_scss_file(
    spec: &str,
    current_dir: &Path,
    overrides_styles: &Path,
) -> Option<(String, PathBuf)> {
    let clean = spec.trim().trim_matches(['"', '\'']);
    if clean.starts_with("sass:") || Path::new(clean).is_absolute() || clean.contains('\\') {
        return None;
    }
    let rel = clean.strip_prefix("./").unwrap_or(clean);
    let mut candidates = vec![rel.to_string()];
    if !rel.ends_with(".scss") {
        candidates.push(format!("{rel}.scss"));
        if let Some((dir, file)) = rel.rsplit_once('/') {
            candidates.push(format!("{dir}/_{file}.scss"));
        } else {
            candidates.push(format!("_{rel}.scss"));
        }
    }
    for base_dir in [current_dir, overrides_styles] {
        for cand in &candidates {
            let p = base_dir.join(cand);
            if p.is_file()
                && p.canonicalize().is_ok_and(|path| {
                    overrides_styles
                        .canonicalize()
                        .is_ok_and(|root| path.starts_with(root))
                })
                && let Ok(txt) = std::fs::read_to_string(&p)
            {
                return Some((txt, p));
            }
        }
    }
    for cand in &candidates {
        let key = cand.rsplit('/').next().unwrap_or(cand);
        if key == "popover.scss"
            && let Ok(s) = std::str::from_utf8(embedded::POPOVER_SCSS)
        {
            return Some((s.to_string(), PathBuf::from(key)));
        }
        if let Some(bytes) = embedded::lookup(embedded::GLINT_STYLE_SOURCES, key)
            && let Ok(s) = std::str::from_utf8(bytes)
        {
            return Some((s.to_string(), PathBuf::from(key)));
        }
    }
    None
}

fn eval_scss_expr(raw: &str, vars: &HashMap<String, String>) -> String {
    let mut s = raw.trim().trim_end_matches("!default").trim().to_string();
    // Collapse Sass escaped multi-line strings (line continuation `\` before newline).
    s = s.replace("\\\r\n", " ").replace("\\\n", " ");
    // Resolve map.get($breakpoints, key)
    if s.contains("map.get(") {
        s = s
            .replace("map.get($breakpoints, mobile)", "800px")
            .replace("map.get($breakpoints, desktop)", "1200px");
    }
    // Resolve #{...} interpolations
    while let Some(start) = s.find("#{") {
        if let Some(rel_end) = s[start + 2..].find('}') {
            let inner = s[start + 2..start + 2 + rel_end].trim();
            let rep = eval_scss_expr(inner, vars);
            let cleaned = rep.trim_matches(['"', '\'']).to_string();
            s.replace_range(start..start + 3 + rel_end, &cleaned);
        } else {
            break;
        }
    }
    // Replace $var occurrences (longest key first to avoid prefix collision)
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
    for k in keys {
        let pat = format!("${k}");
        if s.contains(&pat)
            && let Some(val) = vars.get(k)
        {
            let rep = if s.starts_with('(') && s.contains(&pat) {
                val.trim_matches(['"', '\''])
            } else {
                val.as_str()
            };
            s = s.replace(&pat, rep);
        }
    }
    s
}

fn split_top_level_statements(src: &str) -> io::Result<Vec<(Option<String>, String)>> {
    // Returns list of (Some(header), block_body) for `{...}` blocks, or (None, stmt) for `;` statements.
    let mut out = Vec::new();
    let b = src.as_bytes();
    let mut i = 0;
    let mut start = 0;
    let mut quote: Option<u8> = None;
    let mut paren = 0usize;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == b'\\' && i + 1 < b.len() {
                i += 2;
                continue;
            }
            if b[i] == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b[i] {
            b'"' | b'\'' => quote = Some(b[i]),
            b'(' => paren += 1,
            b')' => {
                paren = paren
                    .checked_sub(1)
                    .ok_or_else(|| io::Error::other("Unmatched SCSS parenthesis"))?
            }
            b'}' if paren == 0 => return Err(io::Error::other("Unexpected SCSS closing brace")),
            b';' if paren == 0 => {
                let stmt = src[start..i].trim();
                if !stmt.is_empty() {
                    out.push((None, stmt.to_string()));
                }
                start = i + 1;
            }
            b'{' if paren == 0 => {
                let header = src[start..i].trim().to_string();
                let mut depth = 1usize;
                let body_start = i + 1;
                i += 1;
                let mut q2: Option<u8> = None;
                while i < b.len() && depth > 0 {
                    if let Some(q) = q2 {
                        if b[i] == b'\\' && i + 1 < b.len() {
                            i += 2;
                            continue;
                        }
                        if b[i] == q {
                            q2 = None;
                        }
                    } else if matches!(b[i], b'"' | b'\'') {
                        q2 = Some(b[i]);
                    } else if b[i] == b'{' {
                        depth += 1;
                    } else if b[i] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    i += 1;
                }
                if depth != 0 {
                    return Err(io::Error::other("Unclosed SCSS block"));
                }
                let body = src[body_start..i].to_string();
                out.push((Some(header), body));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if quote.is_some() || paren != 0 {
        return Err(io::Error::other("Unclosed SCSS string or parentheses"));
    }
    let tail = src[start..].trim();
    if !tail.is_empty() {
        out.push((None, tail.to_string()));
    }
    Ok(out)
}

fn combine_selectors(parents: &[String], child_sel: &str) -> Vec<String> {
    let children: Vec<String> = split_top_level_commas(child_sel);
    if parents.is_empty() {
        return children;
    }
    let mut out = Vec::new();
    for p in parents {
        for c in &children {
            if c.contains('&') {
                out.push(c.replace('&', p));
            } else {
                out.push(format!("{p} {c}"));
            }
        }
    }
    out
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == b'\\' && i + 1 < b.len() {
                i += 2;
                continue;
            }
            if b[i] == q {
                quote = None;
            }
        } else {
            match b[i] {
                b'"' | b'\'' => quote = Some(b[i]),
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    let part = s[start..i].trim();
                    if !part.is_empty() {
                        out.push(part.to_string());
                    }
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

struct ScssEnv<'a> {
    overrides_styles: &'a Path,
    vars: HashMap<String, String>,
    mixins: HashMap<String, String>,
    visited: HashSet<String>,
    depth: usize,
}

fn expand_scss_block(
    body: &str,
    parents: &[String],
    current_dir: &Path,
    env: &mut ScssEnv<'_>,
    out_css: &mut String,
) -> io::Result<()> {
    if env.depth >= 64 {
        return Err(io::Error::other("SCSS nesting limit reached"));
    }
    env.depth += 1;
    let mut decls = Vec::new();
    for (header_opt, content) in split_top_level_statements(body)? {
        match header_opt {
            None => {
                let stmt = content.trim();
                if let Some(rest) = stmt.strip_prefix("@use ") {
                    let target = rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_matches(['"', '\'']);
                    let emit_rules = !rest.contains(" as *") && !target.ends_with("variables.scss");
                    if let Some((src, loaded_path)) =
                        load_scss_file(target, current_dir, env.overrides_styles)
                    {
                        let key = loaded_path.to_string_lossy().to_string();
                        if env.visited.insert(key) {
                            let next_dir = loaded_path.parent().unwrap_or(current_dir);
                            let clean = strip_scss_comments(&src);
                            if emit_rules {
                                expand_scss_block(&clean, parents, next_dir, env, out_css)?;
                            } else {
                                let mut sink = String::new();
                                expand_scss_block(&clean, parents, next_dir, env, &mut sink)?;
                            }
                        }
                    }
                } else if let Some(rest) = stmt.strip_prefix("@import ") {
                    if rest.contains("http://") || rest.contains("https://") {
                        use std::fmt::Write;
                        let _ = write!(out_css, "{stmt};");
                    } else if let Some((src, loaded_path)) =
                        load_scss_file(rest, current_dir, env.overrides_styles)
                    {
                        let key = loaded_path.to_string_lossy().to_string();
                        if env.visited.insert(key) {
                            let next_dir = loaded_path.parent().unwrap_or(current_dir);
                            let clean = strip_scss_comments(&src);
                            expand_scss_block(&clean, parents, next_dir, env, out_css)?;
                        }
                    }
                } else if let Some(rest) = stmt.strip_prefix("@include ") {
                    let name = rest.split('(').next().unwrap_or("").trim();
                    if let Some(mbody) = env.mixins.remove(name) {
                        expand_scss_block(&mbody, parents, current_dir, env, out_css)?;
                        env.mixins.insert(name.into(), mbody);
                    }
                } else if let Some(after_dollar) = stmt.strip_prefix('$')
                    && let Some((name, val)) = after_dollar.split_once(':')
                {
                    let evaluated = eval_scss_expr(val, &env.vars);
                    env.vars.insert(name.trim().to_string(), evaluated);
                } else if !stmt.is_empty() {
                    if let Some((prop, val)) = stmt.split_once(':') {
                        let ev = eval_scss_expr(val, &env.vars);
                        decls.push(format!("{}:{ev}", prop.trim()));
                    } else if stmt.starts_with('@') {
                        use std::fmt::Write;
                        let _ = write!(out_css, "{};", eval_scss_expr(stmt, &env.vars));
                    }
                }
            }
            Some(raw_header) => {
                let header = eval_scss_expr(&raw_header, &env.vars);
                if let Some(mname) = header.strip_prefix("@mixin ") {
                    let key = mname.split('(').next().unwrap_or("").trim().to_string();
                    env.mixins.insert(key, content);
                } else if header.starts_with("@font-face") || header.starts_with("@keyframes") {
                    let mut inner = String::new();
                    if header.starts_with("@keyframes") {
                        expand_scss_block(&content, &[], current_dir, env, &mut inner)?;
                    } else {
                        for (_, stmt) in split_top_level_statements(&content)? {
                            if let Some((p, v)) = stmt.split_once(':') {
                                use std::fmt::Write;
                                let _ =
                                    write!(inner, "{}:{};", p.trim(), eval_scss_expr(v, &env.vars));
                            }
                        }
                    }
                    use std::fmt::Write;
                    let _ = write!(out_css, "{header}{{{inner}}}");
                } else if header.starts_with("@media")
                    || header.starts_with("@supports")
                    || header.starts_with("@container")
                    || header.starts_with("@layer")
                {
                    let mut inner = String::new();
                    expand_scss_block(&content, parents, current_dir, env, &mut inner)?;
                    if !inner.is_empty() {
                        use std::fmt::Write;
                        let _ = write!(out_css, "{header}{{{inner}}}");
                    }
                } else {
                    let next_parents = combine_selectors(parents, &header);
                    expand_scss_block(&content, &next_parents, current_dir, env, out_css)?;
                }
            }
        }
    }
    if !decls.is_empty() && !parents.is_empty() {
        use std::fmt::Write;
        let _ = write!(out_css, "{}{{{}}}", parents.join(","), decls.join(";"));
    }
    env.depth -= 1;
    Ok(())
}

pub(super) fn compile_scss_entry(
    entry_src: &str,
    entry_dir: &Path,
    overrides_styles: &Path,
) -> io::Result<String> {
    let mut env = ScssEnv {
        overrides_styles,
        vars: HashMap::new(),
        mixins: HashMap::new(),
        visited: HashSet::new(),
        depth: 0,
    };
    let mut out = String::new();
    let clean = strip_scss_comments(entry_src);
    expand_scss_block(&clean, &[], entry_dir, &mut env, &mut out)?;
    Ok(minify_css(&out))
}

fn minify_css(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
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

struct PackedCssLayers<'a> {
    prelude: &'a str,
    callouts: &'a str,
    base: &'a str,
    tokens: &'a str,
    custom: &'a str,
}

impl<'a> PackedCssLayers<'a> {
    fn parse(css: &'a str) -> io::Result<Self> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "unsupported packed theme CSS");
        let after_layer = css
            .strip_prefix("@layer quartz-base{")
            .or_else(|| css.strip_prefix("@layer glint-base{"))
            .unwrap_or(css);
        let callouts_start = after_layer
            .find("span{color:var(--shiki-dark)}")
            .map(|i| i + "span{color:var(--shiki-dark)}".len())
            .ok_or_else(invalid)?;
        let html_rel = after_layer[callouts_start..]
            .find("html{scroll-behavior")
            .ok_or_else(invalid)?;
        let callouts_end = callouts_start + html_rel;
        let tokens_rel = after_layer[callouts_end..]
            .find(":root{--light:")
            .ok_or_else(invalid)?;
        let tokens_start = callouts_end + tokens_rel;
        let accent_rel = after_layer[tokens_start..]
            .rfind("--accent-l:")
            .ok_or_else(invalid)?;
        let token_close_rel = after_layer[tokens_start + accent_rel..]
            .find('}')
            .ok_or_else(invalid)?;
        let tokens_end = tokens_start + accent_rel + token_close_rel + 1;
        let layer_close_rel = after_layer[tokens_end..].find('}').ok_or_else(invalid)?;
        let custom_start = tokens_end + layer_close_rel + 1;
        Ok(Self {
            prelude: &after_layer[..callouts_start],
            callouts: &after_layer[callouts_start..callouts_end],
            base: &after_layer[callouts_end..tokens_start],
            tokens: &after_layer[tokens_start..tokens_end],
            custom: &after_layer[custom_start..],
        })
    }

    fn assemble(prelude: &str, callouts: &str, base: &str, tokens: &str, custom: &str) -> String {
        format!("@layer glint-base{{{prelude}{callouts}{base}{tokens}}}{custom}")
    }
}

fn read_style_source_or_embedded(styles: &Path, name: &str, fallback: &[u8]) -> io::Result<String> {
    let path = styles.join(name);
    if path.is_file() {
        return std::fs::read_to_string(path);
    }
    Ok(std::str::from_utf8(fallback)
        .unwrap_or_default()
        .to_string())
}

fn collect_extra_styles(styles: &Path) -> io::Result<String> {
    let mut rels = Vec::new();
    super::walk_files(styles, styles, &mut rels)?;
    let mut extra = String::new();
    for rel in rels {
        let file_name = rel.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        if file_name.starts_with('_') {
            continue;
        }
        let rel_str = rel.to_string_lossy();
        if matches!(
            rel_str.as_ref(),
            "base.scss"
                | "variables.scss"
                | "syntax.scss"
                | "popover.scss"
                | "callouts.scss"
                | "custom.scss"
        ) {
            continue;
        }
        let full = styles.join(&rel);
        match rel.extension().and_then(|e| e.to_str()) {
            Some("css") => extra.push_str(&std::fs::read_to_string(&full)?),
            Some("scss") => {
                let src = std::fs::read_to_string(&full)?;
                extra.push_str(&compile_scss_entry(
                    &src,
                    full.parent().unwrap_or(styles),
                    styles,
                )?);
            }
            _ => {}
        }
    }
    Ok(extra)
}

fn compile_pure_rust(
    layers: &PackedCssLayers<'_>,
    styles: &Path,
    theme_tokens: &str,
) -> io::Result<String> {
    let custom_src = read_style_source_or_embedded(
        styles,
        "custom.scss",
        embedded::lookup(embedded::GLINT_STYLE_SOURCES, "custom.scss").unwrap_or_default(),
    )?;
    let compiled_custom = compile_scss_entry(&custom_src, styles, styles)?;
    let extra_styles = collect_extra_styles(styles)?;
    let tail = format!("{compiled_custom}{extra_styles}");

    let full_override = ["base.scss", "variables.scss", "syntax.scss", "popover.scss"]
        .iter()
        .any(|f| styles.join(f).is_file());

    if full_override {
        let popover_src =
            read_style_source_or_embedded(styles, "popover.scss", embedded::POPOVER_SCSS)?;
        let base_src = read_style_source_or_embedded(
            styles,
            "base.scss",
            embedded::lookup(embedded::GLINT_STYLE_SOURCES, "base.scss").unwrap_or_default(),
        )?;
        let compiled_popover = compile_scss_entry(&popover_src, styles, styles)?;
        let compiled_base = compile_scss_entry(&base_src, styles, styles)?;
        return Ok(PackedCssLayers::assemble(
            &compiled_popover,
            "",
            &compiled_base,
            theme_tokens,
            &tail,
        ));
    }

    let callouts_path = styles.join("callouts.scss");
    let compiled_callouts = if callouts_path.is_file() {
        let callouts_src = std::fs::read_to_string(&callouts_path)?;
        Some(compile_scss_entry(&callouts_src, styles, styles)?)
    } else {
        None
    };
    let callouts = compiled_callouts.as_deref().unwrap_or(layers.callouts);
    Ok(PackedCssLayers::assemble(
        layers.prelude,
        callouts,
        layers.base,
        theme_tokens,
        &tail,
    ))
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
        let _ = write!(out, "--{key}:{val}");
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
        "{selector}{{--background-primary:var(--light);--background-primary-alt:var(--light);\
--background-secondary:var(--lightgray);--background-secondary-alt:var(--lightgray);\
--background-modifier-border:var(--lightgray);--background-modifier-border-hover:var(--gray);\
--background-modifier-border-focus:var(--secondary);--text-normal:var(--darkgray);\
--text-muted:var(--gray);--text-faint:var(--gray);--text-accent:var(--secondary);\
--text-accent-hover:var(--tertiary);--text-on-accent:var(--light);\
--text-on-accent-inverted:var(--dark);--text-highlight-bg:var(--textHighlight);\
--interactive-normal:var(--light);--interactive-hover:var(--lightgray);\
--interactive-accent:var(--secondary);--interactive-accent-hover:var(--tertiary);\
--color-base-00:var(--light);--color-base-05:var(--light);--color-base-10:var(--light);\
--color-base-20:var(--lightgray);--color-base-25:var(--lightgray);--color-base-30:var(--lightgray);\
--color-base-35:var(--lightgray);--color-base-40:var(--gray);--color-base-50:var(--gray);\
--color-base-60:var(--gray);--color-base-70:var(--darkgray);--color-base-100:var(--dark);\
--font-text:var(--bodyFont);--font-monospace:var(--codeFont);--font-interface:{iface_value};\
--nav-item-color:var(--darkgray);--nav-item-color-hover:var(--dark);\
--nav-item-color-active:var(--secondary);--nav-item-background-hover:var(--lightgray);\
--nav-item-background-active:var(--highlight);--tag-background:var(--highlight);\
--tag-color:var(--secondary);--tag-background-hover:var(--lightgray);\
--icon-color:var(--darkgray);--icon-color-hover:var(--dark);--icon-color-active:var(--secondary);\
--divider-color:var(--lightgray);--link-color:var(--secondary);\
--link-color-hover:var(--tertiary);--accent-h:{h};--accent-s:{s};--accent-l:{l}}}"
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

pub(super) fn use_stock_styles(css: &mut Vec<u8>) -> io::Result<()> {
    let layers = PackedCssLayers::parse(std::str::from_utf8(css).map_err(io::Error::other)?)?;
    *css = PackedCssLayers::assemble(
        layers.prelude,
        include_str!("../../../baseline/resources/callouts.css"),
        layers.base,
        layers.tokens,
        "",
    )
    .into_bytes();
    Ok(())
}

pub(super) fn stylesheet(
    css: &str,
    config: &Value,
    styles: Option<&Path>,
    fallbacks: &Fallbacks,
) -> io::Result<String> {
    let layers = PackedCssLayers::parse(css)?;
    let tokens = build_theme_tokens_css(config, fallbacks)?;
    if let Some(dir) = styles {
        compile_pure_rust(&layers, dir, &tokens)
    } else {
        Ok(PackedCssLayers::assemble(
            layers.prelude,
            layers.callouts,
            layers.base,
            &tokens,
            layers.custom,
        ))
    }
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
        "@layer glint-fonts{{:root{{--titleFont:{title};--bodyFont:{body};--headerFont:{header};--codeFont:{code};--font-text:{body};--font-interface:{iface};--font-monospace:{code}{heading_vars}}}}}{faces}"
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
    fn compiles_fixture_callout_and_custom_scss_in_pure_rust() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let styles_dir = manifest_dir.join("../../fixtures/site/overrides/styles");
        let (packed_css, _) = packed_index_css();

        let config = serde_json::json!({
            "configuration": {
                "theme": {
                    "colors": { "lightMode": {}, "darkMode": {} },
                    "typography": {}
                }
            }
        });
        let compiled = stylesheet(
            packed_css,
            &config,
            Some(&styles_dir),
            &Fallbacks::default(),
        )
        .unwrap();
        assert!(
            compiled.contains("data-callout=example")
                || compiled.contains(r#"data-callout="example""#)
        );
        assert!(compiled.contains(".fixture-highlight{color:var(--secondary)}"));
        assert!(compiled.contains("max-width: 800px") || compiled.contains("max-width:800px"));
    }

    #[test]
    fn theme_tokens_builder_preserves_stock_layers_and_supports_extra_styles() {
        let (packed_css, _) = packed_index_css();
        let default_cfg = serde_json::json!({
            "configuration": {
                "theme": {
                    "colors": { "lightMode": {}, "darkMode": {} },
                    "typography": {}
                }
            }
        });
        let rebuilt = stylesheet(packed_css, &default_cfg, None, &Fallbacks::default()).unwrap();
        let original = PackedCssLayers::parse(packed_css).unwrap();
        let regenerated = PackedCssLayers::parse(&rebuilt).unwrap();
        assert_eq!(regenerated.base, original.base);
        assert_eq!(regenerated.callouts, original.callouts);
        assert!(regenerated.tokens.contains("--secondary:#284b63"));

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
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("quartz-styles-test-{stamp}"));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("custom.scss"), "body{color:var(--dark)}").unwrap();
        std::fs::write(tmp.join("_partial.scss"), ".ignored{display:none}").unwrap();
        std::fs::write(tmp.join("extra.css"), ".extra-card{padding:1rem}").unwrap();
        let layered =
            stylesheet(packed_css, &custom_cfg, Some(&tmp), &Fallbacks::default()).unwrap();
        std::fs::remove_dir_all(&tmp).unwrap();

        assert!(layered.starts_with("@layer glint-base{"));
        assert!(layered.contains("--secondary:#ff0000;"));
        assert!(layered.contains("--headerFont:\"Space Grotesk\""));
        assert!(layered.contains("--titleFont:\"Space Grotesk\""));
        assert!(layered.contains("--font-interface:\"Plus Jakarta Sans\""));
        assert!(layered.contains("body{color:var(--dark)}"));
        assert!(layered.contains(".extra-card{padding:1rem}"));
        assert!(!layered.contains(".ignored{display:none}"));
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
