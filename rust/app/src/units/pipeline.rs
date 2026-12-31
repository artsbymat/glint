use super::assets::{HashedResources, load_hashed_resources_portable};
use super::latex_render::LatexConfig;
use super::locales::label;
use super::og_render::OgWebpPreset;
use chrono::{DateTime, Datelike, Local};
use latex_rs::port::latex as latex_crate;
use og_rs::port::og;
use paths_rs::port::{join_segments, path_to_root, simplify_slug};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use url::{Position, Url};

const COPY_TEX_URL: &str =
    "https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/contrib/copy-tex.min.js";

#[derive(Clone, Debug)]
pub struct FooterConfig {
    pub links: Vec<(String, String)>,
    pub message: Option<String>,
    pub display_class: String,
    pub version: String,
}

pub struct PipelineConfig {
    pub raw_config: Value,
    plugin_indices: HashMap<String, usize>,
    pub(super) asset_inputs: super::assets::AssetInputs,
    pub(super) build_hooks: super::build_hooks::BuildHooks,
    pub(super) markup: super::markup::Markup,
    pub(super) note_properties: super::pipeline_emit::properties::PropertyOptions,
    pub hide_drafts: bool,
    pub reload_script: Option<String>,
    pub(crate) encrypted_toc: bool,
    pub base_url: String,
    pub url_scheme: String,
    pub site_base_path: String,
    site_home_href: String,
    pub page_title: String,
    pub page_title_suffix: String,
    pub locale: String,
    pub(crate) multilingual: Option<super::multilingual::Multilingual>,
    pub(super) feeds: super::pipeline_emit::feeds::FeedOptions,
    pub lang: String,
    pub dir: String,
    pub resources: HashedResources,
    pub katex_css_url: String,
    pub latex_enabled: bool,
    pub generate_og: bool,
    pub(super) og_webp_preset: OgWebpPreset,
    pub footer: Option<FooterConfig>,
}

pub(crate) fn public_plugin_name(source: &str) -> &str {
    source.strip_prefix("@quartz-community/").unwrap_or(source)
}

pub(crate) fn glint_design(config: &Value) -> bool {
    config["configuration"]["theme"]["name"]
        .as_str()
        .is_some_and(|name| !name.is_empty() && name != "quartz")
}

pub(crate) fn glint_defaults() -> &'static Value {
    static DEFAULTS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DEFAULTS.get_or_init(|| {
        serde_yaml::from_str(include_str!("glint_defaults/design.yaml"))
            .expect("valid embedded Glint design")
    })
}

fn apply_glint_layout(config: &mut Value) {
    use super::assets::local::merge;
    let defaults = glint_defaults();
    let mut layout = defaults["layout"].clone();
    if !config["layout"].is_null() {
        merge(&mut layout, config["layout"].take());
    }
    config["layout"] = layout;
    for entry in config["plugins"].as_array_mut().into_iter().flatten() {
        let Some(name) = entry["source"].as_str() else {
            continue;
        };
        let mut layout = defaults["plugins"][public_plugin_name(name)].clone();
        if layout.is_null() {
            continue;
        }
        if !entry["layout"].is_null() {
            merge(&mut layout, entry["layout"].take());
        }
        entry["layout"] = layout;
    }
}

pub fn extract_footer_config_portable(
    config: &Value,
    _repo_root: Option<&Path>,
) -> Option<FooterConfig> {
    let entry = config["plugins"]
        .as_array()?
        .iter()
        .find(|p| p["source"] == "@quartz-community/footer" && p["enabled"] != false)?;
    let opts = &entry["options"];
    let links = opts["links"]
        .as_object()
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|url| (k.clone(), url.to_string())))
                .collect()
        })
        .unwrap_or_else(|| {
            if glint_design(config) && opts.get("links").is_none() {
                vec![("GitHub".into(), "https://github.com/artsbymat/glint".into())]
            } else {
                Vec::new()
            }
        });
    let message = opts["message"].as_str().map(str::to_string);
    let display_class = match entry["layout"]["display"].as_str() {
        Some("mobile-only") => "mobile-only".into(),
        Some("desktop-only") => "desktop-only".into(),
        _ => String::new(),
    };
    Some(FooterConfig {
        links,
        message,
        display_class,
        version: env!("CARGO_PKG_VERSION").into(),
    })
}

pub fn extract_footer_config(config: &Value, repo_root: &Path) -> Option<FooterConfig> {
    extract_footer_config_portable(config, Some(repo_root))
}

pub(crate) fn parse_config(raw: &[u8]) -> io::Result<Value> {
    parse_project(raw, false)
}

/// Only read-only inspection may resolve a legacy list for comparison.
pub(crate) fn parse_project(raw: &[u8], inspect_legacy: bool) -> io::Result<Value> {
    let yaml: serde_yaml::Value = serde_yaml::from_slice(raw)
        .map_err(|_| io::Error::other("Invalid YAML or duplicate configuration key"))?;
    let mut config = serde_json::to_value(yaml)?;
    if !config["configuration"].is_object() {
        return Err(io::Error::other("Expected a configuration mapping"));
    }
    if config.get("plugins").is_none() {
        config["plugins"] = json!({});
    }
    if config["plugins"].is_object() {
        if !inspect_legacy
            && config["plugins"]
                .as_object()
                .unwrap()
                .keys()
                .any(|k| k.starts_with("@quartz-community/"))
        {
            return Err(io::Error::other(
                "Use short plugin names without @quartz-community/. Preview with glint config migrate --dry-run",
            ));
        }
        expand_plugins(&mut config)?;
    } else if inspect_legacy && config["plugins"].is_array() {
        if glint_design(&config) {
            apply_glint_layout(&mut config);
        }
    } else {
        return Err(io::Error::other(
            "Expected a plugins mapping. For a legacy list, run glint config migrate --dry-run",
        ));
    }
    if let Some(entries) = config["plugins"].as_array_mut() {
        for entry in entries {
            if let Some(name) = entry["source"].as_str()
                && !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                entry["source"] = format!("@quartz-community/{name}").into();
            }
        }
    }
    // Keep enabled and disabled entries, but apply the configured order so
    // resource emitters see the same order as the build pipeline.
    sort_plugins(&mut config);
    super::page_layout::validate(&config)?;
    Ok(config)
}

fn sort_plugins(config: &mut Value) {
    let Some(entries) = config["plugins"].as_array_mut() else {
        return;
    };
    let order = |entry: &Value| entry["order"].as_f64().unwrap_or(50.0);
    entries.sort_by(|a, b| order(a).total_cmp(&order(b)));
}

pub(crate) const OPTIONAL_PLUGINS: &[&str] = &[
    "fonts",
    "remove-draft",
    "hard-line-breaks",
    "obsidian-plugin-excalidraw",
];

pub(crate) fn project_defaults(glint: bool) -> io::Result<Value> {
    use super::assets::local::merge;
    let mut defaults: Value =
        serde_yaml::from_str(super::embedded::DEFAULT_CONFIG_YAML).map_err(io::Error::other)?;
    if glint {
        merge(&mut defaults["layout"], glint_defaults()["layout"].clone());
        for entry in defaults["plugins"].as_array_mut().unwrap() {
            let layout = &glint_defaults()["plugins"][entry["source"].as_str().unwrap()];
            if !layout.is_null() {
                merge(&mut entry["layout"], layout.clone());
            }
            if entry["source"] == "footer" {
                entry["options"].as_object_mut().unwrap().remove("links");
            }
        }
    }
    Ok(defaults)
}

fn expand_plugins(cfg: &mut Value) -> io::Result<()> {
    use super::assets::local::{check_name, merge};
    let mut defaults = project_defaults(glint_design(cfg))?;
    let entries = defaults["plugins"].as_array_mut().unwrap();
    let mut seen = std::collections::HashSet::new();
    for (key, value) in cfg["plugins"].as_object_mut().unwrap() {
        let name = public_plugin_name(key);
        if !seen.insert(name) {
            return Err(io::Error::other("Duplicate plugin name"));
        }
        let entry = if let Some(entry) = entries.iter_mut().find(|e| e["source"] == name) {
            entry
        } else {
            if let Some(local) = name.strip_prefix("./plugins/") {
                check_name(local)?;
            } else if !OPTIONAL_PLUGINS.contains(&name) {
                if matches!(name, "content-index" | "crawl-links") {
                    let field = if name == "content-index" {
                        "contentIndex"
                    } else {
                        "links"
                    };
                    return Err(io::Error::other(format!(
                        "Remove plugins.{name}. Configure this feature under configuration.{field}"
                    )));
                }
                let hint = suggest_plugin(name)
                    .map(|candidate| format!(" Did you mean '{candidate}'?"))
                    .unwrap_or_default();
                return Err(io::Error::other(format!(
                    "Unknown plugin {name}.{hint} Use ./plugins/name for a local plugin"
                )));
            }
            entries.push(json!({"source": name}));
            entries.last_mut().unwrap()
        };
        if value.is_boolean() {
            entry["enabled"] = value.take();
            continue;
        }
        let fields = value.as_object_mut().ok_or_else(|| {
            io::Error::other(format!("plugins.{name} must be a boolean or mapping"))
        })?;
        let enabled = fields.remove("enabled").unwrap_or(Value::Bool(true));
        if !enabled.is_boolean() {
            return Err(io::Error::other(format!(
                "plugins.{name}.enabled must be true or false"
            )));
        }
        entry["enabled"] = enabled;
        if let Some(order) = fields.remove("order") {
            if !order.is_number() {
                return Err(io::Error::other("Plugin order must be numeric"));
            }
            entry["order"] = order;
        }
        if let Some(layout) = fields.remove("layout") {
            if !layout.is_object() {
                return Err(io::Error::other("Plugin layout must be a mapping"));
            }
            merge(&mut entry["layout"], layout);
        }
        let options = match fields.remove("options") {
            None => value.take(),
            Some(options) if fields.is_empty() && options.is_object() => options,
            _ => {
                return Err(io::Error::other(
                    "Use either inline plugin settings or an options mapping",
                ));
            }
        };
        if options.as_object().is_some_and(|m| !m.is_empty()) {
            merge(&mut entry["options"], options);
        }
    }
    cfg["plugins"] = defaults["plugins"].take();
    let mut layout = defaults["layout"].take();
    if let Some(custom) = cfg.get_mut("layout") {
        if !custom.is_object() {
            return Err(io::Error::other("Layout must be a mapping"));
        }
        merge(&mut layout, custom.take());
    }
    cfg["layout"] = layout;
    Ok(())
}

fn parse_public_url(value: &str, source: &str) -> io::Result<Url> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{source} must be a public HTTP(S) URL without credentials, query, fragment, or empty path segments"
            ),
        )
    };
    if value.is_empty()
        || value.contains(['\\', '?', '#'])
        || value.chars().any(char::is_whitespace)
    {
        return Err(invalid());
    }
    let (scheme, rest) = value.split_once("://").unwrap_or(("https", value));
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(invalid());
    }
    let url = Url::parse(&format!("{scheme}://{rest}")).map_err(|_| invalid())?;
    if matches!(url.scheme(), "http" | "https") && url.has_host() && !url.path().contains("//") {
        Ok(url)
    } else {
        Err(invalid())
    }
}

impl PipelineConfig {
    pub fn plugin_layout(&self, name: &str) -> &Value {
        self.plugin(name)
            .map(|p| &p["layout"])
            .unwrap_or(&Value::Null)
    }
    pub fn plugin_options(&self, name: &str) -> Option<&Value> {
        self.plugin(name).map(|p| &p["options"])
    }
    fn plugin(&self, name: &str) -> Option<&Value> {
        self.raw_config["plugins"].get(*self.plugin_indices.get(name)?)
    }

    pub fn load_from(
        config_path: &Path,
        pack_dir: Option<&Path>,
        repo_root: Option<&Path>,
    ) -> io::Result<Self> {
        Self::load_for_build(config_path, pack_dir, repo_root, None, None)
    }

    pub(crate) fn load_for_build(
        config_path: &Path,
        pack_dir: Option<&Path>,
        repo_root: Option<&Path>,
        base_url_override: Option<&(String, &'static str)>,
        preview_base_path: Option<&str>,
    ) -> io::Result<Self> {
        let raw = std::fs::read(config_path)?;
        Self::from_parsed(
            parse_config(&raw)?,
            &raw,
            config_path,
            pack_dir,
            repo_root,
            base_url_override,
            preview_base_path,
        )
    }

    pub(crate) fn from_parsed(
        config: Value,
        raw: &[u8],
        config_path: &Path,
        pack_dir: Option<&Path>,
        repo_root: Option<&Path>,
        base_url_override: Option<&(String, &'static str)>,
        preview_base_path: Option<&str>,
    ) -> io::Result<Self> {
        for name in ["webp", "lightbox"] {
            if let Some(value) = config["configuration"]["assets"].get(name)
                && !value.is_boolean()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "configuration.assets.{name} in {} must be true or false",
                        config_path.display()
                    ),
                ));
            }
        }
        let root = config_path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let asset_inputs = super::assets::AssetInputs::resolve(root, raw, config)?;
        let mut config = asset_inputs.config.clone();
        let markup = super::markup::Markup::load(root, &mut config, &asset_inputs.plugins)?;
        let build_hooks = super::build_hooks::BuildHooks::load(root, &asset_inputs.plugins)?;
        super::page_layout::validate(&config)?;
        let configured = &config["configuration"]["baseUrl"];
        let (base_url, source) = match base_url_override {
            Some((url, source)) => (url.as_str(), (*source).to_string()),
            None => {
                let source = format!("configuration.baseUrl in {}", config_path.display());
                let value = if configured.is_null() {
                    "example.com"
                } else {
                    configured.as_str().ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("{source} must be a string"),
                        )
                    })?
                };
                (value, source)
            }
        };
        let url = parse_public_url(base_url, &source)?;
        let public_base_path = url.path().trim_end_matches('/');
        let site_base_path = preview_base_path.unwrap_or(public_base_path).to_string();
        let site_home_href = if site_base_path.is_empty() || preview_base_path.is_some() {
            format!("{site_base_path}/")
        } else {
            site_base_path.clone()
        };
        let base_url = format!(
            "{}{public_base_path}",
            &url[Position::BeforeHost..Position::AfterPort]
        );
        if base_url_override.is_some() {
            config["configuration"]["baseUrl"] = json!(base_url);
        }
        // Quartz absorbs the legacy remove-draft entry before disabled plugins are dropped.
        let drafts = &config["configuration"]["drafts"];
        let legacy = config["plugins"].as_array().and_then(|entries| {
            entries
                .iter()
                .filter(|p| p["source"] == "@quartz-community/remove-draft")
                .max_by_key(|p| p["enabled"] == true)
        });
        let hide_drafts = drafts
            .as_bool()
            .or_else(|| drafts["enabled"].as_bool())
            .or_else(|| legacy.and_then(|p| p["enabled"].as_bool()))
            .unwrap_or(true)
            && drafts["publish"].as_bool().or_else(|| {
                legacy
                    .filter(|p| p["enabled"] == true)
                    .and_then(|p| p["options"]["publish"].as_bool())
            }) != Some(true);

        // Read before disabled plugins are dropped, to learn a custom password field.
        let note_properties = super::pipeline_emit::properties::PropertyOptions::load(&config)
            .map_err(|err| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{}: {err}", config_path.display()),
                )
            })?;
        if let Some(entries) = config["plugins"].as_array_mut() {
            entries.retain(|entry| entry["enabled"] == true);
        }

        let cfg = &config["configuration"];
        let feeds = super::pipeline_emit::feeds::FeedOptions::load(cfg).map_err(|err| {
            io::Error::new(err.kind(), format!("{}: {err}", config_path.display()))
        })?;
        let multilingual =
            super::multilingual::Multilingual::load(&cfg["multilingual"]).map_err(|err| {
                io::Error::new(err.kind(), format!("{}: {err}", config_path.display()))
            })?;
        let locale = multilingual
            .as_ref()
            .map_or_else(
                || cfg["locale"].as_str().unwrap_or("en-US"),
                |settings| settings.default_language().locale.as_str(),
            )
            .to_owned();
        let lang = if multilingual.is_some() {
            locale.clone()
        } else {
            locale.split('-').next().unwrap_or("en").to_owned()
        };
        let resources = load_hashed_resources_portable(pack_dir)?;
        let latex_res: Value = serde_json::from_str(
            &latex_crate(json!(["resources", {}]).to_string()).map_err(io::Error::other)?,
        )?;
        let katex_css_url = latex_res["cssUrl"]
            .as_str()
            .unwrap_or("https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css")
            .to_string();

        let latex_enabled = LatexConfig::from_config(&config).enabled;
        let footer = extract_footer_config_portable(&config, repo_root);
        let og_plugin = config["plugins"].as_array().and_then(|entries| {
            entries
                .iter()
                .find(|entry| entry["source"] == "@quartz-community/og-image")
        });
        let preset = og_plugin.map_or(&Value::Null, |entry| &entry["options"]["webpPreset"]);
        let og_webp_preset = match preset {
            Value::Null => OgWebpPreset::Fast,
            Value::String(value) if matches!(value.trim(), "" | "fast") => OgWebpPreset::Fast,
            Value::String(value) if value.trim() == "compact" => OgWebpPreset::Compact,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "{}: plugins.og-image.webpPreset must be 'fast' or 'compact', got {preset}",
                        config_path.display()
                    ),
                ));
            }
        };

        // Index the resolved order once. Rendering asks for options and
        // layouts for every component on every page.
        let mut plugin_indices = HashMap::new();
        for (index, entry) in config["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let Some(source) = entry["source"].as_str() {
                let name = public_plugin_name(source);
                plugin_indices.entry(name.to_owned()).or_insert(index);
            }
        }

        Ok(Self {
            plugin_indices,
            note_properties,
            hide_drafts,
            base_url,
            url_scheme: url.scheme().to_string(),
            site_base_path,
            site_home_href,
            page_title: cfg["pageTitle"].as_str().unwrap_or("Glint").to_string(),
            page_title_suffix: cfg["pageTitleSuffix"].as_str().unwrap_or("").to_string(),
            dir: label(&locale, "dir").into(),
            locale,
            multilingual,
            feeds,
            lang,
            generate_og: og_plugin.is_some(),
            og_webp_preset,
            raw_config: config,
            asset_inputs,
            markup,
            build_hooks,
            resources,
            katex_css_url,
            latex_enabled,
            reload_script: None,
            encrypted_toc: false,
            footer,
        })
    }

    pub fn load(repo_root: &Path) -> io::Result<Self> {
        Self::load_from(
            &repo_root.join("fixtures/site").join("glint.config.yaml"),
            Some(&repo_root.join("rust/app/baseline/pack")),
            Some(repo_root),
        )
    }

    pub fn footer_vnodes(&self, year: i32, page_type: &str) -> Vec<Value> {
        let nodes = self
            .footer_nodes(year)
            .into_iter()
            .map(|node| ("footer", node))
            .collect();
        super::page_layout::PageLayout::new(self, page_type)
            .render(nodes, false)
            .remove("footer")
            .unwrap_or_default()
    }

    pub(super) fn footer_nodes(&self, year: i32) -> Vec<Value> {
        let Some(fc) = &self.footer else {
            return Vec::new();
        };
        let glint = glint_design(&self.raw_config);
        let mut children = Vec::new();
        if !glint {
            let created_with = self.markup.label(&self.locale, "footer");
            let version_label = if fc.version.is_empty() {
                "Glint".to_string()
            } else {
                format!("Glint v{}", fc.version)
            };
            children.push(json!({
                "t": "p",
                "c": [
                    format!("{created_with} "),
                    {"t": "a", "p": {"href": "https://artsbymat.github.io/glint"}, "c": version_label},
                    format!(" \u{00a9} {year}")
                ]
            }));
        }
        if let Some(msg) = fc.message.as_deref() {
            children.push(json!({
                "t": "p",
                "p": {"className": "footer-message", "dangerouslySetInnerHTML": {"__html": msg}}
            }));
        } else if glint {
            let label = self.markup.labels["footer"]
                .as_str()
                .unwrap_or("Created with");
            children.push(json!({
                "t": "p",
                "p": {"className": "footer-message"},
                "c": [
                    format!("{label} "),
                    {"t":"a", "p":{"href":"https://artsbymat.github.io/glint"}, "c":"Glint"}
                ]
            }));
        }
        let link_items: Vec<Value> = fc
            .links
            .iter()
            .map(|(text, href)| json!({"t": "li", "c": {"t": "a", "p": {"href": href}, "c": text}}))
            .collect();
        children.push(json!({"t": "ul", "c": link_items}));
        let footer = json!({
            "t": "footer",
            "p": {
                "className": "",
                "data-glint-plugin": "footer",
                "data-glint-component": "Footer"
            },
            "c": children
        });
        vec![footer]
    }

    pub fn public_url(&self) -> String {
        format!("{}://{}", self.url_scheme, self.base_url)
    }

    pub fn base_dir_for(&self, slug: &str) -> io::Result<String> {
        if slug == "404" {
            Ok(format!("{}/", self.site_base_path))
        } else {
            path_to_root(slug.to_string()).map_err(io::Error::other)
        }
    }

    pub fn asset_href(&self, slug: &str, rel: &str) -> io::Result<String> {
        let base_dir = self.base_dir_for(slug)?;
        join_segments(vec![base_dir, rel.to_string()]).map_err(io::Error::other)
    }

    pub fn google_fonts_href(&self) -> Option<String> {
        super::assets::google_fonts_href(&self.raw_config)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_head_vnode(
        &self,
        slug: &str,
        title: &str,
        description: &str,
        is_article: bool,
        published_iso: Option<&str>,
        modified_iso: Option<&str>,
        has_math: bool,
        is_real_file: bool,
        relative_path: Option<&str>,
        frontmatter: Option<&Value>,
        all_files: &[String],
    ) -> io::Result<Value> {
        let base_dir = self.base_dir_for(slug)?;
        let index_css_href =
            join_segments(vec![base_dir.clone(), self.resources.index_css.clone()])
                .map_err(io::Error::other)?;
        let component_css_href =
            join_segments(vec![base_dir.clone(), self.resources.component_css.clone()])
                .map_err(io::Error::other)?;
        let prescript_href =
            join_segments(vec![base_dir.clone(), self.resources.prescript_js.clone()])
                .map_err(io::Error::other)?;
        let icon_href = join_segments(vec![base_dir.clone(), "static/icon.png".into()])
            .map_err(io::Error::other)?;
        let content_index_href =
            join_segments(vec![base_dir.clone(), "static/pageIndex.json".into()])
                .map_err(io::Error::other)?;
        let static_url_prefix = format!(
            "{}/",
            join_segments(vec![base_dir.clone(), "static".into()]).map_err(io::Error::other)?
        );

        let page_url = if slug == "404" {
            let url = self.public_url();
            if self.base_url.contains('/') {
                url
            } else {
                format!("{url}/")
            }
        } else {
            let simple = simplify_slug(slug.to_string()).map_err(io::Error::other)?;
            join_segments(vec![self.public_url(), simple]).map_err(io::Error::other)?
        };

        let mut content_index_script = format!(
            "const fetchData = fetch({}).then(r => {{ if (!r.ok) throw new Error(\"HTTP \" + r.status); return r.json() }}).catch(e => {{ console.warn({} + e.message + \"); is configuration.contentIndex disabled?\"); return {{}} }});window.glintStaticUrl = new URL({}, location.href).href",
            serde_json::to_string(&content_index_href)?.replace('<', "\\u003c"),
            serde_json::to_string(&format!("[Quartz] Could not load {content_index_href} ("))?
                .replace('<', "\\u003c"),
            serde_json::to_string(&static_url_prefix)?.replace('<', "\\u003c")
        );

        if let Some(settings) = &self.multilingual {
            let codes: Vec<_> = settings
                .languages()
                .iter()
                .map(|language| settings.prefix(language))
                .filter(|prefix| !prefix.is_empty())
                .collect();
            let prefix = settings.prefix(settings.for_path(slug));
            let codes = serde_json::to_string(&codes)?;
            let prefix = serde_json::to_string(prefix)?;
            content_index_script.push_str(&format!(
                r#";
const glintLocalizedData = fetchData.then(index => {{
    const codes = new Set({codes});
    return Object.fromEntries(Object.entries(index).filter(([slug]) => {{
        const segment = slug.includes("/") ? slug.split("/", 1)[0] : "";
        return (codes.has(segment) ? segment : "") === {prefix};
    }}));
}});"#
            ));
        }

        let all_files = if frontmatter.is_some_and(|fm| fm["socialImage"].is_string()) {
            all_files
        } else {
            &[]
        };
        let og_meta: Value = serde_json::from_str(
            &og(json!([
                "meta",
                {
                    "baseUrl": self.base_url,
                    "scheme": self.url_scheme,
                    "isRealFile": is_real_file && self.generate_og,
                    "slug": slug,
                    "relativePath": relative_path,
                    "frontmatter": frontmatter,
                    "allFiles": all_files,
                    "imageFormat": "webp"
                }
            ])
            .to_string())
            .map_err(io::Error::other)?,
        )?;

        let mut children = vec![
            json!({"t": "title", "c": title}),
            json!({"t": "meta", "p": {"charSet": "utf-8"}}),
            json!({"t": "link", "p": {"rel": "preload", "href": index_css_href, "as": "style"}}),
            json!({"t": "link", "p": {"rel": "preload", "href": prescript_href, "as": "script"}}),
            json!({"t": "meta", "p": {"name": "viewport", "content": "width=device-width, initial-scale=1.0"}}),
            json!({"t": "meta", "p": {"property": "og:site_name", "content": self.page_title}}),
            json!({"t": "meta", "p": {"property": "og:title", "content": title}}),
            json!({"t": "meta", "p": {"property": "og:type", "content": if is_article { "article" } else { "website" }}}),
        ];
        if let Some(p) = published_iso {
            children.push(
                json!({"t": "meta", "p": {"property": "article:published_time", "content": p}}),
            );
        }
        if let Some(m) = modified_iso {
            children.push(
                json!({"t": "meta", "p": {"property": "article:modified_time", "content": m}}),
            );
        }
        children.extend([
            json!({"t": "meta", "p": {"name": "twitter:card", "content": "summary_large_image"}}),
            json!({"t": "meta", "p": {"name": "twitter:title", "content": title}}),
        ]);
        let has_description = !description.trim().is_empty();
        if has_description {
            children.extend([
                json!({"t": "meta", "p": {"name": "twitter:description", "content": description}}),
                json!({"t": "meta", "p": {"property": "og:description", "content": description}}),
            ]);
        }
        children.extend([
            json!({"t": "meta", "p": {"property": "og:image:alt", "content": if has_description { description } else { title }}}),
            json!({"t": "meta", "p": {"property": "twitter:domain", "content": self.base_url}}),
            json!({"t": "meta", "p": {"property": "og:url", "content": page_url}}),
            json!({"t": "meta", "p": {"property": "twitter:url", "content": page_url}}),
        ]);

        if slug != "404" {
            children.push(json!({"t": "link", "p": {"rel": "canonical", "href": page_url}}));
        }
        if let Some(settings) = &self.multilingual {
            let language = settings.for_path(slug);
            children.push(
                json!({"t": "meta", "p": {"name": "glint-language", "content": language.code}}),
            );
        }

        children.push(json!({"t": "link", "p": {"rel": "icon", "href": icon_href}}));
        if has_description {
            children
                .push(json!({"t": "meta", "p": {"name": "description", "content": description}}));
        }
        children.push(json!({"t": "meta", "p": {"name": "generator", "content": "Glint"}}));
        children.push(json!({"t": "link", "p": {"href": index_css_href, "rel": "stylesheet", "type": "text/css", "data-persist": true}}));
        children.push(json!({"t": "link", "p": {"href": component_css_href, "rel": "stylesheet", "type": "text/css", "data-persist": true}}));

        for rel_css in &self.resources.resource_styles {
            let href =
                join_segments(vec![base_dir.clone(), rel_css.clone()]).map_err(io::Error::other)?;
            children.push(json!({"t": "link", "p": {"href": href, "rel": "stylesheet", "type": "text/css", "data-persist": true}}));
        }

        children.push(json!({"t": "script", "p": {"src": prescript_href, "type": "application/javascript", "data-persist": true}, "c": ""}));
        children.push(json!({"t": "script", "p": {"type": "application/javascript", "data-persist": true, "dangerouslySetInnerHTML": {"__html": content_index_script}}}));

        if self.latex_enabled {
            if has_math {
                children.push(json!({"t": "link", "p": {"rel": "stylesheet", "href": self.katex_css_url, "data-persist": true}}));
            } else {
                children.push(json!({"t": "link", "p": {"rel": "preload", "as": "style", "href": self.katex_css_url, "data-persist": true}}));
                children.push(json!({"t": "noscript", "p": {"data-persist": true}, "c": {"t": "link", "p": {"rel": "stylesheet", "href": self.katex_css_url, "data-persist": true}}}));
            }
        }

        if og_meta["includeDimensions"] == true {
            children
                .push(json!({"t": "meta", "p": {"property": "og:image:width", "content": "1200"}}));
            children
                .push(json!({"t": "meta", "p": {"property": "og:image:height", "content": if self.generate_og {"630"} else {"675"}}}));
        }
        let og_path = og_meta["ogImagePath"].as_str().unwrap_or("");
        let og_mime = og_meta["ogImageMimeType"].as_str().unwrap_or("image/png");
        children.push(json!({"t": "meta", "p": {"property": "og:image", "content": og_path}}));
        children.push(json!({"t": "meta", "p": {"property": "og:image:url", "content": og_path}}));
        children.push(json!({"t": "meta", "p": {"name": "twitter:image", "content": og_path}}));
        children.push(json!({"t": "meta", "p": {"property": "og:image:type", "content": og_mime}}));

        if let Some(gf_href) = self.google_fonts_href() {
            children.push(json!({"t": "link", "p": {"rel": "preconnect", "href": "https://fonts.googleapis.com"}}));
            children.push(json!({"t": "link", "p": {"rel": "preconnect", "href": "https://fonts.gstatic.com", "crossOrigin": "anonymous"}}));
            children.push(json!({"t": "link", "p": {"rel": "stylesheet", "href": gf_href}}));
        }

        if let Some(path) = self
            .plugin_options("encrypted-pages")
            .and_then(|opts| opts["outputPath"].as_str())
            && path != "static/encryptedContentIndex.json"
        {
            let value = json!(path.trim_start_matches('/'))
                .to_string()
                .replace('<', r"\u003c");
            children.push(json!({"t":"script","p":{"data-persist":true,"dangerouslySetInnerHTML":{"__html":format!("window.__encryptedPagesShadowIndexPath = {value};")}}}));
        }
        Ok(json!({"t": "head", "c": children}))
    }

    pub fn build_after_scripts(&self, slug: &str) -> io::Result<Vec<Value>> {
        let base_dir = self.base_dir_for(slug)?;
        let mut scripts = Vec::new();
        for item in &self.resources.resource_after {
            let src = join_segments(vec![base_dir.clone(), item.path.clone()])
                .map_err(io::Error::other)?;
            let ty = if item.module {
                "module"
            } else {
                "application/javascript"
            };
            scripts.push(json!({"t": "script", "p": {"src": src, "type": ty, "data-persist": true}, "c": ""}));
        }
        if self.latex_enabled {
            scripts.push(json!({"t": "script", "p": {"src": COPY_TEX_URL, "type": "application/javascript", "data-persist": true}, "c": ""}));
        }
        let postscript_src = join_segments(vec![base_dir, self.resources.postscript_js.clone()])
            .map_err(io::Error::other)?;
        scripts.push(json!({"t": "script", "p": {"src": postscript_src, "type": "module", "data-persist": true}, "c": ""}));
        if self.encrypted_toc {
            // SPA navigation keeps the initial scripts. Populate the sidebar before the
            // existing TOC plugin processes the unlock event in the bubble phase.
            let script = r#"document.addEventListener("render", () => {
  const items = document.querySelector("article > template[data-private-toc]");
  const slot = document.querySelector("template[data-locked-toc]");
  if (!items || !slot) return;
  slot.content.querySelector(".toc-content").append(items.content);
  items.remove();
  slot.replaceWith(slot.content);
}, true);"#;
            scripts.push(json!({"t":"script","p":{"data-persist":true,"dangerouslySetInnerHTML":{"__html":script}}}));
        }
        if let Some(script) = &self.reload_script {
            scripts.push(json!({"t":"script","p":{"type":"application/javascript","data-persist":true,"dangerouslySetInnerHTML":{"__html":script}}}));
        }
        Ok(scripts)
    }

    pub fn render_not_found_html(&self) -> io::Result<String> {
        let not_found_title = self.markup.label(&self.locale, "title");
        let not_found_msg = self.markup.label(&self.locale, "notFound");
        let home_msg = self.markup.label(&self.locale, "home");

        let head = self.build_head_vnode(
            "404",
            not_found_title,
            not_found_title,
            false,
            None,
            None,
            false,
            false,
            None,
            None,
            &[],
        )?;
        let scripts = self.build_after_scripts("404")?;
        let redirect_script = r#"
          if (typeof fetchData !== "undefined") {
            fetchData.then(function(index) {
              var basePath = document.body.dataset.basepath || "";
              if (basePath.length > 1 && basePath.endsWith("/")) {
                basePath = basePath.slice(0, -1);
              }
              var pathname = window.location.pathname;
              var hasBasePrefix = basePath.length > 1 && (pathname === basePath || pathname.startsWith(basePath + "/"));
              if (hasBasePrefix) {
                pathname = pathname.slice(basePath.length);
              }
              if (pathname.startsWith("/")) {
                pathname = pathname.slice(1);
              }
              if (pathname.endsWith("/")) {
                pathname = pathname.slice(0, -1);
              }
              if (pathname.endsWith(".html")) {
                pathname = pathname.slice(0, -5);
              }
              if (pathname.endsWith("/index")) {
                pathname = pathname.slice(0, -6);
              }
              var lowered = pathname.toLowerCase();
              if (lowered !== pathname && index[lowered] != null) {
                var prefix = hasBasePrefix ? basePath : "";
                var target = prefix + (prefix.endsWith("/") ? "" : "/") + lowered;
                window.location.replace(target);
              }
            });
          }
          "#;

        let mut body = json!({
            "t": "article",
            "p": {"className": "popover-hint"},
            "c": [
                {"t": "h1", "c": "404"},
                {"t": "p", "c": not_found_msg},
                {"t": "a", "p": {"href": self.site_home_href}, "c": home_msg},
                {"t": "script", "p": {"dangerouslySetInnerHTML": {"__html": redirect_script}}}
            ]
        });

        let year = std::env::var("GLINT_FIXED_NOW")
            .ok()
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(DateTime::from_timestamp_millis)
            .map(|dt| dt.with_timezone(&Local).year())
            .unwrap_or_else(|| Local::now().year());
        let state = self.markup.state(json!({
            "title": not_found_title, "siteTitle": self.page_title, "slug": "404",
            "locale": self.locale, "lang": self.lang, "dir": self.dir, "base": self.site_base_path,
            "pageType": "404", "homeHref": self.site_home_href, "frameKind": "minimal",
        }));
        let script = self
            .markup
            .has_template("404")
            .then(|| body["c"].as_array_mut().and_then(Vec::pop))
            .flatten();
        let body = self.markup.component("404", body, &state, &[])?;
        let body = if let Some(script) = script {
            json!([body, script])
        } else {
            body
        };
        let placement = super::page_layout::PageLayout::new(self, "404");
        let mut nodes = Vec::new();
        if placement.shows("footer", false) {
            for node in self.footer_nodes(year) {
                nodes.push((
                    "footer",
                    self.markup.component("footer", node, &state, &[])?,
                ));
            }
        }
        nodes.extend(self.markup.widget_nodes(&placement, &state, false));
        let regions = placement.render(nodes, false);
        let page = json!({
                "lang": self.lang,
                "dir": self.dir,
                "slug": "404",
                "base": self.site_base_path,
                "frame": "minimal",
                "head": head,
                "header": [],
                "left": [],
                "right": [],
                "beforeBody": [],
                "body": body,
                "afterBody": [],
                "footer": regions["footer"],
                "scripts": scripts,
                "sidebars": {}
        });
        self.markup.page(page, &state)
    }
}

fn known_plugins() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let registry = project_defaults(false).expect("valid embedded plugin registry");
        registry["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|entry| entry["source"].as_str())
            .chain(OPTIONAL_PLUGINS.iter().copied())
            .map(String::from)
            .collect()
    })
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b_bytes = b.as_bytes();
    let mut prev: Vec<usize> = (0..=b_bytes.len()).collect();
    let mut curr = vec![0; b_bytes.len() + 1];
    for (i, ac) in a.bytes().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_bytes.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_bytes.len()]
}

fn suggest_plugin(name: &str) -> Option<&'static str> {
    known_plugins()
        .iter()
        .map(String::as_str)
        .map(|cand| (edit_distance(name, cand), cand))
        .filter(|(dist, _)| *dist <= 3)
        .min_by_key(|(dist, _)| *dist)
        .map(|(_, cand)| cand)
}

/// Validates parsed project configuration entries for common typos or unsupported
/// settings without breaking compatibility with older list-based configs.
pub(crate) fn validate_config_warnings(config: &Value, project_root: Option<&Path>) -> Vec<String> {
    let mut warnings = Vec::new();
    let theme = &config["configuration"]["theme"];
    if let Some(origin) = theme["fontOrigin"].as_str()
        && !matches!(origin, "googleFonts" | "local")
    {
        warnings.push(format!(
            "Unknown configuration.theme.fontOrigin '{origin}' (expected 'googleFonts' or 'local')"
        ));
    }
    if let Some(name) = theme["name"].as_str().filter(|s| !s.is_empty()) {
        let builtin = super::assets::local::builtin_palette(name).is_some();
        let has_local = project_root
            .is_some_and(|root| root.join("themes").join(name).join("theme.yaml").is_file());
        if !builtin && !has_local {
            warnings.push(format!(
                "Unknown theme '{name}' (not found in themes/{name}/theme.yaml or built-in palettes)"
            ));
        }
    }
    if let Some(entries) = config["plugins"].as_array() {
        let mut seen = std::collections::HashSet::new();
        for entry in entries {
            let Some(src) = entry["source"].as_str() else {
                continue;
            };
            if !seen.insert(src) {
                warnings.push(format!(
                    "Duplicate plugin entry '{}'",
                    public_plugin_name(src)
                ));
            }
            if src == "@quartz-themes/core"
                || src.starts_with("./plugins/")
                || src.contains("://")
                || src.starts_with("github:")
            {
                continue;
            }
            let slug = public_plugin_name(src);
            if !known_plugins().iter().any(|name| name == slug) {
                let hint = suggest_plugin(slug)
                    .map(|cand| format!(" — did you mean '{cand}'?"))
                    .unwrap_or_default();
                warnings.push(format!("Unknown plugin '{slug}'{hint}"));
            }
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_not_found_page_with_quartz_markup() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cfg = PipelineConfig::load(&repo).unwrap();
        let actual = cfg.render_not_found_html().unwrap();
        assert!(actual.contains("<title>Not Found</title>"));
        assert!(actual.contains(r#"<body data-slug="404" data-basepath>"#));
    }

    #[test]
    fn glint_footer_replaces_explicit_messages_and_links() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut cfg = PipelineConfig::load(&repo).unwrap();
        for options in [
            "message: A project footer, links: {About: 'https://example.com/about'}",
            "options: {message: A project footer, links: {About: 'https://example.com/about'}}",
        ] {
            cfg.raw_config = parse_config(
                format!(
                    "configuration: {{theme: {{name: nord}}}}\nplugins:\n  footer: {{{options}}}"
                )
                .as_bytes(),
            )
            .unwrap();
            cfg.footer = extract_footer_config(&cfg.raw_config, &repo);
            let footer = cfg.footer_vnodes(2026, "content");
            assert_eq!(
                footer[0]["c"][0]["p"]["dangerouslySetInnerHTML"]["__html"],
                "A project footer"
            );
            let links = footer[0]["c"][1]["c"].as_array().unwrap();
            assert_eq!(links.len(), 1);
            assert_eq!(links[0]["c"]["c"], "About");
        }
        cfg.raw_config = parse_config(
            b"configuration: {theme: {name: default}}\nplugins: {footer: {links: {}}}",
        )
        .unwrap();
        assert!(
            extract_footer_config(&cfg.raw_config, &repo)
                .unwrap()
                .links
                .is_empty()
        );
    }

    #[test]
    fn renders_footer_plugin_vnodes_when_enabled() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut cfg = PipelineConfig::load(&repo).unwrap();

        let disabled_cfg = json!({
            "plugins": [{
                "source": "@quartz-community/footer",
                "enabled": false
            }]
        });
        assert!(extract_footer_config(&disabled_cfg, &repo).is_none());

        let enabled_cfg = json!({
            "plugins": [{
                "source": "@quartz-community/footer",
                "enabled": true,
                "options": {
                    "links": {
                        "GitHub": "https://github.com/jackyzha0/quartz",
                        "Discord Community": "https://discord.gg/cRFFHYye7t"
                    },
                    "message": "CC BY 4.0"
                },
                "layout": { "position": "footer", "priority": 50 }
            }]
        });
        cfg.footer = extract_footer_config(&enabled_cfg, &repo);
        let vnodes = cfg.footer_vnodes(2026, "content");
        assert_eq!(vnodes.len(), 1);
        assert_eq!(vnodes[0]["t"], "footer");
        assert_eq!(vnodes[0]["p"]["data-glint-plugin"], "footer");
        assert_eq!(vnodes[0]["p"]["data-glint-component"], "Footer");

        let html = cfg.render_not_found_html().unwrap();
        assert!(html.contains(r#"data-glint-plugin="footer""#));
        assert!(html.contains("Created with"));
        assert!(html.contains(concat!("Glint v", env!("CARGO_PKG_VERSION"))));
        assert!(html.contains("CC BY 4.0"));
        assert!(html.contains(r#"<a href="https://github.com/jackyzha0/quartz">GitHub</a>"#));
    }
}

#[test]
fn plugin_mapping_inherits_defaults_and_rejects_ambiguous_settings() {
    let parse = |plugins: &str| {
        parse_config(format!("configuration: {{}}\nplugins:\n{plugins}").as_bytes())
    };
    let cfg = parse("  search: false\n  recent-notes: {limit: 5}\n  table-of-contents: {maxDepth: 2, layout: {priority: 7}}\n  encrypted-pages: {options: {iterations: 1000}}").unwrap();
    let plugin = |name: &str| {
        cfg["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["source"] == format!("@quartz-community/{name}"))
            .unwrap()
    };
    assert_eq!(plugin("search")["enabled"], false);
    assert_eq!(plugin("recent-notes")["enabled"], true);
    assert_eq!(plugin("recent-notes")["options"]["limit"], 5);
    assert_eq!(plugin("table-of-contents")["options"]["maxDepth"], 2);
    assert_eq!(plugin("table-of-contents")["layout"]["priority"], 7);
    assert_eq!(plugin("table-of-contents")["layout"]["position"], "right");
    assert_eq!(plugin("encrypted-pages")["options"]["iterations"], 1000);
    assert_eq!(
        plugin("encrypted-pages")["options"]["passwordField"],
        "password"
    );
    assert_eq!(plugin("explorer")["enabled"], true);
    for invalid in [
        "  search: 'false'",
        "  search: true\n  search: false",
        "  search: true\n  '@quartz-community/search': false",
        "  explicit-publsh: true",
        "  search: {enabled: 1}",
        "  search: {options: {}, limit: 2}",
        "  ./plugins/../bad: true",
    ] {
        assert!(parse(invalid).is_err());
    }
}

#[test]
fn sort_plugins_keeps_disabled_entries_for_resource_selection() {
    let mut config = json!({
        "plugins": [
            {"source": "./plugins/pa", "enabled": true, "order": 90},
            {"source": "@quartz-community/graph", "enabled": false, "order": 1},
            {"source": "./plugins/pb", "enabled": true, "order": 10}
        ]
    });
    sort_plugins(&mut config);
    let sources: Vec<_> = config["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["source"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        sources,
        ["@quartz-community/graph", "./plugins/pb", "./plugins/pa"]
    );
}

#[test]
fn validate_config_warnings_catches_typos_and_accepts_fixture() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture_cfg = PipelineConfig::load(&repo).unwrap();
    assert!(validate_config_warnings(&fixture_cfg.raw_config, None).is_empty());

    let typo = serde_json::json!({
        "configuration": {
            "theme": {
                "fontOrigin": "customCdn",
                "name": "catppucino"
            }
        },
        "plugins": [
            { "source": "@quartz-community/explrer", "enabled": true },
            { "source": "@quartz-community/graph", "enabled": true },
            { "source": "@quartz-community/graph", "enabled": false }
        ]
    });
    let warnings = validate_config_warnings(&typo, Some(Path::new("/nonexistent")));
    assert!(warnings.iter().any(|w| w.contains("fontOrigin")));
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Unknown theme 'catppucino'"))
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("explrer") && w.contains("explorer"))
    );
    assert!(warnings.iter().any(|w| w.contains("Duplicate plugin")));
    assert!(warnings.iter().all(|w| !w.contains("@quartz-community/")));
}

#[test]
fn indexed_plugin_lookup_follows_resolved_order_and_enablement() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/garden");
    let cfg = PipelineConfig::load_from(&project.join("glint.config.yaml"), None, None).unwrap();
    assert!(cfg.plugin_options("explicit-publish").is_none());
    assert_eq!(cfg.plugin_layout("graph")["priority"], 25);
    for entry in cfg.raw_config["plugins"].as_array().unwrap() {
        let source = entry["source"].as_str().unwrap();
        let name = public_plugin_name(source);
        assert_eq!(cfg.plugin(name), Some(entry));
    }
}
