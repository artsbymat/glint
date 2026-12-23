//! Social images that show a drawing. The page already holds its sanitized SVG.
use resvg::tiny_skia::{Color, Pixmap};
use resvg::usvg::{FontResolver, ImageHrefResolver, Options, Transform, Tree, fontdb};
use std::sync::{Arc, LazyLock};

// shortcut: larger drawings get the ordinary text card, raise when rendering them stays fast
const LIMIT: usize = 2 * 1024 * 1024;
const MARGIN: f32 = 40.;

static FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_data(include_bytes!("../og_fonts/PlusJakartaSans-400.ttf").to_vec());
    fonts.set_sans_serif_family("Plus Jakarta Sans");
    for (name, bytes) in super::super::embedded::DRAWING_FONTS {
        let Some(font) = name
            .ends_with(".woff2")
            .then(|| wuff::decompress_woff2(bytes).ok())
            .flatten()
        else {
            continue;
        };
        // `Lilita-Regular-x.woff2` is `GlintLilita` in the viewer's style sheet.
        let family = format!("Glint{}", name.split('-').next().unwrap_or(name));
        let mut part = fontdb::Database::new();
        part.load_font_data(font);
        for face in part.faces() {
            let mut face = face.clone();
            face.families = vec![(family.clone(), fontdb::Language::English_UnitedStates)];
            fonts.push_face_info(face);
        }
    }
    Arc::new(fonts)
});

/// The drawing of a page as standalone SVG. `load` returns a published image as a
/// data address. Notes and formulas need a browser and are left out.
pub(crate) fn thumbnail(
    html: &str,
    mut load: impl FnMut(&str) -> Option<String>,
) -> Option<String> {
    let svg = &html[html.find("<svg")?..html.rfind("</svg>")? + 6];
    if svg.len() > LIMIT {
        return None;
    }
    let mut out = String::with_capacity(svg.len());
    let mut depth = 0usize;
    for part in svg.split_inclusive('>') {
        let tag = part.rfind('<').map_or("", |at| &part[at..]);
        if tag.starts_with("<foreignObject") {
            if depth == 0 {
                out.push_str(&part[..part.len() - tag.len()]);
            }
            depth += usize::from(!tag.ends_with("/>"));
        } else if tag.starts_with("</foreignObject") {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            if tag.starts_with("<image ")
                && let Some((before, rest)) = part.split_once(" href=\"")
                && let Some((href, after)) = rest.split_once('"')
                && !href.starts_with("data:")
            {
                if let Some(data) = load(href) {
                    out.push_str(&format!("{before} href=\"{data}\"{after}"));
                }
                continue;
            }
            // `light-dark()` is unknown here. The attributes hold the light colors.
            if out.is_empty() {
                out.push_str(part);
            } else if let Some((before, rest)) = part.split_once(" style=\"")
                && let Some((_, after)) = rest.split_once('"')
            {
                out.push_str(before);
                out.push_str(after);
            } else {
                out.push_str(part);
            }
        }
    }
    (out.len() <= LIMIT * 8).then_some(out)
}

fn paper(svg: &str) -> Color {
    let value = svg
        .split_once("--drawing-paper:")
        .map_or("", |(_, rest)| rest.split([';', '"']).next().unwrap_or(""));
    value
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6)
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map_or(Color::WHITE, |rgb| {
            Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
        })
}

/// Each drawing font is split by script. Look in its other parts first.
fn fallback(c: char, used: &[fontdb::ID], fonts: &mut Arc<fontdb::Database>) -> Option<fontdb::ID> {
    let select = FontResolver::default_fallback_selector();
    let name = |id| fonts.face(id).map(|face| face.families[0].0.clone());
    let family = name(*used.first()?);
    let mut others = used.to_vec();
    others.extend(
        fonts
            .faces()
            .filter(|face| Some(&face.families[0].0) != family.as_ref())
            .map(|face| face.id),
    );
    select(c, &others, fonts).or_else(|| select(c, used, fonts))
}

pub(super) fn render(svg: &str, width: u32, height: u32) -> Option<Pixmap> {
    let options = Options {
        fontdb: FONTS.clone(),
        font_family: "Plus Jakarta Sans".into(),
        font_resolver: FontResolver {
            select_font: FontResolver::default_font_selector(),
            select_fallback: Box::new(fallback),
        },
        image_href_resolver: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            // The default reads files by path.
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = Tree::from_str(svg, &options).ok()?;
    let (w, h) = (width as f32, height as f32);
    let size = tree.size();
    let scale = ((w - 2. * MARGIN) / size.width())
        .min((h - 2. * MARGIN) / size.height())
        .min(4.);
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.fill(paper(svg));
    let blank = pixmap.clone();
    resvg::render(
        &tree,
        Transform::from_translate(
            (w - size.width() * scale) / 2.,
            (h - size.height() * scale) / 2.,
        )
        .pre_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // A drawing that holds only notes would be an empty sheet.
    (pixmap.data() != blank.data()).then_some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_keep_shapes_and_text_without_reading_files() {
        let html = r#"<glint-drawing><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50" style="--drawing-paper:#ffeecc"><foreignObject><div><br><svg></svg></div></foreignObject><image href="/a.png" width="9" height="9"/><image href="/etc/hosts" width="9" height="9"/><g>TEXT</g></svg></glint-drawing>"#;
        let mut asked = Vec::new();
        let svg = thumbnail(html, |href| {
            asked.push(href.to_owned());
            (href == "/a.png").then(|| "data:image/png;base64,AA".into())
        })
        .unwrap();
        assert_eq!(asked, ["/a.png", "/etc/hosts"]);
        assert!(!svg.contains("<br>") && !svg.contains("/etc/hosts"));
        assert!(render(&svg, 120, 63).is_none(), "nothing visible");
        let text = svg.replace(
            "<g>TEXT</g>",
            r#"<text x="5" y="30" font-size="20" font-family="GlintExcalifont, sans-serif">Map</text>"#,
        );
        let image = render(&text, 120, 63).expect("text is drawn");
        assert_eq!(&image.data()[..4], [0xff, 0xee, 0xcc, 0xff]);
        assert!(
            FONTS
                .faces()
                .filter(|face| face.families[0].0 == "GlintExcalifont")
                .count()
                > 3
        );
    }
}
