//! Read-only scene projection. Never pass source JSON or arbitrary SVG to the browser.
use serde_json::Value;
use std::fmt::Write;
pub const LIMIT: usize = 16 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

// LZ-String reads base64 digits high bit first and codes low bit first.
// Entries point into the output to bound memory even for long repeated runs.
fn decompress(input: &str) -> Result<String> {
    let mut bits = input
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .flat_map(|c| {
            let digit = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
                .iter()
                .position(|&v| v == c);
            (0..6).rev().map(move |i| digit.map(|d| (d >> i) & 1))
        });
    let mut read = |n| {
        (0..n).try_fold(0usize, |v, i| {
            Ok::<usize, &'static str>(
                v | (bits.next().flatten().ok_or("invalid compressed-json")? << i),
            )
        })
    };
    let mut dict = vec![(0usize, 0usize); 3];
    let mut out = Vec::<u16>::new();
    let mut prev = None;
    let mut width = 2;
    loop {
        let code = read(width)?;
        let start = out.len();
        match code {
            2 => return String::from_utf16(&out).map_err(|_| "invalid UTF-16"),
            0 | 1 => {
                out.push(read(if code == 0 { 8 } else { 16 })? as u16);
                dict.push((start, 1));
            }
            _ if code == dict.len() && prev.is_some() => {
                let p = prev.unwrap();
                out.extend_from_within(p..);
                out.push(out[p]);
            }
            _ => {
                let &(p, n) = dict.get(code).ok_or("invalid dictionary reference")?;
                out.extend_from_within(p..p + n);
            }
        }
        if let Some(p) = prev {
            dict.push((p, start - p + 1));
        }
        if dict.len() >= 1 << width {
            width += 1;
        }
        if out.len() > LIMIT / 2 || dict.len() > 1_000_000 {
            return Err("decompression limit");
        }
        prev = Some(start);
    }
}

pub fn parse(body: &str) -> Result<Value> {
    if body.len() > LIMIT {
        return Err("drawing exceeds 16 MiB");
    }
    let data = body
        .rsplit_once("\n## Drawing")
        .or_else(|| body.rsplit_once("\n# Drawing"))
        .map_or(body, |(_, s)| s)
        .trim();
    let data = data
        .strip_prefix("## Drawing")
        .or_else(|| data.strip_prefix("# Drawing"))
        .unwrap_or(data)
        .trim();
    let decoded;
    let source = if let Some(fence) = data.strip_prefix("```") {
        let (lang, tail) = fence.split_once('\n').ok_or("missing drawing data")?;
        let (raw, _) = tail.split_once("```").ok_or("unclosed drawing fence")?;
        match lang.trim() {
            "compressed-json" => {
                decoded = decompress(raw)?;
                decoded.as_str()
            }
            "json" | "" => raw,
            _ => return Err("unknown drawing format"),
        }
    } else {
        data.trim_end_matches("%%").trim()
    };
    let scene: Value = serde_json::from_str(source).map_err(|_| "invalid drawing JSON")?;
    if scene["elements"]
        .as_array()
        .ok_or("missing elements")?
        .len()
        > 100_000
    {
        return Err("too many elements");
    }
    Ok(scene)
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
        assert!(parse(doc).is_ok());
        assert!(parse("broken").is_err());
        assert!(!safe_raster("data:image/svg+xml;base64,AAAA"));
        assert!(!safe_raster("data:image/png;base64,AA\" onload=bad"));
    }
    #[test]
    fn compressed() {
        assert_eq!(decompress("BIUwNmD2AEDukCcwBMg=").unwrap(), "Hello world");
        assert!(decompress("!").is_err());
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
