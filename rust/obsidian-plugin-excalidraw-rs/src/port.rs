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

fn placeholder(svg: &mut String, w: f64, h: f64) {
    write!(svg,r##"<rect width="{w}" height="{h}" stroke-dasharray="4 4"/><text y="16" fill="#555" stroke="none">Unavailable</text>"##).unwrap();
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

fn point_center(points: &[Point]) -> Point {
    let (mut left, mut top) = points[0];
    let (mut right, mut bottom) = (left, top);
    for &(x, y) in points {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    ((left + right) / 2., (top + bottom) / 2.)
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
    lengths: Vec<f64>,
    center: Point,
}

impl ArrowRoute {
    fn new(el: &Value, raw: &[Value], objects: &std::collections::HashMap<&str, &Value>) -> Self {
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
        let center = point_center(&points);
        let mut lengths = Vec::with_capacity(points.len());
        lengths.push(0.);
        for pair in points.windows(2) {
            let [(x, y), (u, v)] = [pair[0], pair[1]];
            lengths.push(lengths.last().unwrap() + (x - u).hypot(y - v));
        }
        Self {
            points,
            lengths,
            center,
        }
    }

    // Cut the label out of the arrow only. A paper-colored rectangle would
    // hide objects below the arrow and would be wrong on transparent paper.
    fn label_mask(&self, arrow: &Value, labels: &[&Value]) -> Result<String> {
        use std::hash::{DefaultHasher, Hash, Hasher};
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
        let (mut left, mut top) = self.center;
        for &(x, y) in &self.points {
            left = left.min(x);
            top = top.min(y);
        }
        let padding = 64. + num(&arrow["strokeWidth"], 2.).clamp(0., 100.) * 2.;
        left -= padding;
        top -= padding;
        let region = format!(
            r#"x="{left}" y="{top}" width="{}" height="{}""#,
            2. * (self.center.0 - left),
            2. * (self.center.1 - top)
        );
        // Identical masks may share a fragment across inline copies. Never use
        // a source element ID, which can recur with different geometry.
        let mut hash = DefaultHasher::new();
        (&region, &holes).hash(&mut hash);
        let id = format!("glint-arrow-{:016x}", hash.finish());
        Ok(format!(
            r##"<defs><mask id="{id}" maskUnits="userSpaceOnUse" {region}><rect {region} fill="#fff" stroke="none"/>{holes}</mask></defs><g mask="url(#{id})">"##
        ))
    }

    fn label_center(&self, parent: &Value, position: Option<f64>) -> Point {
        let n = self.points.len();
        let (i, t) = if let Some(position) = position {
            let distance = self.lengths[n - 1] * position.clamp(0., 1.);
            let i = self
                .lengths
                .partition_point(|&s| s < distance)
                .saturating_sub(1);
            let span = self.lengths[i + 1] - self.lengths[i];
            (
                i,
                if span > 0. {
                    (distance - self.lengths[i]) / span
                } else {
                    0.
                },
            )
        } else {
            ((n - 1) / 2, if n % 2 == 0 { 0.5 } else { 0. })
        };
        let (x, y) = self.points[i];
        let (u, v) = self.points[i + 1];
        let (px, py) = rotate(
            (x + (u - x) * t, y + (v - y) * t),
            self.center,
            num(&parent["angle"], 0.),
        );
        (px + num(&parent["x"], 0.), py + num(&parent["y"], 0.))
    }
}

fn arrowhead(
    svg: &mut String,
    head: &Value,
    (x, y): Point,
    ((u, v), length): (Point, f64),
    stroke: &str,
    sw: f64,
    (seed, rough): (u32, f64),
) {
    let Some(name) = head.as_str() else { return };
    if length == 0. {
        return;
    }
    let direction = (y - v).atan2(x - u).to_degrees();
    let paint = if name.ends_with("_outline") {
        "var(--drawing-paper,white)"
    } else {
        stroke
    };
    let size = (length / 2.).min(15.);
    if rough > 0.
        && matches!(
            name,
            "circle" | "circle_outline" | "dot" | "triangle" | "triangle_outline"
        )
    {
        let path = if name.starts_with("triangle") {
            let point = |angle: f64| {
                let (sin, cos) = (direction + angle).to_radians().sin_cos();
                (x - size * cos, y - size * sin)
            };
            let mut sample = sketch_samples(seed);
            let mut path = String::new();
            for pair in [(x, y), point(-25.), point(25.), (x, y)].windows(2) {
                sketch_edge(
                    &mut path,
                    pair[0],
                    pair[1],
                    rough.min(1.),
                    false,
                    true,
                    &mut sample,
                );
            }
            path
        } else {
            let r = ((size + sw - 2.) / 2.).max(0.);
            sketch_ellipse((x, y), (r, r), seed, rough.min(0.5), false)
        };
        let joined = path[1..].replace('M', "L");
        write!(svg,r#"<path d="M{joined}" fill="{paint}" stroke="none"/><path d="{path}" stroke-dasharray="none" fill="none"/>"#).unwrap();
        return;
    }
    write!(svg,r#"<g transform="translate({x} {y}) rotate({direction})" stroke-dasharray="none" fill="{paint}">"#).unwrap();
    match name {
        "dot" | "circle" | "circle_outline" => {
            write!(svg, r#"<circle r="{}"/>"#, ((size + sw - 2.) / 2.).max(0.)).unwrap()
        }
        "bar" => write!(svg, r#"<path d="M0 -{size}V{size}"/>"#).unwrap(),
        "cardinality_one"
        | "cardinality_many"
        | "cardinality_one_or_many"
        | "cardinality_zero_or_many"
        | "cardinality_exactly_one"
        | "cardinality_zero_or_one"
        | "crowfoot_one"
        | "crowfoot_many"
        | "crowfoot_one_or_many" => {
            let scale = (length / 40.).min(1.);
            write!(svg, r#"<g transform="scale({scale})" fill="none">"#).unwrap();
            if name.ends_with("many") {
                svg.push_str(r#"<path d="M-1.405 -6.339L-15 0L-1.405 6.339"/>"#);
            }
            if name.contains("zero_or") {
                write!(
                    svg,
                    r#"<circle cx="-22.5" r="{}" fill="var(--drawing-paper,white)"/>"#,
                    (13. + sw) * 0.4
                )
                .unwrap();
            }
            if name.ends_with("one_or_many") {
                svg.push_str(r#"<path d="M-13.126 -8.452V8.452"/>"#);
            }
            if matches!(
                name,
                "cardinality_one" | "crowfoot_one" | "cardinality_exactly_one"
            ) {
                svg.push_str(r#"<path d="M-18.126 -8.452V8.452"/>"#);
            }
            if matches!(name, "cardinality_zero_or_one" | "cardinality_exactly_one") {
                svg.push_str(r#"<path d="M-8.126 -8.452V8.452"/>"#);
            }
            svg.push_str("</g>");
        }
        _ => {
            let diamond = matches!(name, "diamond" | "diamond_outline");
            let triangle = matches!(name, "triangle" | "triangle_outline");
            let (side, angle) = if diamond {
                ((length / 4.).min(12.), 25.)
            } else if triangle {
                (size, 25.)
            } else {
                let side = (length / 2.).min(25.);
                (side, 20. + 10. * ((25. - side) / 15.).min(1.))
            };
            let (sin, cos) = angle.to_radians().sin_cos();
            let (dx, dy) = (side * cos, side * sin);
            let close = if diamond {
                format!("L-{} 0Z", 2. * dx)
            } else if triangle {
                "Z".into()
            } else {
                String::new()
            };
            let fill = if close.is_empty() { "none" } else { paint };
            write!(
                svg,
                r#"<path d="M-{dx:.3} -{dy:.3}L0 0L-{dx:.3} {dy:.3}{close}" fill="{fill}"/>"#
            )
            .unwrap();
        }
    }
    svg.push_str("</g>");
}

fn ink(svg: &mut String, el: &Value, points: &[Point], sw: f64) -> Result<()> {
    // Smooth the centerline first. Each side is then a continuous quadratic
    // spline through the pressure offsets, with semicircles at the tips.
    let constant = el["strokeOptions"]["variability"] == "constant";
    let simulated = el["simulatePressure"]
        .as_bool()
        .unwrap_or(!el["pressures"].is_array());
    let step = 1. - 0.85 * num(&el["strokeOptions"]["streamline"], 0.5).clamp(0., 1.);
    let mut pressure = 0.5;
    let mut center = points[0];
    let mut samples = Vec::with_capacity(points.len());
    for (i, &(x, y)) in points.iter().enumerate() {
        let (dx, dy) = (x - center.0, y - center.1);
        if simulated {
            pressure += 0.25 * (1. / (1. + dx.hypot(dy) / (sw + 1.) / 4.) - pressure);
        } else {
            pressure = num(&el["pressures"][i], pressure).clamp(0., 1.);
        }
        let radius = if constant {
            sw * 0.7
        } else {
            sw * 4.25 * ((0.2 + 0.6 * pressure) * std::f64::consts::FRAC_PI_2).sin()
        };
        let t = if i + 1 == points.len() { 1. } else { step };
        center = (center.0 + dx * t, center.1 + dy * t);
        if i == 0 || dx.hypot(dy) > 0.001 {
            samples.push((center, radius));
        }
    }
    let last = samples.len() - 1;
    if last == 0 {
        let ((x, y), r) = samples[0];
        write!(
            svg,
            r#"<circle cx="{x}" cy="{y}" r="{r}" stroke="none" fill="inherit"/>"#
        )
        .unwrap();
        return Ok(());
    }
    // Blend the incoming and outgoing unit tangents according to their
    // alignment. A long subsequent segment must not dominate a short one.
    let tangent = |i: usize| {
        let (x, y) = samples[i].0;
        let (a, b) = samples[i + 1].0;
        let len = (a - x).hypot(b - y).max(0.0001);
        ((a - x) / len, (b - y) / len)
    };
    let edge = |i: usize, side: f64| {
        let ((x, y), r) = samples[i];
        let (u, v) = tangent(i.saturating_sub(1));
        let (a, b) = tangent(i.min(last - 1));
        let dot = (u * a + v * b).clamp(0., 1.);
        let (dx, dy) = (a + (u - a) * dot, b + (v - b) * dot);
        (x + side * dy * r, y - side * dx * r)
    };
    // The exported outline truncates coordinates after midpoint interpolation.
    let truncate = |v: f64| (v * 100.).trunc() / 100.;
    let first = edge(0, 1.);
    write!(
        svg,
        r#"<path stroke="none" fill="inherit" d="M{:.2} {:.2}"#,
        truncate(first.0),
        truncate(first.1)
    )
    .unwrap();
    let mut prev = first;
    let mut append = |next: Point| -> Result<()> {
        if svg.len() > LIMIT * 2 {
            return Err("preview too large");
        }
        write!(
            svg,
            "Q{:.2} {:.2} {:.2} {:.2}",
            truncate(prev.0),
            truncate(prev.1),
            truncate((prev.0 + next.0) / 2.),
            truncate((prev.1 + next.1) / 2.)
        )
        .unwrap();
        prev = next;
        Ok(())
    };
    for side in [1., -1.] {
        for i in 0..=last {
            if side > 0. && i == 0 {
                continue;
            }
            append(edge(if side > 0. { i } else { last - i }, side))?;
        }
        let end = if side > 0. { last } else { 0 };
        let (x, y) = samples[end].0;
        let (u, v) = edge(end, side);
        let (steps, turns) = if side > 0. { (29, 3.) } else { (13, 1.) };
        for i in 1..=steps {
            let (sin, cos) =
                ((std::f64::consts::PI + 0.0001) * turns * i as f64 / steps as f64).sin_cos();
            append((
                x + (u - x) * cos - (v - y) * sin,
                y + (u - x) * sin + (v - y) * cos,
            ))?;
        }
    }
    append(first)?;
    write!(
        svg,
        "L{:.2} {:.2}Z\"/>",
        truncate(first.0),
        truncate(first.1)
    )
    .unwrap();
    Ok(())
}

fn sketch_samples(seed: u32) -> impl FnMut() -> f64 {
    let mut state = if seed == 0 { 1 } else { seed };
    move || {
        state = state.wrapping_mul(48271) & 0x7fff_ffff;
        state as f64 / 2147483648.
    }
}

// Interpolate seeded samples around the ellipse with a Catmull-Rom spline.
fn sketch_ellipse((x, y): Point, (rx, ry): Point, seed: u32, rough: f64, double: bool) -> String {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let count = (9. * (TAU * rx.hypot(ry) / std::f64::consts::SQRT_2 / 200.).sqrt())
        .ceil()
        .clamp(9., 512.) as usize;
    let step = TAU / count as f64;
    let mut sample = sketch_samples(seed);
    let mut random = |a: f64, b: f64| rough * (a + (b - a) * sample());
    let rx = rx + random(-rx * 0.05, rx * 0.05);
    let ry = ry + random(-ry * 0.05, ry * 0.05);
    let max = random(0.4, 1.);
    let overlap = step * random(0.1, max);
    let mut path = String::new();
    for (jitter, extra) in [(1., overlap), (1.5, 0.)]
        .into_iter()
        .take(if double { 2 } else { 1 })
    {
        let start = random(-0.5, 0.5) - FRAC_PI_2;
        let mut point = |angle: f64, scale: f64| {
            let (sin, cos) = angle.sin_cos();
            (
                x + random(-jitter, jitter) + scale * rx * cos,
                y + random(-jitter, jitter) + scale * ry * sin,
            )
        };
        let mut points = vec![point(start - step, 0.9)];
        for i in 0..count {
            points.push(point(start + i as f64 * step, 1.));
        }
        points.push(point(start + extra / 2., 1.));
        points.push(point(start + extra, 0.98));
        points.push(point(start + extra / 2., 0.9));
        write!(path, "M{:.2} {:.2}", points[1].0, points[1].1).unwrap();
        for p in points.windows(4) {
            let (a, b, c, d) = (p[0], p[1], p[2], p[3]);
            write!(
                path,
                "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                b.0 + (c.0 - a.0) / 6.,
                b.1 + (c.1 - a.1) / 6.,
                c.0 + (b.0 - d.0) / 6.,
                c.1 + (b.1 - d.1) / 6.,
                c.0,
                c.1
            )
            .unwrap();
        }
    }
    path
}

fn sketch_edge(
    outline: &mut String,
    (x, y): Point,
    (u, v): Point,
    rough: f64,
    solid: bool,
    preserve: bool,
    sample: &mut impl FnMut() -> f64,
) -> [Point; 2] {
    let mut controls = [(0., 0.); 2];
    let (dx, dy) = (u - x, v - y);
    let length = dx.hypot(dy);
    let gain = rough
        * if length < 200. {
            1.
        } else if length > 500. {
            0.4
        } else {
            1.233334 - length * 0.0016668
        };
    for pass in 0..if solid { 2 } else { 1 } {
        let span = 0.2 * (1. + sample());
        let mut jitter = |radius: f64| gain * radius * (2. * sample() - 1.);
        let (bx, by) = (x + jitter(dy / 100.), y + jitter(-dx / 100.));
        let radius = (length / 10.).min(2.) / (1 + pass) as f64;

        write!(
            outline,
            "M{:.2} {:.2}C",
            x + if preserve { 0. } else { jitter(radius) },
            y + if preserve { 0. } else { jitter(radius) }
        )
        .unwrap();
        for (point, t) in controls.iter_mut().zip([span, span * 2.]) {
            *point = (bx + t * dx + jitter(radius), by + t * dy + jitter(radius));
            write!(outline, "{:.2} {:.2} ", point.0, point.1).unwrap();
        }
        write!(
            outline,
            "{:.2} {:.2}",
            u + if preserve { 0. } else { jitter(radius) },
            v + if preserve { 0. } else { jitter(radius) }
        )
        .unwrap();
    }
    controls
}

// Rounded rectangles and elbows use quadratic joins expressed as cubic SVG curves.
fn sketch_join(
    out: &mut String,
    start: Point,
    corner: Point,
    end: Point,
    rough: f64,
    solid: bool,
    sample: &mut impl FnMut() -> f64,
) {
    for radius in [2., 2.3].into_iter().take(if solid { 2 } else { 1 }) {
        let mut control =
            |a: f64, b: f64| (a + 2. * b) / 3. + rough * radius * (2. * sample() - 1.);
        write!(
            out,
            "M{:.2} {:.2}C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
            start.0,
            start.1,
            control(start.0, corner.0),
            control(start.1, corner.1),
            control(end.0, corner.0),
            control(end.1, corner.1),
            end.0,
            end.1
        )
        .unwrap();
    }
}

// Douglas-Peucker simplification is limited to the sampled rectangle corners.
fn simplify_boundary(points: &[Point], tolerance: f64, result: &mut Vec<Point>) {
    let (x, y) = points[0];
    let &(u, v) = points.last().unwrap();
    let (dx, dy) = (u - x, v - y);
    let mut max = 0.;
    let mut index = 0;
    for (i, &(a, b)) in points.iter().enumerate().skip(1).take(points.len() - 2) {
        let t = if dx == 0. && dy == 0. {
            0.
        } else {
            (((a - x) * dx + (b - y) * dy) / (dx * dx + dy * dy)).clamp(0., 1.)
        };
        let distance = (a - (x + t * dx)).hypot(b - (y + t * dy));
        if distance > max {
            max = distance;
            index = i;
        }
    }
    if max > tolerance {
        simplify_boundary(&points[..=index], tolerance, result);
        simplify_boundary(&points[index..], tolerance, result);
    } else {
        result.push((u, v));
    }
}

fn sketch_elbow(
    points: &[Point],
    radius: f64,
    seed: u32,
    rough: f64,
    solid: bool,
) -> Result<(String, Point)> {
    let mut sample = sketch_samples(seed);
    let mut out = String::new();
    let mut prev = points[0];
    for triple in points.windows(3) {
        let (x, y) = triple[1];
        let radius = radius
            .min((triple[0].0 - x).hypot(triple[0].1 - y) / 2.)
            .min((triple[2].0 - x).hypot(triple[2].1 - y) / 2.);
        let inset = |p: Point| {
            let t = (radius / (p.0 - x).hypot(p.1 - y).max(0.001)).min(0.5);
            (x + (p.0 - x) * t, y + (p.1 - y) * t)
        };
        let start = inset(triple[0]);
        let end = inset(triple[2]);
        sketch_edge(&mut out, prev, start, rough, solid, true, &mut sample);
        sketch_join(&mut out, start, (x, y), end, rough, solid, &mut sample);
        if out.len() > LIMIT * 2 {
            return Err("preview too large");
        }
        prev = end;
    }
    let [a, b] = sketch_edge(
        &mut out,
        prev,
        *points.last().unwrap(),
        rough,
        solid,
        true,
        &mut sample,
    );
    // Orient the tip using the last pass of the cubic shaft at t = 0.7.
    let last = *points.last().unwrap();
    let at = |p: f64, a: f64, b: f64, q: f64| 0.027 * p + 0.189 * a + 0.441 * b + 0.343 * q;
    Ok((
        out,
        (at(prev.0, a.0, b.0, last.0), at(prev.1, a.1, b.1, last.1)),
    ))
}

// Rotate the convex boundary into scanline space. Advance each edge from
// the first sampled row where it becomes active, as in the pinned generator.
fn sketch_hatch(
    boundary: &[Point],
    style: &str,
    sw: f64,
    rough: f64,
    sample: &mut impl FnMut() -> f64,
) -> String {
    let gap = (sw * 4.).round().max(1.);
    let mut out = String::new();
    for angle in [49_f64, 139.]
        .into_iter()
        .take(if style == "cross-hatch" { 2 } else { 1 })
    {
        let (sin, cos) = angle.to_radians().sin_cos();
        let rotated: Vec<_> = boundary
            .iter()
            .map(|&(x, y)| (x * cos - y * sin, x * sin + y * cos))
            .collect();
        let top = rotated.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let step = if rough >= 1. && sample() > 0.7 {
            gap
        } else {
            1.
        };
        for row in 0..=4096 {
            let y = top + row as f64 * gap;
            let mut hits = rotated
                .iter()
                .zip(rotated.iter().cycle().skip(1))
                .filter_map(|(&a, &b)| {
                    let ((x0, y0), (x1, y1)) = if a.1 < b.1 { (a, b) } else { (b, a) };
                    if y < y0 || y >= y1 {
                        return None;
                    }
                    let first = top + ((y0 - top) / step).ceil() * step;
                    Some((x0 + (y - first) * (x1 - x0) / (y1 - y0) + 0.5).floor())
                });
            let (Some(a), Some(b)) = (hits.next(), hits.next()) else {
                break;
            };
            let point = |x: f64| (x * cos + y * sin, y * cos - x * sin);
            let start = point(a.min(b));
            let end = point(a.max(b));
            if style == "zigzag" {
                for sign in [-0.5, 0.5] {
                    sketch_edge(
                        &mut out,
                        (start.0 + sign * gap * sin, start.1 + sign * gap * cos),
                        end,
                        rough,
                        true,
                        true,
                        sample,
                    );
                }
            } else {
                sketch_edge(&mut out, start, end, rough, true, true, sample);
            }
        }
    }
    out
}

// The pinned renderer advances the seed for both passes of each edge
// before generating the independently perturbed solid fill.
fn sketch_polygon(
    svg: &mut String,
    corners: [Point; 4],
    seed: u32,
    rough: f64,
    solid: bool,
    fill: bool,
) {
    let mut sample = sketch_samples(seed);
    let mut outline = String::new();
    for i in 0..4 {
        let (x, y) = corners[i];
        let (u, v) = corners[(i + 1) % 4];
        sketch_edge(
            &mut outline,
            (x, y),
            (u, v),
            rough,
            solid,
            rough < 2.,
            &mut sample,
        );
    }
    if fill {
        svg.push_str(r#"<path stroke="none" fill-rule="evenodd" d="M"#);
        for (x, y) in corners {
            write!(
                svg,
                "{:.2} {:.2} ",
                x + rough * (4. * sample() - 2.),
                y + rough * (4. * sample() - 2.)
            )
            .unwrap();
        }
        svg.push_str(r#"Z"/>"#);
    }
    write!(svg, r#"<path fill="none" d="{outline}"/>"#).unwrap();
}

// Round only the joins, keeping the serialized endpoints and elbow runs intact.
fn path_data(points: &[Point], radius: f64, closed: bool, mut seed: u32, rough: f64) -> String {
    let mut path = String::new();
    let n = points.len();
    let mut offset = || {
        seed = seed.wrapping_mul(48271) & 0x7fffffff;
        (seed as f64 / 1073741824. - 1.) * rough
    };
    for (i, &(x, y)) in points.iter().enumerate() {
        let command = if i == 0 { 'M' } else { 'L' };
        let endpoint = !closed && (i == 0 || i + 1 == n);
        let (dx, dy) = if endpoint {
            (0., 0.)
        } else {
            (offset(), offset())
        };
        if radius > 0. && !endpoint {
            let inset = |(u, v): Point| {
                let t = (radius / (u - x).hypot(v - y).max(0.001)).min(0.5);
                (x + (u - x) * t + dx, y + (v - y) * t + dy)
            };
            let (a, b) = inset(points[(i + n - 1) % n]);
            let (c, d) = inset(points[(i + 1) % n]);
            write!(path, "{command}{a:.3} {b:.3}Q{x} {y} {c:.3} {d:.3}").unwrap();
        } else {
            write!(path, "{command}{:.3} {:.3}", x + dx, y + dy).unwrap();
        }
    }
    if closed {
        path.push('Z')
    }
    path
}

fn raster_image(svg: &mut String, el: &Value, w: f64, h: f64, image: &DrawingImage) {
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
}

fn frame_clip(svg: &mut String, frame: &Value) {
    let (x, y, w, h) = (
        num(&frame["x"], 0.),
        num(&frame["y"], 0.),
        num(&frame["width"], 1.).abs(),
        num(&frame["height"], 1.).abs(),
    );
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let angle = num(&frame["angle"], 0.).to_degrees();
    // A local viewport keeps the rounded clip independent of the scene origin
    // and avoids shared clipPath IDs across repeated and nested drawings.
    write!(svg,r#"<g transform="rotate({angle} {cx} {cy})"><svg x="{x}" y="{y}" width="{w}" height="{h}" viewBox="0 0 {w} {h}" overflow="hidden" style="clip-path:inset(0 round 8px) view-box"><g transform="translate({} {}) rotate({} {cx} {cy})">"#,-x,-y,-angle).unwrap();
}

pub struct Preview {
    pub svg: String,
    pub text: String,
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
    let mut text = String::new();
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let elements = scene["elements"].as_array().ok_or("missing elements")?;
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
            routes.insert(id, ArrowRoute::new(el, raw, &objects));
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
    let selected = scene["clippedSelection"] == true;
    let enabled = selected || settings["enabled"] != false;
    for (index, el) in elements.iter().enumerate() {
        if !visible(el) {
            continue;
        }
        let parent = el["containerId"]
            .as_str()
            .and_then(|id| objects.get(id).copied())
            .filter(|_| el["type"] == "text");
        let kind = el["type"].as_str().unwrap_or("");
        let w = num(&el["width"], 1.).abs();
        let h = element_height(el);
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
        let frame = el["frameId"]
            .as_str()
            .or_else(|| parent?["frameId"].as_str())
            .and_then(|id| objects.get(id))
            .filter(|f| matches!(f["type"].as_str(), Some("frame" | "magicframe")))
            .filter(|_| {
                !matches!(kind, "frame" | "magicframe")
                    && (selected || enabled && settings["clip"] != false)
            });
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
            if frame.is_some() {
                return;
            }
            left = left.min(x + u);
            top = top.min(y + v);
            right = right.max(x + u);
            bottom = bottom.max(y + v);
        };
        if matches!(kind, "line" | "freedraw" | "arrow") && !points.is_empty() {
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
        let fill = color(&el["backgroundColor"], "transparent");
        let sw = num(&el["strokeWidth"], 2.).clamp(0., 100.);
        let opacity = num(&el["opacity"], 100.).clamp(0., 100.) / 100.;
        let dash = match el["strokeStyle"].as_str() {
            Some("dashed") => "8 6",
            Some("dotted") => "2 4",
            _ => "none",
        };
        let polygon = matches!(kind, "diamond" | "rectangle");
        let mut rough = num(&el["roughness"], if polygon { 1. } else { 0. }).clamp(0., 3.);
        if polygon
            && (w.min(h) < 20. || w.max(h) < 50.)
            && !(w.min(h) >= 15. && el["roundness"].is_object())
        {
            rough /= if w.max(h) < 10. { 3. } else { 2. };
        }
        let seed = el["seed"].as_i64().unwrap_or(1) as u32;
        let radius = if el["roundness"].is_object() || el["elbowed"] == true {
            num(
                &el["roundness"]["value"],
                if kind == "rectangle" && el["roundness"]["type"] == 3 {
                    (w.min(h) * 0.25).min(32.)
                } else if el["roundness"]["type"] == 2 {
                    w.min(h) * 0.25
                } else {
                    16.
                },
            )
            .clamp(0., 1000.)
        } else {
            0.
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
        let patterned = matches!(kind, "rectangle" | "ellipse" | "diamond" | "line")
            && fill != "transparent"
            && matches!(
                el["fillStyle"].as_str(),
                Some("hachure" | "cross-hatch" | "zigzag")
            );
        let fill = if matches!(kind, "text" | "freedraw" | "arrow") {
            stroke
        } else {
            fill
        };
        let paint;
        let hatched_rect = patterned
            && kind == "rectangle"
            && w > 0.
            && h > 0.
            && (w + h) <= 4096. * (sw * 4.).round().max(1.);
        let vector = if (!patterned || hatched_rect)
            && (polygon || matches!(kind, "text" | "ellipse" | "freedraw" | "arrow" | "line"))
        {
            let paint_fill = fill;
            paint = format!(
                r#" style="stroke:light-dark({stroke},{});fill:light-dark({paint_fill},{})""#,
                night_color(stroke),
                night_color(paint_fill)
            );
            &paint
        } else if matches!(kind, "video" | "frame" | "magicframe")
            || (kind == "image" && !invert_image)
            || nested.contains_key(&index)
        {
            ""
        } else {
            " class=\"drawing-vector\""
        };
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
        write!(svg,r#"<g data-element="{id}" transform="translate({x} {y}) rotate({} {a} {b})" opacity="{opacity}" stroke="{stroke}" fill="{fill}" stroke-width="{sw}" stroke-dasharray="{dash}" stroke-linejoin="round" stroke-linecap="round"{vector}>"#,angle.to_degrees()).unwrap();
        if patterned && !hatched_rect {
            let style = el["fillStyle"].as_str().unwrap();
            let gap = (sw * 4.).max(4.);
            let pattern = format!("glint-{style}-{}-{}", &fill[1..], sw.to_bits());
            let extra = match style {
                "cross-hatch" => format!("M0 0L{gap} {gap}"),
                "zigzag" => format!("L{gap} {gap}"),
                _ => String::new(),
            };
            write!(svg,r#"<defs><pattern id="{pattern}" width="{gap}" height="{gap}" patternUnits="userSpaceOnUse"><path stroke="{fill}" stroke-width="{}" fill="none" stroke-dasharray="none" d="M0 {gap}L{gap} 0{extra}"/></pattern></defs>"#,sw.max(1.)/2.).unwrap();
            write!(svg, r#"<g fill="url(#{pattern})">"#).unwrap();
        } else if kind == "arrow"
            && let Some(bound) = labels.get(id)
        {
            svg.push_str(&routes[id].label_mask(el, bound)?);
        } else {
            svg.push_str("<g>")
        }
        match kind {
            _ if nested.contains_key(&index) => {
                let child = &nested[&index];
                // Only renderer output is accepted here, never SVG from the source.
                let inner = child.svg.replacen(
                    "width:100%;max-height:70vh;",
                    &format!("width:{w}px;height:{h}px;"),
                    1,
                );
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
                write!(svg,r##"<rect data-local-video="" width="{w}" height="{h}" rx="6" fill="#18212a" stroke="none"/><text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" fill="#ffffff" stroke="none" font-size="16">▶ Play video</text>"##).unwrap();
            }
            "embeddable" | "iframe" if href.is_some() => {
                // A native SVG link shares the scene transform. Never interpret
                // vault HTML or contact the destination until explicit navigation.
                write!(svg,r##"<rect width="{w}" height="{h}" rx="4" fill="#eef6ff"/><text x="{a}" y="{b}" text-anchor="middle" dominant-baseline="middle" fill="#16385c" stroke="none" font-size="14">Open link</text>"##).unwrap();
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
                    let border = color(&custom["frameColor"]["stroke"], "#d4d4d4");
                    write!(svg,r#"<rect width="{w}" height="{h}" rx="8" fill="none" stroke="{border}" style="stroke:light-dark({border},{})" stroke-width="1"/>"#,night_color(border)).unwrap();
                }
                if let Some(name) = title {
                    let ink = color(&custom["frameColor"]["nameColor"], "#7a7a7a");
                    write!(svg,r#"<text y="-7.9697265625" fill="{ink}" style="fill:light-dark({ink},{})" stroke="none" font-size="14" font-family="Helvetica, sans-serif">{}</text>"#,night_color(ink),esc(name)).unwrap();
                }
            }
            "rectangle" if hatched_rect => {
                let r = radius.min(a.min(b));
                let mut sample = sketch_samples(seed);
                let mut outline = String::new();
                // Keep the space between strokes clickable within the frame clip.
                write!(
                    svg,
                    r#"<rect width="{w}" height="{h}" rx="{r}" stroke="none" fill="transparent"/>"#
                )
                .unwrap();
                let mut boundary = vec![(r, 0.)];
                let mut prev = (r, 0.);
                for (start, corner, end) in [
                    ((w - r, 0.), (w, 0.), (w, r)),
                    ((w, h - r), (w, h), (w - r, h)),
                    ((r, h), (0., h), (0., h - r)),
                    ((0., r), (0., 0.), (r, 0.)),
                ] {
                    sketch_edge(
                        &mut outline,
                        prev,
                        start,
                        rough,
                        dash == "none",
                        true,
                        &mut sample,
                    );
                    boundary.push(start);
                    if r > 0. {
                        sketch_join(
                            &mut outline,
                            start,
                            corner,
                            end,
                            rough,
                            dash == "none",
                            &mut sample,
                        );
                        let mut steps = 1;
                        while 2. * r * r >= (steps as f64).powi(4) {
                            steps *= 2;
                        }
                        for i in 1..=steps {
                            let t = i as f64 / steps as f64;
                            let q = |a: f64, b: f64, c: f64| {
                                a * (1. - t) * (1. - t) + 2. * b * t * (1. - t) + c * t * t
                            };
                            boundary
                                .push((q(start.0, corner.0, end.0), q(start.1, corner.1, end.1)));
                        }
                    }
                    prev = end;
                }
                let mut simplified = vec![boundary[0]];
                simplify_boundary(
                    &boundary,
                    ((1. + rough) / 2.).min(w.min(h) / 4.),
                    &mut simplified,
                );
                let hatch = sketch_hatch(
                    &simplified,
                    el["fillStyle"].as_str().unwrap(),
                    sw,
                    rough,
                    &mut sample,
                );
                write!(svg,r#"<path style="stroke:light-dark({fill},{})" stroke-width="{}" stroke-dasharray="none" fill="none" d="{hatch}"/><path fill="none" d="{outline}"/>"#,night_color(fill),sw/2.).unwrap();
            }
            "rectangle" if rough == 0. => {
                let r = radius.min(a.min(b));
                write!(svg, r#"<rect width="{w}" height="{h}" rx="{r}"/>"#).unwrap();
            }
            "ellipse" if rough > 0. => {
                let path = sketch_ellipse((a, b), (a, b), seed, rough, dash == "none");
                if fill != "transparent" {
                    let first = path[1..].split('M').next().unwrap();
                    write!(svg, r#"<path stroke="none" d="M{first}Z"/>"#).unwrap();
                }
                write!(svg, r#"<path d="{path}" fill="none"/>"#).unwrap();
            }
            "ellipse" => write!(svg, r#"<ellipse cx="{a}" cy="{b}" rx="{a}" ry="{b}"/>"#).unwrap(),
            "diamond" | "rectangle" => {
                let corners = if kind == "diamond" {
                    let (mx, my) = ((a.floor() + 1.).min(w), (b.floor() + 1.).min(h));
                    [(mx, 0.), (w, my), (mx, h), (0., my)]
                } else {
                    [(0., 0.), (w, 0.), (w, h), (0., h)]
                };
                if rough > 0. && radius == 0. {
                    sketch_polygon(
                        &mut svg,
                        corners,
                        seed,
                        rough,
                        dash == "none",
                        fill != "transparent",
                    );
                } else {
                    let d = path_data(&corners, radius, true, seed, rough);
                    write!(svg, r#"<path d="{d}"/>"#).unwrap();
                    if rough > 0. {
                        let d = path_data(&corners, radius, true, seed.wrapping_add(13), rough);
                        write!(svg, r#"<path fill="none" d="{d}"/>"#).unwrap();
                    }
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
            "freedraw" if !points.is_empty() => ink(&mut svg, el, points, sw)?,
            "line" | "arrow" if points.len() >= 2 => {
                let mut pts = points.to_vec();
                let first = pts[0];
                let last = pts[pts.len() - 1];
                if rough > 0. && pts.len() == 2 && el["elbowed"] != true {
                    pts.insert(1, ((first.0 + last.0) / 2., (first.1 + last.1) / 2.));
                }
                let (d, approach) = if el["elbowed"] == true && rough > 0. {
                    sketch_elbow(&pts, radius, seed, rough, dash == "none")?
                } else {
                    (
                        path_data(&pts, radius, false, seed, rough),
                        pts[pts.len() - 2],
                    )
                };
                let paint = if kind == "arrow" { "none" } else { "inherit" };
                write!(svg, r#"<path d="{d}" fill="{paint}"/>"#).unwrap();
                let marker = if kind == "arrow" { "inherit" } else { stroke };
                arrowhead(
                    &mut svg,
                    &el["startArrowhead"],
                    first,
                    (
                        points[1],
                        (first.0 - points[1].0).hypot(first.1 - points[1].1),
                    ),
                    marker,
                    sw,
                    (seed, rough),
                );
                arrowhead(
                    &mut svg,
                    &el["endArrowhead"],
                    last,
                    (
                        approach,
                        (last.0 - points[points.len() - 2].0)
                            .hypot(last.1 - points[points.len() - 2].1),
                    ),
                    marker,
                    sw,
                    (seed, rough),
                );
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
            svg.push_str("</g></svg></g>");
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
    let svg = format!(
        r#"<svg data-original="{theme}" xmlns="http://www.w3.org/2000/svg" style="display:block;width:100%;max-height:70vh;--drawing-paper:{bg};--drawing-night:{night};background:var(--drawing-bg,{bg})" viewBox="{} {} {} {}">{svg}</svg>"#,
        left - 16.,
        top - 16.,
        right - left + 32.,
        bottom - top + 32.
    );
    Ok(Preview { svg, text })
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
pub fn canvas_scene(board: &Value, limit: usize) -> Result<Value> {
    let nodes = board["nodes"].as_array().ok_or("invalid canvas")?;
    if nodes.len() > limit {
        return Err("canvas exceeds maxElements");
    }
    let mut elements = Vec::new();
    for node in nodes {
        let mut el = serde_json::json!({"id":node["id"],"x":node["x"],"y":node["y"],"width":node["width"],"height":node["height"]});
        match node["type"].as_str() {
            Some("file") => {
                let file = node["file"].as_str().ok_or("invalid canvas file")?;
                let fragment = node["subpath"].as_str().unwrap_or("");
                el["type"] = "embeddable".into();
                el["link"] = format!("[[/{file}{fragment}]]").into();
            }
            Some("text") => {
                el["type"] = "text".into();
                el["text"] = node["text"].clone();
            }
            _ => continue,
        }
        elements.push(el);
    }
    Ok(serde_json::json!({"elements":elements}))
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
            {"type":"arrow","id":"edge","points":[[0,0],[100,0]],"angle":std::f64::consts::FRAC_PI_2},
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
        assert!(svg.contains("M10.000 0.000L164.000 0.000"));
        assert!(!svg.contains("9000"));
        let route = ArrowRoute::new(
            &scene["elements"][2],
            scene["elements"][2]["points"].as_array().unwrap(),
            &[
                ("from", &scene["elements"][0]),
                ("to", &scene["elements"][1]),
            ]
            .into(),
        );
        let (x, y) = route.label_center(&scene["elements"][2], Some(0.25));
        assert!((x - 88.5).abs() < 1e-8 && (y - 60.).abs() < 1e-8);
        scene["elements"][1]["isDeleted"] = true.into();
        let svg = render(&scene, |_| None).unwrap().svg;
        assert!(svg.contains("L200.000 0.000"));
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
        );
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
        assert!(svg.contains("M86.00 0.00C103.11 13.99 118.73 27.39 170.00 66.00"));
        assert!(svg.contains("M85.53 0.23 168.11 65.71"));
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
        assert!(svg.contains("M22.50 0.00C46.70 -5.42 77.90 -0.32 157.50 0.00"));
        assert!(svg.contains("M0.00 15.00C-1.30 25.53 5.88 31.63 15.00 30.00"));
        assert!(svg.contains("M0.74 -7.72C2.21 -7.67"));
        assert!(svg.contains("M130.00 30.00C127.84 31.94"));
    }

    #[test]
    fn dense_hatches_have_a_bounded_fallback() {
        let scene = serde_json::json!({"elements":[
            {"type":"rectangle","width":10000,"height":10000,"strokeWidth":0.1,"backgroundColor":"#123456","fillStyle":"zigzag"}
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
        assert!(
            svg.contains(r#"<circle cx="-22.5""#)
                && svg.contains("M-8.126")
                && svg.contains("M-18.126")
        );
    }

    #[test]
    fn rotated_frame_clips_in_local_coordinates() {
        let mut svg = String::new();
        frame_clip(
            &mut svg,
            &serde_json::json!({"x":50,"y":-30,"width":80,"height":40,"angle":std::f64::consts::FRAC_PI_2}),
        );
        assert!(svg.contains("rotate(90 90 -10)"));
        assert!(svg.contains(r#"viewBox="0 0 80 40""#));
        assert!(svg.contains("clip-path:inset(0 round 8px) view-box"));
        assert!(svg.contains("translate(-50 30) rotate(-90 90 -10)"));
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
        assert!(svg.contains(r#"overflow="hidden""#));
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
