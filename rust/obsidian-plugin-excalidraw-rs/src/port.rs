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
// Rebuild a static, reference-free SVG. No source XML, CSS, ID, URL,
// animation, embedded document or metadata is carried into the page.
fn vector_node(node: roxmltree::Node, out: &mut String, depth: usize) -> Option<bool> {
    if depth > 48 || out.len() > LIMIT / 2 {
        return None;
    }
    let name = node.tag_name().name();
    if node
        .tag_name()
        .namespace()
        .is_some_and(|n| n != "http://www.w3.org/2000/svg")
    {
        return None;
    }
    match name {
        "svg" if depth == 0 => out.push_str(r#"<svg xmlns="http://www.w3.org/2000/svg""#),
        "g" | "path" | "rect" | "line" | "ellipse" | "circle" | "polygon" | "polyline" | "text"
        | "tspan"
            if depth > 0 =>
        {
            write!(out, "<{name}").ok()?
        }
        "title" | "desc" | "metadata" if depth > 0 => return Some(false),
        _ => return None,
    }
    for a in node.attributes() {
        if a.namespace().is_some() {
            return None;
        }
        let v = a.value().trim();
        let numeric = |b: u8| b.is_ascii_digit() || b" +-,.eE%".contains(&b);
        let valid = match a.name() {
            "id" | "version" | "role" | "aria-label" => continue,
            "width" | "height" | "x" | "y" | "x1" | "x2" | "y1" | "y2" | "cx" | "cy" | "rx"
            | "ry" | "r" | "viewBox" | "stroke-width" | "points" | "stroke-dasharray"
            | "font-size" => v.bytes().all(numeric),
            "opacity" | "stroke-opacity" | "fill-opacity" => {
                v.parse::<f64>().is_ok_and(|n| n > 0. && n <= 1.)
            }
            "d" => v
                .bytes()
                .all(|b| numeric(b) || b"MmZzLlHhVvCcSsQqTtAa".contains(&b)),
            "transform" => v.strip_suffix(')').is_some_and(|list| {
                list.split(')').all(|item| {
                    item.split_once('(').is_some_and(|(function, args)| {
                        matches!(
                            function.trim_matches([' ', ',']),
                            "translate" | "rotate" | "scale" | "matrix" | "skewX" | "skewY"
                        ) && args.bytes().all(numeric)
                    })
                })
            }),
            "fill" | "stroke" => {
                matches!(v, "none" | "white" | "black" | "transparent")
                    || v.strip_prefix('#').is_some_and(|s| {
                        matches!(s.len(), 3 | 4 | 6 | 8) && s.bytes().all(|b| b.is_ascii_hexdigit())
                    })
            }
            "stroke-linecap" | "stroke-linejoin" => {
                matches!(v, "round" | "square" | "butt" | "miter" | "bevel")
            }
            "fill-rule" => matches!(v, "evenodd" | "nonzero"),
            "text-anchor" => matches!(v, "start" | "middle" | "end"),
            _ => false,
        };
        if !valid {
            return None;
        }
        write!(out, r#" {}="{}""#, a.name(), v).ok()?;
    }
    out.push('>');
    let mut has_visual = !matches!(name, "svg" | "g" | "text" | "tspan");
    for child in node.children() {
        if child.is_element() {
            has_visual |= vector_node(child, out, depth + 1)?;
        } else if child.is_text() && matches!(name, "text" | "tspan") {
            has_visual |= !child.text()?.trim().is_empty();
            out.push_str(&esc(child.text()?));
        }
    }
    write!(out, "</{name}>").ok()?;
    Some(has_visual)
}

pub fn vector_preview(bytes: &[u8], walk: &mut Traversal) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if bytes.len() > LIMIT / 2 {
        return None;
    }
    walk.charge(bytes.len()).ok()?;
    let doc = roxmltree::Document::parse_with_options(
        std::str::from_utf8(bytes).ok()?,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 50000,
        },
    )
    .ok()?;
    let mut clean = String::new();
    if !vector_node(doc.root_element(), &mut clean, 0)? || clean.len() > LIMIT / 2 {
        return None;
    }
    Some(format!(
        "data:image/svg+xml;base64,{}",
        STANDARD.encode(clean)
    ))
}

pub struct DrawingImage {
    pub poster: String,
    animation: Option<String>,
}

impl From<String> for DrawingImage {
    fn from(poster: String) -> Self {
        Self {
            poster,
            animation: None,
        }
    }
}

impl DrawingImage {
    pub fn encoded_len(&self) -> usize {
        self.poster.len() + self.animation.as_ref().map_or(0, String::len)
    }
}

pub fn inline_preview(source: &str, walk: &mut Traversal) -> Option<DrawingImage> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (kind, data) = source.split_once(',')?;
    if kind == "data:image/svg+xml;base64" {
        return vector_preview(&STANDARD.decode(data).ok()?, walk).map(Into::into);
    }
    if matches!(kind, "data:image/gif;base64" | "data:image/webp;base64") {
        let bytes = STANDARD.decode(data).ok()?;
        let format = if kind == "data:image/gif;base64" {
            image::ImageFormat::Gif
        } else {
            image::ImageFormat::WebP
        };
        if image::guess_format(&bytes).ok()? != format {
            return None;
        }
        return motion_preview(&bytes, walk);
    }
    raster_preview(source, walk).map(Into::into)
}

fn pixel_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 << 20);
    limits
}

fn png_poster(pixels: &image::RgbaImage) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).ok()?;
    if png.get_ref().len() > LIMIT * 3 / 4 {
        return None;
    }
    Some(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png.into_inner())
    ))
}

// Only composited pixels, timing and repeat count reach the browser. A
// first-frame PNG stays usable without scripting and under reduced motion.
pub fn motion_preview(bytes: &[u8], walk: &mut Traversal) -> Option<DrawingImage> {
    use image::{ImageDecoder, ImageFormat};
    let input = std::io::Cursor::new(bytes);
    match image::guess_format(bytes).ok()? {
        ImageFormat::Gif => frames_preview(image::codecs::gif::GifDecoder::new(input).ok()?, walk),
        ImageFormat::WebP => {
            let mut decoder = image::codecs::webp::WebPDecoder::new(input).ok()?;
            if decoder.has_animation() {
                return frames_preview(decoder, walk);
            }
            decoder.set_limits(pixel_limits()).ok()?;
            let (w, h) = decoder.dimensions();
            if u64::from(w) * u64::from(h) > 8_388_608 {
                return None;
            }
            walk.charge(w as usize * h as usize * 4).ok()?;
            png_poster(
                &image::DynamicImage::from_decoder(decoder)
                    .ok()?
                    .into_rgba8(),
            )
            .map(Into::into)
        }
        _ => None,
    }
}

fn frames_preview<'a>(
    mut decoder: impl image::AnimationDecoder<'a> + image::ImageDecoder,
    walk: &mut Traversal,
) -> Option<DrawingImage> {
    use image::metadata::LoopCount;
    decoder.set_limits(pixel_limits()).ok()?;
    let (w, h) = decoder.dimensions();
    let pixels = u64::from(w) * u64::from(h);
    if !(1..=8_388_608).contains(&pixels) {
        return None;
    }
    let frame_bytes = pixels as usize * 4;
    let repeats = match decoder.loop_count() {
        LoopCount::Finite(n) => n.get(),
        LoopCount::Infinite => 0,
    };
    let mut input = decoder.into_frames();
    walk.charge(frame_bytes).ok()?;
    let first = input.next()?.ok()?;
    let mut preview = DrawingImage::from(png_poster(first.buffer())?);
    let mut frames = vec![first];
    // Do not retain a partial loop or allocate an unbounded frame vector.
    while frames.len() <= 128
        && (frames.len() + 1) * frame_bytes <= 32 << 20
        && walk.bytes >= frame_bytes
    {
        let Some(next) = input.next() else {
            if frames.len() > 1 {
                preview.animation =
                    encode_animation(&frames, repeats, LIMIT - preview.poster.len());
            }
            break;
        };
        walk.charge(frame_bytes).ok()?;
        let Ok(frame) = next else { break };
        if frame.buffer().dimensions() != (w, h) {
            break;
        }
        frames.push(frame);
    }
    Some(preview)
}

fn encode_animation(frames: &[image::Frame], repeats: u32, limit: usize) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (w, h) = frames.first()?.buffer().dimensions();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_animated(frames.len() as u32, repeats).ok()?;
    let mut writer = encoder.write_header().ok()?;
    for frame in frames {
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n / d.max(1);
        // GIF delays can exceed the 16-bit millisecond field.
        let (ticks, rate) = if ms <= 65535 {
            (ms as u16, 1000)
        } else if ms <= 655350 {
            ((ms / 10) as u16, 100)
        } else {
            ((ms / 1000).min(65535) as u16, 1)
        };
        writer.set_frame_delay(ticks, rate).ok()?;
        writer.write_image_data(frame.buffer().as_raw()).ok()?;
    }
    writer.finish().ok()?;
    if bytes.len() > limit * 3 / 4 {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub fn raster_preview(source: &str, walk: &mut Traversal) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use image::{ImageFormat, ImageReader};
    use std::io::Cursor;
    let (kind, body) = source.split_once(',')?;
    let format = match kind {
        "data:image/png;base64" => ImageFormat::Png,
        "data:image/jpeg;base64" => ImageFormat::Jpeg,
        "data:image/gif;base64" => ImageFormat::Gif,
        "data:image/webp;base64" => ImageFormat::WebP,
        _ => return None,
    };
    let bytes = STANDARD.decode(body).ok()?;
    if image::guess_format(&bytes).ok()? != format {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(pixel_limits());
    use image::ImageDecoder;
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 8_388_608 {
        return None;
    }
    walk.charge(usize::try_from(decoder.total_bytes()).ok()?)
        .ok()?;
    let pixels = image::DynamicImage::from_decoder(decoder)
        .ok()?
        .into_rgba8();
    png_poster(&pixels)
}

pub fn element_id(el: &Value) -> Option<&str> {
    el["id"].as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    })
}

fn visible(el: &Value) -> bool {
    ["hidden", "isDeleted"]
        .iter()
        .all(|key| el[*key].is_null() || el[*key] == false)
        && (el["opacity"].is_null() || el["opacity"].as_f64().is_some_and(|v| v > 0.))
}

/// Slides of the default presentation, following the pinned Slideshow script:
/// frames first, otherwise the first line that carries slideshow metadata.
/// Presenter notes and excluded slides stay out of the output.
/// shortcut: build animations are ignored and slides show their final state,
/// upgrade when step playback is needed.
fn slides(elements: &[Value]) -> Vec<Value> {
    let entry = |id: &str, title: &str, [x, y, w, h]: [f64; 4]| {
        let title: String = title.chars().take(200).collect();
        serde_json::json!({"id":id,"title":title,"box":[x, y, w.max(1.), h.max(1.)]})
    };
    let optional = |v: &Value, ok: fn(&Value) -> bool| v.is_null() || ok(v);
    let mut frames: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "frame" && visible(e))
        .enumerate()
        .map(|(i, e)| {
            let name = e["name"]
                .as_str()
                .map_or_else(|| format!("Frame {:02}", i + 1), str::to_owned);
            let meta = &e["customData"]["slideshow"];
            let order = meta["order"].as_u64().filter(|_| {
                meta["schemaVersion"] == 2
                    && meta["kind"] == "frame"
                    && optional(&meta["excluded"], Value::is_boolean)
                    && optional(&meta["notes"], Value::is_string)
                    && optional(&meta["deckName"], Value::is_string)
            });
            (order, name, e)
        })
        .collect();
    if !frames.is_empty() {
        // Ordered frames come first, the rest sort by name. Ties keep scene order.
        frames.sort_by(|(a, x, _), (b, y, _)| {
            (a.is_none(), a)
                .cmp(&(b.is_none(), b))
                .then_with(|| match a {
                    Some(_) => std::cmp::Ordering::Equal,
                    None => x.encode_utf16().cmp(y.encode_utf16()),
                })
        });
        return frames
            .iter()
            .filter(|(order, _, e)| {
                order.is_none() || e["customData"]["slideshow"]["excluded"] != true
            })
            .map(|(_, name, e)| {
                let rect = ["x", "y", "width", "height"].map(|key| num(&e[key], 0.));
                entry(element_id(e).unwrap_or(""), name, rect)
            })
            .collect();
    }
    let Some(path) = elements.iter().find(|e| visible(e) && deck(e)) else {
        return Vec::new();
    };
    let none = Vec::new();
    let points: Vec<_> = path["points"]
        .as_array()
        .unwrap_or(&none)
        .iter()
        .map(xy)
        .collect();
    let origin = (num(&path["x"], 0.), num(&path["y"], 0.));
    let pairs: Vec<_> = points
        .chunks_exact(2)
        .map(|p| [p[0], p[1]].map(|(x, y)| (x + origin.0, y + origin.1)))
        .collect();
    let records = path["customData"]["slideshow"]["slides"]
        .as_array()
        .unwrap_or(&none);
    pairs
        .iter()
        .enumerate()
        .filter_map(|(i, pair)| {
            // Records follow their saved corners when points were reordered.
            let record = records
                .iter()
                .find(|r| {
                    r["pair"].as_array().is_some_and(|saved| {
                        saved.len() == 2
                            && saved.iter().zip(pair).all(|(a, b)| {
                                let a = xy(a);
                                (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
                            })
                    })
                })
                .or_else(|| {
                    records
                        .get(i)
                        .filter(|r| records.len() == pairs.len() || r["pair"].is_null())
                })
                .unwrap_or(&Value::Null);
            if record["excluded"] == true {
                return None;
            }
            let [a, b] = *pair;
            let title = record["title"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("Slide {}", i + 1), str::to_owned);
            let rect = [
                a.0.min(b.0),
                a.1.min(b.1),
                (a.0 - b.0).abs(),
                (a.1 - b.1).abs(),
            ];
            Some(entry("", &title, rect))
        })
        .collect()
}

/// A line or arrow that upstream uses as a presentation path.
fn deck(el: &Value) -> bool {
    let meta = &el["customData"]["slideshow"];
    matches!(el["type"].as_str(), Some("line" | "arrow"))
        && meta["hidden"].is_boolean()
        && meta["originalProps"].is_object()
        && if meta["schemaVersion"].is_null() {
            meta["kind"].is_null()
        } else {
            meta["schemaVersion"] == 2 && meta["kind"] == "path" && meta["slides"].is_array()
        }
}

fn placeholder(svg: &mut String, w: f64, h: f64) {
    write!(svg,r##"<rect width="{w}" height="{h}" stroke-dasharray="4 4"/><text y="16" style="fill:#555" stroke="none">Unavailable</text>"##).unwrap();
}

// Resolve only catalogued vault paths. Denied entries stay in the index so a
// hidden sibling cannot silently redirect a reference to a different file.
#[derive(Default)]
pub struct PathIndex {
    exact: std::collections::HashMap<String, Option<String>>,
    short: std::collections::HashMap<String, Option<String>>,
}
impl PathIndex {
    pub fn insert(&mut self, path: &str, target: &str) {
        let key = path.strip_suffix(".md").unwrap_or(path).to_lowercase();
        let name = key.rsplit('/').next().unwrap_or_default().to_owned();
        for (map, k) in [(&mut self.exact, key), (&mut self.short, name)] {
            let slot = map.entry(k).or_insert_with(|| Some(target.to_owned()));
            if slot.as_deref() != Some(target) {
                *slot = None;
            }
        }
    }
    pub fn resolve(&self, owner: &str, reference: &str) -> Result<&str> {
        let path = reference
            .trim()
            .strip_suffix(".md")
            .unwrap_or(reference.trim())
            .to_lowercase();
        if path.is_empty()
            || path.chars().any(char::is_control)
            || path.contains(['\\', ':', '%', '\0'])
            || path.starts_with("//")
        {
            return Err("invalid vault path");
        }
        let absolute = path.starts_with('/');
        let mut parts = Vec::new();
        let parent = owner
            .rsplit_once('/')
            .map(|v| v.0)
            .unwrap_or("")
            .to_lowercase();
        if !absolute && !parent.is_empty() {
            parts.extend(parent.split('/'));
        }
        for part in path.trim_start_matches('/').split('/') {
            match part {
                ".." => {
                    parts.pop().ok_or("path outside vault")?;
                }
                "." => {}
                "" => return Err("invalid vault path"),
                _ => parts.push(part),
            }
        }
        let local = parts.join("/");
        let found = self.exact.get(&local).or_else(|| {
            if absolute || path.starts_with('.') || path.split('/').any(|s| s == ".." || s == ".") {
                None
            } else if path.contains('/') {
                self.exact.get(&path)
            } else {
                self.short.get(&path)
            }
        });
        found
            .ok_or("unavailable reference")?
            .as_deref()
            .ok_or("ambiguous reference")
    }
}

// Active ancestors, not a global visited set. A sibling may reuse a source.
pub struct Traversal {
    active: Vec<String>,
    depth: usize,
    remaining: usize,
    bytes: usize,
}
impl Traversal {
    pub fn new(root: &str, depth: usize) -> Self {
        Self {
            active: vec![root.to_owned()],
            depth,
            remaining: 4096,
            bytes: LIMIT * 4,
        }
    }
    pub fn nested<'a>(root: &str, depth: usize, parents: impl Iterator<Item = &'a str>) -> Self {
        let mut walk = Self::new(root, depth);
        walk.active.extend(parents.map(str::to_owned));
        walk
    }
    pub fn charge(&mut self, amount: usize) -> Result<()> {
        self.bytes = self
            .bytes
            .checked_sub(amount)
            .ok_or("transclusion input budget")?;
        Ok(())
    }
    pub fn visit<T, E: From<&'static str>>(
        &mut self,
        target: &str,
        run: impl FnOnce(&mut Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        if self.active.iter().any(|p| p == target) {
            return Err("circular transclusion".into());
        }
        if self.active.len() > self.depth {
            return Err("embed depth limit".into());
        }
        self.remaining = self.remaining.checked_sub(1).ok_or("dependency limit")?;
        self.active.push(target.to_owned());
        let result = run(self);
        self.active.pop();
        result
    }
}

// Remove unrelated elements before resolving dependencies or emitting SVG.
// Unknown selectors and ambiguous IDs never fall back to the full drawing.
pub fn subset(scene: &mut Value, fragment: &str) -> Result<()> {
    let elements = scene["elements"].as_array_mut().ok_or("missing elements")?;
    elements.retain(visible);
    if fragment.is_empty() {
        return Ok(());
    }
    let query = fragment.trim_start_matches('#').trim_start_matches('^');
    let (selector, padding) = if let Some((s, p)) = query.rsplit_once(",padding=") {
        (
            s,
            p.parse::<u16>().map_err(|_| "invalid selector padding")? as f64,
        )
    } else {
        (query, 0.)
    };
    let (mode, key) = selector.split_once('=').unwrap_or(("element", selector));
    if key.is_empty() {
        return Err("missing selector");
    }
    let mut matches = elements.iter().enumerate().filter(|(_, e)| {
        e["id"] == key
            || (e["type"] == "frame" && e["name"] == key)
            || e["text"].as_str().is_some_and(|s| {
                s.starts_with('#') && s.trim_start_matches('#').trim().eq_ignore_ascii_case(key)
            })
    });
    let (index, anchor) = matches.next().ok_or("unknown drawing selector")?;
    if matches.next().is_some() {
        return Err("ambiguous drawing selector");
    }
    let id = anchor["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing element ID")?
        .to_owned();
    match mode {
        "element" => {
            let chosen = elements.swap_remove(index);
            elements.clear();
            elements.push(chosen);
        }
        "frame" | "clippedframe" if anchor["type"] == "frame" => {
            // Preserve only the clipping geometry, never the frame's links or label.
            let clip = serde_json::json!({"type":"frame","id":id,"x":anchor["x"],"y":anchor["y"],
                "width":anchor["width"],"height":anchor["height"],"angle":anchor["angle"]});
            elements.retain(|e| e["frameId"] == id);
            if mode == "clippedframe" && !elements.is_empty() {
                elements.push(clip);
                scene["clippedSelection"] = Value::Bool(true);
                return Ok(());
            }
        }
        "group" => {
            let group = anchor["groupIds"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or("missing group")?
                .to_owned();
            elements.retain(|e| {
                e["groupIds"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|g| g == &group))
            });
        }
        "area" => {
            let x = num(&anchor["x"], 0.);
            let y = num(&anchor["y"], 0.);
            let right = x + num(&anchor["width"], 0.) + padding;
            let bottom = y + num(&anchor["height"], 0.) + padding;
            elements.retain(|e| {
                let ex = num(&e["x"], 0.);
                let ey = num(&e["y"], 0.);
                ex >= x - padding
                    && ey >= y - padding
                    && ex + num(&e["width"], 0.) <= right
                    && ey + num(&e["height"], 0.) <= bottom
            });
        }
        _ => return Err("unsupported drawing selector"),
    }
    if elements.is_empty() {
        return Err("empty drawing selection");
    }
    Ok(())
}

// Round the inversion before rotating hue, as in the pinned SVG exporter.
fn night_color(bg: &str) -> String {
    let Some(hex) = bg.strip_prefix('#') else {
        return "transparent".into();
    };
    let full = if hex.len() <= 4 {
        hex.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        hex.to_owned()
    };
    let channel = |i| {
        (0.93 * 255. - 0.86 * f64::from(u8::from_str_radix(&full[i..i + 2], 16).unwrap())).round()
    };
    let (r, g, b) = (channel(0), channel(2), channel(4));
    let l = 0.213 * r + 0.715 * g + 0.072 * b;
    let night = |v: f64| (2. * l - v).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{}",
        night(r),
        night(g),
        night(b),
        &full[6..]
    )
}

type Point = (f64, f64);
fn xy(p: &Value) -> Point {
    (num(&p[0], 0.), num(&p[1], 0.))
}

// Metrics from the pinned renderer's common/src/font-metadata.ts.
// Baselines center the font's ascent and descent inside the saved line box.
struct DrawingFont {
    family: &'static str,
    line_height: f64,
    center: f64,
    bundled: bool,
}

fn drawing_font(value: &Value) -> DrawingFont {
    let id = value
        .as_u64()
        .unwrap_or(if value.is_null() { 5 } else { 4 });
    let (family, units, ascent, descent, line_height, bundled) = match id {
        1 => (
            "GlintVirgil, GlintExcalifont, sans-serif",
            1000.,
            886.,
            374.,
            1.25,
            true,
        ),
        2 => (
            "Helvetica, Arial, sans-serif",
            2048.,
            1577.,
            471.,
            1.15,
            false,
        ),
        3 => ("Cascadia Code, monospace", 2048., 1900., 480., 1.2, false),
        6 => ("GlintNunito, sans-serif", 1000., 1011., 353., 1.25, true),
        7 => ("GlintLilita, sans-serif", 1000., 923., 220., 1.15, true),
        8 => ("GlintComicShanns, monospace", 1000., 750., 250., 1.25, true),
        9 => (
            "Liberation Sans, sans-serif",
            2048.,
            1854.,
            434.,
            1.15,
            false,
        ),
        10 => ("GlintAssistant, sans-serif", 2048., 1021., 287., 1.25, true),
        _ => (
            "GlintExcalifont, sans-serif",
            1000.,
            886.,
            374.,
            1.25,
            id == 5,
        ),
    };
    DrawingFont {
        family,
        line_height,
        center: (ascent - descent) / (2. * units),
        bundled,
    }
}

// Family names in drawings are lookup keys only. CSS names are generated
// from content hashes and URLs come from the publication catalog.
#[derive(Default)]
pub struct LocalFonts(std::collections::HashMap<String, LocalFace>);
struct LocalFace {
    family: String,
    url: String,
}

pub fn font_path(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "woff2" | "woff" | "ttf" | "otf"
        )
    })
}

pub fn font_header(path: &str, data: &[u8]) -> bool {
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    if data.len() < 12 {
        return false;
    }
    match ext.to_ascii_lowercase().as_str() {
        "woff2" | "woff" => {
            let woff2 = ext.eq_ignore_ascii_case("woff2");
            let length = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;
            let decoded = data
                .get(16..20)
                .map(|s| u32::from_be_bytes(s.try_into().unwrap()) as usize)
                .unwrap_or_default();
            data.len() >= if woff2 { 48 } else { 44 }
                && data.starts_with(if woff2 { b"wOF2" } else { b"wOFF" })
                && length == data.len()
                && (1..=LIMIT * 4).contains(&decoded)
        }
        "ttf" | "otf" => {
            let tables = u16::from_be_bytes([data[4], data[5]]) as usize;
            tables > 0
                && 12 + tables * 16 <= data.len()
                && data.starts_with(if ext.eq_ignore_ascii_case("ttf") {
                    b"\x00\x01\x00\x00"
                } else {
                    b"OTTO"
                })
        }
        _ => false,
    }
}

impl LocalFonts {
    pub fn insert(&mut self, key: &str, route: &str, digest: &[u8; 32]) -> Result<()> {
        if !route.starts_with('/')
            || route.starts_with("//")
            || route.contains('\\')
            || route.split('/').any(|part| matches!(part, "." | ".."))
            || route.len() > 4096
        {
            return Err("invalid font route");
        }
        let mut url = String::new();
        for byte in route.bytes() {
            if byte.is_ascii_alphanumeric() || b"/._~-".contains(&byte) {
                url.push(byte as char);
            } else {
                write!(url, "%{byte:02X}").unwrap();
            }
        }
        let mut family = String::from("GlintLocal");
        for byte in &digest[..16] {
            write!(family, "{byte:02x}").unwrap();
        }
        write!(url, "?v={family}").unwrap();
        self.0.insert(key.to_owned(), LocalFace { family, url });
        Ok(())
    }

    fn get(&self, value: &Value) -> Option<&LocalFace> {
        let key = if value.as_u64() == Some(4) {
            "4"
        } else {
            value.as_str()?
        };
        self.0.get(key)
    }

    pub fn available(&self, value: &Value) -> bool {
        drawing_font(value).bundled || self.get(value).is_some()
    }
}

fn rotate((x, y): Point, (a, b): Point, angle: f64) -> Point {
    let (s, c) = angle.sin_cos();
    (a + (x - a) * c - (y - b) * s, b + (x - a) * s + (y - b) * c)
}

fn text_metrics(el: &Value) -> (f64, f64) {
    let size = num(&el["fontSize"], 20.).clamp(1., 4096.);
    let font = drawing_font(&el["fontFamily"]);
    let line = size * num(&el["lineHeight"], font.line_height).clamp(0.5, 10.);
    (size, line)
}

fn element_height(el: &Value) -> f64 {
    // Some plugin exports store zero height until the label is measured.
    // Recover the line box before positioning or rotating the element.
    if el["type"] == "text" && num(&el["height"], 0.) <= 0. {
        let (_, line) = text_metrics(el);
        let rows = el["text"].as_str().unwrap_or("").split('\n').count();
        (line * rows as f64).min(1e7)
    } else {
        num(&el["height"], 1.).abs()
    }
}

fn midpoint(a: Point, b: Point) -> Point {
    ((a.0 + b.0) / 2., (a.1 + b.1) / 2.)
}

fn point_center(points: &[Point]) -> Point {
    let (mut left, mut top) = points[0];
    let (mut right, mut bottom) = (left, top);
    for &(x, y) in points {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    midpoint((left, top), (right, bottom))
}

struct Binding<'a> {
    shape: &'a Value,
    focus: Point,
    center: Point,
    angle: f64,
    inside: bool,
}

impl<'a> Binding<'a> {
    fn read(binding: &Value, objects: &std::collections::HashMap<&str, &'a Value>) -> Option<Self> {
        let shape = *objects.get(binding["elementId"].as_str()?)?;
        if !matches!(
            shape["type"].as_str(),
            Some("rectangle" | "ellipse" | "diamond" | "image" | "text")
        ) {
            return None;
        }
        let inside = match binding["mode"].as_str()? {
            "inside" => true,
            "orbit" => false,
            _ => return None,
        };
        let ratio = &binding["fixedPoint"];
        let fx = ratio[0].as_f64()?.clamp(-10., 10.);
        let fy = ratio[1].as_f64()?.clamp(-10., 10.);
        let (x, y, w, h) = (
            num(&shape["x"], 0.),
            num(&shape["y"], 0.),
            num(&shape["width"], 0.),
            num(&shape["height"], 0.),
        );
        if w <= 0. || h <= 0. {
            return None;
        }
        let center = (x + w / 2., y + h / 2.);
        let angle = num(&shape["angle"], 0.);
        let focus = rotate((x + fx * w, y + fy * h), center, angle);
        Some(Self {
            shape,
            focus,
            center,
            angle,
            inside,
        })
    }

    fn endpoint(&self, other: Point) -> Point {
        if self.inside {
            return self.focus;
        }
        // In the target's own coordinates find where the segment leaves its
        // expanded outline. A focus outside the shape keeps its saved offset.
        let gap = 5. + num(&self.shape["strokeWidth"], 2.).clamp(0., 100.) / 2.;
        let a = num(&self.shape["width"], 0.) / 2. + gap;
        let b = num(&self.shape["height"], 0.) / 2. + gap;
        let inside = |(x, y): Point| {
            let u = (x - self.center.0).abs() / a;
            let v = (y - self.center.1).abs() / b;
            match self.shape["type"].as_str() {
                Some("ellipse") => u * u + v * v <= 1.,
                Some("diamond") => u + v <= 1.,
                _ => u.max(v) <= 1.,
            }
        };
        let from = rotate(self.focus, self.center, -self.angle);
        let to = rotate(other, self.center, -self.angle);
        if !inside(from) || inside(to) {
            return self.focus;
        }
        let along = |t: f64| (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        let (mut low, mut high) = (0., 1.);
        for _ in 0..44 {
            let mid = (low + high) / 2.;
            if inside(along(mid)) {
                low = mid
            } else {
                high = mid
            }
        }
        rotate(along(low), self.center, self.angle)
    }
}

// Keep saved waypoints for legacy bindings and absent or filtered targets.
// Cache distances once so many labels cannot rescan a long arrow per label.
struct ArrowRoute {
    points: Vec<Point>,
    // The visible path, sampled `stride` times per segment when curved.
    trace: Vec<Point>,
    stride: usize,
    lengths: Vec<f64>,
    ops: Vec<sketch::Op>,
    bounds: (Point, Point),
    center: Point,
}

impl ArrowRoute {
    fn new(
        el: &Value,
        raw: &[Value],
        objects: &std::collections::HashMap<&str, &Value>,
    ) -> Result<Self> {
        let mut points: Vec<_> = raw.iter().map(xy).collect();
        let last = points.len() - 1;
        let (x, y) = (num(&el["x"], 0.), num(&el["y"], 0.));
        let global = |(u, v): Point| (x + u, y + v);
        let start = Binding::read(&el["startBinding"], objects);
        let end = Binding::read(&el["endBinding"], objects);
        // Rotated routes already have saved local points around their own
        // pivot. Replacing an endpoint would also change that pivot.
        if num(&el["angle"], 0.) == 0. && (start.is_some() || end.is_some()) {
            let start_target = if last == 1 {
                end.as_ref().map(|b| b.focus)
            } else {
                None
            }
            .unwrap_or_else(|| global(points[1]));
            let end_target = if last == 1 {
                start.as_ref().map(|b| b.focus)
            } else {
                None
            }
            .unwrap_or_else(|| global(points[last - 1]));
            let horizontal = |p: Point, q: Point| (p.0 - q.0).abs() >= (p.1 - q.1).abs();
            let first_horizontal = horizontal(points[0], points[1]);
            let last_horizontal = horizontal(points[last], points[last - 1]);
            for (index, neighbor, binding, target, horizontal) in [
                (0, 1, start, start_target, first_horizontal),
                (last, last - 1, end, end_target, last_horizontal),
            ] {
                let Some(binding) = binding else { continue };
                let (u, v) = binding.endpoint(target);
                // Saved endpoints are rounded. Replace only stale ones.
                if (u - x - points[index].0).hypot(v - y - points[index].1) < 1. {
                    continue;
                }
                points[index] = (u - x, v - y);
                if el["elbowed"] == true && last > 1 {
                    if horizontal {
                        points[neighbor].1 = v - y
                    } else {
                        points[neighbor].0 = u - x
                    }
                }
            }
            if el["elbowed"] == true
                && last == 1
                && points[0].0 != points[1].0
                && points[0].1 != points[1].1
            {
                let corner = if first_horizontal {
                    (points[1].0, points[0].1)
                } else {
                    (points[0].0, points[1].1)
                };
                points.insert(1, corner);
            }
        }
        let ops = sketch::linear(el, &points, &sketch::Paint::default())?.ops;
        let bounds = sketch::bounds(&ops, |p| p).unwrap_or((points[0], points[0]));
        let center = midpoint(bounds.0, bounds.1);
        let mut trace = vec![points[0]];
        let mut stride = 1;
        if sketch::curved(el) {
            stride = if points.len() < 1024 { 64 } else { 4 };
            let mut from = points[0];
            for (a, b, c) in sketch::smooth(&points) {
                for i in 1..=stride {
                    let t = i as f64 / stride as f64;
                    trace.push(sketch::cubic([from, a, b, c], t));
                }
                from = c;
            }
        } else {
            trace.extend(&points[1..]);
        }
        let mut lengths = Vec::with_capacity(trace.len());
        lengths.push(0.);
        for pair in trace.windows(2) {
            let [(x, y), (u, v)] = [pair[0], pair[1]];
            lengths.push(lengths.last().unwrap() + (x - u).hypot(y - v));
        }
        Ok(Self {
            points,
            trace,
            stride,
            lengths,
            ops,
            bounds,
            center,
        })
    }

    // Cut the label out of the arrow only. A paper-colored rectangle would
    // hide objects below the arrow and would be wrong on transparent paper.
    fn label_mask(&self, arrow: &Value, labels: &[&Value]) -> Result<String> {
        let angle = num(&arrow["angle"], 0.);
        let mut holes = String::new();
        for label in labels {
            let (x, y) = self.label_center(arrow, label["labelPosition"].as_f64());
            let (cx, cy) = rotate(
                (x - num(&arrow["x"], 0.), y - num(&arrow["y"], 0.)),
                self.center,
                -angle,
            );
            let w = num(&label["width"], 1.).abs() + 10.;
            let h = element_height(label) + 10.;
            let relative = (num(&label["angle"], 0.) - angle).to_degrees();
            write!(holes,r##"<rect x="{}" y="{}" width="{w}" height="{h}" transform="rotate({relative} {cx} {cy})" fill="#000" stroke="none"/>"##,cx-w/2.,cy-h/2.).unwrap();
            if holes.len() > LIMIT * 2 {
                return Err("preview too large");
            }
        }
        // User-space bounds keep horizontal and vertical arrows visible even
        // when their geometric bounding box has zero height or width.
        let padding = 64. + num(&arrow["strokeWidth"], 2.).clamp(0., 100.) * 2.;
        let (left, top) = (self.bounds.0.0 - padding, self.bounds.0.1 - padding);
        let region = format!(
            r#"x="{left}" y="{top}" width="{}" height="{}""#,
            2. * (self.center.0 - left),
            2. * (self.center.1 - top)
        );
        let id = fragment_id("arrow", &(&region, &holes));
        Ok(format!(
            r##"<defs><mask id="{id}" maskUnits="userSpaceOnUse" {region}><rect {region} fill="#fff" stroke="none"/>{holes}</mask></defs><g mask="url(#{id})">"##
        ))
    }

    fn label_center(&self, parent: &Value, position: Option<f64>) -> Point {
        let n = self.points.len();
        let total = self.lengths[self.lengths.len() - 1];
        let distance = if let Some(position) = position {
            total * position.clamp(0., 1.)
        } else if n % 2 == 0 {
            let i = (n / 2 - 1) * self.stride;
            (self.lengths[i] + self.lengths[i + self.stride]) / 2.
        } else {
            self.lengths[(n / 2) * self.stride]
        };
        let i = self
            .lengths
            .partition_point(|&s| s < distance)
            .saturating_sub(1);
        let span = self.lengths[i + 1] - self.lengths[i];
        let t = if span > 0. {
            (distance - self.lengths[i]) / span
        } else {
            0.
        };
        let (x, y) = self.trace[i];
        let (u, v) = self.trace[i + 1];
        let (px, py) = rotate(
            (x + (u - x) * t, y + (v - y) * t),
            self.center,
            num(&parent["angle"], 0.),
        );
        (px + num(&parent["x"], 0.), py + num(&parent["y"], 0.))
    }
}

// Seeded geometry ported from the pinned MIT renderer: sloppy/src, element/src/shape.ts
// and element/src/bounds.ts. Random draws happen in the same order as upstream,
// because every later coordinate depends on the number of earlier draws.
mod sketch {
    use super::{LIMIT, Point, Result, num, rotate};
    use serde_json::Value;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    use std::fmt::Write;

    #[derive(Clone, Copy)]
    pub enum Op {
        Move(Point),
        Line(Point),
        Curve(Point, Point, Point),
    }

    #[derive(Clone, Copy)]
    pub enum Seg {
        Line(Point),
        Curve(Point, Point, Point),
    }

    pub enum Fill {
        None,
        Solid { path: String, evenodd: bool },
        Hatch(String),
        // Too many strokes to emit. The caller repeats a compact SVG pattern.
        Dense(Vec<Point>),
    }

    pub struct Drawing {
        pub ops: Vec<Op>,
        pub fill: Fill,
    }

    fn lerp(a: Point, b: Point, t: f64) -> Point {
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }
    fn dist(a: Point, b: Point) -> f64 {
        (a.0 - b.0).hypot(a.1 - b.1)
    }

    // Number.toFixed(2) rounds exact ties away from zero, unlike Rust.
    fn fixed(out: &mut String, v: f64) {
        let eighths = v * 8.;
        let v = if eighths.fract() == 0. && eighths % 2. != 0. {
            v + 0.001_f64.copysign(v)
        } else {
            v
        };
        let start = out.len();
        write!(out, "{v:.2}").unwrap();
        let kept = out[start..]
            .trim_end_matches('0')
            .trim_end_matches('.')
            .len();
        out.truncate(start + kept);
        if &out[start..] == "-0" {
            out.replace_range(start.., "0");
        }
    }

    fn pair(out: &mut String, p: Point) {
        fixed(out, p.0);
        out.push(' ');
        fixed(out, p.1);
    }

    pub fn data(ops: &[Op]) -> Result<String> {
        let mut out = String::new();
        for op in ops {
            match *op {
                Op::Move(p) => {
                    out.push('M');
                    pair(&mut out, p);
                }
                Op::Line(p) => {
                    out.push('L');
                    pair(&mut out, p);
                }
                Op::Curve(a, b, c) => {
                    out.push('C');
                    pair(&mut out, a);
                    out.push(' ');
                    pair(&mut out, b);
                    out.push(' ');
                    pair(&mut out, c);
                }
            }
            if out.len() > LIMIT * 2 {
                return Err("preview too large");
            }
        }
        Ok(out)
    }

    fn merged(ops: &[Op], close: bool) -> Vec<Op> {
        ops.iter()
            .enumerate()
            .filter_map(|(i, op)| match *op {
                Op::Move(p) if i > 0 => close.then_some(Op::Line(p)),
                op => Some(op),
            })
            .collect()
    }

    // Exact extents of the emitted cubic curves, optionally rotated.
    pub fn bounds(ops: &[Op], map: impl Fn(Point) -> Point) -> Option<(Point, Point)> {
        let mut low = (f64::INFINITY, f64::INFINITY);
        let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut include = |(x, y): Point| {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        };
        let mut from = (0., 0.);
        for op in ops {
            match *op {
                Op::Move(p) | Op::Line(p) => from = p,
                Op::Curve(a, b, c) => {
                    let (p0, p1, p2, p3) = (map(from), map(a), map(b), map(c));
                    from = c;
                    include(p0);
                    include(p3);
                    let at = |t: f64| cubic([p0, p1, p2, p3], t);
                    let roots = |a: f64, b: f64, c: f64, d: f64| {
                        let (i, j, k) = (b - a, c - b, d - c);
                        let qa = 3. * i - 6. * j + 3. * k;
                        let qb = 6. * j - 6. * i;
                        let qc = 3. * i;
                        let root = (qb * qb - 4. * qa * qc).sqrt();
                        if qa == 0. {
                            [-qc / qb, f64::NAN]
                        } else {
                            [(-qb + root) / (2. * qa), (-qb - root) / (2. * qa)]
                        }
                    };
                    for t in roots(p0.0, p1.0, p2.0, p3.0) {
                        if (0. ..=1.).contains(&t) {
                            include((at(t).0, p0.1));
                        }
                    }
                    for t in roots(p0.1, p1.1, p2.1, p3.1) {
                        if (0. ..=1.).contains(&t) {
                            include((p0.0, at(t).1));
                        }
                    }
                }
            }
        }
        low.0.is_finite().then_some((low, high))
    }

    fn simplify(points: &[Point], tolerance: f64) -> Vec<Point> {
        // shortcut: quadratic in the worst case, raise the cap with a spatial index
        if points.len() < 2 || points.len() > 16384 {
            return points.to_vec();
        }
        let mut out = vec![points[0]];
        let mut stack = vec![(0, points.len() - 1)];
        while let Some((start, end)) = stack.pop() {
            let (a, b) = (points[start], points[end]);
            let length = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
            let (mut max, mut index) = (0., start);
            for (i, &p) in points.iter().enumerate().take(end).skip(start + 1) {
                let t = if length == 0. {
                    0.
                } else {
                    (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / length).clamp(0., 1.)
                };
                let d = dist(p, lerp(a, b, t));
                if d > max {
                    (max, index) = (d, i);
                }
            }
            if max > tolerance {
                stack.push((index, end));
                stack.push((start, index));
            } else {
                out.push(b);
            }
        }
        out
    }

    fn flatten(p: [Point; 4], tolerance: f64, out: &mut Vec<Point>) {
        let [a, b, c, d] = p;
        let far = |a: f64, b: f64, c: f64, d: f64| {
            (3. * b - 2. * a - d)
                .powi(2)
                .max((3. * c - 2. * d - a).powi(2))
        };
        if far(a.0, b.0, c.0, d.0) + far(a.1, b.1, c.1, d.1) < tolerance || out.len() > LIMIT / 64 {
            if out.last().is_none_or(|&last| dist(last, a) > 1.) {
                out.push(a);
            }
            out.push(d);
            return;
        }
        let (q1, q2, q3) = (lerp(a, b, 0.5), lerp(b, c, 0.5), lerp(c, d, 0.5));
        let (r1, r2) = (lerp(q1, q2, 0.5), lerp(q2, q3, 0.5));
        let mid = lerp(r1, r2, 0.5);
        flatten([a, q1, r1, mid], tolerance, out);
        flatten([mid, r2, q3, d], tolerance, out);
    }

    fn catmull(points: &[Point], ops: &mut Vec<Op>) {
        ops.push(Op::Move(points[1]));
        for p in points.windows(4) {
            let handle =
                |a: Point, b: Point, c: Point| (a.0 + (b.0 - c.0) / 6., a.1 + (b.1 - c.1) / 6.);
            ops.push(Op::Curve(
                handle(p[1], p[2], p[0]),
                handle(p[2], p[1], p[3]),
                p[2],
            ));
        }
    }

    #[derive(Clone)]
    pub struct Pen {
        seed: i32,
        state: i32,
        rough: f64,
        double: bool,
        preserve: bool,
    }

    impl Pen {
        fn new(seed: i32, rough: f64, double: bool, preserve: bool) -> Self {
            // Upstream treats zero as a request for a nondeterministic seed.
            let seed = if seed == 0 { 1 } else { seed };
            Self {
                seed,
                state: seed,
                rough,
                double,
                preserve,
            }
        }
        fn next(&mut self) -> f64 {
            self.state = self.state.wrapping_mul(48271);
            f64::from(self.state & 0x7fff_ffff) / 2147483648.
        }
        fn range(&mut self, min: f64, max: f64) -> f64 {
            self.rough * (self.next() * (max - min) + min)
        }
        fn jitter(&mut self, x: f64) -> f64 {
            self.range(-x, x)
        }
        fn near(&mut self, p: Point, x: f64) -> Point {
            let u = p.0 + self.jitter(x);
            (u, p.1 + self.jitter(x))
        }

        fn edge(&mut self, a: Point, b: Point, overlay: bool, ops: &mut Vec<Op>) {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let length = (dx * dx + dy * dy).sqrt();
            let gain = if length < 200. {
                1.
            } else if length > 500. {
                0.4
            } else {
                -0.0016668 * length + 1.233334
            };
            let mut offset = if 400. > length * length {
                length / 10.
            } else {
                2.
            };
            if overlay {
                offset /= 2.;
            }
            let rough = self.rough;
            let diverge = 0.2 + self.next() * 0.2;
            self.rough *= gain;
            let bow = (self.jitter(2. * dy / 200.), self.jitter(-2. * dx / 200.));
            let end = |pen: &mut Self, p| if pen.preserve { p } else { pen.near(p, offset) };
            ops.push(Op::Move(end(self, a)));
            let along = |t: f64| (bow.0 + a.0 + dx * t, bow.1 + a.1 + dy * t);
            let first = self.near(along(diverge), offset);
            let second = self.near(along(2. * diverge), offset);
            let last = end(self, b);
            ops.push(Op::Curve(first, second, last));
            self.rough = rough;
        }

        fn line(&mut self, a: Point, b: Point, ops: &mut Vec<Op>) {
            self.edge(a, b, false, ops);
            if self.double {
                self.edge(a, b, true, ops);
            }
        }

        fn polyline(&mut self, points: &[Point], close: bool) -> Vec<Op> {
            let mut ops = Vec::new();
            for p in points.windows(2) {
                self.line(p[0], p[1], &mut ops);
            }
            if close && points.len() > 2 {
                self.line(points[points.len() - 1], points[0], &mut ops);
            }
            ops
        }

        fn curve(&mut self, points: &[Point]) -> Vec<Op> {
            let mut ops = Vec::new();
            let mut pass = |pen: &mut Self, offset: f64| {
                let mut near = vec![pen.near(points[0], offset)];
                near.extend(points.iter().map(|&p| pen.near(p, offset)));
                near.push(pen.near(points[points.len() - 1], offset));
                if points.len() == 1 {
                    pen.line(near[0], near[1], &mut ops);
                } else {
                    catmull(&near, &mut ops);
                }
            };
            pass(self, 1. + self.rough * 0.2);
            if self.double {
                let seed = self.seed.wrapping_add(1);
                let mut second = Self::new(seed, self.rough, self.double, self.preserve);
                pass(&mut second, 1.5 * (1. + self.rough * 0.22));
            }
            ops
        }

        fn path(&mut self, start: Point, segments: &[Seg]) -> Vec<Op> {
            let mut ops = Vec::new();
            let mut from = start;
            for segment in segments {
                match *segment {
                    Seg::Line(p) => {
                        self.line(from, p, &mut ops);
                        from = p;
                    }
                    Seg::Curve(a, b, c) => {
                        for (i, offset) in [2., 2.3].into_iter().enumerate() {
                            if i == 1 && !self.double {
                                break;
                            }
                            let begin = if i == 0 || self.preserve {
                                from
                            } else {
                                self.near(from, 2.)
                            };
                            ops.push(Op::Move(begin));
                            let end = if self.preserve {
                                c
                            } else {
                                self.near(c, offset)
                            };
                            let first = self.near(a, offset);
                            ops.push(Op::Curve(first, self.near(b, offset), end));
                        }
                        from = c;
                    }
                }
            }
            ops
        }

        fn radii(&mut self, w: f64, h: f64, fit: f64) -> (f64, f64, f64) {
            let (rx, ry) = (w / 2., h / 2.);
            let root = (TAU * ((rx * rx + ry * ry) / 2.).sqrt()).sqrt();
            let steps = (9. / 200_f64.sqrt() * root).max(9.).ceil();
            let rx = rx + self.jitter(rx * fit);
            let ry = ry + self.jitter(ry * fit);
            (rx, ry, TAU / steps)
        }

        fn ring(
            &mut self,
            c: Point,
            (rx, ry, step): (f64, f64, f64),
            offset: f64,
            overlap: f64,
            ops: &mut Vec<Op>,
        ) -> Vec<Point> {
            let at = |angle: f64, scale: f64| {
                (
                    c.0 + scale * rx * angle.cos(),
                    c.1 + scale * ry * angle.sin(),
                )
            };
            let mut all = Vec::new();
            let mut core = Vec::new();
            if self.rough == 0. {
                let step = step / 4.;
                all.push(at(-step, 1.));
                let mut angle = 0.;
                while angle <= TAU {
                    core.push(at(angle, 1.));
                    angle += step;
                }
                all.extend(&core);
                all.extend([at(0., 1.), at(step, 1.)]);
            } else {
                let start = self.jitter(0.5) - FRAC_PI_2;
                all.push(self.near(at(start - step, 0.9), offset));
                let mut angle = start;
                while angle < TAU + start - 0.01 {
                    core.push(self.near(at(angle, 1.), offset));
                    angle += step;
                }
                all.extend(&core);
                for (angle, scale) in [
                    (start + TAU + overlap * 0.5, 1.),
                    (start + overlap, 0.98),
                    (start + overlap * 0.5, 0.9),
                ] {
                    all.push(self.near(at(angle, scale), offset));
                }
            }
            catmull(&all, ops);
            core
        }

        fn ellipse(&mut self, c: Point, radii: (f64, f64, f64)) -> (Vec<Op>, Vec<Point>) {
            let mut ops = Vec::new();
            let max = self.range(0.4, 1.);
            let overlap = radii.2 * self.range(0.1, max);
            let core = self.ring(c, radii, 1., overlap, &mut ops);
            if self.double && self.rough != 0. {
                self.ring(c, radii, 1.5, 0., &mut ops);
            }
            (ops, core)
        }

        // Independent streams keep the arc stable while its sweep changes.
        fn stream(&self, stream: u32) -> Self {
            let mut seed = (self.seed as u32 ^ (stream + 1).wrapping_mul(0x9e37_79b1))
                .wrapping_mul(0x85eb_ca6b);
            seed = ((seed ^ (seed >> 15)) >> 1) | 1;
            Self::new(seed as i32, self.rough, self.double, self.preserve)
        }

        fn arc(
            &mut self,
            c: Point,
            (rx, ry, step): (f64, f64, f64),
            (start, sweep): (f64, f64),
            offset: f64,
        ) -> (Vec<Op>, Vec<Point>) {
            let step = if self.rough == 0. { step / 4. } else { step };
            let mut steps = (sweep / step).floor();
            let mut rest = sweep / step - steps;
            if rest < 1e-9 && steps > 0. {
                steps -= 1.;
                rest = 1.;
            }
            let at = |i: f64| {
                let (sin, cos) = (start + i * step).sin_cos();
                (c.0 + rx * cos, c.1 + ry * sin)
            };
            let mut points = vec![self.near(at(-1.), offset)];
            points.push(if self.preserve {
                at(0.)
            } else {
                self.near(at(0.), offset)
            });
            for i in 1..=steps as usize {
                let (dx, dy) = self.near((0., 0.), offset);
                let settled = (sweep / step - i as f64).min(1.);
                let (x, y) = at(i as f64);
                points.push((x + dx * settled, y + dy * settled));
            }
            points.extend([at(steps + 1.), at(steps + 2.)]);
            let mut ops = Vec::new();
            catmull(&points, &mut ops);
            let end = {
                let (sin, cos) = (start + sweep).sin_cos();
                (c.0 + rx * cos, c.1 + ry * sin)
            };
            let from = points[points.len() - 3];
            if let Some(Op::Curve(a, b, to)) = ops.pop() {
                let (p, q, r) = (lerp(from, a, rest), lerp(a, b, rest), lerp(b, to, rest));
                let (u, v) = (lerp(p, q, rest), lerp(q, r, rest));
                let cut = lerp(u, v, rest);
                ops.push(Op::Curve(
                    p,
                    (u.0 + end.0 - cut.0, u.1 + end.1 - cut.1),
                    end,
                ));
            }
            let mut core = points[1..points.len() - 2].to_vec();
            core.push(end);
            (ops, core)
        }

        fn solid(&mut self, points: &[Point]) -> Result<String> {
            let ops: Vec<_> = points
                .iter()
                .enumerate()
                .map(|(i, &p)| {
                    let p = self.near(p, 2.);
                    if i == 0 { Op::Move(p) } else { Op::Line(p) }
                })
                .collect();
            data(&ops)
        }

        fn hatch(&mut self, area: Vec<Point>, style: &str, gap: f64) -> Result<Fill> {
            let gap = gap.max(0.1);
            let double = std::mem::replace(&mut self.double, true);
            let mut polygon = area.clone();
            let mut ops = Vec::new();
            for angle in [49_f64, 139.]
                .into_iter()
                .take(if style == "cross-hatch" { 2 } else { 1 })
            {
                let step = if self.rough >= 1. && self.next() > 0.7 {
                    gap
                } else {
                    1.
                };
                let Some(lines) = scan(&mut polygon, gap, angle, step) else {
                    self.double = double;
                    return Ok(Fill::Dense(area));
                };
                let (sin, cos) = (PI / 180. * -41.).sin_cos();
                let shift = (gap * 0.5 * cos, gap * 0.5 * sin);
                for (a, b) in lines {
                    if style != "zigzag" {
                        self.line(a, b, &mut ops);
                    } else if a != b {
                        self.line((a.0 - shift.0, a.1 + shift.1), b, &mut ops);
                        self.line((a.0 + shift.0, a.1 - shift.1), b, &mut ops);
                    }
                }
            }
            self.double = double;
            Ok(Fill::Hatch(data(&ops)?))
        }
    }

    fn turn(p: &mut Point, degrees: f64) {
        let (sin, cos) = (PI / 180. * degrees).sin_cos();
        *p = (p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos);
    }

    // Active-edge scanline fill. None means the result would exceed the budget.
    fn scan(polygon: &mut [Point], gap: f64, angle: f64, step: f64) -> Option<Vec<(Point, Point)>> {
        struct Edge {
            top: f64,
            bottom: f64,
            x: f64,
            slope: f64,
        }
        polygon.iter_mut().for_each(|p| turn(p, angle));
        let mut edges: Vec<_> = polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .filter(|(a, b)| a.1 != b.1)
            .map(|(a, b)| Edge {
                top: a.1.min(b.1),
                bottom: a.1.max(b.1),
                x: if a.1 < b.1 { a.0 } else { b.0 },
                slope: (b.0 - a.0) / (b.1 - a.1),
            })
            .collect();
        polygon.iter_mut().for_each(|p| turn(p, -angle));
        edges.sort_by(|a, b| {
            a.top
                .total_cmp(&b.top)
                .then(a.x.total_cmp(&b.x))
                .then(a.bottom.total_cmp(&b.bottom))
        });
        let mut lines = Vec::new();
        let mut waiting = edges.into_iter().peekable();
        let Some(mut y) = waiting.peek().map(|e| e.top) else {
            return Some(lines);
        };
        let mut active: Vec<Edge> = Vec::new();
        let mut budget = 8_000_000_usize;
        let mut row = 0_u64;
        while !active.is_empty() || waiting.peek().is_some() {
            budget = budget.checked_sub(active.len() + 8)?;
            while waiting.peek().is_some_and(|e| e.top <= y) {
                active.extend(waiting.next());
            }
            active.retain(|e| e.bottom > y);
            active.sort_by(|a, b| a.x.total_cmp(&b.x));
            if step != 1. || row as f64 % gap == 0. {
                for pair in active.chunks_exact(2) {
                    let round = |v: f64| (v + 0.5).floor();
                    let mut a = (round(pair[0].x), y);
                    let mut b = (round(pair[1].x), y);
                    turn(&mut a, -angle);
                    turn(&mut b, -angle);
                    lines.push((a, b));
                }
                if lines.len() > 8192 {
                    return None;
                }
            }
            y += step;
            for e in &mut active {
                e.x += step * e.slope;
            }
            row += 1;
        }
        Some(lines)
    }

    #[derive(Clone, Copy, Default)]
    pub struct Paint<'a> {
        pub fill: bool,
        pub style: &'a str,
        pub width: f64,
    }

    fn restored(el: &Value, key: &str, default: f64) -> f64 {
        let v = num(&el[key], default);
        if v == 0. { default } else { v }
    }

    pub fn stroke_width(el: &Value) -> f64 {
        restored(el, "strokeWidth", 2.).clamp(0.1, 100.)
    }

    fn rounded(el: &Value) -> bool {
        el["roundness"].is_object() || el["strokeSharpness"] == "round" && el["type"] != "image"
    }

    pub fn corner(x: f64, el: &Value) -> f64 {
        if !rounded(el) {
            0.
        } else if el["roundness"]["type"] == 3 {
            (x * 0.25).min(num(&el["roundness"]["value"], 32.).max(0.))
        } else {
            x * 0.25
        }
    }

    fn pen(el: &Value, w: f64, h: f64, continuous: bool) -> Pen {
        let raw = num(&el["roughness"], 1.).clamp(0., 10.);
        let (low, high) = (w.min(h), w.max(h));
        let kind = el["type"].as_str().unwrap_or("");
        let keep = low >= 20. && high >= 50.
            || low >= 15. && rounded(el) && !matches!(kind, "ellipse" | "freedraw" | "arrow")
            || matches!(kind, "line" | "draw" | "arrow") && high >= 50.;
        let rough = if keep {
            raw
        } else {
            (raw / if high < 10. { 3. } else { 2. }).min(2.5)
        };
        let solid = !matches!(el["strokeStyle"].as_str(), Some("dashed" | "dotted"));
        let seed = num(&el["seed"], 1.) as i64;
        let seed = el["seed"].as_i64().unwrap_or(seed) as i32;
        Pen::new(seed, rough, solid, continuous || raw < 2.)
    }

    fn closed_path(mut pen: Pen, start: Point, segments: &[Seg], paint: &Paint) -> Result<Drawing> {
        let ops = pen.path(start, segments);
        let fill = if !paint.fill {
            Fill::None
        } else if paint.style == "solid" {
            if pen.rough > 0. {
                pen.rough += 0.8;
            }
            pen.double = false;
            Fill::Solid {
                path: data(&merged(&pen.path(start, segments), false))?,
                evenodd: false,
            }
        } else {
            let mut area = vec![start];
            let mut curves: Vec<Point> = Vec::new();
            let mut from = start;
            for segment in segments {
                match *segment {
                    Seg::Line(p) => {
                        area.append(&mut curves);
                        area.push(p);
                        from = p;
                    }
                    Seg::Curve(a, b, c) => {
                        flatten([from, a, b, c], 1., &mut curves);
                        from = c;
                    }
                }
            }
            area.append(&mut curves);
            let area = simplify(&area, (1. + pen.rough) / 2.);
            pen.hatch(area, paint.style, paint.width * 4.)?
        };
        Ok(Drawing { ops, fill })
    }

    fn quadratic(from: Point, control: Point, to: Point) -> Seg {
        let toward = |p: Point| {
            (
                p.0 + 2. * (control.0 - p.0) / 3.,
                p.1 + 2. * (control.1 - p.1) / 3.,
            )
        };
        Seg::Curve(toward(from), toward(to), to)
    }

    pub fn rectangle(el: &Value, w: f64, h: f64, paint: &Paint) -> Result<Drawing> {
        if !rounded(el) {
            return polygon(
                pen(el, w, h, false),
                &[(0., 0.), (w, 0.), (w, h), (0., h)],
                paint,
            );
        }
        let r = corner(w.min(h), el);
        let mut segments = Vec::new();
        for (from, corner, to) in [
            ((w - r, 0.), (w, 0.), (w, r)),
            ((w, h - r), (w, h), (w - r, h)),
            ((r, h), (0., h), (0., h - r)),
            ((0., r), (0., 0.), (r, 0.)),
        ] {
            segments.extend([Seg::Line(from), quadratic(from, corner, to)]);
        }
        closed_path(pen(el, w, h, true), (r, 0.), &segments, paint)
    }

    pub fn diamond(el: &Value, w: f64, h: f64, paint: &Paint) -> Result<Drawing> {
        let (mx, my) = ((w / 2.).floor() + 1., (h / 2.).floor() + 1.);
        if !rounded(el) {
            return polygon(
                pen(el, w, h, false),
                &[(mx, 0.), (w, my), (mx, h), (0., my)],
                paint,
            );
        }
        let (v, u) = (corner(mx, el), corner(my, el));
        let mut segments = Vec::new();
        for (from, tip, to) in [
            ((w - v, my - u), (w, my), (w - v, my + u)),
            ((mx + v, h - u), (mx, h), (mx - v, h - u)),
            ((v, my + u), (0., my), (v, my - u)),
            ((mx - v, u), (mx, 0.), (mx + v, u)),
        ] {
            segments.extend([Seg::Line(from), Seg::Curve(tip, tip, to)]);
        }
        closed_path(pen(el, w, h, true), (mx + v, u), &segments, paint)
    }

    fn polygon(mut pen: Pen, points: &[Point], paint: &Paint) -> Result<Drawing> {
        let ops = pen.polyline(points, true);
        let fill = if !paint.fill {
            Fill::None
        } else if paint.style == "solid" {
            Fill::Solid {
                path: pen.solid(points)?,
                evenodd: true,
            }
        } else {
            pen.hatch(points.to_vec(), paint.style, paint.width * 4.)?
        };
        Ok(Drawing { ops, fill })
    }

    pub fn ellipse(el: &Value, w: f64, h: f64, paint: &Paint) -> Result<Drawing> {
        let mut pen = pen(el, w, h, false);
        let c = (w / 2., h / 2.);
        let arc = |key: &str| el["arc"][key].as_f64().filter(|v| v.is_finite());
        if let (Some(start), Some(sweep)) = (arc("start"), arc("sweep"))
            && sweep > 0.
            && sweep < TAU - 1e-6
        {
            let span = (start.rem_euclid(TAU), sweep);
            let mut stroke = pen.stream(0);
            let radii = stroke.radii(w, h, 0.);
            let (mut ops, mut area) = stroke.arc(c, radii, span, 1.);
            if pen.double && pen.rough != 0. {
                ops.extend(pen.stream(1).arc(c, radii, span, 1.5).0);
            }
            let mut edges = pen.stream(2);
            edges.double &= pen.rough != 0.;
            let at = |angle: f64| (c.0 + radii.0 * angle.cos(), c.1 + radii.1 * angle.sin());
            edges.line(c, at(span.0), &mut ops);
            edges.line(at(span.0 + sweep), c, &mut ops);
            let mut inside = pen.stream(3);
            let fill = if !paint.fill {
                Fill::None
            } else if paint.style == "solid" {
                let mut ops = inside.arc(c, radii, span, 1.).0;
                ops.push(Op::Line(c));
                Fill::Solid {
                    path: data(&ops)?,
                    evenodd: false,
                }
            } else {
                area.push(c);
                inside.hatch(area, paint.style, paint.width * 4.)?
            };
            return Ok(Drawing { ops, fill });
        }
        let radii = pen.radii(w, h, 0.);
        let (ops, core) = pen.ellipse(c, radii);
        let fill = if !paint.fill {
            Fill::None
        } else if paint.style == "solid" {
            Fill::Solid {
                path: data(&pen.ellipse(c, radii).0)?,
                evenodd: false,
            }
        } else {
            pen.hatch(core, paint.style, paint.width * 4.)?
        };
        Ok(Drawing { ops, fill })
    }

    pub fn loops(points: &[Point]) -> bool {
        points.len() >= 3 && dist(points[0], points[points.len() - 1]) <= 8.
    }

    fn curve(mut pen: Pen, points: &[Point], paint: &Paint) -> Result<Drawing> {
        let ops = pen.curve(points);
        let fill = if !paint.fill || points.len() < 3 {
            Fill::None
        } else if paint.style == "solid" {
            if pen.rough > 0. {
                pen.rough += 0.8;
            }
            pen.double = false;
            Fill::Solid {
                path: data(&merged(&pen.curve(points), false))?,
                evenodd: true,
            }
        } else {
            let mut area = Vec::new();
            if let [a, b, c] = *points {
                flatten([a, b, c, c], 10., &mut area);
            } else {
                let mut from = points[0];
                for (a, b, c) in smooth(points) {
                    flatten([from, a, b, c], 10., &mut area);
                    from = c;
                }
            }
            let area = simplify(&area, (1. + pen.rough) / 2.);
            pen.hatch(area, paint.style, paint.width * 4.)?
        };
        Ok(Drawing { ops, fill })
    }

    // The centerline of a curved path without jitter. Labels follow it.
    pub fn smooth(points: &[Point]) -> Vec<(Point, Point, Point)> {
        let mut padded = vec![points[0]];
        padded.extend(points);
        padded.push(points[points.len() - 1]);
        let mut ops = Vec::new();
        catmull(&padded, &mut ops);
        ops.into_iter()
            .filter_map(|op| match op {
                Op::Curve(a, b, c) => Some((a, b, c)),
                _ => None,
            })
            .collect()
    }

    pub fn cubic(p: [Point; 4], t: f64) -> Point {
        let s = 1. - t;
        let q = |a: f64, b: f64, c: f64, d: f64| {
            s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d
        };
        (
            q(p[0].0, p[1].0, p[2].0, p[3].0),
            q(p[0].1, p[1].1, p[2].1, p[3].1),
        )
    }

    pub fn curved(el: &Value) -> bool {
        rounded(el) && el["elbowed"] != true
    }

    pub fn linear(el: &Value, points: &[Point], paint: &Paint) -> Result<Drawing> {
        let (mut low, mut high) = (points[0], points[0]);
        for p in points {
            low = (low.0.min(p.0), low.1.min(p.1));
            high = (high.0.max(p.0), high.1.max(p.1));
        }
        let elbow = el["type"] == "arrow" && el["elbowed"] == true;
        let mut pen = pen(el, high.0 - low.0, high.1 - low.1, elbow);
        let paint = &Paint {
            fill: paint.fill && el["type"] != "arrow" && loops(points),
            ..*paint
        };
        if elbow {
            let segments = elbow_path(points);
            Ok(Drawing {
                ops: pen.path(points[0], &segments),
                fill: Fill::None,
            })
        } else if rounded(el) {
            curve(pen, points, paint)
        } else if paint.fill {
            polygon(pen, points, paint)
        } else {
            Ok(Drawing {
                ops: pen.polyline(points, false),
                fill: Fill::None,
            })
        }
    }

    fn elbow_path(route: &[Point]) -> Vec<Seg> {
        // Skip a sub-pixel jog between two segments with the same heading.
        let jog = |i: usize| {
            if i < 2 || i + 2 > route.len() {
                return false;
            }
            let Some(&[a, b, c, d]) = route.get(i - 2..i + 2).and_then(|s| s.first_chunk()) else {
                return false;
            };
            dist(b, c) < 1.
                && dist(a, b) >= 1.
                && dist(c, d) >= 1.
                && (b.0 - a.0) * (d.0 - c.0) + (b.1 - a.1) * (d.1 - c.1) > 0.
        };
        let points: Vec<_> = (0..route.len())
            .filter(|&i| !jog(i) && !jog(i + 1))
            .map(|i| route[i])
            .collect();
        let mut out = Vec::new();
        for p in points.windows(3) {
            let (prev, point, next) = (p[0], p[1], p[2]);
            let radius = 16_f64
                .min(dist(point, next) / 2.)
                .min(dist(point, prev) / 2.);
            let toward = |p: Point, vector: Point| {
                if vector.0 > vector.1.abs() || vector.0 <= -vector.1.abs() {
                    let sign = if p.0 < point.0 { -1. } else { 1. };
                    (point.0 + sign * radius, point.1)
                } else {
                    let sign = if p.1 < point.1 { -1. } else { 1. };
                    (point.0, point.1 + sign * radius)
                }
            };
            let start = toward(prev, (point.0 - prev.0, point.1 - prev.1));
            let end = toward(next, (next.0 - point.0, next.1 - point.1));
            out.extend([Seg::Line(start), quadratic(start, point, end)]);
        }
        out.push(Seg::Line(points[points.len() - 1]));
        out
    }

    pub struct Marker {
        pub path: String,
        // None: open strokes. Some(true): filled with the paper color.
        pub fill: Option<(String, bool)>,
        pub dashed: bool,
    }

    fn full_size(name: &str) -> f64 {
        match name {
            "arrow" => 25.,
            "diamond" | "diamond_outline" => 12.,
            "cardinality_one" => 20.,
            _ => 15.,
        }
    }

    fn spread(name: &str, size: f64) -> f64 {
        match name {
            "bar" => 90.,
            "arrow" => 20. + 10. * ((25. - size) / 15.).clamp(0., 1.),
            _ => 25.,
        }
    }

    // How far a marker may reach when its last segment is too short for it.
    fn reach(el: &Value, points: &[Point], at_start: bool, marker: &str, part: &str) -> f64 {
        let n = points.len();
        if n < 3 {
            return 0.;
        }
        let [tip, joint, prev] = if at_start {
            [points[0], points[1], points[2]]
        } else {
            [points[n - 1], points[n - 2], points[n - 3]]
        };
        let (mut length, mut before) = (dist(tip, joint), dist(joint, prev));
        if length == 0. || before == 0. {
            return 0.;
        }
        if el["elbowed"] == true {
            let rounding = 16_f64.min(length / 2.).min(before / 2.) / 2.;
            length -= rounding;
            before -= rounding;
        }
        let dot = (tip.0 - joint.0) * (joint.0 - prev.0) + (tip.1 - joint.1) * (joint.1 - prev.1);
        let turn = (dot / (length * before)).clamp(-1., 1.).acos();
        let max = (length + before) / 2.;
        let curved = curved(el);
        let width = stroke_width(el);
        if marker.starts_with("cardinality_") {
            if curved {
                return 0.;
            }
            let bar = |offset: f64| {
                let (sin, cos) = 25_f64.to_radians().sin_cos();
                length / (20. * (offset + cos + sin * (turn / 2.).tan()))
            };
            let foot = length / 15.;
            let circle = (length - (width - 2.) * 0.8 / 2. - width) / (15. * (1.5 + 0.4));
            let scale = match marker {
                "cardinality_one" => bar(0.),
                "cardinality_many" => foot,
                "cardinality_one_or_many" => foot.min(bar(-0.25)),
                "cardinality_exactly_one" => bar(-0.5).min(bar(0.)),
                "cardinality_zero_or_one" => circle.min(bar(-0.5)),
                _ => foot.min(circle),
            };
            return full_size(part) * scale.min(1.);
        }
        let clear = |degrees: f64, gap: f64| {
            let angle = degrees.to_radians();
            if turn <= angle {
                f64::INFINITY
            } else {
                (length * turn.sin() - gap) / (turn - angle).sin()
            }
        };
        match part {
            "circle" | "circle_outline" => max,
            _ if curved => 0.,
            "bar" => max.min(length / (turn / 2.).tan()),
            "diamond" | "diamond_outline" => length / 2.,
            "triangle" | "triangle_outline" => max.min(clear(25., 0.)),
            "arrow" => max
                .min(12.5)
                .min(clear(spread("arrow", 12.5), width))
                .min(clear(30., width)),
            _ => 0.,
        }
    }

    pub fn arrowhead(
        el: &Value,
        points: &[Point],
        ops: &[Op],
        at_start: bool,
    ) -> Result<Vec<Marker>> {
        let head = &el[if at_start {
            "startArrowhead"
        } else {
            "endArrowhead"
        }];
        let absent = !at_start && el.get("endArrowhead").is_none();
        let name = match head.as_str() {
            None if absent => "arrow",
            None => return Ok(Vec::new()),
            Some("dot") => "circle",
            Some("crowfoot_one") => "cardinality_one",
            Some("crowfoot_many") => "cardinality_many",
            Some("crowfoot_one_or_many") => "cardinality_one_or_many",
            Some(name) => name,
        };
        let index = if at_start {
            1
        } else {
            ops.len().saturating_sub(1)
        };
        let Some(&Op::Curve(p1, p2, p3)) = ops.get(index) else {
            return Ok(Vec::new());
        };
        let p0 = match ops[index - 1] {
            Op::Move(p) | Op::Line(p) | Op::Curve(_, _, p) => p,
        };
        let tip = if at_start { p0 } else { p3 };
        let near = |a: f64, b: f64, c: f64, d: f64| {
            0.343 * d + 3. * 0.3 * 0.49 * c + 3. * 0.09 * 0.7 * b + a * 0.027
        };
        let back = (near(p0.0, p1.0, p2.0, p3.0), near(p0.1, p1.1, p2.1, p3.1));
        let run = dist(tip, back);
        if run == 0. {
            return Ok(Vec::new());
        }
        let n = ((tip.0 - back.0) / run, (tip.1 - back.1) / run);
        let next = if at_start {
            points[1]
        } else {
            points[points.len() - 2]
        };
        let end = if at_start {
            points[0]
        } else {
            points[points.len() - 1]
        };
        let length = dist(end, next);
        let width = stroke_width(el);

        let place = |part: &str, offset: f64| {
            let size = full_size(part);
            let share = if part.starts_with("diamond") {
                0.25
            } else {
                0.5
            };
            let mut actual = size.min(length * share);
            if actual < size {
                actual = size.min(actual.max(reach(el, points, at_start, name, part)));
            }
            let t = (tip.0 - n.0 * actual * offset, tip.1 - n.1 * actual * offset);
            (t, (t.0 - n.0 * actual, t.1 - n.1 * actual), actual)
        };
        let (w, h) = {
            let xs = points.iter().map(|p| p.0);
            let ys = points.iter().map(|p| p.1);
            (
                xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min),
                ys.clone().fold(f64::MIN, f64::max) - ys.fold(f64::MAX, f64::min),
            )
        };
        let base = pen(el, w, h, false);
        let mut out = Vec::new();
        let lines = |out: &mut Vec<Marker>, list: &[(Point, Point)]| -> Result<()> {
            for &(a, b) in list {
                let mut pen = base.clone();
                pen.rough = pen.rough.min(1.);
                let mut ops = Vec::new();
                pen.line(a, b, &mut ops);
                out.push(Marker {
                    path: data(&ops)?,
                    fill: None,
                    dashed: true,
                });
            }
            Ok(())
        };
        let outline = |out: &mut Vec<Marker>, ops: Vec<Op>, paper: bool| -> Result<()> {
            out.push(Marker {
                path: data(&ops)?,
                fill: Some((data(&merged(&ops, true))?, paper)),
                dashed: false,
            });
            Ok(())
        };
        let circle = |out: &mut Vec<Marker>, offset: f64, scale: f64, paper: bool| {
            let (t, s, _) = place("circle", offset);
            let diameter = ((dist(t, s) + width - 2.) * scale).max(0.);
            let mut pen = base.clone();
            pen.rough = pen.rough.min(0.5);
            pen.double = false;
            let radii = pen.radii(diameter, diameter, 0.05);
            let ops = pen.ellipse(t, radii).0;
            outline(out, ops, paper)
        };
        let sides = |part: &str, offset: f64| {
            let (t, s, size) = place(part, offset);
            let angle = spread(part, size).to_radians();
            (t, rotate(s, t, -angle), rotate(s, t, angle), size)
        };
        let bar = |out: &mut Vec<Marker>, offset: f64| {
            let (_, a, b, _) = sides("cardinality_one", offset);
            lines(out, &[(a, b)])
        };
        let foot = |out: &mut Vec<Marker>| {
            let (t, s, size) = place("cardinality_many", 0.);
            let angle = spread("cardinality_many", size).to_radians();
            lines(out, &[(rotate(t, s, -angle), s), (rotate(t, s, angle), s)])
        };
        match name {
            "circle" | "circle_outline" => circle(&mut out, 0., 1., name != "circle")?,
            "triangle" | "triangle_outline" | "diamond" | "diamond_outline" => {
                let (t, a, b, size) = sides(name, 0.);
                let mut points = vec![t, a];
                if name.starts_with("diamond") {
                    let direction = (next.1 - t.1).atan2(next.0 - t.0);
                    points.push(rotate((t.0 + size * 2., t.1), t, direction));
                }
                points.push(b);
                let mut pen = base.clone();
                pen.rough = pen.rough.min(1.);
                pen.double = false;
                pen.preserve = true;
                let ops = pen.polyline(&points, true);
                outline(&mut out, ops, name.ends_with("_outline"))?;
            }
            "cardinality_one" => bar(&mut out, 0.)?,
            "cardinality_many" => foot(&mut out)?,
            "cardinality_one_or_many" => {
                foot(&mut out)?;
                bar(&mut out, -0.25)?;
            }
            "cardinality_exactly_one" => {
                bar(&mut out, -0.5)?;
                bar(&mut out, 0.)?;
            }
            "cardinality_zero_or_one" => {
                circle(&mut out, 1.5, 0.8, true)?;
                bar(&mut out, -0.5)?;
            }
            "cardinality_zero_or_many" => {
                foot(&mut out)?;
                circle(&mut out, 1.5, 0.8, true)?;
            }
            _ => {
                let (t, a, b, _) = sides(name, 0.);
                lines(&mut out, &[(a, t), (b, t)])?;
            }
        }
        Ok(out)
    }

    pub fn freedraw_fill(el: &Value, points: &[Point], paint: &Paint) -> Result<Fill> {
        if !paint.fill || !loops(points) {
            return Ok(Fill::None);
        }
        let size = |key: &str| num(&el[key], 0.).abs();
        let mut pen = pen(el, size("width"), size("height"), false);
        let center = simplify(points, 0.75);
        if let [a, b] = center[..] {
            pen.curve(&[a, b]);
            return Ok(Fill::None);
        }
        Ok(curve(pen, &center, paint)?.fill)
    }

    // Truncate decimal text, as the upstream exporter does.
    fn cut(out: &mut String, v: f64) {
        let start = out.len();
        write!(out, "{v}").unwrap();
        if let Some(dot) = out[start..].find('.') {
            out.truncate((start + dot + 3).min(out.len()));
        }
    }

    pub fn ink(el: &Value, points: &[Point]) -> Result<String> {
        let outline = if el["strokeOptions"]["variability"] == "constant"
            && !el["customData"]["strokeOptions"].is_object()
        {
            laser(el, points)
        } else {
            freehand(el, points)
        };
        let mut out = String::new();
        let Some(&first) = outline.first() else {
            return Ok(out);
        };
        let mut push = |prefix: char, p: Point| {
            out.push(prefix);
            cut(&mut out, p.0);
            out.push(' ');
            cut(&mut out, p.1);
            out.len() < LIMIT * 2
        };
        push('M', first);
        for (i, &p) in outline.iter().enumerate() {
            let q = outline[(i + 1) % outline.len()];
            push(if i == 0 { 'Q' } else { ' ' }, p);
            if !push(' ', ((p.0 + q.0) / 2., (p.1 + q.1) / 2.)) {
                return Err("preview too large");
            }
        }
        push('L', first);
        out.push('Z');
        Ok(out)
    }

    fn easing(name: &str, x: f64) -> f64 {
        let bounce = |mut x: f64| {
            let (n, d) = (7.5625, 2.75);
            let add = if x < 1. / d {
                0.
            } else if x < 2. / d {
                x -= 1.5 / d;
                0.75
            } else if x < 2.5 / d {
                x -= 2.25 / d;
                0.9375
            } else {
                x -= 2.625 / d;
                0.984375
            };
            n * x * x + add
        };
        let (c1, c4, c5) = (1.70158, TAU / 3., TAU / 4.5);
        let c2 = c1 * 1.525;
        let power = |family: &str| match family {
            "Quad" => 2,
            "Cubic" => 3,
            "Quart" => 4,
            "Quint" => 5,
            _ => 1,
        };
        let split = name
            .strip_prefix("easeInOut")
            .map(|f| (2, f))
            .or_else(|| name.strip_prefix("easeIn").map(|f| (0, f)))
            .or_else(|| name.strip_prefix("easeOut").map(|f| (1, f)));
        let Some((phase, family)) = split else {
            return x;
        };
        match (phase, family) {
            (0, "Sine") => 1. - (x * FRAC_PI_2).cos(),
            (1, "Sine") => (x * FRAC_PI_2).sin(),
            (_, "Sine") => -((PI * x).cos() - 1.) / 2.,
            (_, "Expo" | "Elastic") if x == 0. => 0.,
            (_, "Expo" | "Elastic") if x == 1. => 1.,
            (0, "Expo") => 2_f64.powf(10. * x - 10.),
            (1, "Expo") => 1. - 2_f64.powf(-10. * x),
            (_, "Expo") if x < 0.5 => 2_f64.powf(20. * x - 10.) / 2.,
            (_, "Expo") => (2. - 2_f64.powf(-20. * x + 10.)) / 2.,
            (0, "Circ") => 1. - (1. - x * x).sqrt(),
            (1, "Circ") => (1. - (x - 1.).powi(2)).sqrt(),
            (_, "Circ") if x < 0.5 => (1. - (1. - (2. * x).powi(2)).sqrt()) / 2.,
            (_, "Circ") => ((1. - (-2. * x + 2.).powi(2)).sqrt() + 1.) / 2.,
            (0, "Back") => (c1 + 1.) * x * x * x - c1 * x * x,
            (1, "Back") => 1. + (c1 + 1.) * (x - 1.).powi(3) + c1 * (x - 1.).powi(2),
            (_, "Back") if x < 0.5 => (2. * x).powi(2) * ((c2 + 1.) * 2. * x - c2) / 2.,
            (_, "Back") => ((2. * x - 2.).powi(2) * ((c2 + 1.) * (x * 2. - 2.) + c2) + 2.) / 2.,
            (0, "Elastic") => -2_f64.powf(10. * x - 10.) * ((x * 10. - 10.75) * c4).sin(),
            (1, "Elastic") => 2_f64.powf(-10. * x) * ((x * 10. - 0.75) * c4).sin() + 1.,
            (_, "Elastic") if x < 0.5 => {
                -(2_f64.powf(20. * x - 10.) * ((20. * x - 11.125) * c5).sin()) / 2.
            }
            (_, "Elastic") => {
                2_f64.powf(-20. * x + 10.) * ((20. * x - 11.125) * c5).sin() / 2. + 1.
            }
            (0, "Bounce") => 1. - bounce(1. - x),
            (1, "Bounce") => bounce(x),
            (_, "Bounce") if x < 0.5 => (1. - bounce(1. - 2. * x)) / 2.,
            (_, "Bounce") => (1. + bounce(2. * x - 1.)) / 2.,
            (0, _) => x.powi(power(family)),
            (1, _) => 1. - (1. - x).powi(power(family)),
            (_, _) if x < 0.5 => 2_f64.powi(power(family) - 1) * x.powi(power(family)),
            _ => 1. - (-2. * x + 2.).powi(power(family)) / 2.,
        }
    }

    // perfect-freehand 1.2.0, MIT, copyright (c) 2021 Stephen Ruiz Ltd.
    fn freehand(el: &Value, points: &[Point]) -> Vec<Point> {
        #[derive(Clone, Copy)]
        struct Sample {
            point: Point,
            pressure: f64,
            vector: Point,
            distance: f64,
            run: f64,
        }
        let custom = &el["customData"]["strokeOptions"]["options"];
        let customized = custom.is_object();
        let option = |key: &str, default: f64| {
            if customized {
                num(&custom[key], 0.5).clamp(-1., 1.)
            } else {
                default
            }
        };
        let streamline = if customized {
            option("streamline", 0.5)
        } else {
            num(&el["strokeOptions"]["streamline"], 0.5).clamp(0., 1.)
        };
        let thinning = option("thinning", 0.6);
        let smoothing = option("smoothing", 0.5);
        let simulate = custom["simulatePressure"]
            .as_bool()
            .or(el["simulatePressure"].as_bool())
            .unwrap_or(!el["pressures"].is_array());
        let ease_name = if customized {
            custom["easing"].as_str().unwrap_or("")
        } else {
            "easeOutSine"
        };
        let size = stroke_width(el) * 4.25;
        let pressure_at = |i: usize| {
            el["pressures"][i]
                .as_f64()
                .filter(|p| *p >= 0. && !simulate)
        };
        let mut input: Vec<(Point, Option<f64>)> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| (p, pressure_at(i)))
            .collect();
        match input[..] {
            [] => return Vec::new(),
            [(a, p)] => input.push(((a.0 + 1., a.1 + 1.), p)),
            [first, (b, _)] => {
                input.truncate(1);
                input.extend((1..5).map(|i| (lerp(first.0, b, i as f64 / 4.), None)));
            }
            _ => {}
        }
        let t = 0.15 + (1. - streamline) * 0.85;
        let last = input.len() - 1;
        let mut prev = Sample {
            point: input[0].0,
            pressure: input[0].1.unwrap_or(0.25),
            vector: (1., 1.),
            distance: 0.,
            run: 0.,
        };
        let mut e = vec![prev];
        let (mut started, mut run) = (false, 0.);
        for (i, &(target, pressure)) in input.iter().enumerate().skip(1) {
            let point = if i == last {
                target
            } else {
                lerp(prev.point, target, t)
            };
            if point == prev.point {
                continue;
            }
            let distance = dist(point, prev.point);
            run += distance;
            if i < last && !started {
                if run < size {
                    continue;
                }
                started = true;
            }
            prev = Sample {
                point,
                pressure: pressure.unwrap_or(0.5),
                vector: (
                    (prev.point.0 - point.0) / distance,
                    (prev.point.1 - point.1) / distance,
                ),
                distance,
                run,
            };
            e.push(prev);
        }
        e[0].vector = e.get(1).map_or((0., 0.), |s| s.vector);

        let total = e[e.len() - 1].run;
        let taper = |side: &str| match &custom[side]["taper"] {
            Value::Bool(true) => size.max(total),
            v => num(v, 0.).max(0.),
        };
        let (taper_start, taper_end) = (taper("start"), taper("end"));
        let taper_ease = |side: &str, x: f64| match (custom[side]["easing"].as_str(), side) {
            (Some(name), _) => easing(name, x),
            (None, "start") => x * (2. - x),
            _ => (x - 1.).powi(3) + 1.,
        };
        let cap = |side: &str| custom[side]["cap"] != false;
        let radius = |pressure: f64| size * easing(ease_name, 0.5 - thinning * (0.5 - pressure));
        let simulated = |before: f64, distance: f64| {
            let speed = (distance / size).min(1.);
            (before + ((1. - speed).min(1.) - before) * (speed * 0.275)).min(1.)
        };
        let mut before = e.iter().take(10).fold(e[0].pressure, |r, s| {
            let p = if simulate {
                simulated(r, s.distance)
            } else {
                s.pressure
            };
            (r + p) / 2.
        });
        let mut r = radius(e[e.len() - 1].pressure);
        let mut first_radius = None;
        let gap = (size * smoothing).powi(2);
        let far = |a: Point, b: Point| (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) > gap;
        let perp = |v: Point, r: f64| (v.1 * r, -v.0 * r);
        let add = |a: Point, b: Point| (a.0 + b.0, a.1 + b.1);
        let sub = |a: Point, b: Point| (a.0 - b.0, a.1 - b.1);
        let full = PI + 1e-4;
        let mut lefts: Vec<Point> = Vec::new();
        let mut rights: Vec<Point> = Vec::new();
        let mut direction = e[0].vector;
        let (mut left, mut right) = (e[0].point, e[0].point);
        let mut cornered = false;
        for i in 0..e.len() {
            let s = e[i];
            let end = i + 1 == e.len();
            if !end && total - s.run < 3. {
                continue;
            }
            let mut pressure = s.pressure;
            if thinning != 0. {
                if simulate {
                    pressure = simulated(before, s.distance);
                }
                r = radius(pressure);
            } else {
                r = size / 2.;
            }
            first_radius.get_or_insert(r);
            let a = if s.run < taper_start {
                taper_ease("start", s.run / taper_start)
            } else {
                1.
            };
            let b = if total - s.run < taper_end {
                taper_ease("end", (total - s.run) / taper_end)
            } else {
                1.
            };
            r = (r * a.min(b)).max(0.01);
            let next = if end { s.vector } else { e[i + 1].vector };
            let dot = |a: Point, b: Point| a.0 * b.0 + a.1 * b.1;
            let ahead = if end { 1. } else { dot(s.vector, next) };
            let sharp = dot(s.vector, direction) < 0. && !cornered;
            if sharp || ahead < 0. {
                let v = perp(direction, r);
                let mut t = 0.;
                while t <= 1. {
                    left = rotate(sub(s.point, v), s.point, full * t);
                    lefts.push(left);
                    right = rotate(add(s.point, v), s.point, full * -t);
                    rights.push(right);
                    t += 1. / 13.;
                }
                cornered |= ahead < 0.;
                continue;
            }
            cornered = false;
            if end {
                let v = perp(s.vector, r);
                lefts.push(sub(s.point, v));
                rights.push(add(s.point, v));
                continue;
            }
            let v = perp(lerp(next, s.vector, ahead), r);
            let candidate = sub(s.point, v);
            if i <= 1 || far(left, candidate) {
                lefts.push(candidate);
                left = candidate;
            }
            let candidate = add(s.point, v);
            if i <= 1 || far(right, candidate) {
                rights.push(candidate);
                right = candidate;
            }
            before = pressure;
            direction = s.vector;
        }
        let start = e[0].point;
        if e.len() == 1 {
            let r = first_radius.filter(|r| *r != 0.).unwrap_or(r);
            let unit = std::f64::consts::FRAC_1_SQRT_2;
            let from = (start.0 + unit * r, start.1 - unit * r);
            let mut out = Vec::new();
            let mut t = 1. / 13.;
            while t <= 1. {
                out.push(rotate(from, start, full * 2. * t));
                t += 1. / 13.;
            }
            return out;
        }
        let mut head = Vec::new();
        if taper_start == 0. {
            if cap("start") {
                let mut t = 1. / 13.;
                while t <= 1. {
                    head.push(rotate(rights[0], start, full * t));
                    t += 1. / 13.;
                }
            } else {
                let v = sub(lefts[0], rights[0]);
                let (o, s) = ((v.0 * 0.5, v.1 * 0.5), (v.0 * 0.51, v.1 * 0.51));
                head.extend([sub(start, o), sub(start, s), add(start, s), add(start, o)]);
            }
        }
        let tail = e[e.len() - 1];
        let v = perp((-tail.vector.0, -tail.vector.1), 1.);
        let along = |r: f64| (tail.point.0 + v.0 * r, tail.point.1 + v.1 * r);
        if taper_end > 0. {
            lefts.push(tail.point);
        } else if cap("end") {
            let mut t = 1. / 29.;
            while t < 1. {
                lefts.push(rotate(along(r), tail.point, full * 3. * t));
                t += 1. / 29.;
            }
        } else {
            lefts.extend([along(r), along(r * 0.99), along(-r * 0.99), along(-r)]);
        }
        rights.reverse();
        lefts.append(&mut rights);
        lefts.append(&mut head);
        lefts
    }

    // The constant-width outline from laser-pointer/src/state.ts.
    fn laser(el: &Value, input: &[Point]) -> Vec<Point> {
        let size = stroke_width(el) * 1.4;
        let streamline = num(&el["strokeOptions"]["streamline"], 0.5).clamp(0., 1.);
        let mut points = vec![input[0]];
        for p in input.windows(2).filter(|p| p[0] != p[1]) {
            let last = points[points.len() - 1];
            let next = if streamline > 0. {
                lerp(last, p[1], 1. - streamline)
            } else {
                p[1]
            };
            if next != last {
                points.push(next);
            }
        }
        let zero = (0., 0.);
        let around = |c: Point, v: Point, angle: f64| {
            let (x, y) = rotate(v, zero, angle);
            (c.0 + x, c.1 + y)
        };
        let step = PI / 16.;
        let mut out = Vec::new();
        let n = points.len();
        if n <= 2 {
            if size < 0.5 {
                return out;
            }
            if n == 1 {
                let mut angle = 0.;
                while angle <= TAU {
                    out.push(around(points[0], (size, 0.), angle));
                    angle += step;
                }
                out.push((points[0].0 + size, points[0].1));
                return out;
            }
            let (c, d) = (points[0], points[1]);
            let begin = (d.1 - c.1).atan2(d.0 - c.0) + FRAC_PI_2;
            for (center, from) in [(c, begin), (d, PI + begin)] {
                let mut angle = from;
                while angle <= from + PI {
                    out.push(around(center, (size, 0.), angle));
                    angle += step;
                }
            }
            out.push(out[0]);
            return out;
        }
        let unit = |a: Point, b: Point| {
            let d = dist(a, b);
            ((a.0 - b.0) / d, (a.1 - b.1) / d)
        };
        let scale = |v: Point, s: f64| (v.0 * s, v.1 * s);
        let add = |a: Point, b: Point| (a.0 + b.0, a.1 + b.1);
        let (mut forward, mut backward) = (Vec::new(), Vec::new());
        let mut previous = 0.;
        for p in points.windows(3) {
            let (p, c, n) = (p[0], p[1], p[2]);
            let speed = previous + (dist(p, c) - previous) * 0.2;
            let (pc, nc) = (unit(p, c), unit(n, c));
            let side = |v: Point, sign: f64| rotate(v, zero, sign * FRAC_PI_2);
            let (p1, p2, n1, n2) = (side(pc, 1.), side(pc, -1.), side(nc, 1.), side(nc, -1.));
            let blend = |a: Point, b: Point, fallback: Point| {
                let v = add(a, b);
                let m = v.0.hypot(v.1);
                let v = if m == 0. { fallback } else { scale(v, 1. / m) };
                add(c, scale(v, size))
            };
            let (front, rear) = (blend(p1, n2, pc), blend(p2, n1, nc));
            let angle = (n.1 - c.1).atan2(n.0 - c.0) - (p.1 - c.1).atan2(p.0 - c.0);
            let angle = angle.sin().atan2(angle.cos());
            let limit = 75. / 180. * PI * if speed > 35. { 0.5 } else { 1. };
            if angle.abs() < limit {
                let rest = PI - angle;
                let bend = rest.sin().atan2(rest.cos()).abs();
                if bend == 0. {
                    continue;
                }
                let sign = if angle < 0. { 1. } else { -1. };
                let v = scale(p1, sign * size);
                let (outer, inner) = if angle < 0. {
                    backward.extend([add(c, scale(p2, size)), rear]);
                    (&mut forward, &mut backward)
                } else {
                    forward.extend([add(c, scale(p1, size)), front]);
                    (&mut backward, &mut forward)
                };
                let mut t = 0.;
                while t <= bend {
                    outer.push(around(c, v, sign * t));
                    t += bend / 4.;
                }
                let mut t = bend;
                while t >= 0. {
                    inner.push(around(c, v, sign * t));
                    t -= bend / 4.;
                }
                if angle < 0. {
                    inner.extend([rear, add(c, scale(n1, size))]);
                } else {
                    inner.extend([front, add(c, scale(n2, size))]);
                }
            } else {
                forward.push(front);
                backward.push(rear);
            }
            previous = speed;
        }
        let first = points[0];
        let last = points[n - 1];
        let from = scale(rotate(unit(points[1], first), zero, -FRAC_PI_2), size);
        let to = scale(rotate(unit(points[n - 2], last), zero, FRAC_PI_2), size);
        let mut angle = 0.;
        while angle <= PI {
            out.push(around(first, from, -angle));
            angle += step;
        }
        out.push(add(first, scale(from, -1.)));
        out.reverse();
        out.extend(forward);
        let mut end = Vec::new();
        let mut angle = 0.;
        while angle <= PI * 3. {
            end.push(around(last, scale(to, -1.), -angle));
            angle += step;
        }
        out.extend(end.into_iter().rev());
        out.extend(backward.into_iter().rev());
        out.push(out[0]);
        out
    }

    // Sticky notes use a separate generator and never enter the sketch path.
    fn mulberry(seed: u32) -> impl FnMut() -> f64 {
        let mut value = seed;
        move || {
            value = value.wrapping_add(0x6d2b_79f5);
            let mut next = value;
            next = (next ^ (next >> 15)).wrapping_mul(next | 1);
            next ^= next.wrapping_add((next ^ (next >> 7)).wrapping_mul(next | 61));
            f64::from(next ^ (next >> 14)) / 4294967296.
        }
    }

    pub fn note_paper(el: &Value, w: f64, h: f64, shadow: bool) -> String {
        let level = num(&el["roughness"], 1.).round().clamp(0., 2.);
        let amount = [0_f64, 1.5, 8.][level as usize].min(w.min(h) * 0.012);
        let seed = el["seed"].as_i64().unwrap_or(1) as u32;
        let mut random = mulberry(seed.wrapping_add(shadow.into()));
        let shift = if shadow { 3. } else { 0. };
        let mut near = |v: f64| {
            if amount > 0. {
                v + (random() * 2. - 1.) * amount
            } else {
                v
            }
        };
        let points = [(0., 0.), (w, 0.), (w, h), (0., h)].map(|(x, y)| {
            let x = near(shift + x);
            (x, near(shift + y))
        });
        let radius = if rounded(el) {
            (w.min(h) * 0.04).min(16.)
        } else {
            0.
        };
        let lifted = if num(&el["roughness"], 1.) == 2. {
            (mulberry(seed)() * 4.).floor() as usize
        } else {
            4
        };
        let mut out = String::new();
        let mut put = |command: &str, points: &[Point]| {
            out.push_str(command);
            for p in points {
                write!(out, "{} {} ", p.0, p.1).unwrap();
            }
        };
        if radius == 0. && lifted == 4 {
            put("M", &points[..1]);
            put("L", &points[1..]);
        } else {
            let along = |a: Point, b: Point, d: f64| {
                let length = dist(a, b);
                if length == 0. {
                    a
                } else {
                    lerp(a, b, (d / length).min(1.))
                }
            };
            for turn in 0..=4 {
                let i = turn % 4;
                let (prev, p, next) = (points[(i + 3) % 4], points[i], points[(i + 1) % 4]);
                let r = radius.min(dist(p, prev) / 2.).min(dist(p, next) / 2.);
                let size = w.min(h);
                let far = (size * 0.18).min(40.);
                if turn == 0 {
                    let end = if i == lifted { far } else { r };
                    put("M", &[along(p, next, end)]);
                } else if i == lifted {
                    let lift = (size * 0.02).min(5.) * if shadow { 0.5 } else { 1. };
                    let tip = (
                        p.0 + if i == 1 || i == 2 { -lift } else { lift },
                        p.1 + if i >= 2 { -lift } else { lift },
                    );
                    let (start, end) = (along(p, prev, far), along(p, next, far));
                    put("L", &[start]);
                    put("Q", &[along(p, prev, far / 2.), along(tip, start, r)]);
                    put("Q", &[tip, along(tip, end, r)]);
                    put("Q", &[along(p, next, far / 2.), end]);
                } else {
                    put("L", &[along(p, prev, r)]);
                    put("Q", &[p, along(p, next, r)]);
                }
            }
        }
        out.push('Z');
        out
    }

    // UTC keeps builds reproducible. Upstream uses the reader's local zone.
    pub fn note_date(el: &Value, w: f64, h: f64) -> Option<String> {
        let created = el["created"].as_f64().filter(|v| v.abs() < 4e14)?;
        if w < 75. || h < 75. {
            return None;
        }
        let z = (created / 86_400_000.).floor() as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        let name = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][month as usize - 1];
        Some(if w - 32. < 80. {
            format!("{day} {name}")
        } else {
            format!("{day} {name} {year}")
        })
    }
}

fn themed(property: &str, color: &str) -> String {
    format!("{property}:light-dark({color},{})", night_color(color))
}

// Identical fragments may share an ID across inline copies. Never use a source
// element ID, which can recur with different geometry.
fn fragment_id(kind: &str, content: &impl std::hash::Hash) -> String {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    content.hash(&mut hash);
    format!("glint-{kind}-{:016x}", hash.finish())
}

fn paint_fill(
    svg: &mut String,
    fill: &sketch::Fill,
    color: &str,
    style: &str,
    sw: f64,
) -> Result<()> {
    let outline = |area: &[Point]| {
        let mut path = String::new();
        for (i, (x, y)) in area.iter().enumerate() {
            write!(path, "{}{x:.2} {y:.2}", if i == 0 { 'M' } else { 'L' }).unwrap();
        }
        path + "Z"
    };
    match fill {
        sketch::Fill::None => {}
        sketch::Fill::Solid { path, evenodd } => {
            let rule = if *evenodd { r#" fill-rule="evenodd""# } else { "" };
            write!(
                svg,
                r#"<path style="{}" stroke="none"{rule} d="{path}"/>"#,
                themed("fill", color)
            )
            .unwrap();
        }
        sketch::Fill::Hatch(path) => write!(
            svg,
            r#"<path style="{}" stroke-width="{}" stroke-dasharray="none" fill="none" d="{path}"/>"#,
            themed("stroke", color),
            sw / 2.
        )
        .unwrap(),
        sketch::Fill::Dense(area) => {
            let gap = (sw * 4.).max(4.);
            let pattern = format!("glint-{style}-{}-{}", &color[1..], sw.to_bits());
            let extra = match style {
                "cross-hatch" => format!("M0 0L{gap} {gap}"),
                "zigzag" => format!("L{gap} {gap}"),
                _ => String::new(),
            };
            write!(svg,r#"<defs><pattern id="{pattern}" width="{gap}" height="{gap}" patternUnits="userSpaceOnUse"><path style="{}" stroke-width="{}" fill="none" stroke-dasharray="none" d="M0 {gap}L{gap} 0{extra}"/></pattern></defs><path stroke="none" fill="url(#{pattern})" d="{}"/>"#,themed("stroke",color),sw.max(1.)/2.,outline(area)).unwrap();
        }
    }
    if svg.len() > LIMIT * 2 {
        return Err("preview too large");
    }
    Ok(())
}

// Helvetica advance widths for printable ASCII, in thousandths of an em.
// shortcut: other scripts use one average width, measure them with a font parser
fn frame_title(name: &str, width: f64) -> String {
    const ADVANCES: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556,
        556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
        500, 334, 260, 334, 584,
    ];
    let advance = |c: char| {
        let index = (c as usize).wrapping_sub(32);
        f64::from(ADVANCES.get(index).copied().unwrap_or(667)) * 0.014
    };
    if name.chars().map(advance).sum::<f64>() <= width {
        return name.to_owned();
    }
    let mut used = 3. * advance('.');
    if used > width {
        return String::new();
    }
    let kept: String = name
        .chars()
        .take_while(|&c| {
            used += advance(c);
            used <= width
        })
        .collect();
    kept + "..."
}

fn raster_image(svg: &mut String, el: &Value, mut w: f64, mut h: f64, image: &DrawingImage) {
    let radius = sketch::corner(w.min(h), el);
    if radius > 0. {
        clip_group(svg, (0., 0., w, h), radius, 0.);
    }
    let src = &image.poster;
    let motion = image
        .animation
        .as_ref()
        .map_or_else(String::new, |url| format!(r#" data-animation="{url}""#));
    let crop = &el["crop"];
    let nw = num(&crop["naturalWidth"], 0.);
    let nh = num(&crop["naturalHeight"], 0.);
    let x = num(&crop["x"], 0.).clamp(0., nw.max(0.));
    let y = num(&crop["y"], 0.).clamp(0., nh.max(0.));
    let cw = num(&crop["width"], 0.).min(nw - x);
    let ch = num(&crop["height"], 0.).min(nh - y);
    let (x, y, cw, ch, nw, nh) = if cw > 0. && ch > 0. {
        (x, y, cw, ch, nw, nh)
    } else {
        // Uncropped exports snap the box to whole units.
        (w, h) = (w.round(), h.round());
        (0., 0., w, h, w, h)
    };
    let (tx, sx) = if el["scale"][0] == -1 {
        (w, -1)
    } else {
        (0., 1)
    };
    let (ty, sy) = if el["scale"][1] == -1 {
        (h, -1)
    } else {
        (0., 1)
    };
    write!(svg,r#"<g transform="translate({tx} {ty}) scale({sx} {sy})"><svg width="{w}" height="{h}" overflow="hidden" viewBox="{x} {y} {cw} {ch}" preserveAspectRatio="none"><image width="{nw}" height="{nh}" preserveAspectRatio="none" href="{}"{motion}/></svg></g>"#,esc(src)).unwrap();
    if radius > 0. {
        svg.push_str("</g>");
    }
}

// Open a group clipped to a rounded box in the current user space.
fn clip_group(svg: &mut String, (x, y, w, h): (f64, f64, f64, f64), radius: f64, angle: f64) {
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let shape = format!(
        r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" transform="rotate({angle} {cx} {cy})"/>"#
    );
    let id = fragment_id("clip", &shape);
    write!(
        svg,
        r#"<clipPath id="{id}">{shape}</clipPath><g clip-path="url(#{id})">"#
    )
    .unwrap();
}

fn frame_clip(svg: &mut String, frame: &Value) {
    let area = (
        num(&frame["x"], 0.),
        num(&frame["y"], 0.),
        num(&frame["width"], 1.).abs(),
        num(&frame["height"], 1.).abs(),
    );
    clip_group(svg, area, 8., num(&frame["angle"], 0.).to_degrees());
}

pub struct Preview {
    pub svg: String,
    pub text: String,
    pub html: Option<Html>,
}

/// Markup generated by Glint, never copied from a drawing. It is laid out at the
/// element's size divided by `scale`.
pub struct Html {
    pub body: String,
    pub scale: f64,
}
pub fn render(scene: &Value, link: impl FnMut(&str) -> Option<String>) -> Result<Preview> {
    render_nested(scene, link, &Default::default(), &Default::default())
}

pub fn render_nested(
    scene: &Value,
    link: impl FnMut(&str) -> Option<String>,
    nested: &std::collections::HashMap<usize, Preview>,
    images: &std::collections::HashMap<String, Option<DrawingImage>>,
) -> Result<Preview> {
    render_with_fonts(scene, link, nested, images, &LocalFonts::default())
}

pub fn render_with_fonts(
    scene: &Value,
    mut link: impl FnMut(&str) -> Option<String>,
    nested: &std::collections::HashMap<usize, Preview>,
    images: &std::collections::HashMap<String, Option<DrawingImage>>,
    fonts: &LocalFonts,
) -> Result<Preview> {
    let mut emitted = std::collections::HashSet::new();
    let mut svg = String::new();
    let canvas = scene["canvasEdges"].is_array();
    if let Some(edges) = scene["canvasEdges"].as_array() {
        let marker = fragment_id("canvas-arrow", &scene["canvasEdges"].to_string());
        write!(svg, r#"<defs><marker id="{marker}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 0 10 5 0 10Z" fill="context-stroke"/></marker></defs>"#).unwrap();
        for edge in edges {
            let Some(path) = edge["d"].as_str() else {
                continue;
            };
            let tint = color(&edge["tint"], "transparent");
            let stroke = if tint == "transparent" {
                "var(--color-text-muted, #868e96)"
            } else {
                &tint
            };
            write!(svg, r#"<path class="drawing-canvas-edge" d="{}" stroke="{stroke}" stroke-width="2" fill="none""#, esc(path)).unwrap();
            for side in ["start", "end"]
                .into_iter()
                .filter(|side| edge[*side] == true)
            {
                write!(svg, r#" marker-{side}="url(#{marker})""#).unwrap();
            }
            svg.push_str("/>");
            if let (Some(label), Some(x), Some(y)) = (
                edge["label"].as_str(),
                edge["mid"]["x"].as_f64(),
                edge["mid"]["y"].as_f64(),
            ) {
                write!(svg, r#"<text class="drawing-canvas-label drawing-canvas-edge-label" x="{x}" y="{y}" text-anchor="middle" dominant-baseline="central">{}</text>"#, esc(label)).unwrap();
            }
        }
    }

    let mut text = String::new();
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let elements = scene["elements"].as_array().ok_or("missing elements")?;
    let selected = scene["clippedSelection"] == true;
    // Marker frames only guide PDF printing in the editor.
    let visible = |el: &Value| visible(el) && (selected || el["frameRole"] != "marker");
    let mut objects = std::collections::HashMap::new();
    let mut duplicate_ids = std::collections::HashSet::new();
    for element in elements.iter().filter(|e| visible(e)) {
        if let Some(id) = element_id(element)
            && objects.insert(id, element).is_some()
        {
            duplicate_ids.insert(id);
        }
    }
    for id in duplicate_ids {
        objects.remove(id);
    }
    let mut routes = std::collections::HashMap::new();
    for (&id, &el) in &objects {
        if el["type"] == "arrow"
            && let Some(raw) = el["points"].as_array()
            && raw.len() >= 2
        {
            if raw.len() > LIMIT / 128 {
                return Err("preview too large");
            }
            routes.insert(id, ArrowRoute::new(el, raw, &objects)?);
        }
    }
    // Collect only published labels, independently of scene stacking order.
    let mut labels = std::collections::HashMap::new();
    for label in elements {
        if label["type"] == "text"
            && visible(label)
            && let Some(id) = label["containerId"].as_str()
            && routes.contains_key(id)
        {
            labels.entry(id).or_insert_with(Vec::new).push(label);
        }
    }
    let settings = &scene["appState"]["frameRendering"];
    let enabled = selected || settings["enabled"] != false;
    // Upstream paints a label right after its container and embeds last.
    let mut order = Vec::with_capacity(elements.len());
    let mut attached = std::collections::HashMap::new();
    let mut raised = Vec::new();
    for (index, el) in elements.iter().enumerate().filter(|(_, el)| visible(el)) {
        let container = el["containerId"].as_str().filter(|id| {
            el["type"] == "text" && objects.get(id).is_some_and(|c| c["type"] != "text")
        });
        if let Some(id) = container {
            attached.entry(id).or_insert_with(Vec::new).push(index);
        } else if matches!(
            el["type"].as_str(),
            Some("embeddable" | "iframe" | "video" | "audio" | "pdf")
        ) {
            raised.push(index);
        } else {
            order.push(index);
        }
    }
    order.extend(raised);
    let order = order.into_iter().flat_map(|index| {
        let labels = element_id(&elements[index]).and_then(|id| attached.remove(id));
        std::iter::once(index).chain(labels.unwrap_or_default())
    });
    for index in order {
        let el = &elements[index];
        let parent = el["containerId"]
            .as_str()
            .and_then(|id| objects.get(id).copied())
            .filter(|_| el["type"] == "text");
        let kind = el["type"].as_str().unwrap_or("");
        let mut w = num(&el["width"], 1.).abs();
        let mut h = element_height(el);
        if kind == "stickynote" {
            // Notes below the editor's minimum are enlarged when loaded.
            (w, h) = (w.max(75.), h.max(75.));
        }
        let center = |axis: &str, size: &str, extent: f64| {
            parent.map_or(0., |container| {
                num(&container[axis], 0.) + (num(&container[size], 0.) - extent) / 2.
            })
        };
        let mut x = num(&el["x"], center("x", "width", w));
        let mut y = num(&el["y"], center("y", "height", h));
        let label_center = parent.and_then(|container| {
            Some(
                routes
                    .get(element_id(container)?)?
                    .label_center(container, el["labelPosition"].as_f64()),
            )
        });
        if let Some((px, py)) = label_center {
            x = px - w / 2.;
            y = py - h / 2.;
        }
        let angle = num(
            &el["angle"],
            parent
                .filter(|c| c["type"] != "arrow")
                .map_or(0., |c| num(&c["angle"], 0.)),
        );
        let (sin, cos) = angle.sin_cos();
        let (mut a, mut b) = (w / 2., h / 2.);
        let raw = el["points"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if raw.len() > LIMIT / 128 {
            return Err("preview too large");
        }
        let local;
        let points = if kind == "arrow"
            && let Some(route) = element_id(el).and_then(|id| routes.get(id))
        {
            route.points.as_slice()
        } else if matches!(kind, "arrow" | "line" | "freedraw") {
            local = raw.iter().map(xy).collect::<Vec<_>>();
            local.as_slice()
        } else {
            &[]
        };
        let sw = sketch::stroke_width(el);
        let fill = color(&el["backgroundColor"], "transparent");
        let paint = sketch::Paint {
            fill: fill != "transparent"
                && !(matches!(fill.len(), 5 | 9)
                    && fill[fill.len() / 5 * 3 + 1..].bytes().all(|b| b == b'0')),
            style: match el["fillStyle"].as_str() {
                Some(style @ ("hachure" | "cross-hatch" | "zigzag")) => style,
                _ => "solid",
            },
            width: sw,
        };
        let route = element_id(el)
            .and_then(|id| routes.get(id))
            .filter(|_| kind == "arrow");
        let drawing = if matches!(kind, "line" | "arrow") && points.len() >= 2 && route.is_none() {
            Some(sketch::linear(el, points, &paint)?)
        } else {
            None
        };
        let member = el["frameId"]
            .as_str()
            .or_else(|| parent?["frameId"].as_str())
            .and_then(|id| objects.get(id))
            .filter(|f| matches!(f["type"].as_str(), Some("frame" | "magicframe")))
            .filter(|_| !matches!(kind, "frame" | "magicframe"));
        let connector = kind == "arrow" || parent.is_some_and(|c| c["type"] == "arrow");
        let frame =
            member.filter(|_| selected || enabled && settings["clip"] != false && !connector);
        if let Some(f) = frame {
            frame_clip(&mut svg, f)
        }
        let title = el["name"].as_str().filter(|name| {
            !name.is_empty()
                && matches!(kind, "frame" | "magicframe")
                && !selected
                && enabled
                && settings["name"] != false
        });
        let mut include = |u: f64, v: f64| {
            if member.is_some() {
                return;
            }
            left = left.min(x + u);
            top = top.min(y + v);
            right = right.max(x + u);
            bottom = bottom.max(y + v);
        };
        let ops = route
            .map(|r| r.ops.as_slice())
            .or(drawing.as_ref().map(|d| d.ops.as_slice()));
        if let Some(ops) = ops
            && let Some((low, high)) = sketch::bounds(ops, |p| p)
        {
            (a, b) = midpoint(low, high);
            let turned = sketch::bounds(ops, |p| rotate(p, (a, b), angle));
            for (u, v) in turned.into_iter().flat_map(|(low, high)| [low, high]) {
                include(u, v);
            }
        } else if matches!(kind, "line" | "freedraw" | "arrow") && !points.is_empty() {
            // Linear points are relative to the first point and can be negative.
            (a, b) = point_center(points);
            for &(u, v) in points {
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
            if title.is_some() {
                for u in [0., w] {
                    let (u, v) = rotate((u, -20.5), (a, b), angle);
                    include(u, v);
                }
            }
        }
        let stroke = color(&el["strokeColor"], "#1e1e1e");
        let share = |el: &Value| num(&el["opacity"], 100.).clamp(0., 100.) / 100.;
        let opacity = share(el) * member.map_or(1., |f| share(f));
        let solid = !matches!(el["strokeStyle"].as_str(), Some("dashed" | "dotted"));
        let dash = match el["strokeStyle"].as_str() {
            Some("dashed") => format!("8 {}", 8. + sw),
            Some("dotted") => format!("1.5 {}", 6. + sw),
            _ => "none".into(),
        };
        let image = el["fileId"]
            .as_str()
            .and_then(|id| images.get(id)?.as_ref());
        let custom = &el["customData"];
        let invert_image =
            if image.is_some_and(|s| s.poster.starts_with("data:image/svg+xml;base64,")) {
                custom["doNotInvertSVGInDarkMode"] != true
            } else {
                custom["invertBitmapInDarkmode"]
                    .as_bool()
                    .unwrap_or(custom["pdfPageViewProps"].is_object())
            };
        let drawn = matches!(
            kind,
            "rectangle" | "diamond" | "ellipse" | "line" | "arrow" | "freedraw" | "text"
        );
        let fill = if matches!(kind, "text" | "freedraw") {
            stroke
        } else if drawn {
            "none"
        } else {
            fill
        };
        let style;
        let vector = if drawn {
            style = if fill == "none" {
                format!(r#" style="{}""#, themed("stroke", stroke))
            } else {
                format!(
                    r#" style="{};{}""#,
                    themed("stroke", stroke),
                    themed("fill", fill)
                )
            };
            &style
        } else if matches!(
            kind,
            "video" | "pdf" | "frame" | "magicframe" | "stickynote"
        ) || (kind == "image" && !invert_image)
            || nested.contains_key(&index)
        {
            ""
        } else {
            " class=\"drawing-vector\""
        };
        // Overlapping strokes and fills fade separately, as in upstream exports.
        // An outlined pen stroke, such as the highlighter, fades as one shape.
        // Frames never fade themselves, only their children.
        let outlined = kind == "freedraw" && custom["strokeOptions"]["hasOutline"] == true;
        let fade = if opacity == 1. || matches!(kind, "frame" | "magicframe") {
            String::new()
        } else if drawn && !outlined {
            format!(r#" stroke-opacity="{opacity}" fill-opacity="{opacity}""#)
        } else {
            format!(r#" opacity="{opacity}""#)
        };
        let outline = if drawn && !solid { sw + 0.5 } else { sw };
        let id = element_id(el).unwrap_or("");
        let href = el["link"].as_str().and_then(&mut link);
        if let Some(url) = &href {
            let target = if url.starts_with("http") {
                r#" target="_blank" rel="noopener noreferrer""#
            } else {
                ""
            };
            write!(svg, r#"<a href="{}"{target}>"#, esc(url)).unwrap();
        }
        // Targets for deep links and presentations. The viewer reads nothing else.
        let mut marks = String::new();
        if kind == "frame" {
            marks = format!(
                r#" data-frame="{}""#,
                esc(el["name"].as_str().unwrap_or(""))
            );
        } else if deck(el) {
            marks.push_str(r#" data-deck="""#);
        }
        if let Some(group) = el["groupIds"].as_array().and_then(|a| a.last()?.as_str()) {
            write!(marks, r#" data-group="{}""#, esc(group)).unwrap();
        }
        if canvas {
            marks.push_str(r#" data-canvas-node="""#);
        }
        write!(svg,r#"<g data-element="{id}"{marks} transform="translate({x} {y}) rotate({} {a} {b})" stroke="{stroke}" fill="{fill}" stroke-width="{outline}" stroke-dasharray="{dash}" stroke-linecap="round"{fade}{vector}>"#,angle.to_degrees()).unwrap();
        if canvas && let Some(label) = el["canvasLabel"].as_str() {
            write!(
                svg,
                r#"<text class="drawing-canvas-label" x="0" y="-8">{}</text>"#,
                esc(label)
            )
            .unwrap();
        }
        if canvas && matches!(kind, "note" | "embeddable" | "iframe" | "canvas-group") {
            let tint = color(&el["canvasTint"], "transparent");
            let tint = if tint != "transparent" {
                format!(r#" style="--canvas-node-color:{tint}""#)
            } else {
                String::new()
            };
            let class = if kind == "canvas-group" {
                "drawing-canvas-group"
            } else {
                "drawing-canvas-card"
            };
            write!(
                svg,
                r#"<rect class="{class}" width="{w}" height="{h}" rx="6"{tint}/>"#
            )
            .unwrap();
        }
        if let Some(route) = route
            && let Some(bound) = labels.get(id)
        {
            svg.push_str(&route.label_mask(el, bound)?);
        } else {
            svg.push_str("<g>")
        }
        match kind {
            _ if let Some(child) = nested.get(&index)
                && let Some(html) = &child.html =>
            {
                let s = html.scale;
                write!(
                    svg,
                    r#"<g transform="scale({s})"><foreignObject width="{}" height="{}">{}</foreignObject></g>"#,
                    w / s,
                    h / s,
                    html.body
                )
                .unwrap();
                text.push_str(&child.text);
                text.push(' ');
            }
            _ if let Some(child) = nested.get(&index) => {
                // Only renderer output is accepted here, never SVG from the source.
                let inner = child.svg.replacen(
                    "width:100%;max-height:70vh;",
                    &format!("width:{w}px;height:{h}px;"),
                    1,
                );
                // Images stay still. The viewer can focus and move the others.
                // Browsers size an inner SVG by its attributes, not by its style.
                let mark = if kind == "image" {
                    ""
                } else {
                    r#" data-nested="""#
                };
                if kind != "image" {
                    // Empty parts of an inner SVG receive no pointer events.
                    write!(
                        svg,
                        r#"<rect data-hit="" width="{w}" height="{h}" stroke="none" fill="transparent"/>"#
                    )
                    .unwrap();
                }
                let size = format!(r#"<svg{mark} width="{w}" height="{h}" "#);
                let inner = inner.replacen("<svg ", &size, 1);
                svg.push_str(&inner);
                text.push_str(&child.text);
            }
            "video"
                if href
                    .as_deref()
                    .is_some_and(|url| url.starts_with('/') && !url.starts_with("//")) =>
            {
                // The SVG anchor also works without JavaScript. Only local video
                // attachments resolved by the catalog can reach this branch.
                write!(svg,r##"<rect data-local-video="" width="{w}" height="{h}" rx="6" fill="#18212a" stroke="none"/><text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" style="fill:#ffffff" stroke="none" font-size="16">▶ Play video</text>"##).unwrap();
            }
            "audio" if href.is_some() => {
                write!(svg,r##"<rect data-local-audio="" width="{w}" height="{h}" rx="6" fill="#eef6ff"/><text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" style="fill:#16385c" stroke="none" font-size="16">▶ Play audio</text>"##).unwrap();
            }
            "pdf" if href.is_some() => {
                write!(svg,r##"<rect data-local-pdf="" width="{w}" height="{h}" fill="#ffffff" stroke="#ced4da"/>"##).unwrap();
                match image {
                    Some(src) => raster_image(&mut svg, el, w, h, src),
                    None => write!(svg,r##"<text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" style="fill:#16385c" stroke="none" font-size="14">Open PDF</text>"##).unwrap(),
                }
            }
            "embeddable" | "iframe" if href.is_some() => {
                // A native SVG link shares the scene transform and provides a static fallback.
                let url = href.as_deref().unwrap_or_default();
                let (label, player) = player(url);
                let scale = num(&el["scale"][0], 1.).clamp(0.1, 10.);
                let radius = sketch::corner(w.min(h), el);
                let player = player.map_or_else(String::new, |src| {
                    format!(r#" data-embed="{}" data-scale="{scale}""#, esc(&src))
                });
                let host = url
                    .split_once("://")
                    .map_or("", |(_, rest)| rest.split(['/', '?', '#']).next().unwrap());
                let host: String = host.chars().take((w / 6.) as usize).collect();
                write!(svg,r##"<rect{player} width="{w}" height="{h}" rx="{radius}" fill="#eef6ff"/><g stroke="none" text-anchor="middle"><text x="{a}" y="{b}" style="fill:#16385c" font-size="14">{label}</text><text x="{a}" y="{}" style="fill:#16385c" font-size="11">{}</text></g>"##,b+18.,esc(&host)).unwrap();
            }
            "image" => {
                // Never read URLs or cached containers from the source scene here.
                let image = image.filter(|image| {
                    let src = &image.poster;
                    src.starts_with("data:image/svg+xml;base64,")
                        || src.starts_with("data:image/png;base64,")
                        || (src.starts_with('/')
                            && !src.starts_with("//")
                            && !src.contains('\\')
                            && !src.chars().any(char::is_control))
                });
                if let Some(src) = image {
                    raster_image(&mut svg, el, w, h, src);
                } else {
                    placeholder(&mut svg, w, h);
                }
            }
            "frame" | "magicframe" => {
                if !selected && enabled && settings["outline"] != false {
                    let shared = color(&scene["appState"]["frameColor"]["stroke"], "#bbbbbb");
                    let border = color(&custom["frameColor"]["stroke"], shared);
                    write!(svg,r#"<rect width="{w}" height="{h}" rx="8" fill="none" stroke="{border}" style="stroke:light-dark({border},{})" stroke-width="1"/>"#,night_color(border)).unwrap();
                }
                if let Some(name) = title {
                    let ink = color(&custom["frameColor"]["nameColor"], "");
                    let (ink, dark) = if ink.is_empty() {
                        ("#999999", "#7a7a7a".into())
                    } else {
                        (ink, night_color(ink))
                    };
                    write!(svg,r#"<text y="-7.9697265625" fill="{ink}" style="fill:light-dark({ink},{})" stroke="none" font-size="14" font-family="Helvetica, sans-serif">{}</text>"#,dark,esc(&frame_title(name, w))).unwrap();
                }
            }
            "rectangle" | "diamond" | "ellipse" => {
                let shape = match kind {
                    "rectangle" => sketch::rectangle(el, w, h, &paint),
                    "diamond" => sketch::diamond(el, w, h, &paint),
                    _ => sketch::ellipse(el, w, h, &paint),
                }?;
                if matches!(shape.fill, sketch::Fill::Hatch(_)) {
                    // Keep the space between strokes clickable.
                    let r = if kind == "ellipse" { "50%" } else { "0" };
                    write!(svg,r#"<rect width="{w}" height="{h}" rx="{r}" stroke="none" fill="transparent"/>"#).unwrap();
                }
                let base = color(&el["backgroundColor"], "transparent");
                paint_fill(&mut svg, &shape.fill, base, paint.style, sw)?;
                write!(svg, r#"<path d="{}"/>"#, sketch::data(&shape.ops)?).unwrap();
            }
            "stickynote" => {
                let paper = color(&el["backgroundColor"], "#ffdf6b");
                let shadow = sketch::note_paper(el, w, h, true);
                let sheet = sketch::note_paper(el, w, h, false);
                let id = fragment_id("note", &sheet);
                write!(svg,r##"<g stroke="none" stroke-dasharray="none"><path d="{shadow}" fill="#000" fill-opacity="0.16"/><path d="{sheet}" style="{}"/><clipPath id="{id}" clipPathUnits="userSpaceOnUse"><path d="{sheet}"/></clipPath><path d="{sheet}" fill="none" stroke="#000" stroke-width="1" stroke-opacity="0.08" clip-path="url(#{id})"/>"##,themed("fill",paper)).unwrap();
                if let Some(date) = sketch::note_date(el, w, h) {
                    write!(svg,r#"<text x="{}" y="{}" font-family="Helvetica, Arial, sans-serif" font-size="12" text-anchor="end" direction="ltr" style="{}">{date}</text>"#,w-16.,h-14.,themed("fill",stroke)).unwrap();
                }
                svg.push_str("</g>");
            }
            "canvas-group" => {
                if let Some(label) = el["text"].as_str() {
                    write!(
                        svg,
                        r#"<text class="drawing-canvas-label" x="8" y="-9">{}</text>"#,
                        esc(label)
                    )
                    .unwrap();
                }
            }
            "note" => {
                let label = el["text"].as_str().unwrap_or_default();
                if !label.contains('<') {
                    text.push_str(label);
                    text.push(' ');
                }
                write!(svg,r##"<rect width="{w}" height="{h}" fill="#ffffff" stroke="#ced4da" rx="6"/><svg width="{w}" height="{h}" overflow="hidden" stroke="none" fill="#343a40" font-size="16" font-family="sans-serif">"##).unwrap();
                let columns = ((w - 20.) / 9.).max(1.) as usize;
                let mut row = String::new();
                let mut count = 0;
                let mut y = 24.;
                for word in label.split_whitespace() {
                    let length = word.chars().count();
                    if count > 0 && count + 1 + length > columns {
                        write!(svg, r#"<text x="10" y="{y}">{}</text>"#, esc(&row)).unwrap();
                        if svg.len() > LIMIT * 2 {
                            return Err("preview too large");
                        }
                        row.clear();
                        count = 0;
                        y += 21.;
                    }
                    if count > 0 {
                        row.push(' ');
                        count += 1;
                    }
                    row.push_str(word);
                    count += length;
                }
                write!(svg, r#"<text x="10" y="{y}">{}</text></svg>"#, esc(&row)).unwrap();
            }
            "text" => {
                let font = drawing_font(&el["fontFamily"]);
                let custom_family;
                let family = if let Some(face) = fonts.get(&el["fontFamily"]) {
                    if emitted.insert(&face.family) {
                        write!(svg,r#"<style>@font-face{{font-family:{};src:url("{}");font-display:swap}}</style>"#,face.family,face.url).unwrap();
                    }
                    custom_family = format!("{}, {}", face.family, font.family);
                    &custom_family
                } else {
                    font.family
                };
                let (size, line) = text_metrics(el);
                let (anchor, tx) = match el["textAlign"].as_str() {
                    Some("center") => ("middle", a),
                    Some("right") => ("end", w),
                    _ => ("start", 0.),
                };
                let label = el["text"].as_str().unwrap_or("");
                use unicode_bidi::{BidiClass, bidi_class};
                let rtl = label
                    .chars()
                    .find_map(|c| match bidi_class(c) {
                        BidiClass::L => Some(false),
                        BidiClass::R | BidiClass::AL => Some(true),
                        _ => None,
                    })
                    .unwrap_or(false);
                let direction = if rtl { "rtl" } else { "ltr" };
                let anchor = match (rtl, anchor) {
                    (true, "start") => "end",
                    (true, "end") => "start",
                    _ => anchor,
                };
                // A visible markup example is literal SVG text. Keep it out of
                // search snippets that may be consumed as HTML by other clients.
                if !label.contains('<') {
                    text.push_str(label);
                    text.push(' ');
                }
                let fit = if el["width"].is_number() && w > 1. {
                    format!(" data-line-width=\"{w}\"")
                } else {
                    String::new()
                };
                let space = (h - line * label.lines().count() as f64).max(0.);
                let offset = match el["verticalAlign"].as_str() {
                    Some("middle") => space / 2.,
                    Some("bottom") => space,
                    _ => 0.,
                };
                for (i, row) in label.lines().enumerate() {
                    if svg.len() > LIMIT * 2 {
                        return Err("preview too large");
                    }
                    write!(svg,r#"<text x="{tx}" y="{}" text-anchor="{anchor}" font-size="{size}" font-family="{family}" fill="inherit" stroke="none" xml:space="preserve" direction="{direction}"{fit}>{}</text>"#,offset+size*font.center+(i as f64+0.5)*line,esc(row)).unwrap();
                }
            }
            "freedraw" if !points.is_empty() => {
                let base = color(&el["backgroundColor"], "transparent");
                let behind = sketch::freedraw_fill(el, points, &paint)?;
                paint_fill(&mut svg, &behind, base, paint.style, sw)?;
                let path = sketch::ink(el, points)?;
                let mut inside = String::new();
                if outlined {
                    let width =
                        sw * num(&custom["strokeOptions"]["outlineWidth"], 1.).clamp(0., 100.);
                    write!(svg,r#"<path d="{path}" fill="none" stroke-width="{width}" stroke-dasharray="none" stroke-linecap="butt"/>"#).unwrap();
                    inside = format!(r#" style="{}""#, themed("fill", base));
                }
                write!(svg, r#"<path d="{path}" stroke="none"{inside}/>"#).unwrap();
            }
            "line" | "arrow" if points.len() >= 2 => {
                if let Some(drawing) = &drawing {
                    let base = color(&el["backgroundColor"], "transparent");
                    paint_fill(&mut svg, &drawing.fill, base, paint.style, sw)?;
                }
                let ops = ops.unwrap_or_default();
                write!(svg, r#"<path d="{}"/>"#, sketch::data(ops)?).unwrap();
                let paper = color(&scene["appState"]["viewBackgroundColor"], "#ffffff");
                for at_start in [true, false].into_iter().filter(|_| kind == "arrow") {
                    for head in sketch::arrowhead(el, points, ops, at_start)? {
                        if let Some((path, blank)) = &head.fill {
                            let ink = if *blank { paper } else { stroke };
                            write!(
                                svg,
                                r#"<path style="{}" stroke="none" d="{path}"/>"#,
                                themed("fill", ink)
                            )
                            .unwrap();
                        }
                        let dash = if head.dashed && el["strokeStyle"] == "dotted" {
                            format!("1.5 {}", sw + 4.)
                        } else {
                            "none".into()
                        };
                        write!(
                            svg,
                            r#"<path stroke-dasharray="{dash}" d="{}"/>"#,
                            head.path
                        )
                        .unwrap();
                    }
                }
            }
            _ => placeholder(&mut svg, w, h),
        }
        svg.push_str("</g>");
        if href.is_some() {
            write!(svg,r##"<g transform="translate({} 8)" stroke-dasharray="none" stroke-width="1.5"><circle r="8" fill="#fff" stroke="#1971c2"/><path d="M-3 3L3 -3M-2 -3H3V2" fill="none" stroke="#1971c2"/></g>"##,w-8.).unwrap();
        }
        svg.push_str("</g>");
        if href.is_some() {
            svg.push_str("</a>");
        }
        if frame.is_some() {
            svg.push_str("</g>");
        }
        if svg.len() > LIMIT * 2 {
            return Err("preview too large");
        }
    }
    if !left.is_finite() {
        return Err("no visible elements");
    }
    let bg = color(&scene["appState"]["viewBackgroundColor"], "#ffffff");
    let night = night_color(bg);
    let theme = match scene["appState"]["theme"].as_str() {
        Some("dark") => "dark",
        Some("light") => "light",
        _ => "auto",
    };
    let mut show = String::new();
    if !selected {
        let slides = slides(elements);
        if !slides.is_empty() {
            show = format!(
                r#" data-slides="{}""#,
                esc(&Value::from(slides).to_string())
            );
        }
    }
    let mut view_left = left - 16.;
    let mut view_top = top - 16.;
    let mut view_width = right - left + 32.;
    let mut view_height = bottom - top + 32.;
    let board = if canvas {
        // Labels sit just above their cards, so leave room above the entire board.
        view_left -= 4.;
        view_top -= 16.;
        view_width += 8.;
        view_height += 16.;
        let grid = r#"<defs><pattern id="glint-canvas-grid" width="20" height="20" patternUnits="userSpaceOnUse"><circle class="drawing-canvas-dot" cx="1" cy="1" r="1"/></pattern></defs>"#;
        svg = format!(
            r#"{grid}<rect class="drawing-canvas-paper" x="{view_left}" y="{view_top}" width="{view_width}" height="{view_height}"/><rect x="{view_left}" y="{view_top}" width="{view_width}" height="{view_height}" fill="url(#glint-canvas-grid)"/>{svg}"#
        );
        r#" data-drawing-canvas="""#
    } else {
        ""
    };
    let svg = format!(
        r#"<svg data-original="{theme}"{show}{board} xmlns="http://www.w3.org/2000/svg" style="display:block;width:100%;max-height:70vh;--drawing-paper:{bg};--drawing-night:{night};background:var(--drawing-bg,{bg})" viewBox="{view_left} {view_top} {view_width} {view_height}">{svg}</svg>"#,
    );
    Ok(Preview {
        svg,
        text,
        html: None,
    })
}
pub fn raster(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif"
        )
    })
}

// Project only supported fields. Canvas file nodes enter the same traversal
// as drawing references, never a second independent recursion.
pub fn canvas_scene(
    board: &Value,
    limit: usize,
    mut geometry: impl FnMut(&Value, &Value, &Value) -> Option<Value>,
) -> Result<Value> {
    use serde_json::json;
    let empty = Vec::new();
    let nodes = board["nodes"].as_array().ok_or("invalid canvas")?;
    let edges = board["edges"].as_array().unwrap_or(&empty);
    if nodes.len() + edges.len() > limit {
        return Err("canvas exceeds maxElements");
    }
    let tint = |v: &Value| -> Option<String> {
        let color = match v["color"].as_str() {
            Some("1") => "#fb464c",
            Some("2") => "#e9973f",
            Some("3") => "#e0de71",
            Some("4") => "#44cf6e",
            Some("5") => "#53dfdd",
            Some("6") => "#a882ff",
            Some(custom)
                if matches!(custom.len(), 4 | 5 | 7 | 9)
                    && custom.starts_with('#')
                    && custom[1..].bytes().all(|c| c.is_ascii_hexdigit()) =>
            {
                custom
            }
            _ => return None,
        };
        Some(color.to_owned())
    };
    let mut elements = Vec::new();
    for node in nodes {
        let mut el = json!({"id":node["id"],"x":node["x"],"y":node["y"],"width":node["width"],"height":node["height"],"canvasTint":tint(node)});
        match node["type"].as_str() {
            Some("file") => {
                let file = node["file"].as_str().ok_or("invalid canvas file")?;
                let fragment = node["subpath"].as_str().unwrap_or("");
                el["type"] = "embeddable".into();
                el["link"] = format!("[[/{file}{fragment}]]").into();
                el["canvasLabel"] = file
                    .rsplit('/')
                    .next()
                    .unwrap_or(file)
                    .trim_end_matches(".md")
                    .into();
            }
            Some("text") => {
                el["type"] = "note".into();
                el["text"] = node["text"].clone();
            }
            Some("link") => {
                el["type"] = "embeddable".into();
                el["link"] = node["url"].clone();
                if let Some(host) = node["url"]
                    .as_str()
                    .and_then(|url| url.split_once("://"))
                    .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
                {
                    el["canvasLabel"] = host.into();
                }
            }
            Some("group") => {
                el["type"] = "canvas-group".into();
                el["text"] = node["label"].clone();
            }
            _ => continue,
        }
        elements.push(el);
    }
    let by_id: std::collections::HashMap<_, _> = nodes
        .iter()
        .filter_map(|node| Some((node["id"].as_str()?, node)))
        .collect();
    let curves: Vec<_> = edges
        .iter()
        .filter_map(|edge| {
            let from = by_id.get(edge["fromNode"].as_str()?)?;
            let to = by_id.get(edge["toNode"].as_str()?)?;
            let mut path = geometry(edge, from, to)?;
            path["tint"] = tint(edge).into();
            path["start"] = (edge["fromEnd"] == "arrow").into();
            path["end"] = (edge["toEnd"].as_str().unwrap_or("arrow") == "arrow").into();
            path["label"] = edge["label"].clone();
            Some(path)
        })
        .collect();
    Ok(json!({"elements":elements,"canvasEdges":curves}))
}

/// Applies the link rules of drawings to the published HTML of a note inside one.
/// Drops handlers, frames, scripts and unsafe addresses and keeps everything else
/// byte for byte. `link` maps an app address to a page of the site.
pub fn safe_html(html: &str, mut link: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("<!--") {
            // An unclosed comment hides the remainder in browsers too.
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        let closing = rest.starts_with("</");
        let start = if closing { 2 } else { 1 };
        if !rest[start..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push('<');
            rest = &rest[1..];
            continue;
        }
        let space = |c: char| c.is_ascii_whitespace() || c == '/';
        let end = rest[start..]
            .find(|c: char| space(c) || c == '>')
            .map_or(rest.len(), |i| start + i);
        let name = rest[start..end].to_ascii_lowercase();
        let mut tag = rest[..end].to_owned();
        let mut source = None;
        let mut at = end;
        loop {
            let gap = at;
            at += rest[at..].len() - rest[at..].trim_start_matches(space).len();
            if at >= rest.len() || rest[at..].starts_with('>') {
                tag.push_str(&rest[gap..at]);
                break;
            }
            // A leading equals sign belongs to the attribute name.
            let first = rest[at..].chars().next().map_or(0, char::len_utf8);
            let key_end = rest[at + first..]
                .find(|c: char| space(c) || matches!(c, '>' | '='))
                .map_or(rest.len(), |i| at + first + i);
            let key = rest[at..key_end].to_ascii_lowercase();
            let after = rest[key_end..].trim_start();
            let mut value = None;
            at = key_end;
            if let Some(after) = after.strip_prefix('=') {
                let after = after.trim_start();
                let begin = rest.len() - after.len();
                let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
                let (from, to, next) = if let Some(quote) = quote {
                    let to = rest[begin + 1..]
                        .find(quote)
                        .map_or(rest.len(), |i| begin + 1 + i);
                    (begin + 1, to, (to + 1).min(rest.len()))
                } else {
                    let to = after
                        .find(|c: char| c.is_ascii_whitespace() || c == '>')
                        .map_or(rest.len(), |i| begin + i);
                    (begin, to, to)
                };
                value = Some(&rest[from..to]);
                at = next;
            }
            if key.starts_with("on") || matches!(key.as_str(), "srcdoc" | "action" | "formaction") {
                continue;
            }
            if matches!(
                key.as_str(),
                "href" | "xlink:href" | "src" | "poster" | "data" | "to"
            ) {
                let raw = value.unwrap_or("");
                match address(raw) {
                    Address::Safe => {}
                    Address::Image if key == "src" || name == "image" => {}
                    Address::App(url) if key == "href" => {
                        if let Some(route) = link(&url) {
                            write!(tag, r#" href="{}""#, esc(&route)).unwrap();
                        }
                        continue;
                    }
                    _ => continue,
                }
                source = Some(raw);
            }
            tag.push_str(&rest[gap..at]);
        }
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix('>') {
            tag.push('>');
            rest = after;
        }
        match name.as_str() {
            "script" => {
                if !closing {
                    let end = rest.to_ascii_lowercase().find("</script");
                    rest = end.map_or("", |end| &rest[end..]);
                }
            }
            "iframe" => {
                // Frames load at once, so offer their address instead.
                if let Some(source) = source.filter(|_| !closing) {
                    write!(
                        out,
                        r#"<a href="{}" target="_blank" rel="noopener noreferrer">Open embedded page</a>"#,
                        source.replace('"', "&quot;")
                    )
                    .unwrap();
                }
            }
            "object" | "embed" | "meta" | "base" | "link" | "form" => {}
            "style" if !closing => {
                let end = rest
                    .to_ascii_lowercase()
                    .find("</style")
                    .unwrap_or(rest.len());
                out.push_str(&tag);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            _ => out.push_str(&tag),
        }
    }
    out.push_str(rest);
    out
}

enum Address {
    Safe,
    Image,
    App(String),
    Blocked,
}

/// Reads an attribute the way browsers do before they look for a scheme.
fn address(raw: &str) -> Address {
    let mut url = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        url.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let numeric = rest.strip_prefix('#').and_then(|tail| {
            let (radix, digits) = match tail.strip_prefix(['x', 'X']) {
                Some(digits) => (16, digits),
                None => (10, tail),
            };
            let end = digits
                .find(|c: char| !c.is_digit(radix))
                .unwrap_or(digits.len());
            let code = u32::from_str_radix(&digits[..end], radix).ok()?;
            let tail = &digits[end..];
            Some((
                char::from_u32(code)?,
                tail.strip_prefix(';').unwrap_or(tail),
            ))
        });
        let named = [
            ("amp;", '&'),
            ("colon;", ':'),
            ("Tab;", '\t'),
            ("NewLine;", '\n'),
            ("sol;", '/'),
            ("quot;", '"'),
            ("lt;", '<'),
            ("gt;", '>'),
        ];
        let known = named
            .iter()
            .find_map(|(name, c)| Some((*c, rest.strip_prefix(name)?)));
        if let Some((c, tail)) = numeric.or(known) {
            url.push(c);
            rest = tail;
        } else {
            url.push('&');
        }
    }
    url.push_str(rest);
    url.retain(|c| !matches!(c, '\t' | '\n' | '\r'));
    let url = url.trim_matches(|c: char| c <= ' ');
    let head = url.split(['/', '?', '#']).next().unwrap_or("");
    let Some((scheme, _)) = head.split_once(':') else {
        // An unread entity before the path could still hide a scheme.
        return if head.contains('&') {
            Address::Blocked
        } else {
            Address::Safe
        };
    };
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" | "mailto" | "tel" => Address::Safe,
        "data" if url[5..].to_ascii_lowercase().starts_with("image/") => Address::Image,
        "obsidian" => Address::App(url.to_owned()),
        _ => Address::Blocked,
    }
}

/// Breaks lines at spaces to at most `limit` characters, for `![[note]]{40}`.
pub fn wrap_text(text: &str, limit: usize) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, line) in text.lines().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let mut count = 0;
        for word in line.split(' ') {
            let length = word.chars().count();
            if count > 0 {
                let fits = count + 1 + length <= limit;
                out.push(if fits { ' ' } else { '\n' });
                count = if fits { count + 1 } else { 0 };
            }
            out.push_str(word);
            count += length;
        }
    }
    out
}

/// Formulas saved as `fileId: $$latex$$` under the Embedded Files heading.
pub fn equations(body: &str) -> std::collections::HashMap<String, String> {
    let mut found = std::collections::HashMap::new();
    let mut section = false;
    let mut at = 0;
    while let Some(line) = body.get(at..).and_then(|rest| rest.lines().next()) {
        let text = line.trim();
        let mut next = at + line.len();
        next += body[next..].find('\n').map_or(1, |i| i + 1);
        if text.starts_with('#') || text == "%%" {
            section = matches!(text, "# Embedded Files" | "## Embedded Files");
        } else if section
            && let Some((id, rest)) = line.split_once(':')
            && rest.trim_start().starts_with("$$")
        {
            let start = at + line.len() - rest.trim_start().len() + 2;
            let Some(end) = body[start..].find("$$") else {
                break;
            };
            found.insert(
                id.trim().to_owned(),
                body[start..start + end].trim().to_owned(),
            );
            next = start + end;
            next += body[next..].find('\n').map_or(2, |i| i + 1);
        }
        at = next;
    }
    found
}

/// Fits generated KaTeX markup to the saved box of a formula.
pub fn math_html(katex: &str, height: f64) -> Option<Html> {
    // Each strut spans its line, so the tallest one is the natural height in em.
    let tall = katex
        .split(r#"class="strut" style="height:"#)
        .skip(1)
        .filter_map(|part| part.split_once("em")?.0.parse::<f64>().ok())
        .fold(0., f64::max);
    let size = height / tall;
    (size.is_finite() && size > 0.).then(|| Html {
        body: format!(
            r#"<div class="drawing-html drawing-math" style="{};font-size:{size:.3}px">{katex}</div>"#,
            themed("color", "#000000")
        ),
        scale: 1.,
    })
}

/// Picks the label of an external card and the page its frame may load. Providers
/// follow `getEmbedLink` upstream, with their cookie-free players where they exist.
fn player(url: &str) -> (&'static str, Option<String>) {
    let Some(rest) = url.strip_prefix("https://") else {
        return ("Open link", None);
    };
    let rest = rest.split('#').next().unwrap_or("");
    let (address, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = address.split_once('/').unwrap_or((address, ""));
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    let valid = |id: &str| {
        !id.is_empty()
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    };
    let param = |key: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
    };
    let start = param("t").or(param("start")).map_or(0, |time| {
        // Plain seconds or a value such as 1h2m3s.
        let (mut total, mut digits) = (0_u32, 0_u32);
        for c in time.chars() {
            match (c.to_digit(10), c) {
                (Some(d), _) => digits = digits.saturating_mul(10).saturating_add(d),
                (_, 'h') => total = total.saturating_add(digits.saturating_mul(3600)),
                (_, 'm') => total = total.saturating_add(digits.saturating_mul(60)),
                (_, 's') => total = total.saturating_add(digits),
                _ => return 0,
            }
            if !c.is_ascii_digit() {
                digits = 0;
            }
        }
        total.saturating_add(digits)
    });
    let video = match (host, parts.as_slice()) {
        ("youtube.com" | "m.youtube.com" | "youtube-nocookie.com", ["watch", ..]) => param("v"),
        (
            "youtube.com" | "m.youtube.com" | "youtube-nocookie.com",
            ["embed" | "shorts" | "live", id, ..],
        ) if *id != "videoseries" => Some(*id),
        ("youtu.be", [id, ..]) => Some(*id),
        _ => None,
    };
    if let Some(id) = video.filter(|id| valid(id)) {
        let time = if start > 0 {
            format!("?start={start}")
        } else {
            String::new()
        };
        return (
            "▶ Play YouTube video",
            Some(format!("https://www.youtube-nocookie.com/embed/{id}{time}")),
        );
    }
    let site = |src: String| ("Load website", Some(src));
    match (host, parts.as_slice()) {
        ("youtube.com", ["playlist"] | ["embed", "videoseries"])
            if param("list").is_some_and(valid) =>
        {
            (
                "▶ Play YouTube playlist",
                Some(format!(
                    "https://www.youtube-nocookie.com/embed/videoseries?list={}",
                    param("list").unwrap()
                )),
            )
        }
        ("vimeo.com", [id, more @ ..]) | ("player.vimeo.com", ["video", id, more @ ..])
            if id.bytes().all(|c| c.is_ascii_digit()) =>
        {
            // Unlisted videos carry a second path segment or an `h` parameter.
            let hash = more.first().copied().or(param("h")).filter(|h| valid(h));
            let hash = hash.map_or(String::new(), |h| format!("&h={h}"));
            (
                "▶ Play Vimeo video",
                Some(format!("https://player.vimeo.com/video/{id}?dnt=1{hash}")),
            )
        }
        ("drive.google.com", ["file", "d", id, ..]) if valid(id) => {
            let key = param("resourcekey").filter(|key| valid(key));
            let key = key.map_or(String::new(), |key| format!("?resourcekey={key}"));
            (
                "▶ Play Google Drive file",
                Some(format!("https://drive.google.com/file/d/{id}/preview{key}")),
            )
        }
        ("figma.com", _) => {
            let mut target = String::new();
            for byte in url.bytes() {
                if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                    target.push(byte as char);
                } else {
                    target.push_str(&format!("%{byte:02X}"));
                }
            }
            site(format!(
                "https://www.figma.com/embed?embed_host=share&url={target}"
            ))
        }
        ("x.com" | "twitter.com", [_, "status", id, ..])
            if id.bytes().all(|c| c.is_ascii_digit()) =>
        {
            site(format!(
                "https://platform.twitter.com/embed/Tweet.html?dnt=true&id={id}"
            ))
        }
        ("reddit.com", ["r", ..]) => site(format!("https://embed.reddit.com/{path}")),
        (
            "instagram.com",
            [kind @ ("p" | "reel" | "reels" | "tv"), id, ..]
            | [_, kind @ ("p" | "reel" | "reels" | "tv"), id, ..],
        ) if valid(id) => {
            let kind = if *kind == "reels" { "reel" } else { kind };
            site(format!("https://www.instagram.com/{kind}/{id}/embed/"))
        }
        ("val.town", ["v", name]) => site(format!("https://www.val.town/embed/{name}")),
        ("giphy.com", ["gifs" | "clips" | "embed", name, ..]) => {
            let id = name.rsplit('-').next().unwrap_or(name);
            site(format!("https://giphy.com/embed/{id}"))
        }
        ("forms.microsoft.com", _) if param("embed").is_none() => {
            let join = if query.is_empty() { '?' } else { '&' };
            site(format!(
                "{}{join}embed=true",
                url.split('#').next().unwrap()
            ))
        }
        // GitHub refuses frames for gists.
        ("gist.github.com", _) => ("Open link", None),
        _ => site(url.to_owned()),
    }
}

/// Draws one page of a local PDF, or its `rect` crop, as a PNG at least `width`
/// pixels wide. Selection values follow `pdfToDataURL` in the pinned plugin.
pub fn pdf_preview(
    bytes: Vec<u8>,
    fragment: &str,
    width: f64,
    walk: &mut Traversal,
) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use hayro::hayro_syntax::{Pdf, page::Rotation};
    const PIXELS: f64 = 4e6;
    walk.charge(bytes.len()).ok()?;
    let value = |key: &str| {
        fragment
            .trim_start_matches('#')
            .split('&')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
    };
    let number = value("page")
        .and_then(|page| page.parse::<usize>().ok())
        .unwrap_or(1);
    let crop: Vec<f64> = value("rect")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| v.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .map(f64::trunc)
        .collect();
    let crop = <[f64; 4]>::try_from(crop).ok();
    // A malformed file must not stop the build.
    let rendered = std::panic::catch_unwind(|| {
        let pdf = Pdf::new(bytes).ok()?;
        let page = pdf.pages().get(number.checked_sub(1)?)?;
        let (w, h) = page.render_dimensions();
        let (w, h) = (f64::from(w), f64::from(h));
        let view = page.intersected_crop_box();
        let (x0, y0, pw, ph) = (view.x0, view.y0, view.width(), view.height());
        // Left, top, width and height in page units after rotation.
        let area = match (crop, page.rotation()) {
            (None, _) => [0., 0., w, h],
            (Some([a, b, c, d]), Rotation::None) => [a - x0, y0 + ph - d, c - a, d - b],
            (Some([a, b, c, d]), Rotation::Horizontal) => [b, ph - c, d - b, c - a],
            (Some([a, b, c, d]), Rotation::Flipped) => [pw - c, b, c - a, d - b],
            (Some([a, b, c, d]), Rotation::FlippedHorizontal) => [pw - d, a, d - b, c - a],
        };
        if !(area[2] > 0. && area[3] > 0. && w > 0. && h > 0.) {
            return None;
        }
        let scale = (width / area[2])
            .clamp(0.1, 8.)
            .min((PIXELS / (w * h)).sqrt())
            .min(60_000. / w.max(h));
        let (cols, rows) = (
            (area[2] * scale).round().max(1.),
            (area[3] * scale).round().max(1.),
        );
        if cols * rows > PIXELS * 1.01 {
            return None;
        }
        let pixmap = hayro::render(
            page,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            &hayro::PixmapSettings {
                x_scale: scale as f32,
                y_scale: scale as f32,
                ..Default::default()
            },
        );
        let (pw, ph) = (pixmap.width().into(), pixmap.height().into());
        let data = pixmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::Alpha);
        let sheet = image::RgbaImage::from_raw(pw, ph, data)?;
        let mut part = image::RgbaImage::new(cols as u32, rows as u32);
        let place = |v: f64| -(v * scale).round() as i64;
        image::imageops::replace(&mut part, &sheet, place(area[0]), place(area[1]));
        Some(part)
    })
    .ok()??;
    walk.charge(rendered.width() as usize * rendered.height() as usize)
        .ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    rendered.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png.into_inner())
    ))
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
    fn zero_height_labels_use_their_line_box_before_rotation() {
        let label = serde_json::json!({"type":"text","text":"one\ntwo","width":80,"height":0,"fontSize":20,"lineHeight":1.25,"angle":std::f64::consts::FRAC_PI_2});
        for (actual, expected) in bounds(label).into_iter().zip([-1., -31., 82., 112.]) {
            assert!((actual - expected).abs() < 1e-9);
        }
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
    fn inline_pixels_drop_container_payloads() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(2, 1)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let mut bytes = bytes.into_inner();
        bytes.extend_from_slice(b"TRAILING_SENTINEL");
        let uri = format!("data:image/png;base64,{}", STANDARD.encode(bytes));
        let mut walk = Traversal::new("root", 8);
        let clean = raster_preview(&uri, &mut walk).unwrap();
        let output = STANDARD.decode(clean.split_once(',').unwrap().1).unwrap();
        assert!(!output.windows(8).any(|w| w == b"SENTINEL"));
        assert_eq!(image::load_from_memory(&output).unwrap().width(), 2);
        assert!(raster_preview(&uri.replace("png", "jpeg"), &mut walk).is_none());
        walk.bytes = 1;
        assert!(raster_preview(&uri, &mut walk).is_none());
    }

    #[test]
    fn fields() {
        let doc = "## Drawing\r\n```json\r\n{\"elements\":[]}\r\n```";
        assert!(parse(doc, Limits::default()).is_ok());
        assert!(parse("broken", Limits::default()).is_err());
        let mut walk = Traversal::new("root", 8);
        assert!(raster_preview("data:image/svg+xml;base64,AAAA", &mut walk).is_none());
        assert!(raster_preview("data:image/png;base64,AA\" onload=bad", &mut walk).is_none());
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
    fn reference_priority_and_confinement() {
        let mut paths = PathIndex::default();
        for name in ["A/Icon.png", "B/Icon.png", "A/Peer.md", "Top.md"] {
            paths.insert(name, name);
        }
        assert_eq!(paths.resolve("A/Drawing.md", "icon.png"), Ok("A/Icon.png"));
        assert_eq!(
            paths.resolve("A/Drawing.md", "/B/Icon.png"),
            Ok("B/Icon.png")
        );
        assert_eq!(paths.resolve("A/Drawing.md", "../Top"), Ok("Top.md"));
        assert_eq!(paths.resolve("Top.md", "Peer"), Ok("A/Peer.md"));
        assert_eq!(
            paths.resolve("Top.md", "Icon.png"),
            Err("ambiguous reference")
        );
        for bad in [
            "../../Top",
            "//outside",
            "file:Top",
            "/../Top",
            "%2e%2e/Top",
            "..\\Top",
        ] {
            assert!(paths.resolve("A/Drawing.md", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn partial_selection_omits_hidden_content() {
        let scene = serde_json::json!({"elements":[
            {"id":"one","type":"frame","width":100,"height":80},
            {"id":"two","type":"text","frameId":"one","text":"kept","width":30,"height":20},
            {"id":"three","type":"text","frameId":"one","text":"hidden","hidden":true},
            {"id":"four","type":"text","x":120,"text":"outside"}
        ]});
        for selector in [
            "^two",
            "^frame=one",
            "^clippedframe=one",
            "^area=one,padding=0",
        ] {
            let mut selected = scene.clone();
            subset(&mut selected, selector).unwrap();
            let rendered = render(&selected, |_| None).unwrap();
            assert_eq!(rendered.text.trim(), "kept");
            assert!(!rendered.svg.contains("outside"));
        }
        assert!(subset(&mut scene.clone(), "^three").is_err());
        assert!(subset(&mut scene.clone(), "^group=one").is_err());
    }

    #[test]
    fn animated_containers_emit_clean_frames_and_bounded_posters() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use image::AnimationDecoder;
        let samples: [(&str, &[u8]); 2] = [
            (
                "gif",
                include_bytes!("../../../fixtures/excalidraw/content/Pulse.gif"),
            ),
            (
                "webp",
                include_bytes!("../../../fixtures/excalidraw/content/Squares.webp"),
            ),
        ];
        for (mime, bytes) in samples {
            let mut input = bytes.to_vec();
            input.extend_from_slice(b"trailing marker");
            let data = format!("data:image/{mime};base64,{}", STANDARD.encode(&input));
            let image = inline_preview(&data, &mut Traversal::new("sample", 1)).unwrap();
            let decode = |src: &str| {
                STANDARD
                    .decode(src.strip_prefix("data:image/png;base64,").unwrap())
                    .unwrap()
            };
            let poster = decode(&image.poster);
            let animation = decode(image.animation.as_ref().unwrap());
            for bytes in [&poster, &animation] {
                assert!(!bytes.windows(15).any(|s| s == b"trailing marker"));
            }
            let decoder =
                image::codecs::png::PngDecoder::new(std::io::Cursor::new(animation)).unwrap();
            let frames = decoder
                .apng()
                .unwrap()
                .into_frames()
                .collect_frames()
                .unwrap();
            assert!(frames.len() >= 2);
            assert_eq!(
                frames[0].buffer(),
                &image::load_from_memory(&poster).unwrap().into_rgba8()
            );
            assert_ne!(frames[0].buffer(), frames.last().unwrap().buffer());
            assert!(frames[0].delay().numer_denom_ms().0 > 0);
            let mut limited = Traversal::new("sample", 1);
            limited.bytes = 48 * 32 * 4;
            let still = inline_preview(&data, &mut limited).unwrap();
            assert_eq!(still.poster, image.poster);
            assert!(still.animation.is_none());
        }
    }

    #[test]
    fn bound_label_masks_are_local_to_visible_geometry() {
        let mut scene = serde_json::json!({"elements":[
            {"type":"text","id":"label","containerId":"edge","width":40,"height":20,"text":"Flow"},
            {"type":"arrow","id":"edge","points":[[0,0],[100,0]],"roughness":0,"angle":std::f64::consts::FRAC_PI_2},
            {"type":"text","id":"hidden","containerId":"edge","width":400,"text":"Excluded","hidden":true}
        ]});
        let preview = |scene: &Value| render(scene, |_| None).unwrap().svg;
        let svg = preview(&scene);
        assert_eq!(svg, preview(&scene));
        assert!(svg.contains(r#"maskUnits="userSpaceOnUse""#));
        assert!(
            svg.contains(r#"x="25" y="-15" width="50" height="30" transform="rotate(-90 50 0)""#)
        );
        assert_eq!(svg.matches(r##"fill="#000""##).count(), 1);
        assert!(!svg.contains("Excluded"));
        let mask_id = |svg: &str| {
            svg.split_once("<mask id=\"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap()
                .to_owned()
        };
        scene["elements"][0]["width"] = 60.into();
        assert_ne!(mask_id(&svg), mask_id(&preview(&scene)));
        scene["elements"][0]["isDeleted"] = true.into();
        assert!(!preview(&scene).contains("<mask"));
    }

    #[test]
    fn projected_endpoints_and_label_share_the_same_route() {
        let mut scene = serde_json::json!({"elements":[
            {"id":"from","type":"rectangle","x":10,"width":80,"height":40,"angle":std::f64::consts::FRAC_PI_2},
            {"id":"to","type":"ellipse","x":210,"y":40,"width":40,"height":40,"strokeWidth":2},
            {"id":"edge","type":"arrow","x":40,"y":60,"points":[[0,0],[200,0]],
             "startBinding":{"mode":"inside","fixedPoint":[1,0.5],"elementId":"from"},
             "endBinding":{"mode":"orbit","fixedPoint":[0.5,0.5],"elementId":"to"}},
            {"id":"label","type":"text","text":"Flow","containerId":"edge","width":40,"height":20,"x":9000,"y":5000,"labelPosition":0.25}
        ]});
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains("M10 0C"));
        assert!(!svg.contains("9000"));
        let route = ArrowRoute::new(
            &scene["elements"][2],
            scene["elements"][2]["points"].as_array().unwrap(),
            &[
                ("from", &scene["elements"][0]),
                ("to", &scene["elements"][1]),
            ]
            .into(),
        )
        .unwrap();
        let (x, y) = route.label_center(&scene["elements"][2], Some(0.25));
        assert!((x - 88.5).abs() < 1e-8 && (y - 60.).abs() < 1e-8);
        scene["elements"][1]["isDeleted"] = true.into();
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains(" 200 0"));
        assert!(!svg.contains("endBinding"));
    }

    #[test]
    fn elbow_corner_and_dragged_label_use_distinct_anchors() {
        let arrow =
            serde_json::json!({"type":"arrow","elbowed":true,"points":[[0,0],[30,0],[30,90]]});
        let route = ArrowRoute::new(
            &arrow,
            arrow["points"].as_array().unwrap(),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(route.label_center(&arrow, None), (30., 0.));
        assert_eq!(route.label_center(&arrow, Some(0.5)), (30., 30.));
    }

    #[test]
    fn static_vector_projection_rejects_active_or_external_content() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let clean = |s: &str| vector_preview(s.as_bytes(), &mut Traversal::new("test", 1));
        let data=clean(r##"<svg viewBox="0 0 20 20"><metadata>excluded</metadata><g id="excluded"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##).unwrap();
        let xml =
            String::from_utf8(STANDARD.decode(data.split_once(',').unwrap().1).unwrap()).unwrap();
        assert!(xml.contains("#ff0000") && !xml.contains("excluded"));
        for node in [
            r#"<rect onload="alert(1)"/>"#,
            r#"<rect fill="url(https://denied.invalid)"/>"#,
            r#"<image href="file:///blocked"/>"#,
            r#"<use href="external"/>"#,
            "<script/>",
            "<foreignObject/>",
            "<style/>",
            "<animate/>",
            r#"<g style="display:none"/>"#,
        ] {
            assert!(
                clean(&format!("<svg><circle r='3'/>{node}</svg>")).is_none(),
                "{node}"
            );
        }
    }

    #[test]
    fn local_fonts_keep_untrusted_names_and_path_syntax_out_of_css() {
        let mut fonts = LocalFonts::default();
        let key = "alias</style><script>";
        for route in [
            "//remote.invalid/test.ttf",
            "/../test.ttf",
            "https://remote.invalid/a.ttf",
            "/a\\test.ttf",
        ] {
            assert!(fonts.insert(key, route, &[0; 32]).is_err());
        }
        fonts
            .insert(key, "/faces/test \"(1).ttf", &[1; 32])
            .unwrap();
        let scene =
            serde_json::json!({"elements":[{"type":"text","text":"Label","fontFamily":key}]});
        let preview = render_with_fonts(
            &scene,
            |_| None,
            &Default::default(),
            &Default::default(),
            &fonts,
        )
        .unwrap();
        assert!(
            preview
                .svg
                .contains("/faces/test%20%22%281%29.ttf?v=GlintLocal")
        );
        assert!(!preview.svg.contains("<script>"));
        assert!(!font_header("x.ttf", b"invalid"));
        assert!(!font_header("x.woff2", &[0; 64]));
    }

    #[test]
    fn exported_paint_and_geometry_match_pinned_fixtures() {
        assert_eq!(night_color("#ffd8a8"), "#4c2b01");
        assert_eq!(night_color("#1e1e1e"), "#d3d3d3");
        assert_eq!(night_color("#fff8"), "#12121288");
        let scene = serde_json::json!({"elements":[
            {"type":"diamond","width":170,"height":130,"backgroundColor":"#ffd8a8"},
            {"type":"text","text":"مرحبا","textAlign":"left"}
        ]});
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains("M86 0C103.11 13.99 118.73 27.39 170 66"));
        assert!(svg.contains("M85.53 0.23L168.11 65.71"));
        assert!(svg.contains(r#"direction="rtl""#) && svg.contains(r#"text-anchor="end""#));
    }

    #[test]
    fn seeded_hatches_and_elbows_match_exported_controls() {
        let scene = serde_json::json!({"elements":[
            {"type":"rectangle","width":180,"height":90,"roundness":{"type":3},"roughness":2,"seed":73,"backgroundColor":"#74c0fc","fillStyle":"cross-hatch"},
            {"type":"arrow","points":[[0,0],[0,30],[130,30]],"elbowed":true,"seed":1,"roughness":1,"startArrowhead":"circle","endArrowhead":"triangle"}
        ]});
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains("M0.87 23.28C8.89 10.95 12.56 9.14 20.56 0.64"));
        assert!(svg.contains("M22.5 0C46.7 -5.42 77.9 -0.32 157.5 0"));
        assert!(svg.contains("M0 15C-1.3 25.53 5.88 31.63 15 30"));
        assert!(svg.contains("M0.74 -7.72C2.21 -7.67"));
        assert!(svg.contains("M130 30C127.84 31.94"));
    }

    #[test]
    fn paired_scene_reproduces_exported_paths() {
        let doc = include_str!("../../../fixtures/excalidraw/content/Sketch.excalidraw.md");
        let scene = parse(doc, Limits::default()).unwrap();
        let svg = render(&scene, |_| None).unwrap().svg;
        // Leading path data from the pinned plugin's own export of this file.
        for (id, path) in [
            (
                "cross",
                "M2.85 7.77C2.85 7.77 2.85 7.77 2.85 7.77M2.85 7.77C2.85 7.77 2.85 7.77",
            ),
            (
                "zigzag",
                "M-2.01 19.45C2.3 14 10.14 9.56 20.04 0.19M-2.01 19.45C3.12 14.4 10.99",
            ),
            (
                "gemHatch",
                "M6.95 36.52C6.95 36.52 6.95 36.52 6.95 36.52M6.95 36.52C6.95 36.52 6.95",
            ),
            (
                "ovalHatch",
                "M9.77 19.09C9.77 19.09 9.77 19.09 9.77 19.09M9.77 19.09C9.77 19.09 9.77",
            ),
            (
                "blob",
                "M-2.23 8.66C0.36 6.99 5.06 4.32 11.29 -0.79M-2.23 8.66C1.29 5.88 4.91",
            ),
            (
                "ringHead",
                "M2.2 -0.26C12.16 11.73 39.52 68.69 62.21 70.62C84.9 72.55 125.54 21.19",
            ),
            (
                "elbow",
                "M0 0C1.16 5.68 -1.4 12.66 0 24M0 0C0.21 8.31 -0.92 18.39 0 24M0",
            ),
            (
                "pressure",
                "M3.67 -1.80Q3.67 -1.80 5.59 1.18 7.51 4.17 9.10 6.88",
            ),
            (
                "uniform",
                "M74.47 39.06Q74.47 39.06 74.62 38.53 74.76 38.00",
            ),
            ("outlined", "M0.00 -0.00Q0.00 -0.00 11.68 14.51 23.36 29.03"),
            (
                "filled",
                "M-85.58 -28.02C-85.58 -28.02 -85.58 -28.02 -85.58 -28.02M-85.58",
            ),
            (
                "wedge",
                "M7.52 19.79C7.52 19.79 7.52 19.79 7.52 19.79M7.52 19.79C7.52 19.79 7.52",
            ),
        ] {
            let element = svg.split(&format!("data-element=\"{id}\"")).nth(1).unwrap();
            let element = element.split("data-element=").next().unwrap();
            assert!(element.contains(&format!(" d=\"{path}")), "{id}");
        }
        assert!(svg.contains(">29 Feb 2024</text>") && svg.contains(">A long b...</text>"));
        // The label follows its container and the frame fades its own child.
        assert!(svg.find("\"caption\"") > svg.find("\"triangle\""));
        assert!(svg.contains(r#"stroke-opacity="0.3" fill-opacity="0.3""#));
    }

    #[test]
    fn outlined_pen_strokes_fade_as_one_shape() {
        let svg = |outlined: bool| {
            let scene = serde_json::json!({"elements":[{
                "id":"pen","type":"freedraw","x":0,"y":0,"width":40,"height":20,
                "strokeColor":"#a5d8ff","backgroundColor":"#a5d8ff","strokeWidth":2,"opacity":60,
                "points":[[0,0],[20,10],[40,20]],"pressures":[],"simulatePressure":true,
                "customData":{"strokeOptions":{"hasOutline":outlined,"outlineWidth":4}}
            }]});
            render(&scene, |_| None).unwrap().svg
        };
        let highlighter = svg(true);
        assert!(highlighter.contains(r#" opacity="0.6""#));
        assert!(!highlighter.contains("stroke-opacity"));
        assert!(svg(false).contains(r#"stroke-opacity="0.6" fill-opacity="0.6""#));
    }

    #[test]
    fn embedded_notes_lose_app_links_handlers_and_frames() {
        let clean =
            |html: &str| safe_html(html, |url| url.ends_with("Known").then(|| "/known".into()));
        for kept in [
            "<p class='x'>a &lt; b < c <!doctype html></p>",
            "<a href=\"./n#^a\" data-x=1>n</a><a href=mailto:a@example.com>m</a><br/>",
            "<img src=\"data:image/png;base64,AA==\" alt=\"a > b\">",
            "<style>a > b { color: red }</style><input type=\"checkbox\" checked disabled>",
            "<a href=\"https://example.com/?a=1&amp;next=obsidian%3A%2F%2Fopen\">x</a>",
        ] {
            assert_eq!(clean(kept), kept);
        }
        assert_eq!(
            clean("<a class=\"b\" href=\"obsidian://open?file=Known\">k</a>"),
            "<a class=\"b\" href=\"/known\">k</a>"
        );
        for href in [
            "\"obsidian://open?file=Other\"",
            "'OBSIDIAN://command'",
            "obsidian&colon;//open",
            "\"&#111;bsidian&#x3a;//open\"",
            "\" java&Tab;script:alert(1)\"",
            "\"java\nscript:alert(1)\"",
            "\"file:///etc/hosts\"",
            "\"data:text/html,x\"",
            "\"vscode://file\"",
            "\"&bogus;x\"",
        ] {
            assert_eq!(
                clean(&format!("<a href={href}>x</a>")),
                "<a>x</a>",
                "{href}"
            );
            assert_eq!(
                clean(&format!("<a/HREF = {href}>x</a>")),
                "<a>x</a>",
                "{href}"
            );
        }
        assert_eq!(
            clean("<b onclick=\"x('>')\" ONLOAD=y>t</b><script>if (a<b) {}</script>z"),
            "<b>t</b>z"
        );
        assert_eq!(
            clean("<iframe src=\"https://example.com/a\" srcdoc=\"x\"></iframe>"),
            r#"<a href="https://example.com/a" target="_blank" rel="noopener noreferrer">Open embedded page</a>"#
        );
        assert_eq!(
            clean("<iframe src=\"javascript:x\"></iframe><!-- <a \" -->"),
            ""
        );
        // Truncated tags end safely.
        for cut in [
            "<a href=\"javascript:x",
            "<a href=",
            "<a onclick",
            "<script>x",
            "<",
        ] {
            assert!(!clean(cut).contains("script"), "{cut}");
        }
    }

    #[test]
    fn external_cards_use_known_players_only() {
        for (url, src) in [
            (
                "https://www.youtube.com/watch?x=1&v=abc_-1&t=1h2m3s",
                "https://www.youtube-nocookie.com/embed/abc_-1?start=3723",
            ),
            (
                "https://youtube.com/shorts/abc",
                "https://www.youtube-nocookie.com/embed/abc",
            ),
            (
                "https://www.youtube.com/playlist?list=PL1",
                "https://www.youtube-nocookie.com/embed/videoseries?list=PL1",
            ),
            (
                "https://vimeo.com/12/ab",
                "https://player.vimeo.com/video/12?dnt=1&h=ab",
            ),
            (
                "https://drive.google.com/file/d/F1/view?usp=x",
                "https://drive.google.com/file/d/F1/preview",
            ),
            (
                "https://www.figma.com/file/a?b=c",
                "https://www.figma.com/embed?embed_host=share&url=https%3A%2F%2Fwww.figma.com%2Ffile%2Fa%3Fb%3Dc",
            ),
            (
                "https://x.com/name/status/42?s=1",
                "https://platform.twitter.com/embed/Tweet.html?dnt=true&id=42",
            ),
            (
                "https://www.instagram.com/name/reels/Ab/",
                "https://www.instagram.com/reel/Ab/embed/",
            ),
            // Malformed IDs and lookalike hosts load as ordinary websites.
            ("https://youtu.be/a%22b", "https://youtu.be/a%22b"),
            (
                "https://youtube.com.example/watch?v=abc",
                "https://youtube.com.example/watch?v=abc",
            ),
        ] {
            assert_eq!(player(url).1.as_deref(), Some(src), "{url}");
        }
        for url in [
            "http://youtube.com/watch?v=abc",
            "https://gist.github.com/a/b",
            "/note",
        ] {
            assert_eq!(player(url), ("Open link", None));
        }
    }

    #[test]
    fn pdf_pages_reject_bad_selections_and_input() {
        let file = include_bytes!("../../../fixtures/excalidraw/content/Paper.pdf");
        let mut walk = Traversal::new("root", 8);
        let mut size = |fragment: &str, width| {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let uri = pdf_preview(file.to_vec(), fragment, width, &mut walk)?;
            let data = STANDARD.decode(uri.split_once(',')?.1).ok()?;
            let image = image::load_from_memory(&data).ok()?;
            Some((image.width(), image.height()))
        };
        assert_eq!(size("page=2", 100.), Some((100, 50)));
        assert_eq!(
            size("page=2&rect=50,25,150,75&color=red", 100.),
            Some((100, 50))
        );
        assert_eq!(size("page=3", 100.), Some((100, 200)));
        // An incomplete rectangle shows the page, as upstream does.
        assert_eq!(size("page=2&rect=1,2,3", 100.), Some((100, 50)));
        assert_eq!(size("page=0", 100.), None);
        assert_eq!(size("page=9", 100.), None);
        assert_eq!(size("page=2&rect=50,25,50,75", 100.), None);
        assert_eq!(size("page=2&rect=0,0,999999999,999999999", 100.), None);
        assert!(pdf_preview(b"%PDF-1.4 broken".to_vec(), "", 100., &mut walk).is_none());
    }

    #[test]
    fn saved_formulas_and_wrap_limits() {
        let body = "a1: $$not here$$\n## Embedded Files\nb2: [[x.png]]\nc3: $$x\n+ y$$\n\nd4: $$z$$\ne5: $$open\n%%\n";
        let found = equations(body);
        assert_eq!(found.len(), 2);
        assert_eq!(found["c3"], "x\n+ y");
        assert_eq!(found["d4"], "z");
        assert_eq!(wrap_text("one two three\nfour", 7), "one two\nthree\nfour");
        assert_eq!(wrap_text("unbroken é", 3), "unbroken\né");
        let html = math_html(r#"<span class="strut" style="height:2em;"></span>"#, 50.).unwrap();
        assert!(html.body.contains("font-size:25.000px"));
        assert!(math_html("<b>none</b>", 50.).is_none());
    }

    #[test]
    fn slides_follow_upstream_order_and_exclusions() {
        use serde_json::json;
        let titles = |elements: Value| -> Vec<String> {
            slides(elements.as_array().unwrap())
                .iter()
                .map(|s| s["title"].as_str().unwrap().to_owned())
                .collect()
        };
        let frame = |name: Value, meta: Value| json!({"type":"frame","id":"f","name":name,"x":0,"y":0,"width":10,"height":10,"customData":{"slideshow":meta}});
        let order = |n: i64, excluded: bool| json!({"schemaVersion":2,"kind":"frame","order":n,"excluded":excluded});
        // Without metadata names sort by code unit and unnamed frames get numbers.
        assert_eq!(
            titles(json!([
                frame("b".into(), Value::Null),
                frame("B".into(), Value::Null),
                frame(Value::Null, Value::Null)
            ])),
            ["B", "Frame 03", "b"]
        );
        assert_eq!(
            titles(json!([
                frame("a".into(), Value::Null),
                frame("late".into(), order(5, false)),
                frame("out".into(), order(1, true)),
                frame("early".into(), order(0, false)),
                frame("invalid".into(), order(-1, true)),
            ])),
            ["early", "late", "a", "invalid"]
        );
        let line = |meta: Value| json!([{"type":"line","id":"l","x":5,"y":5,"points":[[0,0],[10,10],[40,30],[20,20],[9,9]],"customData":{"slideshow":meta}}]);
        assert!(titles(line(Value::Null)).is_empty());
        let legacy = slides(
            line(json!({"hidden":true,"originalProps":{}}))
                .as_array()
                .unwrap(),
        );
        assert_eq!(legacy.len(), 2);
        assert_eq!(legacy[1]["box"], json!([25.0, 25.0, 20.0, 10.0]));
        // Records match their saved corners before their position.
        assert_eq!(
            titles(line(
                json!({"schemaVersion":2,"kind":"path","hidden":false,"originalProps":{},"slides":[
                    {"id":"x","title":"Second","pair":[[45,35],[25,25]]},
                    {"id":"y","excluded":true,"pair":[[5,5],[15,15]]}
                ]})
            )),
            ["Second"]
        );
    }

    #[test]
    fn extreme_scenes_stay_finite_and_bounded() {
        let sizes = [0., 0.01, 1., 75., 1e4, 1e7];
        let kinds = [
            "rectangle",
            "diamond",
            "ellipse",
            "stickynote",
            "line",
            "arrow",
            "freedraw",
        ];
        for (i, kind) in kinds.into_iter().enumerate() {
            for (j, w) in sizes.into_iter().enumerate() {
                let style = ["cross-hatch", "zigzag", "solid"][j % 3];
                for h in sizes {
                    let scene = serde_json::json!({"elements":[{
                        "type":kind,"width":w,"height":h,"seed":i + j,"backgroundColor":"#fff",
                        "roughness":j % 3,"strokeWidth":0.1,"angle":1,"roundness":{"type":3},
                        "fillStyle":style,
                        "arc":{"start":-1e6,"sweep":w % 7.},"startArrowhead":"cardinality_one_or_many",
                        "points":[[0,0],[w,h],[w,h],[-w,0],[0.001,0]]
                    }]});
                    let svg = render(&scene, |_| None).unwrap().svg;
                    assert!(
                        !svg.contains("NaN") && !svg.contains("inf"),
                        "{kind} {w} {h}"
                    );
                }
            }
        }
    }

    #[test]
    fn dense_hatches_have_a_bounded_fallback() {
        let scene = serde_json::json!({"elements":[
            {"type":"rectangle","width":10000,"height":10000,"strokeWidth":0.25,"backgroundColor":"#123456","fillStyle":"zigzag"}
        ]});
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains("<pattern ") && svg.len() < 10000);
    }

    #[test]
    fn font_metrics_and_arrow_markers() {
        let scene = serde_json::json!({"elements":[
            {"type":"text","fontFamily":8,"fontSize":20,"text":"Example"},
            {"type":"arrow","points":[[0,0],[120,0]],"startArrowhead":"cardinality_zero_or_many","endArrowhead":"cardinality_exactly_one"}
        ]});
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains(r#"y="17.5""#) && svg.contains("GlintComicShanns"));
        // Both ends reproduce the pinned plugin's exported curves.
        for path in [
            "M1.35 6.35C4.78 5.8 6.62 4.7 15 0.12M1.35 6.35C5.27 4.12 8.66 3.34 15 0.12",
            "M23.06 -6.08C24.23 -6.05 25.76 -4.71 26.57 -3.73C27.39 -2.76 27.81 -1.44 27.95 -0.25C28.08 0.94 28.06 2.32 27.39 3.39C26.73 4.45 25.15 5.78 23.96 6.12C22.77 6.47 21.38 6.12 20.26 5.47C19.14 4.81 17.74 3.43 17.24 2.2C16.74 0.96 16.97 -0.8 17.28 -1.94C17.58 -3.08 17.97 -3.94 19.07 -4.63C20.18 -5.31 23.06 -5.96 23.89 -6.04C24.72 -6.13 24.06 -5.22 24.05 -5.12",
            "M111.94 8.52C112.78 5.95 111.76 2.74 111.81 -8.39M111.94 8.52C112.22 3.25 111.82 -0.32 111.81 -8.39",
        ] {
            assert!(svg.contains(path), "{path}");
        }
    }

    #[test]
    fn rotated_frame_clips_in_local_coordinates() {
        let mut svg = String::new();
        frame_clip(
            &mut svg,
            &serde_json::json!({"x":50,"y":-30,"width":80,"height":40,"angle":std::f64::consts::FRAC_PI_2}),
        );
        assert!(svg.contains(
            r#"<rect x="50" y="-30" width="80" height="40" rx="8" transform="rotate(90 90 -10)"/>"#
        ));
        let id = svg.split('"').nth(1).unwrap();
        assert!(svg.ends_with(&format!(r#"<g clip-path="url(#{id})">"#)));
    }

    #[test]
    fn clipping_retains_geometry_without_frame_metadata() {
        let mut scene = serde_json::json!({"elements":[
            {"type":"frame","id":"paper","width":60,"height":30,"name":"excluded","link":"excluded"},
            {"type":"rectangle","x":-400,"width":450,"height":40,"frameId":"paper"}
        ]});
        subset(&mut scene, "^clippedframe=paper").unwrap();
        let svg = render(&scene, |_| panic!("unexpected frame link"))
            .unwrap()
            .svg;
        assert!(svg.contains(r#"viewBox="-16 -16 92 62""#));
        assert!(svg.contains(r#"width="60" height="30" rx="8""#));
        assert!(!svg.contains("excluded"));
    }

    #[test]
    fn crop_flip_and_seeded_strokes() {
        let scene = serde_json::json!({"elements":[
            {"type":"image","width":50,"height":30,"fileId":"asset","scale":[-1,1],
             "crop":{"naturalWidth":300,"naturalHeight":200,"x":25,"y":50,"width":100,"height":60}},
            {"type":"diamond","width":60,"height":40,"seed":12,"roughness":2}
        ]});
        let project = |s: &Value| {
            render_nested(
                s,
                |_| None,
                &Default::default(),
                &[("asset".to_owned(), Some("/example.png".to_owned().into()))].into(),
            )
            .unwrap()
            .svg
        };
        let svg = project(&scene);
        assert_eq!(project(&scene), svg);
        assert!(svg.contains("scale(-1 1)"));
        assert!(svg.contains(r#"viewBox="25 50 100 60""#));
        assert!(svg.contains(r#"<image width="300" height="200""#));
        let mut changed = scene;
        changed["elements"][1]["seed"] = Value::from(91);
        assert_ne!(project(&changed), svg);
    }

    #[test]
    fn branch_stack_unwinds_on_failure() {
        let mut walk = Traversal::new("root", 2);
        for _ in 0..2 {
            let result: Result<()> = walk.visit("child", |walk| walk.visit("root", |_| Ok(())));
            assert_eq!(result, Err("circular transclusion"));
        }
        let result: Result<()> = walk.visit("child", |walk| {
            walk.visit("leaf", |walk| walk.visit("deep", |_| Ok(())))
        });
        assert_eq!(result, Err("embed depth limit"));
        assert_eq!(walk.visit::<_, &str>("child", |_| Ok(7)), Ok(7));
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
