use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt::Write as _;
use syntax_rs::port::syntax as syntax_crate;

#[path = "syntax_themes.rs"]
mod syntax_themes;
#[path = "textmate.rs"]
mod textmate;

use syntax_themes::{ShikiThemePalette, lookup_shiki_theme};

/// Configuration for `@quartz-community/syntax-highlighting`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxHighlightConfig {
    pub enabled: bool,
    pub light_theme: String,
    pub dark_theme: String,
    pub keep_background: bool,
    pub token_classification: bool,
}

impl Default for SyntaxHighlightConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            light_theme: "github-light".into(),
            dark_theme: "github-dark".into(),
            keep_background: true,
            token_classification: true,
        }
    }
}

fn is_syntax_highlighting_source(source: &Value) -> bool {
    let raw = source
        .as_str()
        .or_else(|| source["repo"].as_str())
        .unwrap_or_default();
    let trimmed = raw
        .split('@')
        .next()
        .unwrap_or(raw)
        .trim_end_matches(".git");
    raw == "@quartz-community/syntax-highlighting"
        || raw.starts_with("@quartz-community/syntax-highlighting@")
        || trimmed.ends_with("quartz-community/syntax-highlighting")
}

impl SyntaxHighlightConfig {
    /// Extracts syntax-highlighting theme and behavior options from `glint.config.yaml`.
    pub fn from_config(config: &Value) -> Self {
        let mut out = Self {
            keep_background: false,
            ..Self::default()
        };
        let Some(entry) = config["plugins"].as_array().and_then(|arr| {
            arr.iter()
                .find(|p| is_syntax_highlighting_source(&p["source"]))
        }) else {
            out.enabled = false;
            return out;
        };
        if entry["enabled"].as_bool() == Some(false) {
            out.enabled = false;
            return out;
        }
        let opts = &entry["options"];
        if let Some(keep_bg) = opts["keepBackground"].as_bool() {
            out.keep_background = keep_bg;
        }
        if let Some(classify) = opts["tokenClassification"].as_bool() {
            out.token_classification = classify;
        }
        if let Some(single) = opts["theme"].as_str().filter(|s| !s.is_empty()) {
            out.light_theme = single.to_string();
            out.dark_theme = single.to_string();
        } else {
            if let Some(light) = opts["theme"]["light"].as_str().filter(|s| !s.is_empty()) {
                out.light_theme = light.to_string();
            }
            if let Some(dark) = opts["theme"]["dark"].as_str().filter(|s| !s.is_empty()) {
                out.dark_theme = dark.to_string();
            }
        }
        out
    }

    fn resolve_palettes(&self) -> (&'static ShikiThemePalette, &'static ShikiThemePalette) {
        let light = lookup_shiki_theme(&self.light_theme)
            .unwrap_or_else(|| lookup_shiki_theme("github-light").unwrap());
        let dark = lookup_shiki_theme(&self.dark_theme)
            .unwrap_or_else(|| lookup_shiki_theme("github-dark").unwrap());
        (light, dark)
    }

    fn theme_pair(&self) -> String {
        format!("{} {}", self.light_theme, self.dark_theme)
    }

    fn theme_style_attr(&self, light: &ShikiThemePalette, dark: &ShikiThemePalette) -> String {
        if !self.keep_background {
            return String::new();
        }
        let [fg_light, bg_light] = textmate::defaults(light.name).expect("bundled light theme");
        let [fg_dark, bg_dark] = textmate::defaults(dark.name).expect("bundled dark theme");
        format!(
            r#" style="--shiki-light:{fg_light};--shiki-dark:{fg_dark};--shiki-light-bg:{bg_light};--shiki-dark-bg:{bg_dark};""#
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    Operator,
    Function,
    Tag,
    String,
    Regexp,
    Comment,
    Value,
    Property,
    Important,
    Punctuation,
    Normal,
    TypeName,
    Field,
    Link,
    JsonKey,
    Builtin,
    ImportName,
    Attribute,
    TemplateDelimiter,
    Member,
}

impl TokenKind {
    fn index_and_scope(self) -> (usize, &'static str) {
        match self {
            Self::Keyword => (0, "keyword.control"),
            Self::Operator => (1, "keyword.operator"),
            Self::Function => (2, "entity.name.function"),
            Self::Tag => (3, "entity.name.tag"),
            Self::String => (4, "string"),
            Self::Regexp => (5, "string.regexp"),
            Self::Comment => (6, "comment"),
            Self::Value => (7, "constant.numeric"),
            Self::Property => (8, "support.type"),
            Self::Important => (9, "variable.parameter"),
            Self::Punctuation => (10, "punctuation"),
            Self::Normal => (11, "variable"),
            // Color and CSS classification are independent in Shiki.
            Self::TypeName => (2, "entity.name.type"),
            Self::Field => (9, "variable.other.readwrite"),
            Self::Link => (11, "markup"),
            Self::JsonKey => (7, "punctuation"),
            Self::Builtin => (7, "support.function"),
            Self::ImportName => (11, "keyword.control"),
            Self::Attribute => (2, "variable.parameter"),
            Self::TemplateDelimiter => (4, "keyword.control"),
            Self::Member => (7, "variable.other.readwrite"),
        }
    }

    pub fn token_type(self) -> &'static str {
        let (_, scope) = self.index_and_scope();
        let req =
            json!(["classify", {"token": {"explanation": [{"scopes": [{"scopeName": scope}]}]}}]);
        if let Ok(out) = syntax_crate(req.to_string())
            && let Ok(serde_json::Value::String(kind)) = serde_json::from_str(&out)
        {
            return match kind.as_str() {
                "keyword" => "keyword",
                "operator" => "operator",
                "function" => "function",
                "tag" => "tag",
                "string" => "string",
                "regexp" => "regexp",
                "comment" => "comment",
                "value" => "value",
                "property" => "property",
                "important" => "important",
                "punctuation" => "punctuation",
                _ => "normal",
            };
        }
        "normal"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenSpan {
    pub text: String,
    pub kind: TokenKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeMeta {
    pub lang: String,
    pub title: Option<String>,
    pub caption: Option<String>,
    pub highlight_lines: HashSet<usize>,
    pub highlight_words: Vec<String>,
    pub line_numbers_start: Option<usize>,
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

pub fn parse_fence_meta(lang: &str, meta: &str) -> CodeMeta {
    let mut out = CodeMeta {
        lang: if lang.is_empty() {
            "plaintext".into()
        } else {
            lang.into()
        },
        ..Default::default()
    };

    let rest = meta.trim();
    let quoted = |key: &str| {
        rest.split_once(key)?
            .1
            .split_once('"')
            .map(|(v, _)| v.to_owned())
    };
    out.title = quoted("title=\"");
    out.caption = quoted("caption=\"");

    // Parse showLineNumbers and optional showLineNumbers{20}
    if let Some(idx) = rest.find("showLineNumbers") {
        let tail = &rest[idx + "showLineNumbers".len()..];
        if let Some(inner) = tail.strip_prefix('{')
            && let Some(end) = inner.find('}')
            && let Ok(start) = inner[..end].trim().parse::<usize>()
        {
            out.line_numbers_start = Some(start.max(1));
        } else {
            out.line_numbers_start = Some(1);
        }
    }

    // Parse `{1-3,6}` highlight ranges (excluding `showLineNumbers{N}`)
    let mut pos = 0;
    while let Some(rel) = rest[pos..].find('{') {
        let abs = pos + rel;
        let is_line_num = rest[..abs].ends_with("showLineNumbers");
        if let Some(end_rel) = rest[abs + 1..].find('}') {
            if !is_line_num {
                let inner = &rest[abs + 1..abs + 1 + end_rel];
                for part in inner.split(',') {
                    let part = part.trim();
                    if let Some((a, b)) = part.split_once('-') {
                        if let (Ok(s), Ok(e)) =
                            (a.trim().parse::<usize>(), b.trim().parse::<usize>())
                        {
                            for n in s..=e {
                                out.highlight_lines.insert(n);
                            }
                        }
                    } else if let Ok(n) = part.parse::<usize>() {
                        out.highlight_lines.insert(n);
                    }
                }
            }
            pos = abs + 1 + end_rel + 1;
        } else {
            break;
        }
    }

    // Parse `/word/` highlight patterns outside quotes
    let mut in_quotes = false;
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_quotes = !in_quotes;
            i += 1;
            continue;
        }
        if !in_quotes
            && bytes[i] == b'/'
            && let Some(end_rel) = rest[i + 1..].find('/')
        {
            let word = &rest[i + 1..i + 1 + end_rel];
            if !word.is_empty() {
                out.highlight_words.push(word.to_string());
            }
            i = i + 1 + end_rel + 1;
            continue;
        }
        i += 1;
    }

    out
}

pub fn parse_inline_lang(raw: &str) -> Option<(&str, &str)> {
    let idx = raw.rfind("{:")?;
    if !raw.ends_with('}') {
        return None;
    }
    let lang = raw[idx + 2..raw.len() - 1].trim();
    if lang.is_empty() || lang.contains(char::is_whitespace) {
        return None;
    }
    Some((&raw[..idx], lang))
}

fn lang_keywords(
    lang: &str,
) -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
) {
    match lang {
        "ts" | "tsx" | "typescript" | "mts" | "cts" | "js" | "jsx" | "javascript" | "mjs"
        | "cjs" => (
            &[
                "export",
                "import",
                "from",
                "default",
                "function",
                "const",
                "let",
                "var",
                "return",
                "if",
                "else",
                "for",
                "while",
                "switch",
                "case",
                "break",
                "continue",
                "new",
                "typeof",
                "instanceof",
                "async",
                "await",
                "type",
                "interface",
                "class",
                "extends",
                "implements",
                "declare",
                "module",
                "satisfies",
                "throw",
                "try",
                "catch",
                "finally",
                "as",
                "in",
                "of",
            ],
            &[
                "string", "number", "boolean", "unknown", "never", "void", "any", "Promise",
                "Array", "Record", "Map", "Set", "Partial",
            ],
            "//",
        ),
        "rs" | "rust" => (
            &[
                "pub", "fn", "let", "mut", "const", "struct", "enum", "impl", "trait", "for", "in",
                "while", "loop", "if", "else", "match", "return", "use", "mod", "crate", "self",
                "Self", "where", "as", "async", "await", "move",
            ],
            &[
                "String", "Vec", "Option", "Result", "Path", "PathBuf", "usize", "i64", "bool",
                "u8",
            ],
            "//",
        ),
        "yaml" | "yml" => (&[], &[], "#"),
        "py" | "python" | "nginx" | "apache" | "caddy" | "powershell" => (
            &[
                "if", "then", "else", "elif", "fi", "for", "do", "done", "case", "esac", "in",
                "function", "export", "local", "return", "def", "class", "import", "from", "as",
                "with", "try", "except", "server", "location", "listen",
            ],
            &["true", "false", "null", "True", "False", "None"],
            "#",
        ),
        "css" | "scss" => (
            &[
                "@layer", "@import", "@media", "@include", "@mixin", "@use", "@extend", "from",
                "to",
            ],
            &["px", "rem", "em", "vh", "vw", "var", "calc", "rgb", "rgba"],
            "//",
        ),
        _ => (&[], &["true", "false", "null"], "//"),
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_' || ch == '$'
}

fn quoted_len(s: &str, quote: char) -> usize {
    let mut escaped = false;
    for (i, ch) in s.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return i + ch.len_utf8();
        }
    }
    s.len()
}

// Markdown destinations may contain balanced parentheses and escaped delimiters.
fn markdown_link(s: &str) -> Option<(&str, &str, &str)> {
    let rest = s.strip_prefix('!').unwrap_or(s).strip_prefix('[')?;
    let (label, tail) = rest.split_once("](")?;
    let mut depth = 0usize;
    let mut escape = false;
    for (i, c) in tail.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '\\' => escape = true,
            '(' => depth += 1,
            ')' if depth == 0 => return Some((&s[..s.len() - rest.len()], label, &tail[..i])),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn shell_tokens(line: &str) -> Vec<TokenSpan> {
    let mut tokens = Vec::new();
    let mut rest = line;
    let mut command = true;
    while !rest.is_empty() {
        let word = rest.trim_start();
        let (n, kind) = if word.is_empty() || word.starts_with('#') {
            (
                word.len(),
                if word.is_empty() {
                    TokenKind::Normal
                } else {
                    TokenKind::Comment
                },
            )
        } else if word.starts_with([';', '|', '&', '<', '>']) {
            let n = if ["&&", "||", ">>", "<<"]
                .iter()
                .any(|op| word.starts_with(op))
            {
                2
            } else {
                1
            };
            command = !word.starts_with(['<', '>']);
            (
                n,
                if command {
                    TokenKind::Punctuation
                } else {
                    TokenKind::Operator
                },
            )
        } else {
            let mut end = 0;
            let mut quote = None;
            let mut escaped = false;
            for (i, c) in word.char_indices() {
                if escaped {
                    escaped = false;
                } else if c == '\\' && quote != Some('\'') {
                    escaped = true;
                } else if quote == Some(c) {
                    quote = None;
                } else if quote.is_none() {
                    if c.is_whitespace() || ";|&<>".contains(c) {
                        break;
                    }
                    if "'\"\x60".contains(c) {
                        quote = Some(c);
                    }
                }
                end = i + c.len_utf8();
            }
            let value = &word[..end];
            let kind = if command
                && value.split_once('=').is_some_and(|(k, _)| {
                    !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }) {
                TokenKind::Normal
            } else if command {
                command = false;
                match value {
                    "cd" | "echo" | "export" | "printf" | "exit" | "source" => TokenKind::Builtin,
                    "if" | "then" | "else" | "fi" | "for" | "do" | "done" | "while" => {
                        TokenKind::Keyword
                    }
                    _ => TokenKind::Function,
                }
            } else if value.starts_with('-') {
                TokenKind::Value
            } else {
                TokenKind::String
            };
            (end, kind)
        };
        let len = rest.len() - word.len() + n;
        tokens.push(TokenSpan {
            text: rest[..len].into(),
            kind,
        });
        rest = &rest[len..];
    }
    tokens
}

#[derive(Default)]
struct LexState {
    block_end: Option<&'static str>,
    scopes: Vec<Scope>,
    template: bool,
}

#[derive(PartialEq, Eq)]
enum Scope {
    Object,
    Type,
    Bindings,
    Import,
    Interpolation,
    JsxTag,
    JsxText,
}

impl LexState {
    // Interpolation pushes a scope so nested objects and templates resume correctly.
    fn template_chunk(&mut self, rest: &str) -> usize {
        let offset = usize::from(!self.template);
        self.template = true;
        let mut escaped = false;
        let mut end = rest.len();
        for (j, c) in rest.char_indices().skip(offset) {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
            } else if c == '`' {
                self.template = false;
                end = j + 1;
                break;
            } else if rest[j..].starts_with("${") {
                self.template = false;
                self.scopes.push(Scope::Interpolation);
                end = j + 2;
                break;
            }
        }
        end
    }
}

// shortcut: resolve parameter lists on one line until a full JS grammar is available.
fn js_parameter(before: &str, after: &str) -> bool {
    let Some((prefix, tail)) = before.rsplit_once('(') else {
        return false;
    };
    if tail.contains(')')
        || tail.contains("typeof ")
        || matches!(
            prefix.split_whitespace().next_back(),
            Some("for" | "if" | "switch" | "while")
        )
    {
        return false;
    }
    let Some((args, suffix)) = after.split_once(')') else {
        return false;
    };
    let suffix = suffix.trim_start();
    !args.contains('(')
        && (suffix.starts_with(['{', ':'])
            || suffix.starts_with("=>")
            || before.contains("function "))
}

pub fn tokenize_line(line: &str, lang: &str) -> Vec<TokenSpan> {
    tokenize(line, lang, &mut LexState::default())
}

fn tokenize(line: &str, lang: &str, state: &mut LexState) -> Vec<TokenSpan> {
    let lower_lang = lang.to_ascii_lowercase();
    if matches!(lower_lang.as_str(), "plaintext" | "text" | "txt") {
        return if line.is_empty() {
            Vec::new()
        } else {
            vec![TokenSpan {
                text: line.to_string(),
                kind: TokenKind::Normal,
            }]
        };
    }

    let lang = lower_lang.as_str();
    if matches!(lang, "sh" | "bash" | "shell" | "zsh" | "shellscript") {
        return shell_tokens(line);
    }
    let ts = matches!(lang, "ts" | "tsx" | "typescript" | "mts" | "cts");
    let js = ts || matches!(lang, "js" | "jsx" | "javascript" | "cjs" | "mjs");
    let jsx = matches!(lang, "tsx" | "jsx");
    let start = line.trim_start();
    let imports = js
        && (start.starts_with("import ")
            || start.starts_with("export {")
            || start.starts_with("export type {")
            || state.scopes.last() == Some(&Scope::Import));
    let yaml = matches!(lang, "yaml" | "yml");
    let md = matches!(lang, "md" | "markdown");
    let (keywords, types, line_comment) = lang_keywords(&lower_lang);
    let mut tokens: Vec<TokenSpan> = Vec::new();
    let mut i = 0;

    let push_tok = |tokens: &mut Vec<TokenSpan>, text: &str, kind: TokenKind| {
        if text.is_empty() {
            return;
        }
        if let Some(last) = tokens.last_mut()
            && last.text.trim().is_empty()
        {
            last.kind = kind;
            last.text.push_str(text);
        } else if let Some(last) = tokens.last_mut()
            && last.kind == kind
            && !text.trim().is_empty()
        {
            last.text.push_str(text);
        } else {
            tokens.push(TokenSpan {
                text: text.to_string(),
                kind,
            });
        }
    };

    while i < line.len() {
        let rest = &line[i..];

        if let Some(end) = state.block_end {
            let Some(pos) = rest.find(end) else {
                push_tok(&mut tokens, rest, TokenKind::Comment);
                break;
            };
            i += pos + end.len();
            push_tok(&mut tokens, &rest[..pos + end.len()], TokenKind::Comment);
            state.block_end = None;
            continue;
        }
        if js && (state.template || rest.starts_with('`')) {
            let end = state.template_chunk(rest);
            push_tok(&mut tokens, &rest[..end], TokenKind::String);
            i += end;
            continue;
        }
        if jsx && state.scopes.last() == Some(&Scope::JsxText) && !rest.starts_with(['<', '{']) {
            let end = rest.find(['<', '{']).unwrap_or(rest.len());
            push_tok(&mut tokens, &rest[..end], TokenKind::Punctuation);
            i += end;
            continue;
        }
        if md
            && rest.starts_with(['!', '['])
            && let Some((start, label, url)) = markdown_link(rest)
        {
            push_tok(&mut tokens, start, TokenKind::Punctuation);
            push_tok(&mut tokens, label, TokenKind::String);
            push_tok(&mut tokens, "](", TokenKind::Punctuation);
            push_tok(&mut tokens, url, TokenKind::Link);
            push_tok(&mut tokens, ")", TokenKind::Punctuation);
            i += start.len() + label.len() + url.len() + 3;
            continue;
        }
        if !md && !line_comment.is_empty() && rest.starts_with(line_comment) {
            push_tok(&mut tokens, rest, TokenKind::Comment);
            break;
        }
        if !yaml && (rest.starts_with("<!--") || (!md && rest.starts_with("/*"))) {
            state.block_end = Some(if rest.starts_with("<!--") {
                "-->"
            } else {
                "*/"
            });
            continue;
        }

        let ch = rest.chars().next().unwrap_or(' ');

        if ch.is_whitespace() {
            let ws_len = rest
                .char_indices()
                .find(|(_, c)| !c.is_whitespace())
                .map_or(rest.len(), |(idx, _)| idx);
            push_tok(&mut tokens, &rest[..ws_len], TokenKind::Normal);
            i += ws_len;
            continue;
        }

        // JS/TS regex literals `/pattern/flags` following delimiter/operator/start
        if ch == '/'
            && js
            && !rest.starts_with("//")
            && !rest.starts_with("/*")
            && tokens
                .iter()
                .rev()
                .find(|t| !t.text.trim().is_empty())
                .is_none_or(|t| {
                    t.kind == TokenKind::Operator
                        || t.text.trim().ends_with(['(', '[', '{', ',', ';'])
                        || matches!(t.text.trim(), "return" | "throw" | "=>")
                })
        {
            let mut end = 1;
            let mut escaped = false;
            let mut closed = false;
            for (off, c) in rest[1..].char_indices() {
                if escaped {
                    escaped = false;
                    continue;
                }
                if c == '\\' {
                    escaped = true;
                    continue;
                }
                if c == '/' {
                    end = 1 + off + 1;
                    closed = true;
                    break;
                }
            }
            if closed {
                while rest[end..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                {
                    end += 1;
                }
                push_tok(&mut tokens, &rest[..end], TokenKind::Regexp);
                i += end;
                continue;
            }
        }

        // Quoted string literals
        if matches!(ch, '"' | '\'' | '`') {
            let end = quoted_len(rest, ch);
            let kind = if rest[end..].trim_start().starts_with(':') {
                match lang {
                    "json" | "jsonc" => TokenKind::JsonKey,
                    "yaml" | "yml" => TokenKind::Tag,
                    _ => TokenKind::String,
                }
            } else {
                TokenKind::String
            };
            push_tok(&mut tokens, &rest[..end], kind);
            i += end;
            continue;
        }

        if md {
            push_tok(&mut tokens, &rest[..ch.len_utf8()], TokenKind::Normal);
            i += ch.len_utf8();
            continue;
        }
        if yaml {
            if "[]{},:".contains(ch) || (ch == '-' && rest[1..].starts_with(char::is_whitespace)) {
                push_tok(&mut tokens, &rest[..1], TokenKind::Punctuation);
                i += 1;
                continue;
            }
            let end = rest
                .char_indices()
                .find(|(j, c)| {
                    c.is_whitespace()
                        || "[]{},\"'".contains(*c)
                        || (*c == ':'
                            && (rest[*j + 1..].is_empty()
                                || rest[*j + 1..].starts_with(char::is_whitespace)))
                })
                .map_or(rest.len(), |(j, _)| j);
            let word = &rest[..end];
            let kind = if rest[end..].starts_with(':') {
                TokenKind::Tag
            } else if matches!(word, "true" | "false" | "null" | "~") || word.parse::<f64>().is_ok()
            {
                TokenKind::Value
            } else if matches!(word, "|" | ">") {
                TokenKind::Keyword
            } else {
                TokenKind::String
            };
            push_tok(&mut tokens, word, kind);
            i += end;
            continue;
        }
        let before = line[..i].trim_end();
        if js && ch == '{' {
            let scope = if imports {
                Scope::Import
            } else if matches!(before.split_whitespace().next_back(), Some("const" | "let")) {
                Scope::Bindings
            } else if ts
                && (start.starts_with("interface ")
                    || start.starts_with("export interface ")
                    || start.starts_with("class ")
                    || start.starts_with("type ")
                    || start.starts_with("export type ")
                    || before.ends_with(" as")
                    || before.ends_with(':') && state.scopes.last() == Some(&Scope::Type))
            {
                Scope::Type
            } else {
                Scope::Object
            };
            state.scopes.push(scope);
        }
        if js && ch == '}' && state.scopes.pop() == Some(Scope::Interpolation) {
            state.template = true;
            push_tok(&mut tokens, "}", TokenKind::TemplateDelimiter);
            i += 1;
            continue;
        }
        if jsx
            && ch == '<'
            && (before.is_empty()
                || before.ends_with(['(', '=', '>', '{', '[', ',', ':', '?'])
                || before.ends_with("return")
                || state.scopes.last() == Some(&Scope::JsxText))
        {
            let closing = rest.starts_with("</");
            let off = if closing { 2 } else { 1 };
            let name = rest[off..]
                .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '.' | '$'))
                .next()
                .unwrap_or_default();
            if (!name.is_empty() || rest[off..].starts_with('>'))
                && !rest[off + name.len()..].starts_with(',')
                && !rest[off + name.len()..].starts_with(">(")
                && !rest[off + name.len()..].starts_with(" extends ")
            {
                if closing {
                    state.scopes.pop();
                } else {
                    state.scopes.push(Scope::JsxTag);
                }
                push_tok(&mut tokens, &rest[..off], TokenKind::Punctuation);
                push_tok(
                    &mut tokens,
                    name,
                    if name.starts_with(char::is_uppercase) {
                        TokenKind::Property
                    } else {
                        TokenKind::Tag
                    },
                );
                i += off + name.len();
                if closing && line[i..].starts_with('>') {
                    push_tok(&mut tokens, ">", TokenKind::Punctuation);
                    i += 1;
                }
                continue;
            }
        }
        if jsx
            && state.scopes.last() == Some(&Scope::JsxTag)
            && (ch == '>' || rest.starts_with("/>"))
        {
            state.scopes.pop();
            if ch == '>' {
                state.scopes.push(Scope::JsxText);
            }
            let len = if ch == '>' { 1 } else { 2 };
            push_tok(&mut tokens, &rest[..len], TokenKind::Punctuation);
            i += len;
            continue;
        }
        if js
            && ch == ':'
            && !before.contains('?')
            && state.scopes.last() == Some(&Scope::Object)
            && !before.ends_with(')')
            && !before.ends_with('}')
            && !before.contains("const ")
            && !before
                .rsplit_once('(')
                .is_some_and(|(_, tail)| !tail.contains([')', '{']))
        {
            push_tok(&mut tokens, ":", TokenKind::Punctuation);
            i += 1;
            continue;
        }
        if js && rest.starts_with("...") {
            push_tok(&mut tokens, "...", TokenKind::Operator);
            i += 3;
            continue;
        }
        if js && rest.starts_with("?.") {
            push_tok(&mut tokens, "?.", TokenKind::Normal);
            i += 2;
            continue;
        }
        if js && ch == '?' && !rest.starts_with("?:") {
            push_tok(&mut tokens, "?", TokenKind::Operator);
            i += 1;
            continue;
        }
        if imports && ch == '*' {
            push_tok(&mut tokens, "*", TokenKind::Value);
            i += 1;
            continue;
        }
        if js && rest.starts_with("=>") {
            push_tok(&mut tokens, "=>", TokenKind::Keyword);
            i += 2;
            continue;
        }
        if ts && rest.starts_with("?:") {
            push_tok(&mut tokens, "?:", TokenKind::Operator);
            i += 2;
            continue;
        }
        if ts
            && matches!(ch, '<' | '>')
            && !rest.starts_with("<=")
            && !rest.starts_with(">=")
            && i > 0
            && !line[..i].ends_with(char::is_whitespace)
        {
            push_tok(&mut tokens, &rest[..1], TokenKind::Punctuation);
            i += 1;
            continue;
        }

        // Numeric literals
        if ch.is_ascii_digit() {
            let mut end = 0;
            for (off, c) in rest.char_indices() {
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                    end = off + c.len_utf8();
                } else {
                    break;
                }
            }
            push_tok(&mut tokens, &rest[..end], TokenKind::Value);
            i += end;
            continue;
        }

        // CSS selectors/at-rules or HTML tags
        if ch == '<' && matches!(lower_lang.as_str(), "html" | "xml") {
            let after = &rest[1..];
            if let Some(tag_len) = after
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .filter(|&n| n > 0)
            {
                push_tok(&mut tokens, "<", TokenKind::Punctuation);
                push_tok(&mut tokens, &after[..tag_len], TokenKind::Tag);
                i += 1 + tag_len;
                continue;
            }
        }

        // Identifiers / keywords / YAML keys / function calls
        if is_ident_start(ch) || (ch == '@' && matches!(lower_lang.as_str(), "css" | "scss")) {
            let mut end = ch.len_utf8();
            for (off, c) in rest[end..].char_indices() {
                let allow_dash = matches!(lang, "css" | "scss");
                if c.is_ascii_alphanumeric() || c == '_' || c == '$' || (allow_dash && c == '-') {
                    end = ch.len_utf8() + off + c.len_utf8();
                } else {
                    break;
                }
            }
            let word = &rest[..end];
            let after = rest[end..].trim_start();
            let param = js && js_parameter(before, after);
            let typed = js
                && before.ends_with(':')
                && (before.contains("const ")
                    || before.contains("let ")
                    || before.ends_with("):")
                    || param
                    || before.contains("=> {")
                    || state.scopes.last() == Some(&Scope::Type));
            let kind = if imports
                && !matches!(
                    word,
                    "export" | "import" | "type" | "from" | "as" | "default"
                ) {
                TokenKind::ImportName
            } else if jsx && state.scopes.last() == Some(&Scope::JsxTag) {
                TokenKind::Attribute
            } else if js && (matches!(before.split_whitespace().next_back(), Some("const" | "let")))
            {
                let rhs = after
                    .split_once('=')
                    .map(|(_, s)| s.trim_start())
                    .unwrap_or_default();
                if rhs.starts_with("function")
                    || rhs.starts_with("({")
                    || rhs == "async ("
                    || rhs.split_once("=>").is_some_and(|(args, _)| {
                        args.starts_with('(') || !args.contains('(') || args.starts_with("async ")
                    })
                {
                    TokenKind::Function
                } else if before.ends_with("const") {
                    TokenKind::Value
                } else {
                    TokenKind::Normal
                }
            } else if js
                && (state.scopes.last() == Some(&Scope::Bindings)
                    || before
                        .rsplit_once("const [")
                        .is_some_and(|(_, tail)| !tail.contains(']')))
            {
                TokenKind::Value
            } else if js
                && param
                && !before.ends_with(['<', '|', '&'])
                && !before.ends_with("...")
                && !after.starts_with(':')
                && (!before.ends_with(':')
                    || before
                        .rsplit_once('{')
                        .is_some_and(|(_, tail)| !tail.contains('}')))
                && !keywords.contains(&word)
                && !types.contains(&word)
                && !before.ends_with('.')
            {
                TokenKind::Important
            } else if js && (after.starts_with(':') || after.starts_with("?:")) {
                let annotation = after
                    .trim_start_matches('?')
                    .trim_start_matches(':')
                    .trim_start();
                if (annotation.starts_with('(') || annotation.starts_with("async ("))
                    && (annotation.contains("=>") || annotation == "({")
                {
                    TokenKind::Function
                } else if before
                    .rfind(['(', ')', '{'])
                    .is_some_and(|j| before.as_bytes()[j] == b'(')
                {
                    TokenKind::Important
                } else if state.scopes.last() == Some(&Scope::Type) || after.starts_with("?:") {
                    TokenKind::Field
                } else {
                    TokenKind::Punctuation
                }
            } else if js
                && (after.starts_with("?(")
                    || after.starts_with('<') && after.contains(">(")
                    || after.starts_with('(') && (!keywords.contains(&word) || word == "import"))
            {
                TokenKind::Function
            } else if js && word == "undefined" && (before.ends_with('|') || before.ends_with('<'))
            {
                TokenKind::Property
            } else if js
                && !typed
                && word.len() > 1
                && word
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c == b'_' || c.is_ascii_digit())
            {
                TokenKind::Value
            } else if js && before.ends_with('.') && word == "length" {
                TokenKind::Member
            } else if js
                && ch.is_uppercase()
                && !typed
                && !after.starts_with('<')
                && (before.ends_with("return")
                    || before.ends_with([':', '[']) && state.scopes.last() == Some(&Scope::Object)
                    || after.starts_with('.')
                    || before.ends_with("..."))
            {
                TokenKind::Normal
            } else if ts
                && matches!(
                    word,
                    "object" | "unknown" | "never" | "symbol" | "bigint" | "readonly"
                )
            {
                TokenKind::Property
            } else if ts && ch.is_uppercase() && !after.starts_with(['(', '.']) {
                TokenKind::TypeName
            } else if keywords.contains(&word) {
                TokenKind::Keyword
            } else if matches!(word, "true" | "false" | "null" | "undefined" | "NaN") {
                TokenKind::Value
            } else if types.contains(&word) {
                TokenKind::Property
            } else if after.starts_with('(') {
                TokenKind::Function
            } else {
                TokenKind::Normal
            };
            push_tok(&mut tokens, word, kind);
            i += end;
            continue;
        }

        // Operators vs structural punctuation
        if ch == ':' && matches!(lang, "json" | "jsonc") {
            push_tok(&mut tokens, ":", TokenKind::Punctuation);
        } else if matches!(
            ch,
            '=' | '+' | '-' | '*' | '/' | '%' | '!' | '&' | '|' | '<' | '>' | ':'
        ) {
            push_tok(&mut tokens, &rest[..ch.len_utf8()], TokenKind::Operator);
        } else if matches!(ch, '(' | ')' | '{' | '}' | '[' | ']' | ',' | ';' | '.') {
            push_tok(&mut tokens, &rest[..ch.len_utf8()], TokenKind::Punctuation);
        } else {
            push_tok(&mut tokens, &rest[..ch.len_utf8()], TokenKind::Normal);
        }
        i += ch.len_utf8();
    }

    if js {
        // Shiki assigns the first scope to adjacent foreground-colored text.
        let mut run = None;
        for token in &mut tokens {
            if matches!(
                token.kind,
                TokenKind::Normal | TokenKind::Punctuation | TokenKind::ImportName
            ) {
                if imports {
                    token.kind = TokenKind::ImportName;
                } else if let Some(first) = run {
                    token.kind = first;
                }
                run = Some(token.kind);
            } else {
                run = None;
            }
        }
    }
    tokens
}

fn render_token_span(
    tok: &TokenSpan,
    words: &[String],
    light_pal: &ShikiThemePalette,
    dark_pal: &ShikiThemePalette,
    classify: bool,
    out: &mut String,
) {
    let (idx, _) = tok.kind.index_and_scope();
    let light = light_pal.tokens[idx];
    let dark = dark_pal.tokens[idx];
    let style = if tok.kind == TokenKind::Link {
        format!(
            "--shiki-light:{light};--shiki-light-text-decoration:underline;--shiki-dark:{dark};--shiki-dark-text-decoration:underline"
        )
    } else {
        format!("--shiki-light:{light};--shiki-dark:{dark}")
    };
    let ttype_attr = if classify {
        format!(r#" data-token-type="{}""#, tok.kind.token_type())
    } else {
        String::new()
    };
    render_span(&tok.text, &style, &ttype_attr, words, out);
}

fn render_span(text: &str, style: &str, ttype_attr: &str, words: &[String], out: &mut String) {
    if words.is_empty() {
        let _ = write!(
            out,
            r#"<span style="{style}"{ttype_attr}>{}</span>"#,
            html_escape(text)
        );
        return;
    }

    let mut pos = 0usize;
    while pos < text.len() {
        let next_hit = words
            .iter()
            .filter(|w| !w.is_empty())
            .filter_map(|w| text[pos..].find(w.as_str()).map(|rel| (pos + rel, w)))
            .min_by_key(|(idx, _)| *idx);
        let Some((hit_idx, word)) = next_hit else {
            let _ = write!(
                out,
                r#"<span style="{style}"{ttype_attr}>{}</span>"#,
                html_escape(&text[pos..])
            );
            break;
        };
        if hit_idx > pos {
            let _ = write!(
                out,
                r#"<span style="{style}"{ttype_attr}>{}</span>"#,
                html_escape(&text[pos..hit_idx])
            );
        }
        let _ = write!(
            out,
            r#"<mark{ttype_attr} data-highlighted-chars=""><span style="{style}">{}</span></mark>"#,
            html_escape(word)
        );
        pos = hit_idx + word.len();
    }
}

pub fn render_code_block_html(code: &str, lang: &str, meta: &str, keep_background: bool) -> String {
    render_code_block_html_with_options(
        code,
        lang,
        meta,
        &SyntaxHighlightConfig {
            keep_background,
            ..SyntaxHighlightConfig::default()
        },
    )
}

/// Renders a fenced code block using the configured Shiki light/dark theme palettes.
pub fn render_code_block_html_with_options(
    code: &str,
    lang: &str,
    meta: &str,
    cfg: &SyntaxHighlightConfig,
) -> String {
    // A trailing `\r` changes tokens and makes the TextMate result unusable.
    let code = &code.replace("\r\n", "\n");
    let parsed = parse_fence_meta(lang, meta);
    let (light_pal, dark_pal) = cfg.resolve_palettes();
    let pre_style = cfg.theme_style_attr(light_pal, dark_pal);
    let theme_pair = html_escape(&cfg.theme_pair());

    let lines: Vec<&str> = code.split('\n').collect();
    let mut code_attrs = String::new();
    if let Some(start) = parsed.line_numbers_start {
        let max_line = start.saturating_add(lines.len().saturating_sub(1));
        let max_digits = max_line.to_string().len();
        code_attrs.push_str(r#" data-line-numbers="""#);
        if start != 1 {
            let _ = write!(
                code_attrs,
                r#" style="counter-set: line {};display: grid;""#,
                start.saturating_sub(1)
            );
        }
        let _ = write!(
            code_attrs,
            r#" data-language="{}" data-theme="{theme_pair}" data-line-numbers-max-digits="{max_digits}""#,
            html_escape(&parsed.lang)
        );
    } else {
        let _ = write!(
            code_attrs,
            r#" data-language="{}" data-theme="{theme_pair}""#,
            html_escape(&parsed.lang)
        );
    }

    let mut out = String::with_capacity(code.len() * 4 + 256);
    out.push_str("<figure data-rehype-pretty-code-figure=\"\">");
    if let Some(title) = &parsed.title {
        let tag = if parsed.caption.is_some() {
            "div"
        } else {
            "figcaption"
        };
        let _ = write!(
            out,
            r#"<{tag} data-rehype-pretty-code-title="" data-language="{}" data-theme="{theme_pair}">{}</{tag}>"#,
            html_escape(&parsed.lang),
            html_escape(title)
        );
    }
    let _ = write!(
        out,
        r#"<pre{pre_style} tabindex="0" data-language="{}" data-theme="{theme_pair}"><code{code_attrs}>"#,
        html_escape(&parsed.lang)
    );

    let highlighted = textmate::highlight(code, &parsed.lang, light_pal.name, dark_pal.name);
    let mut state = LexState::default();
    for (idx, line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        out.push_str("<span data-line=\"\"");
        if parsed.highlight_lines.contains(&line_no) {
            out.push_str(" data-highlighted-line=\"\"");
        }
        out.push('>');
        if line.is_empty() {
            out.push(' ');
        } else if let Some(result) = &highlighted {
            textmate::render_line(
                result,
                idx,
                &parsed.highlight_words,
                cfg.token_classification,
                &mut out,
            );
        } else if !textmate::known(&parsed.lang) && parsed.highlight_words.is_empty() {
            let _ = write!(out, "<span>{}</span>", html_escape(line));
        } else {
            for tok in tokenize(line, &parsed.lang, &mut state) {
                render_token_span(
                    &tok,
                    &parsed.highlight_words,
                    light_pal,
                    dark_pal,
                    cfg.token_classification,
                    &mut out,
                );
            }
        }
        out.push_str("</span>");
        if idx + 1 < lines.len() {
            out.push('\n');
        }
    }

    out.push_str("</code></pre>");
    if let Some(caption) = parsed.caption {
        let _ = write!(
            out,
            r#"<figcaption data-rehype-pretty-code-caption="" data-language="{}" data-theme="{theme_pair}">{}</figcaption>"#,
            html_escape(&parsed.lang),
            html_escape(&caption)
        );
    }
    out.push_str("</figure>");
    out
}

pub fn render_inline_code_html(raw: &str, keep_background: bool) -> String {
    render_inline_code_html_with_options(
        raw,
        &SyntaxHighlightConfig {
            keep_background,
            ..SyntaxHighlightConfig::default()
        },
    )
}

/// Renders inline syntax-highlighted code (`code{:lang}`) using the configured Shiki palettes.
pub fn render_inline_code_html_with_options(raw: &str, cfg: &SyntaxHighlightConfig) -> String {
    let Some((code, lang)) = parse_inline_lang(raw) else {
        return format!("<code>{}</code>", html_escape(raw));
    };
    let (light_pal, dark_pal) = cfg.resolve_palettes();
    let style = cfg.theme_style_attr(light_pal, dark_pal);
    let theme_pair = html_escape(&cfg.theme_pair());
    let mut out = String::with_capacity(code.len() * 3 + 128);
    let _ = write!(
        out,
        r#"<span data-rehype-pretty-code-figure=""><code data-language="{}" data-theme="{theme_pair}"{style}><span data-line="">"#,
        html_escape(lang)
    );
    if let Some(result) = textmate::highlight(code, lang, light_pal.name, dark_pal.name) {
        for idx in 0..result.lines.len() {
            if idx != 0 {
                out.push('\n');
            }
            textmate::render_line(&result, idx, &[], cfg.token_classification, &mut out);
        }
    } else if !textmate::known(lang) {
        out.push_str(&html_escape(code));
    } else {
        for tok in tokenize_line(code, lang) {
            render_token_span(
                &tok,
                &[],
                light_pal,
                dark_pal,
                cfg.token_classification,
                &mut out,
            );
        }
    }
    out.push_str("</span></code></span>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn javascript_contexts_preserve_text_and_scopes() {
        use TokenKind::*;
        let mut state = LexState::default();
        for (lang, line, expected) in [
            (
                "tsx",
                "const View: Renderer = ({ items }) => (",
                vec![
                    ("View", Function),
                    ("Renderer", TypeName),
                    ("items", Important),
                ],
            ),
            ("tsx", "<section", vec![("section", Tag)]),
            (
                "tsx",
                " style={{ color: palette.primary }}>",
                vec![("style", Attribute), ("color:", Punctuation)],
            ),
            (
                "tsx",
                "{items.map((item) => item.name)}</section>",
                vec![("map", Function), ("item", Important), ("section", Tag)],
            ),
            ("tsx", ")", vec![]),
            (
                "tsx",
                "const el = query<Element>(root)",
                vec![("query", Function), ("Element", TypeName)],
            ),
            (
                "ts",
                "interface Box { label: string }",
                vec![("label", Field), ("string", Property)],
            ),
            ("js", "if (ready) {", vec![("ready", Punctuation)]),
            ("js", "  const [name] = values", vec![("name", Value)]),
            ("js", "}", vec![]),
            (
                "jsx",
                "<input disabled />",
                vec![("input", Tag), ("disabled", Attribute)],
            ),
        ] {
            let spans = tokenize(line, lang, &mut state);
            assert_eq!(
                spans
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<std::string::String>(),
                line
            );
            for (word, kind) in expected {
                assert!(
                    spans
                        .iter()
                        .any(|s| s.text.trim() == word && s.kind == kind),
                    "{word}: {spans:?}"
                );
            }
        }
        assert!(state.scopes.is_empty());
    }

    #[test]
    fn multiline_nested_templates_resume_after_interpolation() {
        let code = "const label = `start\n${format({ text: `inner ${value}` })} end`";
        let html = render_code_block_html(code, "js", "{2}", false);
        assert!(html.contains(r#"data-token-type="function">format</span>"#));
        assert!(html.contains(r#"data-token-type="keyword">} end`</span>"#));
        let mut state = LexState::default();
        let fallback = code
            .lines()
            .flat_map(|line| tokenize(line, "js", &mut state))
            .last()
            .unwrap();
        assert_eq!(fallback.kind, TokenKind::String);
        assert_eq!(fallback.text, " end`");
        assert!(html.contains("data-highlighted-line"));
    }

    #[test]
    fn shiki_language_boundaries_and_colors() {
        for (lang, code) in [
            (
                "shell",
                r#"npx tool add owner/repo#branch --yes "two words" # note"#,
            ),
            ("md", "![](https://example.org/a(b)?x=1&y=2)"),
            ("yaml", "  source: https://example.org/α#ref # note"),
            ("typescript", "type Callback = (a: Node) => string"),
            ("json", r#"{"key": "value"}"#),
        ] {
            let tokens = tokenize_line(code, lang);
            assert_eq!(
                tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<std::string::String>(),
                code
            );
            let kinds = tokens.iter().map(|t| t.kind).collect::<Vec<_>>();
            use TokenKind::*;
            match lang {
                "shell" => assert_eq!(
                    kinds,
                    [Function, String, String, String, Value, String, Comment]
                ),
                "md" => assert_eq!(kinds, [Punctuation, Link, Punctuation]),
                "yaml" => assert_eq!(kinds, [Tag, Punctuation, String, Comment]),
                "typescript" => assert_eq!(
                    kinds,
                    [
                        Keyword,
                        TypeName,
                        Operator,
                        Punctuation,
                        Important,
                        Operator,
                        TypeName,
                        Punctuation,
                        Keyword,
                        Property
                    ]
                ),
                "json" => assert_eq!(
                    kinds,
                    [Punctuation, JsonKey, Punctuation, String, Punctuation]
                ),
                _ => unreachable!(),
            }
        }
        let html = render_code_block_html("![](https://a/x&y)", "markdown", "", false);
        assert!(html.contains("--shiki-dark-text-decoration:underline"));
        assert!(html.contains(r#"data-token-type="normal">https://a/x&amp;y</span>"#));
        let html = render_code_block_html("type Example = string", "ts", "", false);
        assert!(html.contains(
            r#"--shiki-light:#6F42C1;--shiki-dark:#B392F0" data-token-type="property"> Example"#
        ));
    }

    #[test]
    fn comments_and_line_highlights_preserve_css_hooks() {
        let code = "/* start\nconst ignored = true\n*/ const name = '/* literal */'\n// last";
        let html = render_code_block_html(code, "javascript", "{2-3} showLineNumbers{20}", false);
        assert_eq!(html.matches("data-highlighted-line").count(), 2);
        assert_eq!(html.matches(r#"data-token-type="comment""#).count(), 4);
        assert_eq!(html.matches(r#"data-token-type="keyword""#).count(), 1);
        assert_eq!(html.matches(r#"data-token-type="string""#).count(), 1);
        let cfg = SyntaxHighlightConfig {
            token_classification: false,
            ..Default::default()
        };
        let html = render_code_block_html_with_options(code, "js", "{1}", &cfg);
        assert!(!html.contains("data-token-type"));
        assert!(html.contains("data-highlighted-line") && html.contains("--shiki-dark:"));
    }

    #[test]
    fn crlf_code_renders_like_lf_code() {
        let code = "let a = 1;\n// note\nlet b;\n";
        let lf = render_code_block_html(code, "js", "{1} showLineNumbers", true);
        let crlf = render_code_block_html(
            &code.replace('\n', "\r\n"),
            "js",
            "{1} showLineNumbers",
            true,
        );
        assert_eq!(lf, crlf);
    }

    #[test]
    fn unstyled_plain_text_preserves_escaping_and_blank_lines() {
        let html = render_code_block_html("a<&\n\nb", "txt", "", true);
        assert!(html.contains("<span>a&lt;&amp;</span>"));
        assert!(!html.contains("data-token-type"));
        assert!(html.contains(r#"<span data-line=""> </span>"#));
    }

    #[test]
    fn renders_official_syntax_highlighting_docs_features_in_pure_rust() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/site/content/features/syntax highlighting.md");
        let md = std::fs::read_to_string(doc).unwrap();
        assert!(md.contains("title=\"src/example.ts\""));

        let ts_html = render_code_block_html(
            "export function trimPathSuffix(fp: string): string {\n  return fp\n}\n",
            "ts",
            r#"title="src/example.ts" {2} showLineNumbers{20}"#,
            true,
        );
        assert!(ts_html.contains("data-rehype-pretty-code-figure="));
        assert!(ts_html.contains("data-rehype-pretty-code-title="));
        assert!(ts_html.contains("src/example.ts</figcaption>"));
        assert!(ts_html.contains("counter-set: line 19;display: grid;"));
        assert!(ts_html.contains(r#"data-line-numbers-max-digits="2""#));
        assert!(ts_html.contains("data-highlighted-line="));
        assert!(ts_html.contains(r#"data-token-type="keyword""#));
        assert!(ts_html.contains(r#"data-token-type="function""#));
        assert!(ts_html.contains("--shiki-light:#D73A49;--shiki-dark:#F97583"));

        let word_html = render_code_block_html(
            "const [age, setAge] = useState(50)",
            "js",
            "/useState/",
            true,
        );
        assert!(word_html.contains(r#"data-highlighted-chars="""#));
        assert!(word_html.contains(">useState</span></mark>"));

        let inline = render_inline_code_html("[1, 2, 3]{:js}", true);
        assert!(inline.contains(r#"<span data-rehype-pretty-code-figure="">"#));
        assert!(inline.contains(r#"data-language="js""#));
        assert!(inline.contains(r#"data-token-type="value""#));
    }

    #[test]
    fn released_quartz_grammar_handles_template_declarations_and_css_math() {
        // The npm plugin and the rebuilt workspace resolve different grammar versions.
        let fixture = include_str!("../../../../fixtures/code-highlighting.md");
        let block = |lang| {
            let (_, tail) = fixture.split_once(&format!("```{lang}\n")).unwrap();
            let (code, _) = tail.split_once("\n```").unwrap();
            render_code_block_html(code, lang, "", false)
        };
        let cpp = block("cpp");
        assert_eq!(cpp.matches(r#"data-token-type="operator">&lt;</span><span style="--shiki-light:#24292E;--shiki-dark:#E1E4E8">User</span>"#).count(),2);
        assert!(cpp.contains(r#"data-token-type="property">vector</span>"#));
        assert!(block("css").contains(r#"data-token-type="important"> -</span>"#));
    }

    #[test]
    fn resolves_and_renders_configured_shiki_themes_and_keep_background() {
        let cfg_json = json!({
            "plugins": [{
                "source": "@quartz-community/syntax-highlighting",
                "enabled": true,
                "options": {
                    "theme": {
                        "light": "everforest-light",
                        "dark": "everforest-dark"
                    },
                    "keepBackground": false
                }
            }]
        });
        let cfg = SyntaxHighlightConfig::from_config(&cfg_json);
        assert!(cfg.enabled);
        assert_eq!(cfg.light_theme, "everforest-light");
        assert_eq!(cfg.dark_theme, "everforest-dark");
        assert!(!cfg.keep_background);

        let html = render_code_block_html_with_options("const x = 1", "ts", "", &cfg);
        assert!(html.contains(r#"data-theme="everforest-light everforest-dark""#));
        assert!(html.contains(
            r#"<pre tabindex="0" data-language="ts" data-theme="everforest-light everforest-dark">"#
        ));
        assert!(!html.contains("--shiki-light-bg"));
        assert!(html.contains("--shiki-light:#F57D26;--shiki-dark:#E69875"));
        let mut fallback = String::new();
        let (light, dark) = cfg.resolve_palettes();
        render_token_span(
            &tokenize_line("const", "ts")[0],
            &[],
            light,
            dark,
            true,
            &mut fallback,
        );
        assert!(fallback.contains("--shiki-light:#f85552;--shiki-dark:#e67e80"));

        let inline = render_inline_code_html_with_options("const x = 1{:ts}", &cfg);
        assert!(inline.contains(r#"data-theme="everforest-light everforest-dark""#));
        assert!(!inline.contains("--shiki-light-bg"));
        assert!(inline.contains(
            r#"<code data-language="ts" data-theme="everforest-light everforest-dark">"#
        ));
        assert!(inline.contains("--shiki-light:#F57D26;--shiki-dark:#E69875"));

        let cfg = SyntaxHighlightConfig {
            keep_background: true,
            ..cfg
        };
        let block = render_code_block_html_with_options("const x = 1", "ts", "", &cfg);
        let inline = render_inline_code_html_with_options("const x = 1{:ts}", &cfg);
        for (html, tag) in [(&block, "<pre "), (&inline, "<code ")] {
            let opening = html.split_once(tag).unwrap().1.split_once('>').unwrap().0;
            assert!(opening.contains(r#"style="--shiki-light:#5c6a72;--shiki-dark:#d3c6aa;"#));
            assert!(opening.contains("--shiki-light-bg:"));
            assert!(opening.contains("--shiki-dark-bg:"));
        }
    }
}
