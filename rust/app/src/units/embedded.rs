include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

pub fn lookup(table: &'static [(&'static str, &'static [u8])], key: &str) -> Option<&'static [u8]> {
    table.iter().find_map(|(k, v)| (*k == key).then_some(*v))
}

pub(crate) fn glint_default(key: &str) -> Option<&'static str> {
    lookup(GLINT_DEFAULTS, key)
        .map(|bytes| std::str::from_utf8(bytes).expect("Glint defaults are UTF-8 source files"))
}

pub(crate) fn component_source(glint: bool, key: &str) -> Option<&'static [u8]> {
    if key == "slides/script.js" {
        return Some(include_bytes!("assets/slides.js"));
    }
    if glint && let Some(bytes) = lookup(GLINT_DEFAULTS, &format!("components/{key}")) {
        return Some(bytes);
    }
    lookup(COMPONENT_SOURCES, key)
}

pub(crate) fn og_source(glint: bool, key: &str) -> &'static str {
    if glint && let Some(source) = glint_default(key) {
        return source;
    }
    match key {
        "og.yaml" => include_str!("og.yaml"),
        "og/template.html" => include_str!("og/template.html"),
        "og/style.css" => include_str!("og/style.css"),
        _ => unreachable!("unknown built-in OG file"),
    }
}

pub const DEFAULT_CONFIG_YAML: &str = include_str!("../../baseline/default.yaml");
pub const DEFAULT_PALETTE: &str = include_str!("../../baseline/classic-palette.yaml");
