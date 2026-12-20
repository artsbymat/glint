//! The Rust port of `syntax.ts`.

#![forbid(unsafe_code)]

use serde_json::{Map, Value as V, json};
use std::sync::LazyLock;

static ASSETS: LazyLock<V> =
    LazyLock::new(|| serde_json::from_str(include_str!("../baseline.json")).expect("assets.json"));

#[rustfmt::skip]
const SCOPE_TO_TOKEN: &[(&str, &str)] = &[
    ("invalid.broken", "error"), ("invalid.deprecated", "error"), ("invalid.illegal", "error"),
    ("invalid.unimplemented", "error"), ("invalid", "error"), ("message.error", "error"),
    ("comment", "comment"), ("punctuation.definition.comment", "comment"), ("string.comment", "comment"),
    ("string.regexp", "regexp"), ("constant.other.reference.link", "regexp"), ("string.other.link", "string"),
    ("string", "string"), ("punctuation.definition.string", "string"), ("keyword.control", "keyword"),
    ("keyword.operator.new", "keyword"), ("keyword.operator.expression", "keyword"), ("keyword.operator", "operator"),
    ("keyword", "keyword"), ("storage.modifier.import", "normal"), ("storage.modifier.package", "normal"),
    ("storage.modifier", "keyword"), ("storage.type", "keyword"), ("storage", "keyword"),
    ("constant.numeric", "value"), ("constant.language", "value"), ("constant.character.escape", "string"),
    ("constant", "value"), ("variable.parameter", "important"), ("variable.language", "value"),
    ("variable.other.constant", "value"), ("variable.other.enummember", "value"), ("variable.other.readwrite", "normal"),
    ("variable.other.property", "property"), ("variable.other.object", "normal"), ("variable.function", "function"),
    ("variable", "normal"), ("entity.name.function", "function"), ("entity.name.constant", "value"),
    ("entity.name.type.class", "property"), ("entity.name.type.module", "property"), ("entity.name.type", "property"),
    ("entity.name.tag", "tag"), ("entity.name.section", "tag"), ("entity.name", "function"),
    ("entity.other.inherited-class", "property"), ("entity.other.attribute-name", "important"),
    ("support.function", "function"), ("support.class", "property"), ("support.type", "property"),
    ("support.constant", "value"), ("support.variable", "normal"), ("support", "function"),
    ("markup.inserted", "string"), ("markup.deleted", "error"), ("markup.changed", "important"),
    ("markup.heading", "tag"), ("markup.bold", "normal"), ("markup.italic", "normal"),
    ("markup.inline.raw", "value"), ("markup.quote", "comment"), ("markup.ignored", "comment"),
    ("markup.untracked", "comment"), ("markup", "normal"), ("punctuation.definition.template-expression", "keyword"),
    ("punctuation.definition.inserted", "string"), ("punctuation.definition.deleted", "error"),
    ("punctuation.definition.changed", "important"), ("punctuation.definition.list.begin.markdown", "important"),
    ("punctuation.section", "punctuation"), ("punctuation.separator", "punctuation"), ("punctuation.accessor", "punctuation"),
    ("punctuation.terminator", "punctuation"), ("punctuation", "punctuation"), ("brackethighlighter.unmatched", "error"),
    ("brackethighlighter", "punctuation"), ("meta.property-name", "property"), ("meta.module-reference", "value"),
    ("meta.diff.header", "tag"), ("meta.diff.range", "function"), ("meta.separator", "comment"),
    ("meta.output", "value"), ("meta.function-call", "function"), ("meta.import", "keyword"),
    ("meta.export", "keyword"), ("source.regexp", "regexp"),
];

fn js_truthy(v: &V) -> bool {
    match v {
        V::Null => false,
        V::Bool(b) => *b,
        V::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        V::String(s) => !s.is_empty(),
        V::Array(_) | V::Object(_) => true,
    }
}

pub fn scope_type(name: &str) -> Option<&'static str> {
    SCOPE_TO_TOKEN
        .iter()
        .find(|(p, _)| name.starts_with(p))
        .map(|(_, k)| *k)
}

fn classify_token(token: &Map<String, V>) -> V {
    let Some(explanations) = token
        .get("explanation")
        .filter(|v| js_truthy(v))
        .and_then(V::as_array)
    else {
        return V::Null;
    };
    for item in explanations {
        let Some(scopes) = item
            .as_object()
            .and_then(|o| o.get("scopes"))
            .and_then(V::as_array)
        else {
            return V::Null;
        };
        for s in scopes.iter().rev() {
            let Some(name) = s
                .as_object()
                .and_then(|o| o.get("scopeName"))
                .and_then(V::as_str)
            else {
                return V::Null;
            };
            if let Some(kind) = scope_type(name) {
                return json!(kind);
            }
        }
    }
    V::Null
}

fn resolve_options(d: &Map<String, V>) -> V {
    let mut opts = Map::from_iter([
        (
            "theme".into(),
            json!({"light": "github-light", "dark": "github-dark"}),
        ),
        ("keepBackground".into(), json!(false)),
        ("clipboard".into(), json!(true)),
        ("tokenClassification".into(), json!(true)),
    ]);
    if let Some(user_opts) = d.get("userOpts").and_then(V::as_object) {
        for (k, v) in user_opts {
            opts.insert(k.clone(), v.clone());
        }
    }
    let clipboard = opts
        .shift_remove("clipboard")
        .is_some_and(|v| js_truthy(&v));
    let token_classification = opts
        .shift_remove("tokenClassification")
        .is_some_and(|v| js_truthy(&v));
    json!({"clipboard": clipboard, "tokenClassification": token_classification, "codeOpts": V::Object(opts)})
}

fn normalize_js_numbers(v: &mut V) {
    match v {
        V::Number(n) if n.is_f64() => {
            if let Some(f) = n.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0) {
                if f == 0.0 {
                    *n = 0.into();
                } else if f >= i64::MIN as f64 && f < -(i64::MIN as f64) {
                    *n = (f as i64).into();
                } else if f >= 0.0 && f <= u64::MAX as f64 {
                    *n = (f as u64).into();
                }
            }
        }
        V::Array(arr) => arr.iter_mut().for_each(normalize_js_numbers),
        V::Object(map) => map.values_mut().for_each(normalize_js_numbers),
        _ => {}
    }
}

/// Port of `syntax` (`syntax.ts`).
pub fn syntax(raw: String) -> Result<String, String> {
    let Ok(V::Array(items)) = serde_json::from_str::<V>(&raw) else {
        return Ok("null".into());
    };
    let (Some(op), Some(d)) = (
        items.first().and_then(V::as_str),
        items.get(1).and_then(V::as_object),
    ) else {
        return Ok("null".into());
    };
    let mut out = match op {
        "classify" => d
            .get("token")
            .and_then(V::as_object)
            .map_or(V::Null, classify_token),
        "options" => resolve_options(d),
        "resources" if d.get("clipboard").and_then(V::as_bool) == Some(false) => {
            json!({"js": [], "css": []})
        }
        "resources" => ASSETS.clone(),
        _ => V::Null,
    };
    normalize_js_numbers(&mut out);
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
