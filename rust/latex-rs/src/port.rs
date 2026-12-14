//! The Rust port of `latex.ts`.

#![forbid(unsafe_code)]

use serde_json::{Map, Value as V, json};

const KATEX_CSS: &str = "https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css";
const COPY_TEX_JS: &str = "https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/contrib/copy-tex.min.js";
const APPLY_KATEX_STYLESHEET: &str = "(() => {\n  const href = \"https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css\";\n  const linked = [...document.head.querySelectorAll('link[rel=\"stylesheet\"]')].some(\n    (link) => link.getAttribute(\"href\") === href,\n  );\n  if (linked) return;\n  const link = document.createElement(\"link\");\n  link.rel = \"stylesheet\";\n  link.href = href;\n  link.setAttribute(\"data-persist\", \"\");\n  document.head.appendChild(link);\n})();";

fn classes_of(el: &V) -> Result<Vec<String>, ()> {
    let props = el.get("properties").and_then(V::as_object).ok_or(())?;
    Ok(match props.get("className") {
        Some(V::Array(arr)) => arr
            .iter()
            .map(|item| match item {
                V::String(s) => s.clone(),
                V::Number(n) => n.to_string(),
                V::Bool(b) => b.to_string(),
                V::Null => "null".to_string(),
                other => other.to_string(),
            })
            .collect(),
        Some(V::String(s)) if !s.is_empty() => s.split_whitespace().map(str::to_owned).collect(),
        Some(V::Number(n)) => vec![n.to_string()],
        Some(V::Bool(true)) => vec!["true".to_string()],
        _ => Vec::new(),
    })
}

fn math_kind(el: &V) -> Result<Option<&'static str>, ()> {
    let tag = el.get("tagName").and_then(V::as_str).unwrap_or("");
    if tag == "pre" {
        let children = el.get("children").and_then(V::as_array).ok_or(())?;
        let Some(code) = children.iter().find(|c| {
            c.get("type").and_then(V::as_str) == Some("element")
                && c.get("tagName").and_then(V::as_str) == Some("code")
        }) else {
            return Ok(None);
        };
        let classes = classes_of(code)?;
        let is_block = classes.iter().any(|c| c == "math-display")
            || (classes.iter().any(|c| c == "language-math")
                && !classes.iter().any(|c| c == "math-inline"));
        return Ok(is_block.then_some("block"));
    }
    if tag != "code" {
        return Ok(None);
    }
    let classes = classes_of(el)?;
    if classes.iter().any(|c| c == "math-inline") {
        return Ok(Some("inline"));
    }
    if classes.iter().any(|c| c == "math-display") {
        return Ok(Some("block"));
    }
    Ok(None)
}

fn has_marker(el: &V) -> Result<bool, ()> {
    let props = el.get("properties").and_then(V::as_object).ok_or(())?;
    Ok(props.contains_key("dataObsidianMath") && !props["dataObsidianMath"].is_null())
}

fn mark_walk(node: &mut V) -> Result<(), ()> {
    let parent_is_marked = node.get("type").and_then(V::as_str) == Some("element")
        && has_marker(node).unwrap_or(false);
    let parent_is_pre = node.get("type").and_then(V::as_str) == Some("element")
        && node.get("tagName").and_then(V::as_str) == Some("pre");
    let len = node.get("children").and_then(V::as_array).ok_or(())?.len();
    for i in 0..len {
        let is_element = node["children"][i].get("type").and_then(V::as_str) == Some("element");
        if !is_element {
            continue;
        }
        let child = &node["children"][i];
        let marked = has_marker(child)?;
        if !marked
            && !parent_is_marked
            && !parent_is_pre
            && let Some(kind) = math_kind(child)?
        {
            let original = node["children"][i].clone();
            let mut props = Map::new();
            props.insert("dataObsidianMath".to_string(), json!(kind));
            node["children"][i] = json!({
                "type": "element",
                "tagName": if kind == "inline" { "span" } else { "div" },
                "properties": V::Object(props),
                "children": [original],
            });
        }
        mark_walk(&mut node["children"][i])?;
    }
    Ok(())
}

fn classes_walk(node: &mut V, has_math: &mut bool) -> Result<(), ()> {
    let len = node.get("children").and_then(V::as_array).ok_or(())?.len();
    for i in 0..len {
        let is_element = node["children"][i].get("type").and_then(V::as_str) == Some("element");
        if !is_element {
            continue;
        }
        let child = &mut node["children"][i];
        let props = child
            .get_mut("properties")
            .and_then(V::as_object_mut)
            .ok_or(())?;
        if let Some(kind) = props
            .get("dataObsidianMath")
            .and_then(V::as_str)
            .filter(|k| *k == "inline" || *k == "block")
            .map(str::to_owned)
        {
            *has_math = true;
            props.shift_remove("dataObsidianMath");
            props.insert(
                "className".to_string(),
                json!([
                    "math",
                    if kind == "inline" {
                        "math-inline"
                    } else {
                        "math-block"
                    },
                    "is-loaded"
                ]),
            );
        }
        classes_walk(child, has_math)?;
    }
    Ok(())
}

fn katex_head_html(has_math: bool) -> String {
    if has_math {
        format!(r#"<link rel="stylesheet" href="{KATEX_CSS}" data-persist="true"/>"#)
    } else {
        format!(
            r#"<link rel="preload" as="style" href="{KATEX_CSS}" data-persist="true"/><noscript data-persist="true"><link rel="stylesheet" href="{KATEX_CSS}" data-persist="true"/></noscript>"#
        )
    }
}

fn evaluate(op: &str, d: &V) -> V {
    let Some(obj) = d.as_object() else {
        return V::Null;
    };
    match op {
        "mark" => {
            let Some(tree) = obj.get("tree").filter(|t| t.is_object()) else {
                return V::Null;
            };
            let mut cloned = tree.clone();
            if mark_walk(&mut cloned).is_err() {
                return V::Null;
            }
            cloned
        }
        "classes" => {
            let Some(tree) = obj.get("tree").filter(|t| t.is_object()) else {
                return V::Null;
            };
            let mut cloned = tree.clone();
            let mut has_math = false;
            if classes_walk(&mut cloned, &mut has_math).is_err() {
                return V::Null;
            }
            json!([cloned, has_math])
        }
        "head" => json!(katex_head_html(
            obj.get("hasMath").and_then(V::as_bool) == Some(true)
        )),
        "macros" => {
            let Some(macros) = obj.get("macros").and_then(V::as_object) else {
                return V::Null;
            };
            let mut out = Map::new();
            for (k, v) in macros {
                let name = k.strip_prefix('\\').unwrap_or(k);
                out.insert(name.to_string(), v.clone());
            }
            V::Object(out)
        }
        "resources" => json!({
            "cssUrl": KATEX_CSS,
            "applyKatexStylesheet": APPLY_KATEX_STYLESHEET,
            "copyTexUrl": COPY_TEX_JS,
        }),
        _ => V::Null,
    }
}

fn normalize_js_numbers(v: &mut V) {
    match v {
        V::Number(n) => {
            if n.is_f64()
                && let Some(f) = n.as_f64()
                && f.is_finite()
                && f.fract() == 0.0
            {
                if f == 0.0 {
                    *n = serde_json::Number::from(0);
                } else if f >= i64::MIN as f64 && f < -(i64::MIN as f64) {
                    *n = serde_json::Number::from(f as i64);
                } else if f >= 0.0 && f <= u64::MAX as f64 {
                    *n = serde_json::Number::from(f as u64);
                }
            }
        }
        V::Array(arr) => arr.iter_mut().for_each(normalize_js_numbers),
        V::Object(map) => map.values_mut().for_each(normalize_js_numbers),
        _ => {}
    }
}

/// Port of `latex` (`latex.ts`).
pub fn latex(raw: String) -> Result<String, String> {
    let Ok(V::Array(items)) = serde_json::from_str::<V>(&raw) else {
        return Ok("null".to_string());
    };
    let Some(op) = items.first().and_then(V::as_str) else {
        return Ok("null".to_string());
    };
    let Some(payload) = items.get(1) else {
        return Ok("null".to_string());
    };
    let mut out = evaluate(op, payload);
    normalize_js_numbers(&mut out);
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
