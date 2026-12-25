#[path = "og/drawing.rs"]
mod drawing;
#[path = "og/html.rs"]
mod html;
#[path = "og_template.rs"]
mod template;
use base64::Engine;
use cosmic_text::{
    Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap, fontdb,
};
pub(crate) use drawing::thumbnail;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ColorType, ImageEncoder};
use resvg::tiny_skia::Pixmap;
use resvg::usvg::{self, Options, Tree};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Arc;
pub(crate) use template::Template;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct OgThemeColors {
    pub light: String,
    pub lightgray: String,
    pub gray: String,
    pub darkgray: String,
    pub dark: String,
    pub secondary: String,
    pub highlight: String,
}

impl Default for OgThemeColors {
    fn default() -> Self {
        Self {
            light: "#faf8f8".into(),
            lightgray: "#e5e5e5".into(),
            gray: "#727272".into(),
            darkgray: "#4e4e4e".into(),
            dark: "#2b2b2b".into(),
            secondary: "#284b63".into(),
            highlight: "rgba(143, 159, 169, 0.15)".into(),
        }
    }
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OgImageFormat {
    Webp,
    Jpeg,
}

impl OgImageFormat {
    #[allow(dead_code)]
    pub fn from_opt(fmt: Option<&str>) -> Self {
        if fmt == Some("jpeg") {
            Self::Jpeg
        } else {
            Self::Webp
        }
    }
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct OgCardInput {
    pub base_url: String,
    pub title: String,
    pub description: String,
    pub date_text: Option<String>,
    pub reading_time_text: String,
    pub tags: Vec<String>,
    #[serde(skip)]
    pub icon_png: Option<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub format: OgImageFormat,
    pub webp_preset: OgWebpPreset,
    pub template: Template,
    /// Static SVG of a drawing. It takes the place of the text card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing: Option<String>,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OgWebpPreset {
    Fast,
    Compact,
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

fn parse_css_color(hex: &str) -> Color {
    let h = hex.trim();
    if let Some(raw) = h.strip_prefix('#')
        && raw.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&raw[0..2], 16),
            u8::from_str_radix(&raw[2..4], 16),
            u8::from_str_radix(&raw[4..6], 16),
        )
    {
        return Color::rgb(r, g, b);
    }
    Color::rgb(0x2b, 0x2b, 0x2b)
}

fn blend_pixel(pixmap: &mut Pixmap, x: i32, y: i32, color: Color) {
    if x < 0 || y < 0 {
        return;
    }
    let ux = x as u32;
    let uy = y as u32;
    if ux >= pixmap.width() || uy >= pixmap.height() {
        return;
    }
    let idx = ((uy * pixmap.width() + ux) * 4) as usize;
    let data = pixmap.data_mut();
    let [sr, sg, sb, sa] = [color.r(), color.g(), color.b(), color.a()];
    if sa == 0 {
        return;
    }
    if sa == 255 {
        data[idx] = sr;
        data[idx + 1] = sg;
        data[idx + 2] = sb;
        data[idx + 3] = 255;
        return;
    }
    let a = f32::from(sa) / 255.0;
    let inv = 1.0 - a;
    data[idx] = (f32::from(sr) * a + f32::from(data[idx]) * inv)
        .round()
        .min(255.0) as u8;
    data[idx + 1] = (f32::from(sg) * a + f32::from(data[idx + 1]) * inv)
        .round()
        .min(255.0) as u8;
    data[idx + 2] = (f32::from(sb) * a + f32::from(data[idx + 2]) * inv)
        .round()
        .min(255.0) as u8;
    data[idx + 3] = 255;
}

struct TextBlock<'a> {
    text: &'a str,
    x: f32,
    y: f32,
    max_width: f32,
    font_size: f32,
    line_height: f32,
    weight: Weight,
    color: Color,
    max_lines: Option<usize>,
}

fn clamp_and_shape(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    line_height: f32,
    max_width: f32,
    weight: Weight,
    max_lines: Option<usize>,
) -> (Buffer, usize, f32) {
    let mut attrs = Attrs::new()
        .family(Family::Name(OG_FONT_FAMILY))
        .weight(weight);
    // Match Quartz's glyph advances without changing the built-in or user fonts.
    if font_system.db().faces().any(|face| {
        face.weight == weight
            && matches!(
                face.post_script_name.as_str(),
                "SchibstedGrotesk-Bold" | "SourceSansPro-Regular"
            )
    }) {
        attrs
            .font_features
            .disable(cosmic_text::FeatureTag::KERNING);
    }
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut candidate = normalized.clone();
    let mut kept = normalized.as_str();
    let mut by_char = false;

    loop {
        let mut buf = Buffer::new(font_system, Metrics::new(font_size, line_height));
        buf.set_wrap(Wrap::Word);
        buf.set_size(Some(max_width), None);
        buf.set_text(&candidate, &attrs, Shaping::Advanced, None);
        buf.shape_until_scroll(font_system, false);

        let runs: Vec<_> = buf.layout_runs().collect();
        let line_count = runs.len();
        let max_line_w = runs.iter().map(|r| r.line_w).fold(0.0_f32, f32::max);

        if let Some(limit) = max_lines
            && line_count > limit
            && !kept.is_empty()
        {
            if kept.len() == normalized.len() {
                let glyphs = runs[limit - 1].glyphs;
                let start = glyphs.iter().map(|g| g.start).min().unwrap_or(0);
                let end = glyphs.iter().map(|g| g.end).max().unwrap_or(0);
                let word = normalized[..end].rfind(' ').map_or(0, |i| i + 1);
                by_char = word <= start && !normalized[end..].starts_with(' ');
                if by_char {
                    kept = &normalized[..end];
                }
            }
            kept = match kept.rfind(' ') {
                Some(space) if !by_char => &kept[..space],
                _ => {
                    by_char = true;
                    kept.char_indices()
                        .next_back()
                        .map_or("", |(i, _)| &kept[..i])
                }
            };
            candidate = format!("{}...", kept.trim_end());
            continue;
        }
        return (buf, line_count, max_line_w);
    }
}

fn measure_text_width(
    font_system: &mut FontSystem,
    text: &str,
    font_size: f32,
    weight: Weight,
) -> f32 {
    let (_, _, w) = clamp_and_shape(
        font_system,
        text,
        font_size,
        font_size * 1.2,
        4096.0,
        weight,
        None,
    );
    w
}

fn draw_text_block(
    font_system: &mut FontSystem,
    cache: &mut SwashCache,
    pixmap: &mut Pixmap,
    block: &TextBlock<'_>,
) -> f32 {
    let (mut buf, line_count, _) = clamp_and_shape(
        font_system,
        block.text,
        block.font_size,
        block.line_height,
        block.max_width,
        block.weight,
        block.max_lines,
    );
    let ox = block.x.round() as i32;
    let oy = block.y.round() as i32;
    buf.draw(font_system, cache, block.color, |dx, dy, w, h, color| {
        if w == 1 && h == 1 {
            blend_pixel(pixmap, ox + dx, oy + dy, color);
        } else {
            for py in 0..h as i32 {
                for px in 0..w as i32 {
                    blend_pixel(pixmap, ox + dx + px, oy + dy + py, color);
                }
            }
        }
    });
    (line_count.max(1) as f32) * block.line_height
}

struct MeasuredFooter {
    date_width: f32,
    reading_width: f32,
    tag_widths: Vec<(String, f32)>,
}

fn build_og_chrome_svg(card: &OgCardInput, footer: &MeasuredFooter, footer_only: bool) -> String {
    let w = card.width as f32;
    let h = card.height as f32;
    let pad = f32::from(card.template.padding);
    let footer_line_y = h - pad - 68.0;
    let footer_icon_y = footer_line_y
        + if card.template.quartz_body {
            37.0
        } else {
            24.0
        };
    let stroke = if card.template.quartz_body { 1 } else { 2 };

    let mut svg = String::with_capacity(2048);
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        card.width, card.height, card.width, card.height
    );
    if !footer_only {
        let _ = writeln!(
            svg,
            r#"  <rect x="0" y="0" width="{}" height="{}" fill="{}" />"#,
            card.width,
            card.height,
            xml_escape(&card.template.colors.light)
        );

        if let Some(icon) = &card.icon_png {
            let b64 = base64::engine::general_purpose::STANDARD.encode(icon);
            let cx = pad + 28.0;
            let cy = pad + 28.0;
            let _ = writeln!(
                svg,
                r#"  <defs><clipPath id="og-icon-clip"><circle cx="{cx}" cy="{cy}" r="28"/></clipPath></defs>"#
            );
            let _ = writeln!(
                svg,
                r#"  <image href="data:image/png;base64,{b64}" x="{pad}" y="{pad}" width="56" height="56" clip-path="url(#og-icon-clip)" preserveAspectRatio="xMidYMid slice" />"#
            );
        }
    }
    let _ = writeln!(
        svg,
        r#"  <line x1="{pad}" y1="{footer_line_y:.1}" x2="{:.1}" y2="{footer_line_y:.1}" stroke="{}" stroke-width="1" />"#,
        w - pad,
        xml_escape(&card.template.colors.lightgray)
    );

    let mut left_x = pad;
    let gray = xml_escape(&card.template.colors.gray);
    if card.date_text.is_some() {
        let _ = writeln!(
            svg,
            r#"  <g transform="translate({left_x:.1}, {footer_icon_y:.1}) scale(1.1667)" fill="none" stroke="{gray}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="18" rx="2" ry="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/></g>"#
        );
        left_x += 28.0 + 8.0 + footer.date_width + 32.0;
    }

    let _ = writeln!(
        svg,
        r#"  <g transform="translate({left_x:.1}, {footer_icon_y:.1}) scale(1.1667)" fill="none" stroke="{gray}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></g>"#
    );
    left_x += 28.0 + 8.0 + footer.reading_width;

    let mut right_x = w - pad;
    let highlight = xml_escape(&card.template.colors.highlight);
    for (_label, label_w) in footer.tag_widths.iter().rev() {
        let pill_w = label_w + 32.0;
        let pill_x = right_x - pill_w;
        if pill_x < left_x + 48.0 {
            break;
        }
        let pill_y = footer_line_y
            + if card.template.quartz_body {
                31.0
            } else {
                18.0
            };
        let _ = writeln!(
            svg,
            r#"  <rect x="{pill_x:.1}" y="{pill_y:.1}" width="{pill_w:.1}" height="40" rx="10" fill="{highlight}" />"#
        );
        right_x = pill_x - 8.0;
    }

    svg.push_str("</svg>\n");
    svg
}

type Hash = [u8; 32];
pub(crate) type Fingerprint = (Hash, Hash, u64);

// Only fingerprints survive a preview build. The published WebP is the cache payload.
pub(crate) struct OgCache {
    root: PathBuf,
    disk: PathBuf,
    entries: HashMap<String, Fingerprint>,
    #[cfg(test)]
    pub(crate) hits: usize,
}

impl OgCache {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            disk: root.parent().unwrap_or(root).join(".glint/cache/og"),
            entries: HashMap::new(),
            #[cfg(test)]
            hits: 0,
        }
    }

    pub(crate) fn retain_pages(&mut self, live: &std::collections::HashSet<String>) {
        self.entries.retain(|name, _| {
            name.strip_suffix("-og-image.webp")
                .is_some_and(|slug| live.contains(slug))
        });
    }

    pub(crate) fn record(&mut self, rel: String, entry: Option<Fingerprint>) {
        if let Some(entry) = entry {
            self.entries.insert(rel, entry);
        } else {
            #[cfg(test)]
            {
                self.hits += 1;
            }
        }
    }

    pub(crate) fn render(
        &self,
        rel: &str,
        card: &OgCardInput,
        bank: &OgFontBank,
        worker: &mut Option<OgWorker>,
    ) -> io::Result<(Vec<u8>, Option<Fingerprint>)> {
        let mut digest = Sha256::new();
        digest.update(b"og-v5");
        digest.update(bank.font_hash);
        if let Some(icon) = &card.icon_png {
            digest.update(Sha256::digest(icon));
        }
        serde_json::to_writer(&mut digest, card)?;
        let key: Hash = digest.finalize().into();
        if let Some((previous, expected, len)) = self.entries.get(rel)
            && *previous == key
            && let Ok(meta) = std::fs::symlink_metadata(self.root.join(rel))
            && meta.is_file()
            && meta.len() == *len
            && let Ok(bytes) = std::fs::read(self.root.join(rel))
            && Hash::from(Sha256::digest(&bytes)) == *expected
        {
            return Ok((bytes, None));
        }
        let cached = self.disk.join(format!("{}.webp", hex::encode(key)));
        if let Ok(meta) = std::fs::symlink_metadata(&cached)
            && meta.is_file()
            && let Ok(bytes) = std::fs::read(&cached)
            && bytes.starts_with(b"RIFF")
            && bytes.get(8..12) == Some(b"WEBP")
        {
            let entry = (key, Sha256::digest(&bytes).into(), bytes.len() as u64);
            return Ok((bytes, Some(entry)));
        }
        let bytes = worker
            .get_or_insert_with(|| bank.worker())
            .render_card(card)?;
        let entry = (key, Sha256::digest(&bytes).into(), bytes.len() as u64);
        std::fs::create_dir_all(&self.disk)?;
        let temp = self.disk.join(format!(
            "{}-{}-{:?}.tmp",
            hex::encode(key),
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&temp, &bytes)?;
        std::fs::rename(temp, cached)?;
        Ok((bytes, Some(entry)))
    }
}

const OG_FONT_FAMILY: &str = "Plus Jakarta Sans";

pub struct OgFontBank {
    custom: Option<fontdb::Database>,
    font_hash: Hash,
    fonts: Vec<Arc<Vec<u8>>>,
}

pub(crate) struct OgWorker {
    font_system: FontSystem,
    swash_cache: SwashCache,
}

impl OgFontBank {
    pub fn from_ttf_bytes(fonts: &[&[u8]]) -> Self {
        let mut hash = Sha256::new();
        for font in fonts {
            hash.update(Sha256::digest(font));
        }
        Self {
            custom: None,
            font_hash: hash.finalize().into(),
            fonts: fonts.iter().map(|f| Arc::new(f.to_vec())).collect(),
        }
    }

    pub fn from_embedded() -> Self {
        Self::from_ttf_bytes(&[
            include_bytes!("og_fonts/PlusJakartaSans-400.ttf"),
            include_bytes!("og_fonts/PlusJakartaSans-700.ttf"),
        ])
    }

    pub(crate) fn worker(&self) -> OgWorker {
        let sources = self
            .fonts
            .iter()
            .map(|bytes| fontdb::Source::Binary(bytes.clone()));
        let font_system = if let Some(db) = &self.custom {
            FontSystem::new_with_locale_and_db("en-US".into(), db.clone())
        } else {
            FontSystem::new_with_fonts(sources)
        };
        OgWorker {
            font_system,
            swash_cache: SwashCache::new(),
        }
    }
}

impl OgWorker {
    pub(crate) fn render_card(&mut self, card: &OgCardInput) -> io::Result<Vec<u8>> {
        if let Some(pixmap) = card
            .drawing
            .as_deref()
            .and_then(|svg| drawing::render(svg, card.width, card.height))
        {
            return encode_image(pixmap.data(), card);
        }
        let date_width = card
            .date_text
            .as_deref()
            .map(|d| measure_text_width(&mut self.font_system, d, 28.0, Weight::NORMAL))
            .unwrap_or(0.0);
        let reading_width = measure_text_width(
            &mut self.font_system,
            &card.reading_time_text,
            28.0,
            Weight::NORMAL,
        );
        let tag_widths: Vec<(String, f32)> = card
            .tags
            .iter()
            .take(3)
            .map(|t| {
                let label = format!("#{t}");
                let w = measure_text_width(&mut self.font_system, &label, 24.0, Weight::NORMAL);
                (label, w)
            })
            .collect();
        let footer = MeasuredFooter {
            date_width,
            reading_width,
            tag_widths,
        };

        if let Some(layout) = &card.template.layout {
            return layout.render(self, card, &footer);
        }
        let svg = build_og_chrome_svg(card, &footer, false);
        let tree = Tree::from_str(&svg, &Options::default()).map_err(io::Error::other)?;
        let mut pixmap = Pixmap::new(card.width, card.height)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid dimensions"))?;
        resvg::render(&tree, usvg::Transform::default(), &mut pixmap.as_mut());

        let pad = f32::from(card.template.padding);
        let content_w = (card.width as f32 - 2.0 * pad).max(100.0);
        let header_x = if card.icon_png.is_some() {
            pad + 56.0 + 16.0
        } else {
            pad
        };
        draw_text_block(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pixmap,
            &TextBlock {
                text: &card.base_url,
                x: header_x,
                y: pad + 10.0,
                max_width: content_w - (header_x - pad),
                font_size: 32.0,
                line_height: 38.0,
                weight: Weight::NORMAL,
                color: parse_css_color(&card.template.colors.gray),
                max_lines: Some(1),
            },
        );

        let use_smaller = card.title.encode_utf16().count() > 32;
        let title_size =
            f32::from(card.template.title_size) * if use_smaller { 64.0 / 72.0 } else { 1.0 };
        let gap = f32::from(card.template.gap);
        let desc_size = f32::from(card.template.description_size);
        let title_h = draw_text_block(
            &mut self.font_system,
            &mut self.swash_cache,
            &mut pixmap,
            &TextBlock {
                text: &card.title,
                x: pad,
                y: pad + 56.0 + gap,
                max_width: content_w,
                font_size: title_size,
                line_height: title_size * 1.2,
                weight: Weight::BOLD,
                color: parse_css_color(&card.template.colors.dark),
                max_lines: Some(2),
            },
        );

        let footer_line_y = card.height as f32 - pad - 68.0;
        let desc_y = pad + 56.0 + gap + title_h + gap + f32::from(card.template.quartz_body);
        let max_desc_lines = ((footer_line_y - desc_y - 16.0) / (desc_size * 1.4))
            .floor()
            .max(1.0) as usize;
        if card.template.show_description && desc_y + desc_size * 1.4 <= footer_line_y {
            draw_text_block(
                &mut self.font_system,
                &mut self.swash_cache,
                &mut pixmap,
                &TextBlock {
                    text: &card.description,
                    x: pad,
                    y: desc_y,
                    max_width: content_w,
                    font_size: desc_size,
                    line_height: desc_size * 1.4,
                    weight: Weight::NORMAL,
                    color: parse_css_color(&card.template.colors.darkgray),
                    max_lines: Some(max_desc_lines.min(5)),
                },
            );
        }
        self.draw_footer(card, &footer, &mut pixmap);
        unpremultiply_rgba(pixmap.data_mut());
        encode_image(pixmap.data(), card)
    }

    fn draw_footer(&mut self, card: &OgCardInput, footer: &MeasuredFooter, pixmap: &mut Pixmap) {
        let pad = f32::from(card.template.padding);
        let footer_line_y = card.height as f32 - pad - 68.0;
        let footer_text_y = footer_line_y
            + if card.template.quartz_body {
                35.0
            } else {
                22.0
            };
        let mut left_x = pad;
        if let Some(date_str) = &card.date_text {
            left_x += 28.0 + 8.0;
            draw_text_block(
                &mut self.font_system,
                &mut self.swash_cache,
                pixmap,
                &TextBlock {
                    text: date_str,
                    x: left_x,
                    y: footer_text_y,
                    max_width: footer.date_width + 16.0,
                    font_size: 28.0,
                    line_height: 34.0,
                    weight: Weight::NORMAL,
                    color: parse_css_color(&card.template.colors.gray),
                    max_lines: Some(1),
                },
            );
            left_x += footer.date_width + 32.0;
        }
        left_x += 28.0 + 8.0;
        draw_text_block(
            &mut self.font_system,
            &mut self.swash_cache,
            pixmap,
            &TextBlock {
                text: &card.reading_time_text,
                x: left_x,
                y: footer_text_y,
                max_width: footer.reading_width + 16.0,
                font_size: 28.0,
                line_height: 34.0,
                weight: Weight::NORMAL,
                color: parse_css_color(&card.template.colors.gray),
                max_lines: Some(1),
            },
        );
        left_x += footer.reading_width;

        let mut right_x = card.width as f32 - pad;
        let tag_color = parse_css_color(&card.template.colors.secondary);
        for (label, label_w) in footer.tag_widths.iter().rev() {
            let pill_w = label_w + 32.0;
            let pill_x = right_x - pill_w;
            if pill_x < left_x + 48.0 {
                break;
            }
            draw_text_block(
                &mut self.font_system,
                &mut self.swash_cache,
                pixmap,
                &TextBlock {
                    text: label,
                    x: pill_x + 16.0,
                    y: footer_line_y
                        + if card.template.quartz_body {
                            37.0
                        } else {
                            24.0
                        },
                    max_width: label_w + 8.0,
                    font_size: 24.0,
                    line_height: 29.0,
                    weight: Weight::NORMAL,
                    color: tag_color,
                    max_lines: Some(1),
                },
            );
            right_x = pill_x - 8.0;
        }
    }
}

pub(super) fn resize_icon(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    if rgba.width().min(rgba.height()) <= 56 {
        return None;
    }
    // Resample premultiplied colors so transparent pixels do not bleed into thin strokes.
    for pixel in rgba.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for c in &mut pixel.0[..3] {
            *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
        }
    }
    let mut icon = image::DynamicImage::ImageRgba8(rgba)
        .resize_to_fill(56, 56, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    unpremultiply_rgba(&mut icon);
    let mut png = Cursor::new(Vec::new());
    icon.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

fn unpremultiply_rgba(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a != 0 && a != 255 {
            let alpha = f32::from(a) / 255.0;
            for channel in &mut px[..3] {
                *channel = (f32::from(*channel) / alpha).round().min(255.0) as u8;
            }
        }
    }
}

fn encode_image(rgba: &[u8], card: &OgCardInput) -> io::Result<Vec<u8>> {
    let (width, height) = (card.width, card.height);
    match card.format {
        OgImageFormat::Webp if card.webp_preset == OgWebpPreset::Fast => {
            let mut buf = Vec::new();
            WebPEncoder::new_lossless(&mut buf)
                .write_image(rgba, width, height, ColorType::Rgba8.into())
                .map_err(|err| io::Error::other(format!("encoding OG WebP: {err}")))?;
            Ok(buf)
        }
        OgImageFormat::Webp => {
            let mut config = webp::WebPConfig::new()
                .map_err(|()| io::Error::other("initializing OG WebP encoder"))?;
            config.lossless = 1;
            config.exact = 1;
            config.method = 3;
            // In lossless mode, quality controls encoding effort.
            config.quality = 75.0;
            webp::Encoder::from_rgba(rgba, width, height)
                .encode_advanced(&config)
                .map(|encoded| encoded.to_vec())
                .map_err(|err| io::Error::other(format!("encoding OG WebP: {err:?}")))
        }
        OgImageFormat::Jpeg => {
            let mut buf = Vec::new();
            let mut rgb = Vec::with_capacity((width * height * 3) as usize);
            for px in rgba.as_chunks::<4>().0 {
                rgb.extend_from_slice(&px[..3]);
            }
            JpegEncoder::new_with_quality(Cursor::new(&mut buf), 85)
                .write_image(&rgb, width, height, ColorType::Rgb8.into())
                .map_err(io::Error::other)?;
            Ok(buf)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_titles_stay_within_their_line_limit() {
        let mut fonts = OgFontBank::from_embedded().worker().font_system;
        let cjk = "静的サイト生成器の設計".repeat(12);
        for (text, least) in [
            (cjk.clone(), 20),
            (format!("Glint {cjk}"), 20),
            ("several ordinary words ".repeat(12), 20),
            ("unbroken".repeat(40), 1),
        ] {
            let (buffer, lines, _) =
                clamp_and_shape(&mut fonts, &text, 64.0, 76.8, 1080.0, Weight::BOLD, Some(2));
            let shown = buffer.lines[0].text();
            assert!(lines <= 2, "{lines} lines: {shown}");
            assert!(shown.chars().count() >= least, "{shown}");
            assert!(lines == 1 || shown.ends_with("..."), "{shown}");
        }
    }

    #[test]
    fn renders_og_webp_and_jpeg_cards_at_exact_dimensions() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bank = OgFontBank::from_embedded();
        let icon = std::fs::read(repo.join("rust/app/src/units/brand/icon.png")).unwrap();

        let card = OgCardInput {
            base_url: "example.com".into(),
            title: "Social Images and Rust Rendering".into(),
            description: "Rendered in pure Rust via usvg, resvg, cosmic-text and image-webp without Node or Sharp at runtime.".into(),
            date_text: Some("13 Des 2026".into()),
            reading_time_text: "2 min read".into(),
            tags: vec!["rust".into(), "quartz".into()],
            icon_png: Some(icon),
            width: 1200,
            height: 630,
            format: OgImageFormat::Webp,
            webp_preset: OgWebpPreset::Compact,
            template: Template::load(&repo.join("og.yaml"),&serde_json::Value::Null).unwrap(),
            drawing: None,
        };

        let mut worker = bank.worker();
        let webp_bytes = worker.render_card(&card).unwrap();
        assert_eq!(&webp_bytes[..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");
        let decoded = image::load_from_memory(&webp_bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (1200, 630));

        let img = decoded.to_rgba8();
        let mut fast_card = card.clone();
        fast_card.webp_preset = OgWebpPreset::Fast;
        let fast_webp = encode_image(img.as_raw(), &fast_card).unwrap();
        assert!(webp_bytes.len() < fast_webp.len());
        assert_eq!(image::load_from_memory(&fast_webp).unwrap().to_rgba8(), img);
        let bg = img.get_pixel(0, 0).0;
        let non_bg = img.pixels().filter(|p| p.0 != bg).count();
        assert!(
            non_bg > 5_000,
            "expected rendered glyphs/icon, got {non_bg} non-bg pixels"
        );

        let mut jpg_card = card;
        jpg_card.format = OgImageFormat::Jpeg;
        let jpg_bytes = worker.render_card(&jpg_card).unwrap();
        assert_eq!(&jpg_bytes[..2], &[0xFF, 0xD8]);
        let decoded_jpg = image::load_from_memory(&jpg_bytes).unwrap();
        assert_eq!((decoded_jpg.width(), decoded_jpg.height()), (1200, 630));
    }
}
