use super::*;
use simplecss::{AttributeOperator, Element, PseudoClass, StyleSheet};

struct Node<'a>(roxmltree::Node<'a, 'a>);
impl Element for Node<'_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(Self)
    }
    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(Self)
    }
    fn has_local_name(&self, name: &str) -> bool {
        self.0.has_tag_name(name)
    }
    fn attribute_matches(&self, name: &str, op: AttributeOperator<'_>) -> bool {
        self.0.attribute(name).is_some_and(|s| op.matches(s))
    }
    fn pseudo_class_matches(&self, _: PseudoClass<'_>) -> bool {
        false
    }
}

#[derive(Debug)]
struct Layer {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    background: Option<Color>,
    color: Color,
    size: u32,
    bold: bool,
    icon: bool,
    text: String,
    auto_y: bool,
    native: bool,
}
#[derive(Debug)]
pub(super) struct Layout(Vec<Layer>);

impl Layout {
    pub(super) fn standard_icon(&self) -> bool {
        self.0
            .iter()
            .filter(|layer| layer.icon)
            .all(|layer| layer.w == 56 && layer.h == 56)
    }
    pub(super) fn parse(html: &str, css: &str, template: &Template) -> io::Result<Self> {
        let palette = &template.colors;
        let pad = u32::from(template.padding);
        let gap = u32::from(template.gap);
        let doc = roxmltree::Document::parse(html)
            .map_err(|e| io::Error::other(format!("og/template.html: {e}")))?;
        let sheet = StyleSheet::parse(css);
        if sheet.rules.is_empty() {
            return Err(io::Error::other("og/style.css: missing CSS rules"));
        }
        let tokens = serde_json::to_value(palette)?;
        let root = doc.root_element();
        let mut layers = Vec::new();
        let mut inherited = parse_css_color(&palette.dark);
        for node in doc.descendants().filter(|n| n.is_element()) {
            let canvas = node == root;
            let tag = node.tag_name().name();
            if !canvas && node.parent_element() != Some(root)
                || !matches!(
                    tag,
                    "article"
                        | "div"
                        | "section"
                        | "header"
                        | "footer"
                        | "main"
                        | "span"
                        | "h1"
                        | "h2"
                        | "p"
                        | "time"
                        | "img"
                )
            {
                return Err(io::Error::other(
                    "og/template.html: use a single container with direct text or image children",
                ));
            }
            let native = root.attribute("data-layout") == Some("quartz") && !canvas;
            let mut layer = Layer {
                native,
                auto_y: native && tag == "p",
                x: 0,
                y: 0,
                w: 1200,
                h: if canvas { 630 } else { 40 },
                background: canvas.then(|| parse_css_color(&palette.light)),
                color: inherited,
                size: 26,
                bold: false,
                icon: tag == "img",
                text: node.text().unwrap_or("").trim().to_owned(),
            };
            if native {
                layer.x = pad;
                layer.w = 1200 - 2 * pad;
                layer.y = match tag {
                    "img" => pad,
                    "header" => {
                        if template.show_icon {
                            layer.x += 72;
                            layer.w -= 72;
                        }
                        pad + 10
                    }
                    "h1" => pad + 56 + gap,
                    "footer" => 630 - pad - 68,
                    _ => 0,
                };
            }
            if layer.icon && node.attribute("src") != Some("{{icon}}") {
                return Err(io::Error::other(
                    "og/template.html: expected img src={{icon}}",
                ));
            }
            for rule in &sheet.rules {
                if !rule.selector.matches(&Node(node)) {
                    continue;
                }
                for decl in &rule.declarations {
                    let v = decl.value.trim();
                    let px = || {
                        v.strip_suffix("px")
                            .unwrap_or(v)
                            .parse::<u32>()
                            .map_err(|_| io::Error::other("og/style.css: expected whole pixels"))
                    };
                    let color = || {
                        let value = if let Some(key) =
                            v.strip_prefix("var(--").and_then(|s| s.strip_suffix(')'))
                        {
                            let palette_key = match key {
                                "color-background" => "light",
                                "color-border" => "lightgray",
                                "color-text-muted" => "gray",
                                "color-text" => "darkgray",
                                "color-heading" => "dark",
                                "color-accent" => "secondary",
                                "color-accent-hover" => "tertiary",
                                "color-highlight" => "highlight",
                                "color-mark" => "textHighlight",
                                "color-link" => "secondary",
                                "color-surface" => "lightgray",
                                _ => {
                                    return Err(io::Error::other(
                                        "og/style.css: expected a semantic theme color",
                                    ));
                                }
                            };
                            tokens[palette_key].as_str().unwrap_or("")
                        } else {
                            v
                        };
                        if value.len() != 7
                            || !value.starts_with('#')
                            || !value[1..].bytes().all(|b| b.is_ascii_hexdigit())
                        {
                            return Err(io::Error::other(
                                "og/style.css: expected #RRGGBB or theme color",
                            ));
                        }
                        Ok(parse_css_color(value))
                    };
                    match decl.name {
                        "position" if matches!(v, "absolute" | "relative") => {}
                        "left" => layer.x = px()?,
                        "top" => {
                            layer.y = px()?;
                            layer.auto_y = false;
                        }
                        "width" => layer.w = px()?,
                        "height" => layer.h = px()?,
                        "font-size" => {
                            layer.size = match v {
                                "var(--titleSize)" => template.title_size.into(),
                                "var(--descriptionSize)" => template.description_size.into(),
                                _ => px()?,
                            }
                        }
                        "color" => layer.color = color()?,
                        "background" | "background-color" => layer.background = Some(color()?),
                        "font-weight" if matches!(v, "bold" | "700" | "400" | "normal") => {
                            layer.bold = matches!(v, "bold" | "700")
                        }
                        other => {
                            return Err(io::Error::other(format!(
                                "og/style.css: unsupported property or value for {other}"
                            )));
                        }
                    }
                }
            }
            if !(8..=200).contains(&layer.size)
                || layer.w == 0
                || layer.h == 0
                || layer.x.saturating_add(layer.w) > 1200
                || layer.y.saturating_add(layer.h) > 630
            {
                return Err(io::Error::other(format!(
                    "og/style.css: invalid size or position for {tag}"
                )));
            }
            if canvas {
                inherited = layer.color;
            }
            layers.push(layer);
        }
        Ok(Self(layers))
    }

    pub(super) fn render(
        &self,
        worker: &mut OgWorker,
        card: &OgCardInput,
        footer: &MeasuredFooter,
    ) -> io::Result<Vec<u8>> {
        let pad = f32::from(card.template.padding);
        let gap = f32::from(card.template.gap);
        let footer_y = card.height as f32 - pad - 68.0;
        let mut next_y = pad + 56.0 + gap;
        let mut pixmap = Pixmap::new(card.width, card.height).unwrap();
        let tags = card
            .tags
            .iter()
            .map(|t| format!("#{t}"))
            .collect::<Vec<_>>()
            .join(" ");
        for layer in &self.0 {
            if let Some(c) = layer.background {
                let mut paint = resvg::tiny_skia::Paint::default();
                paint.set_color_rgba8(c.r(), c.g(), c.b(), 255);
                let rect = resvg::tiny_skia::Rect::from_xywh(
                    layer.x as f32,
                    layer.y as f32,
                    layer.w as f32,
                    layer.h as f32,
                )
                .unwrap();
                pixmap.fill_rect(rect, &paint, Default::default(), None);
            }
            if layer.text == "{{footer}}" {
                let svg = build_og_chrome_svg(card, footer, true);
                let tree = Tree::from_str(&svg, &Options::default()).map_err(io::Error::other)?;
                resvg::render(&tree, Default::default(), &mut pixmap.as_mut());
                worker.draw_footer(card, footer, &mut pixmap);
                continue;
            }
            if layer.icon {
                if let Some(bytes) = &card.icon_png {
                    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
                    let clip = if layer.native {
                        format!(
                            r#"<defs><clipPath id="circle"><ellipse cx="{}" cy="{}" rx="{}" ry="{}"/></clipPath></defs>"#,
                            layer.x + layer.w / 2,
                            layer.y + layer.h / 2,
                            layer.w / 2,
                            layer.h / 2
                        )
                    } else {
                        String::new()
                    };
                    let attrs = if layer.native {
                        r#"clip-path="url(#circle)" preserveAspectRatio="xMidYMid slice""#
                    } else {
                        ""
                    };
                    let svg = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630">{clip}<image {attrs} x="{}" y="{}" width="{}" height="{}" href="data:image/png;base64,{data}"/></svg>"#,
                        layer.x, layer.y, layer.w, layer.h
                    );
                    let tree =
                        Tree::from_str(&svg, &Options::default()).map_err(io::Error::other)?;
                    resvg::render(&tree, Default::default(), &mut pixmap.as_mut());
                }
                continue;
            }
            if layer.text.is_empty() {
                continue;
            }
            let mut text = String::new();
            let mut rest = layer.text.as_str();
            while let Some((prefix, tail)) = rest.split_once("{{") {
                let (key, suffix) = tail
                    .split_once("}}")
                    .ok_or_else(|| io::Error::other("Unclosed OG placeholder"))?;
                text.push_str(prefix);
                text.push_str(match key.trim() {
                    "title" => &card.title,
                    "baseUrl" => &card.base_url,
                    "description" => {
                        if card.template.show_description {
                            &card.description
                        } else {
                            ""
                        }
                    }
                    "date" => card.date_text.as_deref().unwrap_or(""),
                    "readingTime" => &card.reading_time_text,
                    "tags" => &tags,
                    _ => return Err(io::Error::other("Unknown OG placeholder")),
                });
                rest = suffix;
            }
            text.push_str(rest);
            let y = if layer.auto_y { next_y } else { layer.y as f32 };
            let mut size = layer.size as f32;
            let (line_height, lines) = match layer.text.as_str() {
                "{{title}}" if layer.native => {
                    if text.encode_utf16().count() > 32 {
                        size *= 64.0 / 72.0;
                    }
                    (size * 1.2, 2)
                }
                "{{baseUrl}}" if layer.native => ((size * 1.2).round(), 1),
                "{{description}}" if layer.native => {
                    if !card.template.show_description || y + size * 1.4 > footer_y {
                        continue;
                    }
                    (
                        size * 1.4,
                        ((footer_y - y - 16.0) / (size * 1.4))
                            .floor()
                            .clamp(1.0, 5.0) as usize,
                    )
                }
                _ => (
                    size * 1.2,
                    ((layer.h as f32 / (size * 1.2)).floor() as usize).max(1),
                ),
            };
            let height = draw_text_block(
                &mut worker.font_system,
                &mut worker.swash_cache,
                &mut pixmap,
                &TextBlock {
                    text: &text,
                    x: layer.x as f32,
                    y,
                    max_width: layer.w as f32,
                    font_size: size,
                    line_height,
                    weight: if layer.bold {
                        Weight::BOLD
                    } else {
                        Weight::NORMAL
                    },
                    color: layer.color,
                    max_lines: Some(lines),
                },
            );
            next_y = y + height + gap + f32::from(card.template.quartz_body);
        }
        unpremultiply_rgba(pixmap.data_mut());
        encode_image(pixmap.data(), card)
    }
}
