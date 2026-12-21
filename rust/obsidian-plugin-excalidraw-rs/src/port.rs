//! Read-only scene projection. Never pass source JSON or arbitrary SVG to the browser.
use serde_json::Value;
use std::fmt::Write;
pub const LIMIT: usize = 16 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub source: usize,
    pub decoded: usize,
    pub elements: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source: LIMIT,
            decoded: LIMIT,
            elements: 100_000,
        }
    }
}

// LZ-String packs low-bit-first codes into high-bit-first base64 digits.
// Dictionary entries are slices of already emitted UTF-16 units.
fn decompress(input: &str, limit: usize) -> Result<String> {
    let mut padding = 0;
    for c in input.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' && padding < 3 {
            padding += 1;
        } else if padding != 0 || !(c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/')) {
            return Err("invalid compressed-json base64");
        }
    }
    let mut bits = input
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .flat_map(|c| {
            let digit = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                _ => 63,
            };
            (0..6).rev().map(move |i| usize::from((digit >> i) & 1))
        });
    let mut read = |n| {
        (0..n).try_fold(0usize, |v, i| {
            Ok::<usize, &'static str>(v | (bits.next().ok_or("truncated compressed-json")? << i))
        })
    };
    let mut dict = vec![(0usize, 0usize); 3];
    let mut out = Vec::<u16>::new();
    let mut prev = None;
    let mut width = 2;
    loop {
        let code = read(width)?;
        let start = out.len();
        let remaining = limit.saturating_sub(start);
        match code {
            2 => {
                // At most one zero-filled base64 digit can follow the end code.
                if bits
                    .by_ref()
                    .take(7)
                    .enumerate()
                    .any(|(i, b)| i == 6 || b != 0)
                {
                    return Err("trailing compressed-json data");
                }
                let mut decoded = String::new();
                for c in char::decode_utf16(out) {
                    let c = c.map_err(|_| "invalid compressed-json UTF-16")?;
                    if decoded.len() + c.len_utf8() > limit {
                        return Err("decoded drawing exceeds maxDecodedBytes");
                    }
                    decoded.push(c);
                }
                return Ok(decoded);
            }
            0 | 1 => {
                if remaining == 0 {
                    return Err("decoded drawing exceeds maxDecodedBytes");
                }
                out.push(read(if code == 0 { 8 } else { 16 })? as u16);
                dict.push((start, 1));
            }
            _ if code == dict.len() && prev.is_some() => {
                let p = prev.unwrap();
                if start - p >= remaining {
                    return Err("decoded drawing exceeds maxDecodedBytes");
                }
                out.extend_from_within(p..);
                out.push(out[p]);
            }
            _ => {
                let &(p, n) = dict
                    .get(code)
                    .ok_or("invalid compressed-json dictionary reference")?;
                if n > remaining {
                    return Err("decoded drawing exceeds maxDecodedBytes");
                }
                out.extend_from_within(p..p + n);
            }
        }
        if let Some(p) = prev {
            dict.push((p, start - p + 1));
        }
        if dict.len() >= 1 << width {
            width += 1;
        }
        if dict.len() > 1_000_000 {
            return Err("compressed-json dictionary limit");
        }
        prev = Some(start);
    }
}

// Match complete headings only. A text element may itself contain "# Drawing".
fn payload(body: &str) -> Result<(&str, bool)> {
    let mut data = body.trim_start_matches('\u{feff}').trim();
    if data.starts_with('{') {
        return Ok((data.strip_suffix("%%").unwrap_or(data).trim_end(), false));
    }
    let mut section = false;
    let mut rest = data;
    let mut fenced = false;
    for line in data.split_inclusive('\n') {
        rest = &rest[line.len()..];
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced && matches!(line.trim(), "# Drawing" | "## Drawing") {
            section = true;
            data = rest;
        }
    }
    let data = data.trim();
    let data = data.strip_prefix("%%").unwrap_or(data).trim();
    let data = data.strip_suffix("%%").unwrap_or(data).trim();
    if data.is_empty() {
        return Err("missing Drawing section data");
    }
    Ok((data, section))
}

// Borrow the array from the source. Unknown top-level fields (including editor
// history) need no Value tree. Stop allocating elements at the configured cap.
#[derive(serde::Deserialize)]
struct Scene<'a> {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(borrow)]
    elements: &'a serde_json::value::RawValue,
    #[serde(default)]
    files: Value,
    #[serde(rename = "appState", default)]
    app_state: Value,
}
struct Elements<'a> {
    limit: usize,
    overflow: &'a mut bool,
}
impl<'de> serde::de::Visitor<'de> for Elements<'_> {
    type Value = Vec<Value>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an elements array")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        let mut items = Vec::new();
        while items.len() < self.limit {
            let Some(item) = seq.next_element::<Value>()? else {
                return Ok(items);
            };
            items.push(item);
        }
        if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            *self.overflow = true;
            return Err(serde::de::Error::custom("maxElements"));
        }
        Ok(items)
    }
}

fn scene_json(source: &str, limit: usize) -> std::result::Result<Value, String> {
    use serde::Deserializer;
    let header: Scene = serde_json::from_str(source).map_err(|e| {
        format!(
            "invalid drawing JSON at line {}, column {} (expected scene with elements)",
            e.line(),
            e.column()
        )
    })?;
    if header.kind.as_deref().is_some_and(|k| k != "excalidraw") {
        return Err("expected scene type excalidraw".into());
    }
    let mut overflow = false;
    let elements = serde_json::Deserializer::from_str(header.elements.get())
        .deserialize_seq(Elements {
            limit,
            overflow: &mut overflow,
        })
        .map_err(|_| {
            if overflow {
                format!("drawing exceeds maxElements ({limit})")
            } else {
                "invalid elements array".to_string()
            }
        })?;
    for (i, item) in elements.iter().enumerate() {
        if !item["type"].is_string() {
            return Err(format!("invalid elements[{i}].type, expected a string"));
        }
    }
    let mut scene = Value::Object(Default::default());
    scene["elements"] = Value::Array(elements);
    scene["files"] = header.files;
    scene["appState"] = header.app_state;
    Ok(scene)
}
pub fn parse(body: &str, limits: Limits) -> std::result::Result<Value, String> {
    if body.len() > limits.source {
        return Err("drawing exceeds maxSourceBytes".into());
    }
    let (data, section) = payload(body)?;
    let decoded;
    let source = if let Some(fence) = data.strip_prefix("```") {
        let (lang, tail) = fence.split_once('\n').ok_or("missing drawing data")?;
        let mut raw = tail;
        let mut found = false;
        for line in tail.split_inclusive('\n') {
            if matches!(line.trim(), "```" | "```%%") {
                found = true;
                break;
            }
            raw = &raw[line.len()..];
        }
        if !found {
            return Err("unclosed drawing fence".into());
        }
        let raw = &tail[..tail.len() - raw.len()];
        match lang.trim() {
            "compressed-json" => {
                decoded = decompress(raw, limits.decoded)?;
                decoded.as_str()
            }
            "json" | "" => raw,
            _ => return Err("unknown Drawing fence, expected json or compressed-json".into()),
        }
    } else if data.starts_with('{') {
        data
    } else if section {
        // Older Obsidian documents can omit the compressed-json fence.
        decoded = decompress(data, limits.decoded)?;
        decoded.as_str()
    } else {
        return Err("invalid drawing JSON or missing Drawing section".into());
    };
    if source.len() > limits.decoded {
        return Err("decoded drawing exceeds maxDecodedBytes".into());
    }
    scene_json(source, limits.elements)
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn num(v: &Value, default: f64) -> f64 {
    v.as_f64().unwrap_or(default).clamp(-1e7, 1e7)
}
fn color<'a>(v: &'a Value, default: &'a str) -> &'a str {
    v.as_str()
        .filter(|c| {
            *c == "transparent"
                || c.strip_prefix('#').is_some_and(|s| {
                    matches!(s.len(), 3 | 4 | 6 | 8) && s.bytes().all(|b| b.is_ascii_hexdigit())
                })
        })
        .unwrap_or(default)
}
fn safe_raster(s: &str) -> bool {
    let Some((kind, body)) = s.split_once(',') else {
        return false;
    };
    matches!(
        kind,
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/gif;base64"
            | "data:image/webp;base64"
    ) && !body.is_empty()
        && body
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
}

fn placeholder(svg: &mut String, w: f64, h: f64) {
    write!(svg,r##"<rect width="{w}" height="{h}" stroke-dasharray="4 4"/><text y="16" fill="#555" stroke="none">Unavailable</text>"##).unwrap();
}

pub struct Preview {
    pub svg: String,
    pub text: String,
}
pub fn render(scene: &Value, mut link: impl FnMut(&str) -> Option<String>) -> Result<Preview> {
    let mut svg = String::new();
    let mut text = String::new();
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for el in scene["elements"].as_array().ok_or("missing elements")? {
        if el["isDeleted"] == true || el["hidden"] == true {
            continue;
        }
        let (x, y, w, h) = (
            num(&el["x"], 0.),
            num(&el["y"], 0.),
            num(&el["width"], 1.).abs(),
            num(&el["height"], 1.).abs(),
        );
        let kind = el["type"].as_str().unwrap_or("");
        let angle = num(&el["angle"], 0.);
        let (sin, cos) = angle.sin_cos();
        let (mut a, mut b) = (w / 2., h / 2.);
        let points = el["points"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let xy = |p: &Value| (num(&p[0], 0.), num(&p[1], 0.));
        let mut include = |u: f64, v: f64| {
            left = left.min(x + u);
            top = top.min(y + v);
            right = right.max(x + u);
            bottom = bottom.max(y + v);
        };
        if matches!(kind, "line" | "freedraw" | "arrow") && !points.is_empty() {
            // Linear points are relative to the first point and can be negative.
            let (mut min_x, mut min_y) = xy(&points[0]);
            let (mut max_x, mut max_y) = (min_x, min_y);
            for (u, v) in points.iter().map(xy) {
                min_x = min_x.min(u);
                max_x = max_x.max(u);
                min_y = min_y.min(v);
                max_y = max_y.max(v);
            }
            a = (min_x + max_x) / 2.;
            b = (min_y + max_y) / 2.;
            for (u, v) in points.iter().map(xy) {
                include(
                    a + (u - a) * cos - (v - b) * sin,
                    b + (u - a) * sin + (v - b) * cos,
                );
            }
        } else {
            // Project each shape onto both viewport axes.
            let extent = |u: f64, v: f64| match kind {
                "ellipse" => u.hypot(v),
                "diamond" => u.abs().max(v.abs()),
                _ => u.abs() + v.abs(),
            };
            let (dx, dy) = (extent(a * cos, b * sin), extent(a * sin, b * cos));
            include(a - dx, b - dy);
            include(a + dx, b + dy);
        }
        let stroke = color(&el["strokeColor"], "#1e1e1e");
        let fill = color(&el["backgroundColor"], "transparent");
        let sw = num(&el["strokeWidth"], 2.).clamp(0., 100.);
        let opacity = num(&el["opacity"], 100.).clamp(0., 100.) / 100.;
        let dash = match el["strokeStyle"].as_str() {
            Some("dashed") => "8 6",
            Some("dotted") => "2 4",
            _ => "none",
        };
        let id = esc(el["id"].as_str().unwrap_or(""));
        let href = el["link"].as_str().and_then(&mut link);
        if let Some(url) = &href {
            let target = if url.starts_with("http") {
                r#" target="_blank" rel="noopener noreferrer""#
            } else {
                ""
            };
            write!(svg, r#"<a href="{}"{target}>"#, esc(url)).unwrap();
        }
        write!(svg,r#"<g data-element="{id}" transform="translate({x} {y}) rotate({} {a} {b})" opacity="{opacity}" stroke="{stroke}" fill="{fill}" stroke-width="{sw}" stroke-dasharray="{dash}" stroke-linejoin="round">"#,angle.to_degrees()).unwrap();
        match kind {
            "embeddable" | "iframe" if href.is_some() => {
                // A native SVG link shares the scene transform. Never interpret
                // vault HTML or contact the destination until explicit navigation.
                write!(svg,r##"<rect width="{w}" height="{h}" rx="4" fill="#eef6ff"/><text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" fill="#16385c" stroke="none" font-size="14">Open link</text>"##).unwrap();
            }
            "image" => {
                let image = el["fileId"]
                    .as_str()
                    .and_then(|id| scene["files"][id]["dataURL"].as_str())
                    .filter(|s| safe_raster(s))
                    .or_else(|| {
                        scene["files"][el["fileId"].as_str()?]["resolved"]
                            .as_str()
                            .filter(|path| path.starts_with('/') && !path.starts_with("//"))
                    });
                if let Some(src) = image {
                    let src = esc(src);
                    write!(svg,r#"<image width="{w}" height="{h}" preserveAspectRatio="none" href="{src}"/>"#).unwrap();
                } else {
                    placeholder(&mut svg, w, h);
                }
            }
            "rectangle" | "frame" => {
                let r = if el["roundness"].is_object() {
                    a.min(b).min(16.)
                } else {
                    0.
                };
                write!(svg, r#"<rect width="{w}" height="{h}" rx="{r}"/>"#).unwrap();
            }
            "ellipse" => write!(svg, r#"<ellipse cx="{a}" cy="{b}" rx="{a}" ry="{b}"/>"#).unwrap(),
            "diamond" => write!(svg, r#"<polygon points="{a},0 {w},{b} {a},{h} 0,{b}"/>"#).unwrap(),
            "text" => {
                let family = match el["fontFamily"].as_u64().unwrap_or(5) {
                    5 | 1 => "GlintExcalifont, sans-serif",
                    3 | 8 => "monospace",
                    _ => "sans-serif",
                };
                let size = num(&el["fontSize"], 20.).clamp(1., 4096.);
                let line = size * num(&el["lineHeight"], 1.25);
                let (anchor, tx) = match el["textAlign"].as_str() {
                    Some("center") => ("middle", a),
                    Some("right") => ("end", w),
                    _ => ("start", 0.),
                };
                let label = el["text"].as_str().unwrap_or("");
                text.push_str(label);
                text.push(' ');
                for (i, row) in label.lines().enumerate() {
                    write!(svg,r#"<text x="{tx}" y="{}" text-anchor="{anchor}" font-size="{size}" font-family="{family}" fill="{stroke}" stroke="none" xml:space="preserve">{}</text>"#,size*0.881+i as f64*line,esc(row)).unwrap();
                }
            }
            "line" | "freedraw" | "arrow" => {
                let mut last = None;
                let mut direction = 0.;
                svg.push_str(r#"<polyline fill="none" points=""#);
                for (u, v) in points.iter().map(xy) {
                    if let Some((px, py)) = last {
                        direction = f64::atan2(v - py, u - px).to_degrees();
                    }
                    write!(svg, "{u},{v} ").unwrap();
                    last = Some((u, v));
                }
                svg.push_str("\"/>");
                if let Some((u, v)) = last
                    && el["endArrowhead"].is_string()
                {
                    write!(svg,r#"<path transform="translate({u} {v}) rotate({direction})" d="M-12 -6L0 0L-12 6" fill="none"/>"#).unwrap();
                }
            }
            _ => placeholder(&mut svg, w, h),
        }
        svg.push_str("</g>");
        if href.is_some() {
            svg.push_str("</a>");
        }
        if svg.len() > LIMIT * 2 {
            return Err("preview too large");
        }
    }
    if !left.is_finite() {
        return Err("no visible elements");
    }
    let bg = color(&scene["appState"]["viewBackgroundColor"], "#ffffff");
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" style="display:block;width:100%;max-height:70vh;background:{bg}" viewBox="{} {} {} {}">{svg}</svg>"#,
        left - 16.,
        top - 16.,
        right - left + 32.,
        bottom - top + 32.
    );
    Ok(Preview { svg, text })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn bounds(el: Value) -> Vec<f64> {
        let p = render(&serde_json::json!({"elements":[el]}), |_| None).unwrap();
        p.svg
            .split_once("viewBox=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect()
    }

    #[test]
    fn rotated_extents_include_only_the_shape_and_padding() {
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
        for (kind, radius) in [
            ("ellipse", 2000_f64.sqrt()),
            ("diamond", 60. / 2_f64.sqrt()),
        ] {
            let actual =
                bounds(serde_json::json!({"type":kind,"width":120,"height":40,"angle":FRAC_PI_4}));
            for (v, want) in actual.iter().zip([
                60. - radius - 16.,
                20. - radius - 16.,
                2. * radius + 32.,
                2. * radius + 32.,
            ]) {
                assert!((v - want).abs() < 1e-8);
            }
        }
        let line = bounds(
            serde_json::json!({"type":"line","x":160,"y":40,"points":[[0,0],[-80,-40]],"angle":FRAC_PI_2}),
        );
        for (v, want) in line.iter().zip([84., -36., 72., 112.]) {
            assert!((v - want).abs() < 1e-8);
        }
    }

    #[test]
    fn fields() {
        let doc = "## Drawing\r\n```json\r\n{\"elements\":[]}\r\n```";
        assert!(parse(doc, Limits::default()).is_ok());
        assert!(parse("broken", Limits::default()).is_err());
        assert!(!safe_raster("data:image/svg+xml;base64,AAAA"));
        assert!(!safe_raster("data:image/png;base64,AA\" onload=bad"));
    }
    #[test]
    fn compressed() {
        assert_eq!(
            decompress("BIUwNmD2AEDukCcwBMg=", LIMIT).unwrap(),
            "Hello world"
        );
        assert!(decompress("!", LIMIT).is_err());
    }
    #[test]
    fn legacy_and_compressed_sections() {
        let limits = Limits::default();
        let encoded = "N4IgLgngDgpiBcIYA8DGBDANgSwCYCd0B3EAGiUxgFsYA7MAZwQG1RJYFwUwyvkfEAGRgBzdKggACQLwbgKN2QAXwC6CoA==";
        let json = decompress(encoded, limits.decoded).unwrap();
        for doc in [
            format!("\u{feff}%%\r\n# Drawing\r\n{json}\r\n%%"),
            format!("## Drawing\n{encoded}"),
            format!("## Drawing\n```compressed-json\n{encoded}\n```"),
            format!("## Drawing\n```\n{json}\n```"),
        ] {
            assert_eq!(
                parse(&doc, limits).unwrap()["elements"][0]["text"],
                "Legacy 🖊"
            );
        }
        assert!(decompress(encoded, json.len() - 1).is_err());
        assert_eq!(decompress(encoded, json.len()).unwrap(), json);
        assert!(decompress(&encoded[..40], limits.decoded).is_err());
        assert!(decompress(&format!("{encoded}x"), limits.decoded).is_err());
        assert!(decompress("BIUwNmD2AEDukCcwBMg=", 5).is_err());
    }

    #[test]
    fn reject_wrong_formats_and_enforce_budgets() {
        let limits = Limits {
            elements: 1,
            ..Limits::default()
        };
        let scene = r#"{"elements":[{"type":"text"}]}"#;
        assert!(parse(scene, limits).is_ok());
        assert!(
            parse(
                scene,
                Limits {
                    source: scene.len() - 1,
                    ..limits
                }
            )
            .is_err()
        );
        assert!(
            parse(
                scene,
                Limits {
                    decoded: scene.len() - 1,
                    ..limits
                }
            )
            .is_err()
        );
        assert!(
            parse(r#"{"elements":[{"type":"line"},{"type":"arrow"}]}"#, limits)
                .unwrap_err()
                .contains("maxElements")
        );
        for bad in [
            r#"{"type":"other","elements":[]}"#,
            r#"{"elements":{}}"#,
            r#"{"elements":[null]}"#,
            "## Drawing notes\n{\"elements\":[]}",
            "## Drawing\n```json\n{}",
            "## Drawing\n```html\n{}\n```",
        ] {
            assert!(parse(bad, limits).is_err(), "{bad}");
        }
        let err = parse("{\nSECRET", limits).unwrap_err();
        assert!(err.contains("line 2") && !err.contains("SECRET"));
    }

    #[test]
    fn safe() {
        let s = serde_json::json!({"elements":[{"type":"text","text":"<script>","strokeColor":"url(x)","link":"obsidian://open"},{"isDeleted":true,"text":"SECRET","type":"text"}]});
        let p = render(&s, |_| None).unwrap();
        for bad in ["SECRET", "<script>", "url(", "obsidian:"] {
            assert!(!p.svg.contains(bad));
        }
    }
}
