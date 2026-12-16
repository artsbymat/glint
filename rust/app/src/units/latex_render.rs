use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Configuration for `@quartz-community/latex`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatexConfig {
    pub enabled: bool,
    pub mathml: bool,
    pub macros: HashMap<String, String>,
}

impl Default for LatexConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mathml: false,
            macros: HashMap::new(),
        }
    }
}

pub fn is_latex_source(source: &Value) -> bool {
    let raw = source
        .as_str()
        .or_else(|| source["repo"].as_str())
        .unwrap_or_default();
    let trimmed = raw
        .split('@')
        .next()
        .unwrap_or(raw)
        .trim_end_matches(".git");
    raw == "@quartz-community/latex"
        || raw.starts_with("@quartz-community/latex@")
        || trimmed.ends_with("quartz-community/latex")
}

impl LatexConfig {
    /// Extracts `@quartz-community/latex` enablement and `customMacros` from `quartz.config.yaml`.
    pub fn from_config(config: &Value) -> Self {
        let Some(arr) = config["plugins"].as_array() else {
            return Self::default();
        };
        let Some(entry) = arr
            .iter()
            .find(|p| is_latex_source(&p["source"]) && p["enabled"] == true)
        else {
            return Self {
                enabled: false,
                mathml: false,
                macros: HashMap::new(),
            };
        };
        let macros = entry["options"]["customMacros"]
            .as_object()
            .map(|obj| {
                obj.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            enabled: true,
            mathml: entry["options"]["katexOptions"]["output"] == "htmlAndMathml",
            macros,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathNode {
    Row(Vec<MathNode>),
    Ident(String),
    Number(String),
    Operator(String, OpClass),
    Text(String, TextFont),
    Space(&'static str),
    SupSub {
        base: Box<MathNode>,
        sub: Option<Box<MathNode>>,
        sup: Option<Box<MathNode>>,
    },
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        body: Box<MathNode>,
    },
    Accent {
        cmd: &'static str,
        body: Box<MathNode>,
    },
    Delimited {
        left: String,
        right: String,
        body: Box<MathNode>,
    },
    Matrix {
        env: String,
        col_spec: Option<String>,
        rows: Vec<Vec<MathNode>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpClass {
    Bin,
    Rel,
    Large,
    Punct,
    Open,
    Close,
    Ord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFont {
    Normal,
    Rm,
    Bf,
    Cal,
    Bb,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathOccurrence {
    pub raw: String,
    pub display: bool,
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

fn is_obsidian_inline_delim_valid(bytes: &[u8], open: usize, close: usize) -> bool {
    if close <= open + 1 {
        return false;
    }
    // Dollar preceded by backslash is escaped.
    if open > 0 && bytes[open - 1] == b'\\' {
        return false;
    }
    // In Obsidian, `$1 and $2` (digits immediately adjacent cleanly outside math) shouldn't match.
    let next_after_open = bytes[open + 1];
    if next_after_open.is_ascii_whitespace() {
        return false;
    }
    if bytes[close - 1].is_ascii_whitespace() {
        return false;
    }
    if let Some(&after_close) = bytes.get(close + 1)
        && after_close.is_ascii_digit()
    {
        return false;
    }
    true
}

/// Extracts Obsidian/remark-math inline (`$...$`) and block (`$$...$$`) segments outside code.
pub fn extract_math_occurrences(markdown: &str) -> Vec<MathOccurrence> {
    let mut out = Vec::new();
    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0;
    let mut in_fence = false;
    let mut fence_char = '`';
    let mut fence_len = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if !in_fence {
            let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
            let tildes = trimmed.bytes().take_while(|&b| b == b'~').count();
            if ticks >= 3 {
                in_fence = true;
                fence_char = '`';
                fence_len = ticks;
                i += 1;
                continue;
            }
            if tildes >= 3 {
                in_fence = true;
                fence_char = '~';
                fence_len = tildes;
                i += 1;
                continue;
            }
        } else {
            let run = trimmed
                .bytes()
                .take_while(|&b| b == fence_char as u8)
                .count();
            if run >= fence_len && trimmed[run..].trim().is_empty() {
                in_fence = false;
            }
            i += 1;
            continue;
        }

        if trimmed == "$$" {
            let start = i + 1;
            i += 1;
            while i < lines.len() && lines[i].trim() != "$$" {
                i += 1;
            }
            if i < lines.len() {
                let raw = lines[start..i].join("\n");
                out.push(MathOccurrence { raw, display: true });
                i += 1;
                continue;
            }
            break;
        }

        // Single-line `$$...$$`
        if trimmed.starts_with("$$") && trimmed.ends_with("$$") && trimmed.len() > 4 {
            let inner = trimmed[2..trimmed.len() - 2].trim().to_string();
            out.push(MathOccurrence {
                raw: inner,
                display: true,
            });
            i += 1;
            continue;
        }

        // Scan inline `$...$` skipping inline code spans `` `...` ``
        let bytes = line.as_bytes();
        let mut idx = 0;
        while idx < bytes.len() {
            if bytes[idx] == b'`' {
                let tick_run = bytes[idx..].iter().take_while(|&&b| b == b'`').count();
                idx += tick_run;
                while idx < bytes.len() {
                    if bytes[idx] == b'`'
                        && bytes[idx..].iter().take_while(|&&b| b == b'`').count() == tick_run
                    {
                        idx += tick_run;
                        break;
                    }
                    idx += 1;
                }
                continue;
            }
            if bytes[idx] == b'\\' {
                idx += 2;
                continue;
            }
            if bytes[idx] == b'$' {
                if bytes.get(idx + 1) == Some(&b'$') {
                    idx += 2;
                    continue;
                }
                let mut close = idx + 1;
                let mut found = None;
                while close < bytes.len() {
                    if bytes[close] == b'\\' {
                        close += 2;
                        continue;
                    }
                    if bytes[close] == b'$' && bytes.get(close + 1) != Some(&b'$') {
                        if is_obsidian_inline_delim_valid(bytes, idx, close) {
                            found = Some(close);
                        }
                        break;
                    }
                    close += 1;
                }
                if let Some(end) = found {
                    out.push(MathOccurrence {
                        raw: line[idx + 1..end].to_string(),
                        display: false,
                    });
                    idx = end + 1;
                    continue;
                }
            }
            idx += 1;
        }

        i += 1;
    }

    out
}

fn expand_macros(src: &str, macros: &HashMap<String, String>) -> String {
    if macros.is_empty() {
        return src.to_string();
    }
    let mut current = src.to_string();
    for _ in 0..8 {
        let mut next = String::with_capacity(current.len());
        let bytes = current.as_bytes();
        let mut i = 0;
        let mut changed = false;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                let start = i;
                i += 1;
                if i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let cmd = &current[start..i];
                    if let Some(repl) = macros.get(cmd) {
                        let count = repl
                            .as_bytes()
                            .windows(2)
                            .filter(|pair| pair[0] == b'#' && pair[1].is_ascii_digit())
                            .map(|pair| usize::from(pair[1] - b'0'))
                            .max()
                            .unwrap_or(0);
                        let mut args = Parser::new(&current[i..]);
                        let mut values = Vec::new();
                        for _ in 0..count {
                            args.skip_ws();
                            let start = args.pos;
                            let arg = if args.rest().starts_with('{') {
                                args.read_braced()
                            } else {
                                match args.consume_char() {
                                    Some('\\') => {
                                        args.read_command_name();
                                    }
                                    None => return src.into(),
                                    _ => {}
                                }
                                args.input[start..args.pos].to_string()
                            };
                            values.push(arg);
                        }
                        i += args.pos;
                        let mut chars = repl.chars().peekable();
                        while let Some(c) = chars.next() {
                            if c == '#'
                                && let Some(&d @ '1'..='9') = chars.peek()
                            {
                                chars.next();
                                next.push_str(&values[d as usize - '1' as usize]);
                            } else {
                                next.push(c);
                            }
                            // Bound recursive macro expansion even when a replacement doubles its argument.
                            if next.len() > 1_048_576 {
                                return src.into();
                            }
                        }
                        changed = true;
                        continue;
                    }
                } else if i < bytes.len() {
                    i += current[i..].chars().next().map_or(1, char::len_utf8);
                }
                next.push_str(&current[start..i]);
            } else {
                let ch = current[i..].chars().next().unwrap_or(' ');
                next.push(ch);
                i += ch.len_utf8();
            }
        }
        current = next;
        if !changed {
            break;
        }
    }
    current
}

fn lookup_symbol(cmd: &str) -> Option<(&'static str, SymbolKind)> {
    use SymbolKind::*;
    Some(match cmd {
        // Lowercase Greek
        "alpha" => ("α", Ident),
        "beta" => ("β", Ident),
        "gamma" => ("γ", Ident),
        "delta" => ("δ", Ident),
        "epsilon" => ("ϵ", Ident),
        "varepsilon" => ("ε", Ident),
        "zeta" => ("ζ", Ident),
        "eta" => ("η", Ident),
        "theta" => ("θ", Ident),
        "vartheta" => ("ϑ", Ident),
        "iota" => ("ι", Ident),
        "kappa" => ("κ", Ident),
        "lambda" => ("λ", Ident),
        "mu" => ("μ", Ident),
        "nu" => ("ν", Ident),
        "xi" => ("ξ", Ident),
        "pi" => ("π", Ident),
        "rho" => ("ρ", Ident),
        "sigma" => ("σ", Ident),
        "tau" => ("τ", Ident),
        "upsilon" => ("υ", Ident),
        "phi" => ("ϕ", Ident),
        "varphi" => ("φ", Ident),
        "chi" => ("χ", Ident),
        "psi" => ("ψ", Ident),
        "omega" => ("ω", Ident),
        // Uppercase Greek
        "Gamma" => ("Γ", Ident),
        "Delta" => ("Δ", Ident),
        "Theta" => ("Θ", Ident),
        "Lambda" => ("Λ", Ident),
        "Xi" => ("Ξ", Ident),
        "Pi" => ("Π", Ident),
        "Sigma" => ("Σ", Ident),
        "Phi" => ("Φ", Ident),
        "Psi" => ("Ψ", Ident),
        "Omega" => ("Ω", Ident),
        // Special identifiers
        "infty" => ("∞", OrdIdent),
        "partial" => ("∂", OrdIdent),
        "hbar" => ("ℏ", OrdIdent),
        "prime" => ("′", OrdIdent),
        "iiint" => ("∭", Large),
        "nabla" => ("∇", OrdIdent),
        "ell" => ("ℓ", Ident),
        "emptyset" | "varnothing" => ("∅", OrdIdent),
        // Large operators
        "int" => ("∫", Large),
        "iint" => ("∬", Large),
        "oint" => ("∮", Large),
        "sum" => ("∑", Large),
        "prod" => ("∏", Large),
        "lim" => ("lim", RmOp),
        "sin" => ("sin", RmOp),
        "cos" => ("cos", RmOp),
        "tan" => ("tan", RmOp),
        "log" => ("log", RmOp),
        "ln" => ("ln", RmOp),
        "exp" => ("exp", RmOp),
        // Relations & Binary ops
        "le" | "leq" => ("≤", Rel),
        "ge" | "geq" => ("≥", Rel),
        "ne" | "neq" => ("≠", Rel),
        "approx" => ("≈", Rel),
        "equiv" => ("≡", Rel),
        "sim" => ("∼", Rel),
        "to" | "rightarrow" => ("→", Rel),
        "leftarrow" => ("←", Rel),
        "Rightarrow" => ("⇒", Rel),
        "Leftarrow" => ("⇐", Rel),
        "Leftrightarrow" => ("⇔", Rel),
        "Downarrow" => ("⇓", Rel),
        "Uparrow" => ("⇑", Rel),
        "in" => ("∈", Rel),
        "notin" => ("∉", Rel),
        "subset" => ("⊂", Rel),
        "subseteq" => ("⊆", Rel),
        "cdot" => ("⋅", Bin),
        "times" => ("×", Bin),
        "div" => ("÷", Bin),
        "pm" => ("±", Bin),
        "mp" => ("∓", Bin),
        "cup" => ("∪", Bin),
        "cap" => ("∩", Bin),
        "dots" | "ldots" | "cdots" => ("…", OrdIdent),
        "|" | "Vert" => ("∥", OrdIdent),
        "{" => ("{", Open),
        "}" => ("}", Close),
        "$" => ("$", OrdIdent),
        "%" => ("%", OrdIdent),
        "&" => ("&", OrdIdent),
        "#" => ("#", OrdIdent),
        _ => return None,
    })
}

enum SymbolKind {
    Ident,
    OrdIdent,
    Large,
    RmOp,
    Rel,
    Bin,
    Open,
    Close,
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn consume_char(&mut self) -> Option<char> {
        let ch = self.rest().chars().next()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn read_braced(&mut self) -> String {
        self.skip_ws();
        if !self.rest().starts_with('{') {
            return String::new();
        }
        self.pos += 1;
        let start = self.pos;
        let mut depth = 1usize;
        while let Some(ch) = self.consume_char() {
            if ch == '\\' {
                let _ = self.consume_char();
                continue;
            }
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    return self.input[start..self.pos - 1].to_string();
                }
            }
        }
        self.input[start..].to_string()
    }

    fn read_optional_bracket(&mut self) -> Option<String> {
        self.skip_ws();
        if !self.rest().starts_with('[') {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(ch) = self.consume_char() {
            if ch == ']' {
                return Some(self.input[start..self.pos - 1].to_string());
            }
        }
        Some(self.input[start..].to_string())
    }

    fn read_command_name(&mut self) -> String {
        let start = self.pos;
        if let Some(ch) = self.rest().chars().next() {
            if ch.is_ascii_alphabetic() {
                while let Some(c) = self.rest().chars().next() {
                    if c.is_ascii_alphabetic() {
                        self.pos += c.len_utf8();
                    } else {
                        break;
                    }
                }
                return self.input[start..self.pos].to_string();
            }
            self.pos += ch.len_utf8();
            return ch.to_string();
        }
        String::new()
    }

    fn parse_nodes(&mut self, stop_tokens: &[&str]) -> Vec<MathNode> {
        let mut nodes = Vec::new();
        loop {
            self.skip_ws();
            if self.rest().is_empty() {
                break;
            }
            if stop_tokens.iter().any(|tok| self.rest().starts_with(tok)) {
                break;
            }
            if let Some(node) = self.parse_with_scripts() {
                nodes.push(node);
            }
        }
        nodes
    }

    fn parse_arg_node(&mut self) -> MathNode {
        self.skip_ws();
        if self.rest().starts_with('{') {
            let inner = self.read_braced();
            let mut sub = Parser::new(&inner);
            let items = sub.parse_nodes(&[]);
            MathNode::Row(items)
        } else if self
            .rest()
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
        {
            // Unbraced arguments consume one token, e.g. \frac12.
            MathNode::Number(self.consume_char().unwrap().to_string())
        } else if let Some(atom) = self.parse_atom() {
            atom
        } else {
            MathNode::Row(Vec::new())
        }
    }

    fn parse_with_scripts(&mut self) -> Option<MathNode> {
        let base = self.parse_atom()?;
        let mut sub: Option<Box<MathNode>> = None;
        let mut sup: Option<Box<MathNode>> = None;
        loop {
            self.skip_ws();
            if self.rest().starts_with('_') && sub.is_none() {
                self.pos += 1;
                sub = Some(Box::new(self.parse_arg_node()));
            } else if self.rest().starts_with('\'') && sup.is_none() {
                let mut primes = Vec::new();
                while self.rest().starts_with('\'') {
                    self.pos += 1;
                    primes.push(MathNode::Operator("′".into(), OpClass::Ord));
                }
                sup = Some(Box::new(MathNode::Row(primes)));
            } else if self.rest().starts_with('^') && sup.is_none() {
                self.pos += 1;
                sup = Some(Box::new(self.parse_arg_node()));
            } else {
                break;
            }
        }
        if sub.is_some() || sup.is_some() {
            Some(MathNode::SupSub {
                base: Box::new(base),
                sub,
                sup,
            })
        } else {
            Some(base)
        }
    }

    fn parse_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let ch = self.rest().chars().next()?;
        match ch {
            '{' => {
                let inner = self.read_braced();
                let mut sub = Parser::new(&inner);
                Some(MathNode::Row(sub.parse_nodes(&[])))
            }
            '}' => {
                self.pos += 1;
                None
            }
            '0'..='9' => {
                let start = self.pos;
                while let Some(c) = self.rest().chars().next() {
                    if c.is_ascii_digit() || c == '.' {
                        self.pos += c.len_utf8();
                    } else {
                        break;
                    }
                }
                Some(MathNode::Number(self.input[start..self.pos].to_string()))
            }
            '\\' => {
                self.pos += 1;
                let cmd = self.read_command_name();
                self.parse_command(&cmd)
            }
            '+' => {
                self.pos += 1;
                Some(MathNode::Operator("+".into(), OpClass::Bin))
            }
            '-' => {
                self.pos += 1;
                Some(MathNode::Operator("−".into(), OpClass::Bin))
            }
            '*' => {
                self.pos += 1;
                Some(MathNode::Operator("∗".into(), OpClass::Bin))
            }
            '=' => {
                self.pos += 1;
                Some(MathNode::Operator("=".into(), OpClass::Rel))
            }
            '<' | '>' => {
                self.pos += 1;
                Some(MathNode::Operator(ch.to_string(), OpClass::Rel))
            }
            ',' | ';' => {
                self.pos += 1;
                Some(MathNode::Operator(ch.to_string(), OpClass::Punct))
            }
            '(' | '[' => {
                self.pos += 1;
                Some(MathNode::Operator(ch.to_string(), OpClass::Open))
            }
            ')' | ']' => {
                self.pos += 1;
                Some(MathNode::Operator(ch.to_string(), OpClass::Close))
            }
            '/' | '|' | '\'' | '!' | ':' | '.' => {
                self.pos += 1;
                Some(MathNode::Operator(ch.to_string(), OpClass::Ord))
            }
            c => {
                self.pos += c.len_utf8();
                Some(MathNode::Ident(c.to_string()))
            }
        }
    }

    fn parse_command(&mut self, cmd: &str) -> Option<MathNode> {
        match cmd {
            "," => Some(MathNode::Space("0.1667em")),
            ":" => Some(MathNode::Space("0.2222em")),
            ";" => Some(MathNode::Space("0.2778em")),
            "quad" => Some(MathNode::Space("1em")),
            "qquad" => Some(MathNode::Space("2em")),
            "!" => Some(MathNode::Space("-0.1667em")),
            "frac" | "dfrac" | "tfrac" => {
                let num = Box::new(self.parse_arg_node());
                let den = Box::new(self.parse_arg_node());
                Some(MathNode::Frac { num, den })
            }
            "sqrt" => {
                let index = self
                    .read_optional_bracket()
                    .map(|s| Box::new(parse_latex_ast(&s, &HashMap::new())));
                let body = Box::new(self.parse_arg_node());
                Some(MathNode::Sqrt { index, body })
            }
            "hat" => Some(MathNode::Accent {
                cmd: "hat",
                body: Box::new(self.parse_arg_node()),
            }),
            "bar" => Some(MathNode::Accent {
                cmd: "bar",
                body: Box::new(self.parse_arg_node()),
            }),
            "vec" => Some(MathNode::Accent {
                cmd: "vec",
                body: Box::new(self.parse_arg_node()),
            }),
            "dot" => Some(MathNode::Accent {
                cmd: "dot",
                body: Box::new(self.parse_arg_node()),
            }),
            "tilde" => Some(MathNode::Accent {
                cmd: "tilde",
                body: Box::new(self.parse_arg_node()),
            }),
            "text" | "textrm" | "mathrm" | "mathbf" | "mathcal" | "mathbb" | "operatorname" => {
                let inner = self.read_braced();
                let font = match cmd {
                    "text" | "textrm" => TextFont::Text,
                    "mathrm" | "operatorname" => TextFont::Rm,
                    "mathbf" => TextFont::Bf,
                    "mathcal" => TextFont::Cal,
                    "mathbb" => TextFont::Bb,
                    _ => TextFont::Normal,
                };
                if font == TextFont::Text && inner.contains('$') {
                    // Parse nested math once for layout, HTML and accessible MathML.
                    let mut parts = Vec::new();
                    let mut rest = inner.as_str();
                    while let Some((text, tail)) = rest.split_once('$') {
                        let Some((math, end)) = tail.split_once('$') else {
                            break;
                        };
                        if !text.is_empty() {
                            parts.push(MathNode::Text(text.to_string(), font));
                        }
                        parts.push(parse_latex_ast(math, &HashMap::new()));
                        rest = end;
                    }
                    if !rest.is_empty() {
                        parts.push(MathNode::Text(rest.to_string(), font));
                    }
                    return Some(MathNode::Row(parts));
                }
                Some(MathNode::Text(inner, font))
            }
            "left" => {
                self.skip_ws();
                let left = self.read_delimiter();
                let body_nodes = self.parse_nodes(&["\\right"]);
                if self.rest().starts_with("\\right") {
                    self.pos += "\\right".len();
                }
                self.skip_ws();
                let right = self.read_delimiter();
                Some(MathNode::Delimited {
                    left,
                    right,
                    body: Box::new(MathNode::Row(body_nodes)),
                })
            }
            "begin" => {
                let env = self.read_braced();
                let col_spec = if env == "array" {
                    Some(self.read_braced())
                } else {
                    None
                };
                let end_tag = format!("\\end{{{env}}}");
                let body = if let Some(rel_end) = self.rest().find(&end_tag) {
                    let slice = &self.rest()[..rel_end];
                    self.pos += rel_end + end_tag.len();
                    slice.to_string()
                } else {
                    let s = self.rest().to_string();
                    self.pos = self.input.len();
                    s
                };
                let rows = parse_matrix_rows(&body);
                Some(MathNode::Matrix {
                    env,
                    col_spec,
                    rows,
                })
            }
            other => {
                if let Some((sym, kind)) = lookup_symbol(other) {
                    Some(match kind {
                        SymbolKind::Ident => MathNode::Ident(sym.into()),
                        SymbolKind::OrdIdent => MathNode::Operator(sym.into(), OpClass::Ord),
                        SymbolKind::Large => MathNode::Operator(sym.into(), OpClass::Large),
                        SymbolKind::RmOp => MathNode::Text(sym.into(), TextFont::Rm),
                        SymbolKind::Rel => MathNode::Operator(sym.into(), OpClass::Rel),
                        SymbolKind::Bin => MathNode::Operator(sym.into(), OpClass::Bin),
                        SymbolKind::Open => MathNode::Operator(sym.into(), OpClass::Open),
                        SymbolKind::Close => MathNode::Operator(sym.into(), OpClass::Close),
                    })
                } else {
                    Some(MathNode::Text(format!("\\{other}"), TextFont::Rm))
                }
            }
        }
    }

    fn read_delimiter(&mut self) -> String {
        if self.rest().starts_with('\\') {
            self.pos += 1;
            let cmd = self.read_command_name();
            match cmd.as_str() {
                "{" => "{".into(),
                "}" => "}".into(),
                "|" | "Vert" => "∥".into(),
                _ => cmd,
            }
        } else if let Some(ch) = self.consume_char() {
            if ch == '.' {
                String::new()
            } else {
                ch.to_string()
            }
        } else {
            String::new()
        }
    }
}

fn split_top_level(input: &str, delim: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut env_depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if input[i..].starts_with("\\begin{") {
                env_depth += 1;
            } else if input[i..].starts_with("\\end{") {
                env_depth = env_depth.saturating_sub(1);
            }
            if depth == 0 && env_depth == 0 && input[i..].starts_with(delim) {
                parts.push(input[start..i].to_string());
                i += delim.len();
                start = i;
                continue;
            }
            i += 1;
            if i < bytes.len() {
                i += input[i..].chars().next().map_or(1, char::len_utf8);
            }
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && env_depth == 0 && input[i..].starts_with(delim) {
            parts.push(input[start..i].to_string());
            i += delim.len();
            start = i;
            continue;
        }
        i += input[i..].chars().next().unwrap().len_utf8();
    }
    let tail = &input[start..];
    if !tail.trim().is_empty() || !parts.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn parse_matrix_rows(body: &str) -> Vec<Vec<MathNode>> {
    split_top_level(body, "\\\\")
        .into_iter()
        .filter(|row| !row.trim().is_empty())
        .map(|row| {
            split_top_level(&row, "&")
                .into_iter()
                .map(|cell| parse_latex_ast(cell.trim(), &HashMap::new()))
                .collect()
        })
        .collect()
}

pub fn parse_latex_ast(src: &str, macros: &HashMap<String, String>) -> MathNode {
    let expanded = expand_macros(src, macros);
    let mut parser = Parser::new(&expanded);
    MathNode::Row(parser.parse_nodes(&[]))
}

fn column_align(env: &str, spec: Option<&str>, column: usize) -> char {
    match env {
        "aligned" if column.is_multiple_of(2) => 'r',
        "aligned" | "cases" => 'l',
        _ => spec
            .and_then(|s| {
                s.chars()
                    .filter(|c| matches!(c, 'l' | 'r' | 'c'))
                    .nth(column)
            })
            .unwrap_or('c'),
    }
}

fn emit_mathml_node(node: &MathNode, out: &mut String) {
    match node {
        MathNode::Row(items) => {
            out.push_str("<mrow>");
            for item in items {
                emit_mathml_node(item, out);
            }
            out.push_str("</mrow>");
        }
        MathNode::Ident(s) => {
            let _ = write!(out, "<mi>{}</mi>", html_escape(s));
        }
        MathNode::Number(n) => {
            let _ = write!(out, "<mn>{}</mn>", html_escape(n));
        }
        MathNode::Operator(op, _) => {
            let _ = write!(out, "<mo>{}</mo>", html_escape(op));
        }
        MathNode::Text(txt, TextFont::Bb) => {
            let mapped: String = txt
                .chars()
                .map(|c| match c {
                    'R' => 'ℝ',
                    'N' => 'ℕ',
                    'Z' => 'ℤ',
                    'Q' => 'ℚ',
                    'C' => 'ℂ',
                    other => other,
                })
                .collect();
            let _ = write!(out, "<mi>{}</mi>", html_escape(&mapped));
        }
        MathNode::Text(txt, TextFont::Rm | TextFont::Bf | TextFont::Cal) => {
            let variant = match node {
                MathNode::Text(_, TextFont::Bf) => "bold",
                MathNode::Text(_, TextFont::Cal) => "script",
                _ => "normal",
            };
            let _ = write!(
                out,
                r#"<mi mathvariant="{variant}">{}</mi>"#,
                html_escape(txt)
            );
        }
        MathNode::Text(txt, _) => {
            let _ = write!(out, "<mtext>{}</mtext>", html_escape(txt));
        }
        MathNode::Space(w) => {
            let _ = write!(out, r#"<mspace width="{w}"></mspace>"#);
        }
        MathNode::SupSub { base, sub, sup } => match (sub, sup) {
            (Some(b), Some(p)) => {
                out.push_str("<msubsup>");
                emit_mathml_node(base, out);
                emit_mathml_node(b, out);
                emit_mathml_node(p, out);
                out.push_str("</msubsup>");
            }
            (Some(b), None) => {
                out.push_str("<msub>");
                emit_mathml_node(base, out);
                emit_mathml_node(b, out);
                out.push_str("</msub>");
            }
            (None, Some(p)) => {
                out.push_str("<msup>");
                emit_mathml_node(base, out);
                emit_mathml_node(p, out);
                out.push_str("</msup>");
            }
            (None, None) => emit_mathml_node(base, out),
        },
        MathNode::Frac { num, den } => {
            out.push_str("<mfrac>");
            emit_mathml_node(num, out);
            emit_mathml_node(den, out);
            out.push_str("</mfrac>");
        }
        MathNode::Sqrt { index: None, body } => {
            out.push_str("<msqrt>");
            emit_mathml_node(body, out);
            out.push_str("</msqrt>");
        }
        MathNode::Sqrt {
            index: Some(idx),
            body,
        } => {
            out.push_str("<mroot>");
            emit_mathml_node(body, out);
            emit_mathml_node(idx, out);
            out.push_str("</mroot>");
        }
        MathNode::Accent { cmd, body } => {
            let sym = match *cmd {
                "hat" => "^",
                "bar" => "ˉ",
                "vec" => "→",
                "dot" => "˙",
                "tilde" => "~",
                _ => "^",
            };
            out.push_str(r#"<mover accent="true">"#);
            emit_mathml_node(body, out);
            let _ = write!(out, "<mo>{sym}</mo></mover>");
        }
        MathNode::Delimited { left, right, body } => {
            out.push_str("<mrow>");
            if !left.is_empty() {
                let _ = write!(out, "<mo>{}</mo>", html_escape(left));
            }
            emit_mathml_node(body, out);
            if !right.is_empty() {
                let _ = write!(out, "<mo>{}</mo>", html_escape(right));
            }
            out.push_str("</mrow>");
        }
        MathNode::Matrix {
            env,
            rows,
            col_spec,
        } => {
            let (open, close) = match env.as_str() {
                "Bmatrix" => ("{", "}"),
                "Vmatrix" => ("∥", "∥"),
                "bmatrix" => ("[", "]"),
                "pmatrix" => ("(", ")"),
                "vmatrix" => ("|", "|"),
                "cases" => ("{", ""),
                _ => ("", ""),
            };
            out.push_str("<mrow>");
            if !open.is_empty() {
                let _ = write!(out, "<mo>{open}</mo>");
            }
            let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
            let align = (0..columns)
                .map(|c| match column_align(env, col_spec.as_deref(), c) {
                    'r' => "right",
                    'l' => "left",
                    _ => "center",
                })
                .collect::<Vec<_>>()
                .join(" ");
            let _ = write!(out, r#"<mtable columnalign="{align}">"#);
            for row in rows {
                out.push_str("<mtr>");
                for cell in row {
                    out.push_str("<mtd>");
                    emit_mathml_node(cell, out);
                    out.push_str("</mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
            if !close.is_empty() {
                let _ = write!(out, "<mo>{close}</mo>");
            }
            out.push_str("</mrow>");
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Display,
    Text,
    Script,
    CrampedScript,
    Tiny,
}
impl Style {
    fn script(self) -> Self {
        match self {
            Self::Display | Self::Text => Self::Script,
            _ => Self::Tiny,
        }
    }
    fn fraction(self) -> (Self, f64, f64, f64) {
        if self == Self::Display {
            (Self::Text, 1., 0.677, 0.686)
        } else {
            (
                self.script(),
                match self {
                    Self::Text => 0.7,
                    Self::Tiny => 1.,
                    _ => 0.5 / 0.7,
                },
                0.394,
                0.345,
            )
        }
    }
    fn sub_shift(self, has_sup: bool) -> f64 {
        match (self.tight(), has_sup) {
            (false, false) => 0.15,
            (false, true) => 0.247,
            (true, false) => 0.143,
            (true, true) => 0.286,
        }
    }
    fn tight(self) -> bool {
        matches!(self, Self::Script | Self::CrampedScript | Self::Tiny)
    }
}
fn node_metrics(node: &MathNode, style: Style) -> (f64, f64) {
    match node {
        MathNode::Row(items) => items.iter().fold((0., 0.), |(h, d), item| {
            let (ih, id) = node_metrics(item, style);
            (h.max(ih), d.max(id))
        }),
        MathNode::Frac { num, den } => {
            let (child, scale, up, down) = style.fraction();
            (
                up + scale * node_metrics(num, child).0,
                down + scale * node_metrics(den, child).1,
            )
        }
        MathNode::Sqrt { body, .. } => {
            let (h, d) = node_metrics(body, style);
            if h + d > 1.35 {
                ((h + 0.15).max(1.5447), d.max(0.8953))
            } else if h + d > 0.95 {
                (h.max(0.8602), d.max(0.3798))
            } else {
                (h.max(0.8492), d.max(0.1908))
            }
        }
        MathNode::Accent { .. } => (1.0134, 0.25),
        MathNode::SupSub { base, sub, sup } => {
            if let MathNode::Operator(op, OpClass::Large) = base.as_ref() {
                return if op.contains(['∫', '∬', '∭', '∮']) {
                    (1.4143, 0.9703)
                } else {
                    (1.6514, 1.2671)
                };
            }
            let (mut h, mut d) = node_metrics(base, style);
            if let Some(power) = sup {
                let (up, scale) = match style {
                    Style::Display => (0.413, 0.7),
                    Style::Text => (0.363, 0.7),
                    Style::CrampedScript => (0.286, 0.5 / 0.7),
                    _ => (0.431, 0.5 / 0.7),
                };
                h = h.max(up + scale * node_metrics(power, style.script()).0);
            }
            if let Some(idx) = sub {
                d = d.max(
                    style.sub_shift(sup.is_some()) + 0.7 * node_metrics(idx, style.script()).1,
                );
            }
            (h, d)
        }
        MathNode::Delimited { body, .. } => node_metrics(body, style),
        MathNode::Matrix { rows, env, .. } => {
            let (top, bot, _) = matrix_row_layout(rows, env);
            (top, bot)
        }
        MathNode::Number(_) => (0.64444, 0.),
        MathNode::Space(_) => (0., 0.),
        MathNode::Operator(_, OpClass::Open | OpClass::Close) => (0.75, 0.25),
        MathNode::Operator(_, OpClass::Rel) => (0.3669, 0.),
        MathNode::Operator(op, _) => match op.as_str() {
            "ℏ" | "∂" => (0.69444, 0.),
            "−" | "+" => (0.58333, 0.08333),
            "′" => (0.55556, 0.),
            _ => (0.64, 0.),
        },
        MathNode::Ident(id) => match id.as_str() {
            "i" | "j" => (0.65952, 0.),
            "f" | "ξ" | "ψ" => (0.69444, 0.19444),
            "k" | "b" | "d" | "h" | "l" => (0.69444, 0.),
            _ if id.starts_with(char::is_uppercase) => (0.68333, 0.),
            _ => (0.43056, 0.),
        },
        MathNode::Text(..) => (0.69444, 0.19444),
    }
}

// TeX array struts are 70% height and 30% depth of a 1.2em baseline.
// Aligned equations add a 3pt jot. Center the result on the math axis.
fn matrix_row_layout(rows: &[Vec<MathNode>], env: &str) -> (f64, f64, Vec<f64>) {
    let aligned = env == "aligned";
    let mut total = 0.;
    let mut offsets = Vec::with_capacity(rows.len());
    for row in rows {
        let (mut h, mut d) = (0.84_f64, 0.36_f64);
        for cell in row {
            let (ch, cd) = node_metrics(cell, if aligned { Style::Display } else { Style::Text });
            h = h.max(ch);
            d = d.max(cd);
        }
        if aligned && !offsets.is_empty() {
            total += 0.3;
        }
        total += h;
        offsets.push(total);
        total += d;
    }
    let top = total / 2. + 0.25;
    for offset in &mut offsets {
        *offset = top - *offset;
    }
    (top, total - top, offsets)
}

struct VlistSubSupLayout<'a> {
    style: Style,
    sub_top: &'a str,
    sub_ml: &'a str,
    sup_top: &'a str,
    pstrut: &'a str,
    top_h: &'a str,
    bot_h: &'a str,
}

fn emit_vlist_msupsub(
    sub: Option<&MathNode>,
    sup: Option<&MathNode>,
    layout: &VlistSubSupLayout<'_>,
    out: &mut String,
) {
    let class = if sub.is_some() {
        "vlist-t vlist-t2"
    } else {
        "vlist-t"
    };
    let _ = write!(
        out,
        r#"<span class="msupsub"><span class="{class}"><span class="vlist-r"><span class="vlist" style="height:{};">"#,
        layout.top_h
    );
    let (size, margin) = if layout.style.tight() {
        ("reset-size3 size1", "0.0714em")
    } else {
        ("reset-size6 size3", "0.05em")
    };
    if let Some(b) = sub {
        let _ = write!(
            out,
            r#"<span style="top:{};{}margin-right:{margin};"><span class="pstrut" style="height:{};"></span><span class="sizing {size} mtight"><span class="mord mtight">"#,
            layout.sub_top, layout.sub_ml, layout.pstrut
        );
        emit_katex_html_node(b, out, layout.style.script());
        out.push_str("</span></span></span>");
    }
    if let Some(p) = sup {
        let _ = write!(
            out,
            r#"<span style="top:{};margin-right:{margin};"><span class="pstrut" style="height:{};"></span><span class="sizing {size} mtight"><span class="mord mtight">"#,
            layout.sup_top, layout.pstrut
        );
        emit_katex_html_node(p, out, layout.style.script());
        out.push_str("</span></span></span>");
    }
    out.push_str("</span>");
    if sub.is_some() {
        out.push_str("<span class=\"vlist-s\">\u{200b}</span>");
    }
    out.push_str("</span>");
    if sub.is_some() {
        let _ = write!(
            out,
            r#"<span class="vlist-r"><span class="vlist" style="height:{};"><span></span></span></span>"#,
            layout.bot_h
        );
    }
    out.push_str("</span></span>");
}

fn emit_katex_html_node(node: &MathNode, out: &mut String, style: Style) {
    match node {
        MathNode::Row(items) => {
            for (i, item) in items.iter().enumerate() {
                let prev = i.checked_sub(1).map(|j| &items[j]);
                let unary = matches!(
                    prev,
                    None | Some(MathNode::Operator(
                        _,
                        OpClass::Bin | OpClass::Rel | OpClass::Open | OpClass::Punct
                    ))
                );
                if let MathNode::Operator(op, class) = item
                    && ((*class == OpClass::Bin && unary)
                        || (style.tight() && matches!(class, OpClass::Rel | OpClass::Bin)))
                {
                    let _ = write!(out, r#"<span class="mord">{}</span>"#, html_escape(op));
                    continue;
                }
                if i == 0
                    && items.len() == 1
                    && style == Style::Text
                    && let MathNode::Operator(op, OpClass::Rel) = item
                {
                    let _ = write!(out, r#"<span class="mrel">{}</span>"#, html_escape(op));
                    continue;
                }
                if i == 0
                    && style == Style::Text
                    && let MathNode::Operator(op, OpClass::Rel) = item
                {
                    let _ = write!(
                        out,
                        r#"<span class="mrel">{}</span><span class="mspace" style="margin-right:0.2778em;"></span>"#,
                        html_escape(op)
                    );
                    continue;
                }
                emit_katex_html_node(item, out, style);
                if matches!(item,MathNode::SupSub{base,..} if matches!(base.as_ref(),MathNode::Operator(_,OpClass::Large)))
                    && i + 1 < items.len()
                {
                    out.push_str(r#"<span class="mspace" style="margin-right:0.1667em;"></span>"#);
                }
            }
        }
        MathNode::Ident(s) => {
            let correction = match s.as_str() {
                "f" => 0.10764,
                "E" => 0.05764,
                "H" => 0.08125,
                "π" | "ψ" | "ω" => 0.03588,
                "ξ" => 0.04601,
                "k" => 0.03148,
                _ => 0.,
            };
            out.push_str(r#"<span class="mord mathnormal""#);
            if correction > 0. {
                let _ = write!(out, r#" style="margin-right:{correction:.4}em;""#);
            }
            let _ = write!(out, ">{}</span>", html_escape(s));
        }
        MathNode::Number(n) => {
            let _ = write!(out, r#"<span class="mord">{}</span>"#, html_escape(n));
        }
        MathNode::Operator(op, class) => {
            let esc = html_escape(op);
            match class {
                OpClass::Bin => {
                    let _ = write!(
                        out,
                        r#"<span class="mspace" style="margin-right:0.2222em;"></span><span class="mbin">{esc}</span><span class="mspace" style="margin-right:0.2222em;"></span>"#
                    );
                }
                OpClass::Rel => {
                    let _ = write!(
                        out,
                        r#"<span class="mspace" style="margin-right:0.2778em;"></span><span class="mrel">{esc}</span><span class="mspace" style="margin-right:0.2778em;"></span>"#
                    );
                }
                OpClass::Large => {
                    let _ = write!(out, r#"<span class="mop op-symbol large-op">{esc}</span>"#);
                }
                OpClass::Punct => {
                    let _ = write!(
                        out,
                        r#"<span class="mpunct">{esc}</span><span class="mspace" style="margin-right:0.1667em;"></span>"#
                    );
                }
                OpClass::Open => {
                    let _ = write!(out, r#"<span class="mopen">{esc}</span>"#);
                }
                OpClass::Close => {
                    let _ = write!(out, r#"<span class="mclose">{esc}</span>"#);
                }
                OpClass::Ord if op == "∂" => {
                    out.push_str(r#"<span class="mord" style="margin-right:0.0556em;">∂</span>"#);
                }
                OpClass::Ord => {
                    let _ = write!(out, r#"<span class="mord">{esc}</span>"#);
                }
            }
        }
        MathNode::Text(txt, TextFont::Text) => {
            out.push_str(r#"<span class="mord text"><span class="mord">"#);
            out.push_str(&html_escape(&txt.replace(' ', "\u{a0}")));
            out.push_str("</span></span>");
        }
        MathNode::Text(txt, font) => {
            let cls = match font {
                TextFont::Rm | TextFont::Normal => "mord mathrm",
                TextFont::Bf => "mord mathbf",
                TextFont::Cal => "mord mathcal",
                TextFont::Bb => "mord mathbb",
                TextFont::Text => "mord text",
            };
            let _ = write!(out, r#"<span class="{cls}">{}</span>"#, html_escape(txt));
        }
        MathNode::Space(w) => {
            let _ = write!(
                out,
                r#"<span class="mspace" style="margin-right:{w};"></span>"#
            );
        }
        MathNode::SupSub { base, sub, sup } => {
            if let MathNode::Operator(op, OpClass::Large) = base.as_ref() {
                let is_integral = matches!(op.as_str(), "∫" | "∬" | "∭" | "∮");
                let esc = html_escape(op);
                if is_integral {
                    let _ = write!(
                        out,
                        r#"<span class="mop"><span class="mop op-symbol large-op" style="margin-right:0.4445em;position:relative;top:-0.0011em;">{esc}</span>"#
                    );
                    emit_vlist_msupsub(
                        sub.as_deref(),
                        sup.as_deref(),
                        &VlistSubSupLayout {
                            style,
                            sub_top: "-1.7881em",
                            sub_ml: "margin-left:-0.4445em;",
                            sup_top: "-3.8129em",
                            pstrut: "2.7em",
                            top_h: "1.4143em",
                            bot_h: "0.9703em",
                        },
                        out,
                    );
                    out.push_str("</span>");
                } else {
                    out.push_str(
                        r#"<span class="mop op-limits"><span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:1.6514em;">"#,
                    );
                    if let Some(b) = sub.as_deref() {
                        out.push_str(
                            r#"<span style="top:-1.8829em;margin-left:0em;"><span class="pstrut" style="height:3.05em;"></span><span class="sizing reset-size6 size3 mtight"><span class="mord mtight">"#,
                        );
                        emit_katex_html_node(b, out, style.script());
                        out.push_str("</span></span></span>");
                    }
                    let _ = write!(
                        out,
                        r#"<span style="top:-3.05em;"><span class="pstrut" style="height:3.05em;"></span><span><span class="mop op-symbol large-op">{esc}</span></span></span>"#
                    );
                    if let Some(p) = sup.as_deref() {
                        out.push_str(
                            r#"<span style="top:-4.3em;margin-left:0em;"><span class="pstrut" style="height:3.05em;"></span><span class="sizing reset-size6 size3 mtight"><span class="mord mtight">"#,
                        );
                        emit_katex_html_node(p, out, style.script());
                        out.push_str("</span></span></span>");
                    }
                    out.push_str("</span><span class=\"vlist-s\">\u{200b}</span></span><span class=\"vlist-r\"><span class=\"vlist\" style=\"height:1.2671em;\"><span></span></span></span></span></span>");
                }
            } else {
                out.push_str(r#"<span class="mord">"#);
                emit_katex_html_node(base, out, style);
                let (height, depth) = node_metrics(node, style);
                let top_h = format!("{height:.4}em");
                let bot_h = format!("{depth:.4}em");
                let sub_top = format!(
                    "{:.4}em",
                    style.sub_shift(sup.is_some()) - if style.tight() { 2.5 } else { 2.7 }
                );
                emit_vlist_msupsub(
                    sub.as_deref(),
                    sup.as_deref(),
                    &VlistSubSupLayout {
                        style,
                        sub_top: &sub_top,
                        sub_ml: "",
                        sup_top: match style {
                            Style::Display => "-3.113em",
                            Style::Text => "-3.063em",
                            Style::CrampedScript => "-2.786em",
                            _ => "-2.931em",
                        },
                        pstrut: if style.tight() { "2.5em" } else { "2.7em" },
                        top_h: &top_h,
                        bot_h: &bot_h,
                    },
                    out,
                );
                out.push_str("</span>");
            }
        }
        MathNode::Frac { num, den } => {
            let (h, d) = node_metrics(node, style);
            let (child, _, up, down) = style.fraction();
            let classes = match style {
                Style::Display | Style::Tiny => "mord",
                Style::Text => "sizing reset-size6 size3 mtight",
                _ => "sizing reset-size3 size1 mtight",
            };
            let _ = write!(
                out,
                r#"<span class="mord"><span class="mopen nulldelimiter"></span><span class="mfrac"><span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:{h:.4}em;">"#
            );
            for (part, shift) in [(den, down), (num, -up)] {
                if shift < 0. {
                    out.push_str(r#"<span style="top:-3.23em;"><span class="pstrut" style="height:3em;"></span><span class="frac-line" style="border-bottom-width:0.04em;"></span></span>"#);
                }
                let _ = write!(
                    out,
                    r#"<span style="top:{:.4}em;"><span class="pstrut" style="height:3em;"></span><span class="{classes}">"#,
                    shift - 3.
                );
                let child = if shift > 0. && child == Style::Script {
                    Style::CrampedScript
                } else {
                    child
                };
                emit_katex_html_node(part, out, child);
                out.push_str("</span></span>");
            }
            let _ = write!(
                out,
                r#"</span><span class="vlist-s">​</span></span><span class="vlist-r"><span class="vlist" style="height:{d:.4}em;"><span></span></span></span></span></span><span class="mclose nulldelimiter"></span></span>"#
            );
        }
        MathNode::Sqrt { index, body } => {
            let (bh, bd) = node_metrics(body, style);
            let tall = bh + bd > 1.35;
            out.push_str(r#"<span class="mord sqrt">"#);
            if let Some(idx) = index {
                out.push_str(
                    r#"<span class="root"><span class="sizing reset-size6 size3 mtight">"#,
                );
                emit_katex_html_node(idx, out, style);
                out.push_str("</span></span>");
            }
            if tall {
                out.push_str(
                    r#"<span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:1.5447em;"><span class="svg-align" style="top:-4.4em;"><span class="pstrut" style="height:4.4em;"></span><span class="mord" style="padding-left:1em;">"#,
                );
                emit_katex_html_node(body, out, style);
                out.push_str(
                    "</span></span><span style=\"top:-3.5047em;\"><span class=\"pstrut\" style=\"height:4.4em;\"></span><span class=\"hide-tail\" style=\"min-width:1.02em;height:2.48em;\"><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400em\" height=\"2.48em\" viewBox=\"0 0 400000 2592\" preserveAspectRatio=\"xMinYMin slice\"><path d=\"M424,2478c-1.3,-0.7,-38.5,-172,-111.5,-514c-73,-342,-109.8,-513.3,-110.5,-514c0,-2,-10.7,14.3,-32,49c-4.7,7.3,-9.8,15.7,-15.5,25c-5.7,9.3,-9.8,16,-12.5,20s-5,7,-5,7c-4,-3.3,-8.3,-7.7,-13,-13s-13,-13,-13,-13s76,-122,76,-122s77,-121,77,-121s209,968,209,968c0,-2,84.7,-361.7,254,-1079c169.3,-717.3,254.7,-1077.7,256,-1081l0 -0c4,-6.7,10,-10,18,-10 H400000v40H1014.6s-87.3,378.7,-272.6,1166c-185.3,787.3,-279.3,1182.3,-282,1185c-2,6,-10,9,-24,9c-8,0,-12,-0.7,-12,-2z M1001 80h400000v40h-400000z\"/></svg></span></span></span><span class=\"vlist-s\">\u{200b}</span></span><span class=\"vlist-r\"><span class=\"vlist\" style=\"height:0.8953em;\"><span></span></span></span></span>",
                );
            } else {
                out.push_str(
                    r#"<span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:0.8492em;"><span class="svg-align" style="top:-3em;"><span class="pstrut" style="height:3em;"></span><span class="mord" style="padding-left:0.833em;">"#,
                );
                emit_katex_html_node(body, out, style);
                out.push_str(
                    "</span></span><span style=\"top:-2.8092em;\"><span class=\"pstrut\" style=\"height:3em;\"></span><span class=\"hide-tail\" style=\"min-width:0.853em;height:1.08em;\"><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400em\" height=\"1.08em\" viewBox=\"0 0 400000 1080\" preserveAspectRatio=\"xMinYMin slice\"><path d=\"M95,702c-2.7,0,-7.17,-2.7,-13.5,-8c-5.8,-5.3,-9.5,-10,-9.5,-14c0,-2,0.3,-3.3,1,-4c1.3,-2.7,23.83,-20.7,67.5,-54c44.2,-33.3,65.8,-50.3,66.5,-51c1.3,-1.3,3,-2,5,-2c4.7,0,8.7,3.3,12,10s173,378,173,378c0.7,0,35.3,-71,104,-213c68.7,-142,137.5,-285,206.5,-429c69,-144,104.5,-217.7,106.5,-221l0 -0c5.3,-9.3,12,-14,20,-14H400000v40H845.2724s-225.272,467,-225.272,467s-235,486,-235,486c-2.7,4.7,-9,7,-19,7c-6,0,-10,-1,-12,-3s-194,-422,-194,-422s-65,47,-65,47z M834 80h400000v40h-400000z\"/></svg></span></span></span><span class=\"vlist-s\">\u{200b}</span></span><span class=\"vlist-r\"><span class=\"vlist\" style=\"height:0.1908em;\"><span></span></span></span></span>",
                );
            }
            out.push_str("</span>");
        }
        MathNode::Accent { cmd, body } => {
            let sym = match *cmd {
                "hat" => "^",
                "bar" => "ˉ",
                "vec" => "→",
                "dot" => "˙",
                "tilde" => "~",
                _ => "^",
            };
            out.push_str(
                r#"<span class="mord accent"><span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:1.0134em;"><span style="top:-3em;"><span class="pstrut" style="height:3em;"></span>"#,
            );
            emit_katex_html_node(body, out, style);
            let _ = write!(
                out,
                r#"</span><span style="top:-3.319em;"><span class="pstrut" style="height:3em;"></span><span class="accent-body" style="left:-0.25em;"><span class="mord">{sym}</span></span></span></span><span class="vlist-s">{}</span></span><span class="vlist-r"><span class="vlist" style="height:0.25em;"><span></span></span></span></span></span>"#,
                '\u{200b}'
            );
        }
        MathNode::Delimited { left, right, body } => {
            if !left.is_empty() {
                let _ = write!(out, r#"<span class="mopen">{}</span>"#, html_escape(left));
            }
            emit_katex_html_node(body, out, style);
            if !right.is_empty() {
                let _ = write!(out, r#"<span class="mclose">{}</span>"#, html_escape(right));
            }
        }
        MathNode::Matrix {
            env,
            col_spec,
            rows,
        } => {
            let (open, close) = match env.as_str() {
                "Bmatrix" => ("{", "}"),
                "Vmatrix" => ("∥", "∥"),
                "bmatrix" => ("[", "]"),
                "pmatrix" => ("(", ")"),
                "vmatrix" => ("|", "|"),
                "cases" => ("{", ""),
                _ => ("", ""),
            };
            let (top_h, bot_h, offsets) = if rows.is_empty() {
                (0.85, 0.25, Vec::new())
            } else {
                matrix_row_layout(rows, env)
            };
            let total_h = top_h + bot_h;
            let delim_sz = if env == "bmatrix" {
                // KaTeX sizes the brackets from the math axis using TeX's delimiter factor.
                let axis_distance = (top_h - 0.25).max(bot_h + 0.25);
                let required = (axis_distance * 901.0 / 500.0).max(2.0 * axis_distance - 0.5);
                // shortcut: cap at size4, use stacked brackets when supporting taller matrices.
                [1.20001, 1.80002, 2.40003]
                    .iter()
                    .position(|&height| height > required)
                    .map_or(4, |index| index + 1)
            } else if total_h <= 2.45 {
                2
            } else if total_h <= 3.6 {
                3
            } else {
                4
            };
            let has_delims = !open.is_empty() || !close.is_empty();
            if has_delims {
                out.push_str(r#"<span class="minner">"#);
                if !open.is_empty() {
                    let _ = write!(
                        out,
                        r#"<span class="mopen delimcenter" style="top:0em;"><span class="delimsizing size{delim_sz}">{open}</span></span>"#
                    );
                }
            }
            out.push_str(r#"<span class="mord"><span class="mtable">"#);
            let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
            if env == "array" {
                out.push_str(r#"<span class="arraycolsep" style="width:0.5em;"></span>"#);
            }
            for c in 0..cols {
                let align_cls = format!("col-align-{}", column_align(env, col_spec.as_deref(), c));
                let _ = write!(
                    out,
                    r#"<span class="{align_cls}"><span class="vlist-t vlist-t2"><span class="vlist-r"><span class="vlist" style="height:{top_h:.4}em;">"#
                );
                for (r, row) in rows.iter().enumerate() {
                    let top_em = -3.0 - offsets[r];
                    let _ = write!(
                        out,
                        r#"<span style="top:{top_em:.4}em;"><span class="pstrut" style="height:3em;"></span><span class="mord">"#
                    );
                    if let Some(cell) = row.get(c) {
                        emit_katex_html_node(
                            cell,
                            out,
                            if env == "aligned" {
                                Style::Display
                            } else {
                                Style::Text
                            },
                        );
                    }
                    out.push_str("</span></span>");
                }
                let _ = write!(
                    out,
                    r#"</span><span class="vlist-s">{}</span></span><span class="vlist-r"><span class="vlist" style="height:{bot_h:.4}em;"><span></span></span></span></span></span>"#,
                    '\u{200b}'
                );
                if (c + 1 < cols || env == "array") && !(env == "aligned" && c % 2 == 0) {
                    out.push_str(r#"<span class="arraycolsep" style="width:0.5em;"></span>"#);
                    if c + 1 < cols {
                        out.push_str(r#"<span class="arraycolsep" style="width:0.5em;"></span>"#);
                    }
                }
            }
            out.push_str("</span></span>");
            if has_delims {
                if !close.is_empty() {
                    let _ = write!(
                        out,
                        r#"<span class="mclose delimcenter" style="top:0em;"><span class="delimsizing size{delim_sz}">{close}</span></span>"#
                    );
                }
                out.push_str("</span>");
            }
        }
    }
}

/// Renders TeX source to KaTeX-compatible HTML (`output: "htmlAndMathml"`) purely in Rust.
pub fn render_katex_html(
    src: &str,
    display: bool,
    macros: &HashMap<String, String>,
    include_mathml: bool,
) -> String {
    let ast = parse_latex_ast(src, macros);
    let mut mathml = String::new();
    if include_mathml {
        mathml.push_str(
            r#"<span class="katex-mathml"><math xmlns="http://www.w3.org/1998/Math/MathML""#,
        );
        if display {
            mathml.push_str(r#" display="block""#);
        }
        mathml.push_str("><semantics>");
        emit_mathml_node(&ast, &mut mathml);
        let _ = write!(
            mathml,
            r#"<annotation encoding="application/x-tex">{}</annotation></semantics></math></span>"#,
            html_escape(src)
        );
    }
    let style = if display { Style::Display } else { Style::Text };
    let (base_h, base_d) = node_metrics(&ast, style);
    let mut html = String::with_capacity(512);
    let _ = write!(
        html,
        r#"<span class="katex-html" aria-hidden="true"><span class="base"><span class="strut" style="height:{:.4}em;vertical-align:-{base_d:.4}em;"></span>"#,
        base_h + base_d
    );
    emit_katex_html_node(&ast, &mut html, style);
    html.push_str("</span></span>");

    let label = if include_mathml {
        String::new()
    } else {
        format!(r#" role="math" aria-label="{}""#, html_escape(src))
    };
    let inner = format!(r#"<span class="katex"{label}>{mathml}{html}</span>"#);
    if display {
        format!(
            r#"<div class="math math-block is-loaded"><span class="katex-display">{inner}</span></div>"#
        )
    } else {
        format!(r#"<span class="math math-inline is-loaded">{inner}</span>"#)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn matrix_metrics_and_alignment() {
        for (env, height, depth) in [("aligned", 1.6, 1.1), ("bmatrix", 1.45, 0.95)] {
            let tex = format!(r"\begin{{{env}}}α&β\\γ&δ\end{{{env}}}");
            let (h, d) = node_metrics(&parse_latex_ast(&tex, &HashMap::new()), Style::Display);
            assert!((h - height).abs() < 1e-6 && (d - depth).abs() < 1e-6);
        }
        let html = render_katex_html(
            r"\begin{array}{rl}x&=\frac{a^2}{b_i}\\y&=\text{if $x>0$}\end{array}",
            true,
            &HashMap::new(),
            true,
        );
        for token in [
            r#"columnalign="right left""#,
            "col-align-r",
            "col-align-l",
            "<mfrac>",
            "<msup>",
            "<msub>",
            "<mo>&gt;</mo>",
        ] {
            assert!(html.contains(token), "{token}");
        }
    }

    #[test]
    fn macro_arguments_and_accessible_output() {
        let macros = HashMap::from([
            (r"\ratio".into(), r"\frac{#1}{#2}".into()),
            (r"\norm".into(), r"\sqrt[3]{#1}".into()),
        ]);
        let html = render_katex_html(r"\ratio{\norm{x_i^2}}{\vartheta}", false, &macros, true);
        for token in [
            "<mfrac>",
            "<mroot>",
            "<msubsup>",
            "<mi>ϑ</mi>",
            r#"encoding="application/x-tex">\ratio"#,
        ] {
            assert!(html.contains(token), "{token}");
        }
        let html = render_katex_html(r#"a < b "x""#, false, &macros, false);
        assert!(html.contains(r#"role="math" aria-label="a &lt; b &quot;x&quot;""#));
    }

    #[test]
    fn unbraced_fraction_and_script_order() {
        let html = render_katex_html(r"\frac12", false, &HashMap::new(), true);
        assert!(html.contains("<mfrac><mn>1</mn><mn>2</mn></mfrac>"));
        assert_eq!(
            parse_latex_ast("x_i^2", &HashMap::new()),
            parse_latex_ast("x^2_i", &HashMap::new())
        );
    }

    #[test]
    fn primes_are_superscripts() {
        let ast = parse_latex_ast("f''", &HashMap::new());
        let mut math = String::new();
        emit_mathml_node(&ast, &mut math);
        assert!(math.contains("<msup>") && math.matches('′').count() == 2);
    }

    #[test]
    fn quartz_html_only() {
        let html = render_katex_html("x_i^2", true, &HashMap::new(), false);
        assert!(html.starts_with(r#"<div class="math math-block is-loaded">"#));
        assert!(!html.contains("mathml"));
        assert!(html.contains('\u{200b}'));
    }

    #[test]
    fn extracts_and_renders_official_latex_docs_in_pure_rust() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/quartz/docs/features/Latex.md");
        let md = std::fs::read_to_string(doc).unwrap();
        let occs = extract_math_occurrences(&md);

        // 4 display blocks + 1 inline `$e^{i\pi} = -1$` (ignoring `$1`/`$2` and escaped `\$`)
        assert_eq!(occs.len(), 5);
        assert_eq!(occs.iter().filter(|o| o.display).count(), 4);
        assert_eq!(occs.iter().filter(|o| !o.display).count(), 1);
        assert_eq!(occs[4].raw, "e^{i\\pi} = -1");
        // Reference heights in em, measured on the public documentation.
        for (occ, height) in occs.iter().zip([2.3846, 2.7, 2.4, 7.9315]) {
            let (h, d) = node_metrics(&parse_latex_ast(&occ.raw, &HashMap::new()), Style::Display);
            assert!((h + d - height).abs() < 0.0002, "height {}", h + d);
        }

        let macros = HashMap::from([("\\R".to_string(), "\\mathbb{R}".to_string())]);
        for occ in &occs {
            let rendered = render_katex_html(&occ.raw, occ.display, &macros, true);
            assert!(rendered.contains(r#"class="katex""#));
            assert!(rendered.contains(r#"class="katex-mathml""#));
            assert!(rendered.contains(r#"class="katex-html""#));
            if occ.display {
                assert!(rendered.contains("math-block is-loaded"));
                assert!(rendered.contains(r#"class="katex-display""#));
            } else {
                assert!(rendered.contains("math-inline is-loaded"));
            }
        }

        let macro_out = render_katex_html("\\R", false, &macros, true);
        assert!(macro_out.contains("ℝ"));
        assert!(macro_out.contains("mathbb"));

        let matrix_html = render_katex_html(
            "\\begin{bmatrix}\n1 & 2 & 3 \\\\\na & b & c\n\\end{bmatrix}",
            true,
            &macros,
            false,
        );
        assert!(matrix_html.contains(r#"class="mtable""#));
        assert!(matrix_html.contains(r#"<span class="delimsizing size3">[</span>"#));
        assert!(matrix_html.contains(r#"<span class="delimsizing size3">]</span>"#));
        assert!(matrix_html.contains(r#"<span class="pstrut" style="height:3em;"></span>"#));

        let sqrt_html = render_katex_html("\\sqrt{\\frac{\\omega}{\\hbar}}", true, &macros, false);
        assert!(sqrt_html.contains("<svg "));
        assert!(sqrt_html.contains(r#"class="hide-tail""#));

        let hat_html = render_katex_html("f\\hat(\\xi)", true, &macros, false);
        assert!(hat_html.contains(r#"style="top:-3.319em;"#));
        assert!(hat_html.contains(r#"class="accent-body""#));

        let int_html = render_katex_html("\\int_{-\\infty}^\\infty", true, &macros, false);
        assert!(int_html.contains("margin-left:-0.4445em;"));
        assert!(int_html.contains("top:-3.8129em;"));
    }
}
