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

pub fn parse_fixture(raw: String) -> Result<String, String> {
    let invalid = || "Error: Invalid fixture".to_string();
    let doc: serde_json::Value = serde_yaml::from_str(&raw).map_err(|_| invalid())?;
    if !doc["configuration"].is_object() || !doc["plugins"].is_array() {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    doc.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, JsNumbers,
    ))
    .map_err(|_| invalid())?;
    String::from_utf8(bytes).map_err(|_| invalid())
}

fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            _ => parts.push(part),
        }
    }
    let prefix = if absolute { "/" } else { "" };
    format!("{prefix}{}", parts.join("/"))
}

pub fn resolve_path(root: String, name: String) -> Result<String, String> {
    if name.starts_with('/') {
        Ok(normalize(&name))
    } else {
        Ok(normalize(&format!("/{root}/{name}")))
    }
}

pub fn cname_path(output: String) -> Result<String, String> {
    if output.is_empty() {
        return Ok("CNAME".into());
    }
    Ok(normalize(&format!("{output}/CNAME")))
}
