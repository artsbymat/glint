#![forbid(unsafe_code)]

use serde::Serialize;
struct JsNumbers;
impl serde_json::ser::Formatter for JsNumbers {
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        writer.write_all(ryu_js::Buffer::new().format(value).as_bytes())
    }
    fn write_i64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: i64,
    ) -> std::io::Result<()> {
        self.write_f64(writer, value as f64)
    }
    fn write_u64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: u64,
    ) -> std::io::Result<()> {
        self.write_f64(writer, value as f64)
    }
}

use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

fn encode(data: &Value) -> Result<String, String> {
    let mut bytes = Vec::new();
    data.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, JsNumbers,
    ))
    .map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}
fn parse(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or(Value::Null)
}
pub fn plan_plugins(raw: String) -> Result<String, String> {
    let mut rows = Vec::new();
    if let Value::Array(input) = parse(&raw) {
        for (index, row) in input.iter().enumerate() {
            let entry = &row["entry"];
            if entry["enabled"] != true {
                continue;
            }
            let manifest = &row["manifest"];
            let order = if entry["order"].is_null() {
                &manifest["defaultOrder"]
            } else {
                &entry["order"]
            };
            let order = order.as_f64().unwrap_or(50.);
            let mut options = serde_json::Map::new();
            for layer in [
                &manifest["defaultOptions"],
                &entry["options"],
                &row["overrides"],
            ] {
                if let Some(values) = layer.as_object() {
                    options.extend(values.clone());
                }
            }
            rows.push((
                order,
                json!({"index":index,"enabled":true,"order":order,"options":options}),
            ));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    encode(&Value::Array(rows.into_iter().map(|(_, v)| v).collect()))
}

pub fn read_properties(source: String) -> Result<String, String> {
    let invalid = || "Error: Invalid properties".to_string();
    let Some(body) = source.trim_start_matches('\u{feff}').strip_prefix("---") else {
        return Ok("{}".into());
    };
    if body.starts_with('-') {
        return Ok("{}".into());
    }
    // gray-matter handles empty/comment-only blocks before selecting an engine.
    let (language, rest) = body.split_once('\n').unwrap_or((body, ""));
    let block = if rest.starts_with("---") {
        ""
    } else {
        rest.split_once("\n---").map_or(rest, |(s, _)| s)
    };
    if block
        .lines()
        .all(|s| s.trim().is_empty() || s.trim_start().starts_with('#'))
    {
        return Ok("{}".into());
    }
    if !matches!(language.trim(), "" | "yaml" | "yml") {
        return Err(invalid());
    }
    // js-yaml terminates a literal block with a newline. Decode a YAML map first
    // so duplicate keys are rejected before converting to the JSON wire format.
    let yaml: serde_yaml::Value =
        serde_yaml::from_str(&format!("{block}\n")).map_err(|_| invalid())?;
    let doc = serde_json::to_value(yaml).map_err(|_| invalid())?;
    if doc.is_null() {
        return Ok("{}".into());
    }
    if !doc.is_object() {
        return Err(invalid());
    }
    encode(&doc)
}

fn truthy(v: &Value) -> bool {
    !v.is_null() && v != false && v != "" && v.as_f64() != Some(0.)
}
pub fn metadata_fields(raw: String) -> Result<String, String> {
    let mut data = parse(&raw);
    if !data.is_object() {
        return Ok("{}".into());
    }
    for (key, names) in [
        ("created", &["created", "date"][..]),
        (
            "modified",
            &["modified", "lastmod", "updated", "last-modified"][..],
        ),
        ("published", &["published", "publishDate", "date"][..]),
        ("socialImage", &["socialImage", "image", "cover"][..]),
    ] {
        let value = names
            .iter()
            .map(|&name| &data[name])
            .find(|v| !v.is_null())
            .cloned();
        if let Some(v) = value.filter(truthy) {
            data[key] = v;
        }
        if key == "modified" && !truthy(&data[key]) {
            let created = ["created", "date"]
                .iter()
                .map(|&name| &data[name])
                .find(|v| !v.is_null())
                .cloned();
            if let Some(v) = created {
                data[key] = v;
            } else {
                data.as_object_mut().map(|obj| obj.shift_remove(key));
            }
        }
    }
    encode(&data)
}

pub fn select_dates(priority: Vec<String>, values: Vec<String>) -> Result<Vec<String>, String> {
    let at = |i: usize| values.get(i).map_or("", String::as_str);
    let mut fields = [""; 3];
    for source in priority {
        let slots: &[(usize, usize)] = match source.as_str() {
            "frontmatter" => &[(0, 0), (1, 1), (2, 2)],
            "git" => &[(1, 3)],
            "filesystem" => &[(0, 4), (1, 5)],
            _ => continue,
        };
        for &(field, value) in slots {
            if fields[field].is_empty() {
                fields[field] = at(value);
            }
        }
    }
    let mut result = fields
        .map(|s| if s.is_empty() { at(6) } else { s }.to_owned())
        .to_vec();
    for (value, key) in fields.iter().zip(["created", "modified", "published"]) {
        if value.is_empty() {
            result.push(key.into());
        }
    }
    Ok(result)
}

fn description_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n
            .as_f64()
            .map_or_else(String::new, |v| ryu_js::Buffer::new().format(v).to_owned()),
        Value::Array(items) => items
            .iter()
            .map(description_value)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}
fn shorten(s: &str) -> String {
    static URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?-u:(?:https?://)?([0-9a-z.-]+\.[a-z.]{2,6}(?::[0-9]+)?)([/\w.-]*)(?:\?[/\w.=&;-]*)?)").expect("constant URL expression")
    });
    URL.replace_all(s, "$1$2").into_owned()
}
pub fn describe(page: String, raw: String, settings: String) -> Result<String, String> {
    let opts = parse(&settings);
    let limit = opts["descriptionLength"].as_f64().unwrap_or(150.);
    let max = opts["maxDescriptionLength"].as_f64().unwrap_or(300.);
    let value = serde_json::from_str(&raw).unwrap_or(Value::String(raw));
    let mut description = description_value(&value);
    let mut text = page
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;");
    if opts["replaceExternalLinks"] != false {
        description = shorten(&description);
        text = shorten(&text);
    }
    if description.is_empty() {
        let mut flat = String::new();
        let mut space = false;
        for c in text.chars() {
            if c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}') {
                if !space {
                    flat.push(' ');
                }
                space = true;
            } else {
                flat.push(c);
                space = false;
            }
        }
        for s in flat.split(". ") {
            if s.is_empty() {
                break;
            }
            let dot = !s.ends_with('.');
            if !description.is_empty() {
                let size = description.encode_utf16().count()
                    + 1
                    + s.encode_utf16().count()
                    + usize::from(dot);
                if size as f64 > limit {
                    break;
                }
                description.push(' ');
            }
            description.push_str(s);
            if dot {
                description.push('.');
            }
        }
        let mut units = description.encode_utf16().collect::<Vec<_>>();
        if units.len() as f64 > max {
            let end = if max < 0. {
                (units.len() as f64 + max.trunc()).max(0.)
            } else {
                max
            };
            units.truncate(end as usize);
            description = String::from_utf16_lossy(&units) + "...";
        }
    }
    encode(&json!({"description":description,"text":text}))
}
