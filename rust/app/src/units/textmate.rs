use super::render_span;
use irosashi::{CodeToTokensOptions, Highlighter, HighlighterBuilder, ThemedToken, TokensResult};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

#[derive(Deserialize)]
struct Index {
    aliases: HashMap<String, String>,
    languages: HashMap<String, Vec<String>>,
    grammar: HashMap<String, [usize; 2]>,
    themes: HashMap<String, [usize; 2]>,
    defaults: HashMap<String, [String; 2]>,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../shiki/index.json")).expect("Shiki index")
});
pub(super) fn defaults(name: &str) -> Option<&'static [String; 2]> {
    INDEX.defaults.get(name)
}

fn unpack([start, len]: [usize; 2]) -> Vec<u8> {
    let data = include_bytes!("../../shiki/assets.pack");
    miniz_oxide::inflate::decompress_to_vec_zlib(&data[start..start + len])
        .expect("bundled Shiki data")
}

// The grammar set is part of the key. Loading a second page must not change
// which embedded languages are available to a concurrent build.
type Key = (Vec<String>, String, String);
fn dependencies(lang: &str, code: &str) -> Vec<String> {
    let mut names: BTreeSet<_> = INDEX.languages[lang].iter().cloned().collect();
    let mut add = |id: &str| {
        let key = id.to_ascii_lowercase();
        let id = INDEX.aliases.get(&key).unwrap_or(&key);
        if let Some(deps) = INDEX.languages.get(id) {
            names.extend(deps.iter().cloned());
        }
    };
    if matches!(lang, "markdown" | "mdx" | "vue" | "astro" | "svelte") {
        if code.starts_with("---") {
            add("yaml");
        }
        if lang == "mdx" {
            add("tsx");
        }
        for line in code.lines().map(str::trim_start) {
            if line.starts_with("```") || line.starts_with("~~~") {
                if let Some(id) = line
                    .trim_start_matches(['`', '~'])
                    .split_whitespace()
                    .next()
                {
                    add(id);
                }
            } else if line.starts_with('<')
                && let Some((_, attr)) = line.split_once("lang=")
            {
                add(attr
                    .trim_start_matches(['\'', '"'])
                    .split(['\'', '"', ' ', '>'])
                    .next()
                    .unwrap_or_default());
            }
        }
    }
    names.into_iter().collect()
}
type Engine = Arc<OnceLock<Option<Highlighter>>>;
static ENGINES: LazyLock<Mutex<std::collections::VecDeque<(Key, Engine)>>> =
    LazyLock::new(Default::default);

fn build(names: &[String], light: &str, dark: &str) -> Result<Highlighter, irosashi::Error> {
    let mut builder = HighlighterBuilder::without_bundled_assets();
    for name in names {
        builder = builder.grammar(name, unpack(INDEX.grammar[name]))?;
    }
    builder = builder.theme(light, unpack(INDEX.themes[light]))?;
    if light != dark {
        builder = builder.theme(dark, unpack(INDEX.themes[dark]))?;
    }
    builder.build()
}

pub(super) fn highlight(code: &str, lang: &str, light: &str, dark: &str) -> Option<TokensResult> {
    let lower = lang.to_ascii_lowercase();
    let lang = INDEX.aliases.get(&lower).unwrap_or(&lower);
    if !INDEX.languages.contains_key(lang)
        || !INDEX.themes.contains_key(light)
        || !INDEX.themes.contains_key(dark)
    {
        return None;
    }
    let names = dependencies(lang, code);
    let engine = {
        let mut engines = ENGINES.lock().unwrap();
        let key = (names.clone(), light.into(), dark.into());
        // Bound retained grammars when switching themes in a long-running preview.
        if let Some(pos) = engines.iter().position(|(k, _)| k == &key) {
            let entry = engines.remove(pos).unwrap();
            engines.push_back(entry);
        } else {
            if engines.len() >= 32 {
                engines.pop_front();
            }
            engines.push_back((key, Engine::default()));
        }
        engines.back().unwrap().1.clone()
    };
    let hl = engine
        .get_or_init(|| build(&names, light, dark).ok())
        .as_ref()?;
    let themes = BTreeMap::from([("dark".into(), dark.into()), ("light".into(), light.into())]);
    let mut opts = CodeToTokensOptions::new(lang, light);
    opts.include_scopes = true;
    let result = hl.code_to_tokens_multi(code, &themes, &opts).ok()?;
    if !result.diagnostics.is_empty()
        || !result
            .lines
            .iter()
            .map(|l| result.line_text(l))
            .eq(code.split('\n'))
    {
        return None;
    }
    Some(result)
}

fn css(result: &TokensResult, t: &ThemedToken) -> String {
    let mut style = String::new();
    for (i, key) in [(1, "light"), (0, "dark")] {
        let s = result.style_in(t, i);
        let color = s
            .color
            .map_or_else(|| result.fg_of(i), |id| result.color_in(i, id));
        if i == 0 {
            style.push(';');
        }
        let _ = write!(style, "--shiki-{key}:{}", color.to_ascii_uppercase());
        // Shiki's default dual-theme renderer puts backgrounds on the pre only.
        let font = s.font_style;
        if font.is_italic() {
            let _ = write!(style, ";--shiki-{key}-font-style:italic");
        }
        if font.is_bold() {
            let _ = write!(style, ";--shiki-{key}-font-weight:bold");
        }
        if font.is_underline() || font.is_strikethrough() {
            let decoration = match (font.is_underline(), font.is_strikethrough()) {
                (true, true) => "underline line-through",
                (true, false) => "underline",
                _ => "line-through",
            };
            let _ = write!(style, ";--shiki-{key}-text-decoration:{decoration}");
        }
    }
    style
}

// VS Code's encoded tokens also split when the standard token type changes.
fn standard(result: &TokensResult, t: &ThemedToken) -> u8 {
    for s in result.scopes_of(t).unwrap_or_default().iter().rev() {
        match s.split('.').next().unwrap_or_default() {
            "string" => return 1,
            "comment" => return 2,
            "regexp" => return 3,
            "meta" if s.starts_with("meta.embedded") => return 0,
            _ => {}
        }
    }
    0
}

pub(super) fn render_line(
    result: &TokensResult,
    idx: usize,
    words: &[String],
    classify: bool,
    out: &mut String,
) {
    let row = &result.lines[idx];
    let line = result.line_text(row);
    let mut start = 0;
    let mut spans = row.tokens.iter().peekable();
    while let Some(first) = spans.next() {
        let mut end = first.end;
        let kind = |t: &ThemedToken| {
            result
                .scopes_of(t)?
                .iter()
                .rev()
                .find_map(|scope| syntax_rs::port::scope_type(scope))
        };
        let mut class = kind(first);
        while let Some(next) = spans.next_if(|next| {
            first.style == next.style
                && standard(result, first) == standard(result, next)
                && result.style_in(first, 1) == result.style_in(next, 1)
        }) {
            end = next.end;
            class = class.or_else(|| kind(next));
        }
        if end <= start {
            continue;
        }
        let text = &line[start..end];
        if spans.peek().is_some() && text.trim().is_empty() {
            continue;
        }
        let attr = class
            .filter(|_| classify)
            .map(|k| format!(r#" data-token-type="{k}""#))
            .unwrap_or_default();
        render_span(text, &css(result, first), &attr, words, out);
        start = end;
    }
    if start < line.len() {
        render_span(&line[start..], "", "", words, out);
    }
}
pub(super) fn known(lang: &str) -> bool {
    let key = lang.to_ascii_lowercase();
    INDEX.languages.contains_key(&key) || INDEX.aliases.contains_key(&key)
}

#[cfg(test)]
mod tests {
    use super::super::{SyntaxHighlightConfig, render_code_block_html_with_options};
    use super::*;
    use std::fs;

    #[test]
    fn catalog_and_embedded_grammars() {
        assert_eq!(
            (
                INDEX.languages.len(),
                INDEX.aliases.len(),
                INDEX.themes.len()
            ),
            (242, 104, 65)
        );
        for theme in INDEX.themes.keys() {
            assert!(super::super::lookup_shiki_theme(theme).is_some(), "{theme}");
        }
        for target in INDEX.aliases.values() {
            assert!(INDEX.languages.contains_key(target));
        }
        for (lang, code, scope) in [
            ("md", "---\ntitle: test\n---", "entity.name.tag.yaml"),
            ("markdown", "```js\nconst x = true\n```", "storage.type.js"),
            ("html", "<script>let n = 42</script>", "source.js"),
            ("rs", "fn main() {}", "source.rust"),
        ] {
            let r = highlight(code, lang, "github-light", "github-dark").unwrap();
            assert!(
                r.lines.iter().flat_map(|l| &l.tokens).any(|t| r
                    .scopes_of(t)
                    .unwrap()
                    .iter()
                    .any(|s| s.as_ref() == scope)),
                "{lang}: {scope}"
            );
        }
        assert!(!known("unknown-language"));
    }

    #[test]
    #[ignore = "requires an external Shiki corpus supplied through SHIKI_CORPUS"]
    fn shiki_corpus() {
        #[derive(Deserialize)]
        struct Case {
            name: String,
            lang: String,
            code: String,
            light: String,
            dark: String,
            scopes: Vec<Vec<String>>,
        }
        let root = std::path::PathBuf::from(std::env::var_os("SHIKI_CORPUS").unwrap());
        let cases: Vec<Case> =
            serde_json::from_slice(&fs::read(root.join("cases.json")).unwrap()).unwrap();
        assert_eq!(
            cases.len(),
            INDEX.languages.len() + INDEX.aliases.len() + INDEX.themes.len()
        );
        let dir = root.join("rs");
        fs::create_dir_all(&dir).unwrap();
        let mut audit = BTreeMap::new();
        let mut failed = Vec::new();
        for c in cases {
            assert!(!c.name.contains(['/', '\\']));
            let result = highlight(&c.code, &c.lang, &c.light, &c.dark);
            let mut mismatches = 0;
            let mut count = 0;
            if let Some(r) = result {
                for (line, expected) in r.lines.iter().zip(c.scopes) {
                    let mut n = 0;
                    for t in &line.tokens {
                        let scope = r
                            .scopes_of(t)
                            .unwrap()
                            .iter()
                            .map(AsRef::as_ref)
                            .collect::<Vec<&str>>()
                            .join(" ");
                        for _ in t.text(r.line_text(line)).chars() {
                            mismatches += usize::from(scope != expected[n]);
                            n += 1;
                        }
                    }
                    assert_eq!(n, expected.len(), "{}", c.name);
                    count += n;
                }
            } else {
                failed.push(c.name.clone());
            }
            let cfg = SyntaxHighlightConfig {
                light_theme: c.light,
                dark_theme: c.dark,
                ..Default::default()
            };
            let html = render_code_block_html_with_options(&c.code, &c.lang, "", &cfg);
            fs::write(dir.join(format!("{}.html", c.name)), html).unwrap();
            audit.insert(c.name, (count, mismatches));
        }
        fs::write(
            root.join("scopes.json"),
            serde_json::to_vec(&audit).unwrap(),
        )
        .unwrap();
        assert!(failed.is_empty(), "Engine failures {failed:?}");
    }
}
