use super::{OgFontBank, OgThemeColors, fontdb};
use crate::units::assets::local::{merge, og_files, validate};
use crate::units::assets::{font_name, resolve_font_spec};
use crate::units::{embedded, pipeline};
use serde_json::Value;
use sha2::Digest;
use std::{fs, io, path::Path, sync::Arc};

#[derive(serde::Deserialize, serde::Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Template {
    color_scheme: String,
    #[serde(skip_deserializing)]
    pub(super) quartz_body: bool,
    #[serde(skip_deserializing)]
    quartz_title: bool,
    #[serde(default)]
    html: bool,
    #[serde(skip)]
    pub(super) layout: Option<Arc<super::html::Layout>>,
    #[serde(skip_deserializing)]
    layout_hash: String,
    pub colors: OgThemeColors,
    title_font: Option<String>,
    body_font: Option<String>,
    icon: Option<String>,
    pub(super) show_icon: bool,
    pub show_date: bool,
    pub show_tags: bool,
    pub show_description: bool,
    pub padding: u8,
    pub gap: u8,
    pub title_size: u8,
    pub description_size: u8,
}

impl Template {
    pub fn load(path: &Path, cfg: &Value) -> io::Result<Self> {
        let glint = pipeline::glint_design(cfg);
        let mut settings: Value = serde_yaml::from_str(embedded::og_source(glint, "og.yaml"))
            .map_err(io::Error::other)?;
        let mut colors = serde_json::to_value(OgThemeColors::default())?;
        let files = og_files(path)?;
        // Legacy html: false can still disable a local template.
        settings["html"] = (glint || files.iter().any(|file| file != path)).into();
        if files.iter().any(|file| file == path) {
            let patch: Value = serde_yaml::from_slice(&fs::read(path)?)
                .map_err(|e| io::Error::other(format!("og.yaml: {e}")))?;
            if !patch.is_object() {
                return Err(io::Error::other("og.yaml must contain a mapping"));
            }
            merge(&mut settings, patch);
        }
        {
            let scheme = settings["colorScheme"]
                .as_str()
                .filter(|s| matches!(*s, "lightMode" | "darkMode"))
                .ok_or_else(|| io::Error::other("og.yaml: expected lightMode or darkMode"))?;
            let palette = &cfg["configuration"]["theme"]["colors"][scheme];
            for (key, token) in colors.as_object_mut().unwrap() {
                if !palette[key].is_null() {
                    *token = palette[key].clone();
                }
            }
        }
        merge(&mut colors, settings["colors"].take());
        settings["colors"] = colors;
        let mut t: Self = serde_json::from_value(settings)
            .map_err(|e| io::Error::other(format!("og.yaml: {e}")))?;
        let family = |role| resolve_font_spec(cfg, role).and_then(font_name);
        t.quartz_body = t.body_font.is_none()
            && family("body").unwrap_or("Source Sans Pro") == "Source Sans Pro";
        t.quartz_title = t.title_font.is_none()
            && family("header").unwrap_or("Schibsted Grotesk") == "Schibsted Grotesk";
        if t.padding > 80
            || t.gap > 48
            || !(16..=96).contains(&t.title_size)
            || !(12..=48).contains(&t.description_size)
        {
            return Err(io::Error::other(
                "og.yaml: invalid padding (0–80), gap (0–48), titleSize (16–96) or descriptionSize (12–48)",
            ));
        }
        let c = &t.colors;
        for color in [
            &c.dark,
            &c.darkgray,
            &c.light,
            &c.lightgray,
            &c.gray,
            &c.secondary,
        ] {
            if !color.starts_with('#')
                || color.len() != 7
                || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(io::Error::other("og.yaml: expected #RRGGBB colors"));
            }
        }
        if t.html {
            let dir = path.parent().unwrap().join("og");
            let read = |name: &str| {
                let file = dir.join(name);
                validate(path.parent().unwrap(), &file)?;
                if glint && !file.try_exists()? {
                    return Ok(embedded::og_source(true, &format!("og/{name}")).to_owned());
                }
                fs::read_to_string(file).map_err(|e| io::Error::other(format!("og/{name}: {e}")))
            };
            let html = read("template.html")?;
            let css = read("style.css")?;
            let mut digest = sha2::Sha256::new();
            digest.update(html.as_bytes());
            digest.update([0]);
            digest.update(css.as_bytes());
            t.layout_hash = hex::encode(digest.finalize());
            t.layout = Some(Arc::new(super::html::Layout::parse(&html, &css, &t)?));
        }
        Ok(t)
    }

    pub fn apply(
        &self,
        dir: &Path,
        bank: &mut OgFontBank,
        icon: &mut Option<Vec<u8>>,
    ) -> io::Result<()> {
        let read = |base: &Path, name: &str| {
            if Path::new(name).is_absolute() {
                return Err(io::Error::other("og.yaml: use relative paths"));
            }
            let path = base.join(name);
            validate(dir, &path)?;
            validate(base, &path)?;
            if !path.is_file() {
                return Err(io::Error::other(format!("og.yaml: missing asset {name}")));
            }
            fs::read(path)
        };
        if !self.show_icon {
            *icon = None;
        } else if let Some(file) = &self.icon {
            let bytes = read(dir, file)?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || image::load_from_memory(&bytes).is_err()
            {
                return Err(io::Error::other("og.yaml: invalid PNG icon"));
            }
            *icon = Some(bytes);
        }
        if self
            .layout
            .as_ref()
            .is_none_or(|layout| layout.standard_icon())
            && let Some(bytes) = icon.as_deref().and_then(super::resize_icon)
        {
            *icon = Some(bytes);
        }
        if self.body_font.is_some()
            || self.title_font.is_some()
            || self.quartz_body
            || self.quartz_title
        {
            let mut fonts = bank.fonts.clone();
            if self.quartz_body {
                fonts[0] = Arc::new(include_bytes!("og_fonts/SourceSansPro-Regular.ttf").to_vec());
            }
            if self.quartz_title {
                fonts[1] = Arc::new(include_bytes!("og_fonts/SchibstedGrotesk-Bold.ttf").to_vec());
            }
            for (i, file) in [&self.body_font, &self.title_font].into_iter().enumerate() {
                if let Some(name) = file {
                    let data = read(
                        &dir.join("fonts"),
                        name.strip_prefix("fonts/").unwrap_or(name),
                    )?;
                    fonts[i] = Arc::new(data);
                }
            }
            let mut db = fontdb::Database::new();
            let mut hash = sha2::Sha256::new();
            // Alias the selected files to the family used for shaping and measurement.
            for (bytes, weight) in fonts
                .into_iter()
                .zip([fontdb::Weight::NORMAL, fontdb::Weight::BOLD])
            {
                hash.update(sha2::Sha256::digest(bytes.as_slice()));
                let ids = db.load_font_source(fontdb::Source::Binary(bytes));
                let [id] = ids.as_slice() else {
                    return Err(io::Error::other(
                        "og.yaml: expected a single TTF or OTF face",
                    ));
                };
                let mut face = db.face(*id).unwrap().clone();
                db.remove_face(*id);
                face.families[0].0 = super::OG_FONT_FAMILY.into();
                face.weight = weight;
                db.push_face_info(face);
            }
            bank.font_hash = hash.finalize().into();
            bank.custom = Some(db);
        }
        Ok(())
    }
}
