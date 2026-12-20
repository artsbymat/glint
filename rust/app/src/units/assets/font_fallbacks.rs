use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;

use serde::Deserialize;
use serde_json::Value;

const FONT_METRICS: &str = include_str!("../../../../.parity/default-assets/font-metrics.json");

const FONT_ROLES: [&str; 11] = [
    "header",
    "body",
    "code",
    "title",
    "interface",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];

// The table stores the family, category, units per em, vertical metrics, and
// average Latin character widths for regular and bold.
#[derive(Deserialize)]
struct Metrics {
    family: String,
    category: String,
    units_per_em: f64,
    ascent: f64,
    descent: f64,
    line_gap: f64,
    width: f64,
    bold_width: Option<f64>,
}

struct LocalFont {
    family: &'static str,
    generic: &'static str,
    regular: &'static str,
    bold: &'static str,
}

const SANS: LocalFont = LocalFont {
    family: "arial",
    generic: "sans-serif",
    regular: r#"local("Arial"),local("ArialMT"),local("Liberation Sans"),local("LiberationSans"),local("Arimo")"#,
    bold: r#"local("Arial Bold"),local("Arial-BoldMT"),local("Liberation Sans Bold"),local("LiberationSans-Bold"),local("Arimo Bold"),local("Arimo-Bold")"#,
};
const SERIF: LocalFont = LocalFont {
    family: "times new roman",
    generic: "serif",
    regular: r#"local("Times New Roman"),local("TimesNewRomanPSMT"),local("Liberation Serif"),local("LiberationSerif"),local("Tinos")"#,
    bold: r#"local("Times New Roman Bold"),local("TimesNewRomanPS-BoldMT"),local("Liberation Serif Bold"),local("LiberationSerif-Bold"),local("Tinos Bold"),local("Tinos-Bold")"#,
};
const MONO: LocalFont = LocalFont {
    family: "courier new",
    generic: "monospace",
    regular: r#"local("Courier New"),local("CourierNewPSMT"),local("Liberation Mono"),local("LiberationMono"),local("Cousine")"#,
    bold: r#"local("Courier New Bold"),local("CourierNewPS-BoldMT"),local("Liberation Mono Bold"),local("LiberationMono-Bold"),local("Cousine Bold"),local("Cousine-Bold")"#,
};

fn family_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Default)]
pub(super) struct Fallbacks {
    families: BTreeMap<String, (String, &'static str)>,
    pub(super) css: String,
}

impl Fallbacks {
    pub(super) fn for_config(config: &Value) -> io::Result<Self> {
        let mut result = Self::default();
        if !super::fonts_enabled(config)
            || !matches!(super::font_origin(config), "googleFonts" | "selfHosted")
        {
            return Ok(result);
        }
        let metrics: BTreeMap<String, Metrics> =
            serde_json::from_str(FONT_METRICS).map_err(io::Error::other)?;
        for role in FONT_ROLES {
            let Some(name) = super::resolve_font_spec(config, role).and_then(super::font_name)
            else {
                continue;
            };
            let key = family_key(name);
            if result.families.contains_key(&key) {
                continue;
            }
            let Some(font) = metrics.get(&key) else {
                continue;
            };
            let local = match font.category.as_str() {
                "serif" => &SERIF,
                "monospace" => &MONO,
                _ => &SANS,
            };
            let Some(reference) = metrics.get(local.family) else {
                continue;
            };
            let family = super::dynamic::quote_css_font(&format!("{} Fallback", font.family))?;
            let regular_widths = (font.width, reference.width);
            let bold_widths = font
                .bold_width
                .zip(reference.bold_width)
                .unwrap_or(regular_widths);
            for (weights, sources, (width, reference_width)) in [
                ("100 549", local.regular, regular_widths),
                ("550 900", local.bold, bold_widths),
            ] {
                let size_adjust = if width > 0.0 && reference_width > 0.0 {
                    (width / font.units_per_em) / (reference_width / reference.units_per_em)
                } else {
                    1.0
                };
                let em = font.units_per_em * size_adjust;
                let _ = write!(
                    result.css,
                    "@font-face{{font-family:{family};src:{sources};font-weight:{weights};ascent-override:{:.4}%;descent-override:{:.4}%;line-gap-override:{:.4}%;size-adjust:{:.4}%}}",
                    font.ascent / em * 100.0,
                    font.descent.abs() / em * 100.0,
                    font.line_gap / em * 100.0,
                    size_adjust * 100.0,
                );
            }
            result.families.insert(key, (family, local.generic));
        }
        Ok(result)
    }

    pub(super) fn stack(&self, name: &str, primary: String, existing_tail: Option<&str>) -> String {
        match (self.families.get(&family_key(name)), existing_tail) {
            (Some((fallback, generic)), tail) => {
                format!("{primary}, {fallback}, {}", tail.unwrap_or(generic))
            }
            (None, Some(tail)) => format!("{primary}, {tail}"),
            (None, None) => primary,
        }
    }
}
