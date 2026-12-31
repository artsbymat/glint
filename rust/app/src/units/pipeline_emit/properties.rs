use super::*;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

/// Fields that stay visible on a protected page before it is unlocked.
const PROTECTED: [&str; 2] = ["tags", "aliases"];
/// Fields that Glint normalizes, so the panel matches the rest of the page.
const NORMALIZED: [&str; 3] = ["description", "tags", "aliases"];
/// Settings for this panel, not note content.
const CONTROLS: [&str; 4] = [
    "quartz-properties",
    "quartzProperties",
    "quartz-properties-collapse",
    "quartzPropertiesCollapse",
];

#[derive(Debug, Default)]
pub(crate) struct PropertyOptions {
    include_all: bool,
    included: Vec<String>,
    excluded: HashSet<String>,
    hidden: bool,
}

impl PropertyOptions {
    pub(crate) fn load(config: &Value) -> Result<Self, String> {
        let options = |name: &str| {
            config["plugins"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|entry| entry["source"] == format!("@quartz-community/{name}"))
                .find(|entry| entry["enabled"] == true || name == "encrypted-pages")
                .map_or(&Value::Null, |entry| &entry["options"])
        };
        let opts = options("note-properties");
        let flag = |key: &str| match &opts[key] {
            Value::Null => Ok(false),
            Value::Bool(value) => Ok(*value),
            other => Err(format!(
                "plugins.note-properties.{key} must be true or false, got {other}"
            )),
        };
        let names = |key: &str| {
            match &opts[key] {
            Value::Null => Ok(None),
            value => serde_json::from_value::<Vec<String>>(value.clone())
                .map(Some)
                .map_err(|_| {
                    format!(
                        "plugins.note-properties.{key} must be a list of property names, got {value}"
                    )
                }),
        }
        };
        let mut excluded: HashSet<String> = names("excludedProperties")?
            .unwrap_or_default()
            .into_iter()
            .collect();
        // A password must never reach the page, even when encryption is off.
        excluded.insert("password".into());
        if let Some(field) = options("encrypted-pages")["passwordField"].as_str() {
            excluded.insert(field.into());
        }
        if crate::units::assets::dynamic::plugin_enabled(config, "reading-order") {
            excluded.insert(reading_order::PROPERTY.into());
        }
        if crate::units::assets::dynamic::plugin_enabled(config, "slides") {
            excluded.insert("slides".into());
        }
        Ok(Self {
            include_all: flag("includeAll")?,
            included: names("includedProperties")?
                .unwrap_or_else(|| NORMALIZED.map(str::to_owned).to_vec()),
            excluded,
            hidden: flag("hidePropertiesView")?,
        })
    }

    /// Whether the panel shows fields beyond the ones kept on every page.
    pub(super) fn needs_source(&self) -> bool {
        self.include_all
            || self
                .included
                .iter()
                .any(|key| !NORMALIZED.contains(&key.as_str()))
    }

    fn entries<'a>(&'a self, doc: &'a SiteDoc) -> Vec<(&'a str, &'a Value)> {
        let mut seen = HashSet::new();
        let rest = doc
            .bases_raw_props
            .keys()
            .filter(|key| self.include_all && !CONTROLS.contains(&key.as_str()));
        self.included
            .iter()
            .chain(rest)
            .map(String::as_str)
            .filter(|key| !self.excluded.contains(*key))
            .filter(|key| !doc.encrypted || PROTECTED.contains(key))
            .filter(|key| seen.insert(*key))
            .filter_map(|key| {
                let source = if NORMALIZED.contains(&key) {
                    &doc.frontmatter
                } else {
                    &doc.bases_raw_props
                };
                source.get(key).map(|value| (key, value))
            })
            .collect()
    }
}

fn parse_date(text: &str) -> Option<(NaiveDate, Option<NaiveTime>)> {
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return (text.len() == 10).then_some((date, None));
    }
    [
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d %H:%M:%S",
    ]
    .iter()
    .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok())
    .map(|value| (value.date(), Some(value.time())))
}

fn scalar(key: &str, value: &Value, doc: &SiteDoc, locale: &str) -> String {
    match value {
        Value::Number(number) => format!(r#"<span class="note-properties-number">{number}</span>"#),
        Value::Bool(checked) => format!(
            r#"<input type="checkbox" class="note-properties-boolean" aria-label="{}" disabled{}>"#,
            html_escape(key),
            if *checked { " checked" } else { "" }
        ),
        Value::String(text) => {
            let content = match parse_date(text) {
                Some((date, time)) => format!(
                    r#"<time datetime="{}">{}{}</time>"#,
                    html_escape(&text.replace(' ', "T")),
                    crate::units::locales::date(locale, date),
                    time.map(|time| time.format(" %H:%M").to_string())
                        .unwrap_or_default()
                ),
                None => linked_text(text, doc),
            };
            format!(r#"<span class="note-properties-text">{content}</span>"#)
        }
        other => format!(
            r#"<span class="note-properties-text">{}</span>"#,
            html_escape(&other.to_string())
        ),
    }
}

fn linked_text(text: &str, doc: &SiteDoc) -> String {
    let trimmed = text.trim();
    if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && !trimmed.contains(char::is_whitespace)
    {
        let url = html_escape(trimmed);
        return format!(
            r#"<a href="{url}" class="external external-link note-properties-link" rel="noopener noreferrer">{url}</a>"#
        );
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("[[") {
        let Some((inner, tail)) = after.split_once("]]") else {
            break;
        };
        out.push_str(&html_escape(before));
        let (target, label) = inner
            .split_once('|')
            .map_or((inner, None), |(target, label)| (target, Some(label)));
        let label = label.map_or_else(
            || target.trim_start_matches('#').replace('#', " > "),
            str::to_owned,
        );
        let label = html_escape(label.trim());
        match doc.property_links.get(target) {
            Some(link) => {
                let _ = write!(
                    out,
                    r#"<a href="{}" class="internal internal-link note-properties-link{}" data-slug="{}">{label}</a>"#,
                    html_escape(&link.href),
                    if link.missing { " broken" } else { "" },
                    html_escape(&link.slug)
                );
            }
            None => out.push_str(&label),
        }
        rest = tail;
    }
    out.push_str(&html_escape(rest));
    out
}

fn icon(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "tags" => (
            "tags",
            r#"<path d='M13.172 2a2 2 0 0 1 1.414.586l6.71 6.71a2.4 2.4 0 0 1 0 3.408l-4.592 4.592a2.4 2.4 0 0 1-3.408 0l-6.71-6.71A2 2 0 0 1 6 9.172V3a1 1 0 0 1 1-1z'/><path d='M2 7v6.172a2 2 0 0 0 .586 1.414l6.71 6.71a2.4 2.4 0 0 0 3.191.193'/><circle cx='10.5' cy='6.5' r='.5' fill='currentColor'/>"#,
        ),
        "aliases" => (
            "forward",
            r#"<path d='m15 17 5-5-5-5'/><path d='M4 18v-2a4 4 0 0 1 4-4h12'/>"#,
        ),
        "multitext" => (
            "list",
            r#"<path d='M3 5h.01'/><path d='M3 12h.01'/><path d='M3 19h.01'/><path d='M8 5h13'/><path d='M8 12h13'/><path d='M8 19h13'/>"#,
        ),
        "checkbox" => (
            "square-check",
            r#"<rect width='18' height='18' x='3' y='3' rx='2'/><path d='m9 12 2 2 4-4'/>"#,
        ),
        "number" => (
            "hash",
            r#"<path d='M4 9h16'/><path d='M4 15h16'/><path d='M10 3 8 21'/><path d='M16 3l-2 18'/>"#,
        ),
        "date" | "datetime" => (
            "calendar",
            r#"<path d='M8 2v4'/><path d='M16 2v4'/><rect width='18' height='18' x='3' y='4' rx='2'/><path d='M3 10h18'/>"#,
        ),
        _ => (
            "text",
            r#"<path d='M21 5H3'/><path d='M15 12H3'/><path d='M17 19H3'/>"#,
        ),
    }
}

pub(super) fn vnode(
    cfg: &PipelineConfig,
    doc: &SiteDoc,
    index: &RenderIndex<'_>,
    scope: &ListingScope<'_>,
) -> Option<Value> {
    let prefix = scope.prefix;
    let glint_design = crate::units::pipeline::glint_design(&cfg.raw_config);
    let heading_label = cfg.markup.labels["properties"]
        .as_str()
        .unwrap_or("Properties");
    if doc.is_folder_or_tag_virtual || doc.relative_path.is_none() {
        return None;
    }
    let show_override = doc
        .frontmatter
        .get("quartz-properties")
        .or_else(|| doc.frontmatter.get("quartzProperties"))
        .and_then(|v| match v {
            Value::Bool(b) => Some(*b),
            Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
            Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        });
    if !show_override.unwrap_or(!cfg.note_properties.hidden) {
        return None;
    }
    let collapsed = doc
        .frontmatter
        .get("quartz-properties-collapse")
        .or_else(|| doc.frontmatter.get("quartzPropertiesCollapse"))
        .and_then(|v| match v {
            Value::Bool(b) => Some(*b),
            Value::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
            Value::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        })
        .unwrap_or(false);

    let entries = cfg.note_properties.entries(doc);
    if entries.is_empty() {
        return None;
    }

    let mut rows_html = String::new();
    for (key, value) in &entries {
        let ptype = match *key {
            "tags" => "tags",
            "aliases" => "aliases",
            _ if value.is_array() => "multitext",
            _ if value.is_boolean() => "checkbox",
            _ if value.is_number() => "number",
            _ => match value.as_str().and_then(parse_date) {
                Some((_, None)) => "date",
                Some(_) => "datetime",
                None => "text",
            },
        };
        let (icon_name, icon_svg) = icon(ptype);

        let val_html = if value.is_null() || value.as_array().is_some_and(Vec::is_empty) {
            r#"<div class="metadata-input-longtext"><span class="note-properties-empty">—</span></div>"#.to_string()
        } else if ptype == "tags" {
            let items: Vec<String> = match value {
                Value::Array(arr) => arr
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string())
                    })
                    .collect(),
                Value::String(s) => vec![s.clone()],
                other => vec![other.to_string()],
            };
            let mut pills =
                String::from(r#"<div class="multi-select-container note-properties-list">"#);
            for tag in items {
                let page_slug = tag_page_for(index, &tag, prefix);
                let esc = html_escape(&tag);
                if let Some(target) = page_slug {
                    let href = resolve_relative(
                        doc.slug.clone(),
                        simplify_slug(target.to_string()).unwrap_or_else(|_| target.to_string()),
                    )
                    .unwrap_or_else(|_| target.to_string());
                    let _ = write!(
                        pills,
                        r#"<div class="multi-select-pill"><div class="multi-select-pill-content"><a href="{href}" class="internal tag-link note-properties-tag">{esc}</a></div></div>"#
                    );
                } else {
                    let _ = write!(
                        pills,
                        r#"<div class="multi-select-pill"><div class="multi-select-pill-content"><span class="tag-link note-properties-tag">{esc}</span></div></div>"#
                    );
                }
            }
            pills.push_str("</div>");
            pills
        } else if ptype == "aliases" || ptype == "multitext" {
            let items: Vec<&Value> = match value {
                Value::Array(arr) => arr.iter().collect(),
                other => vec![other],
            };
            let mut pills =
                String::from(r#"<div class="multi-select-container note-properties-list">"#);
            for item in items {
                let inner = scalar(key, item, doc, scope.locale);
                let _ = write!(
                    pills,
                    r#"<div class="multi-select-pill"><div class="multi-select-pill-content">{inner}</div></div>"#
                );
            }
            pills.push_str("</div>");
            pills
        } else {
            format!(
                r#"<div class="metadata-input-longtext">{}</div>"#,
                scalar(key, value, doc, scope.locale)
            )
        };

        let key = html_escape(key);
        let _ = write!(
            rows_html,
            r#"<div class="note-properties-row metadata-property" data-property-key="{key}"><div class="note-properties-key metadata-property-key"><span class="metadata-property-icon" aria-hidden="true"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="svg-icon lucide-{icon_name}">{icon_svg}</svg></span><span class="metadata-property-key-input">{key}</span></div><div class="note-properties-value metadata-property-value" data-property-type="{ptype}">{val_html}</div></div>"#
        );
    }

    let cls = if collapsed {
        "note-properties metadata-container is-collapsed"
    } else {
        "note-properties metadata-container"
    };
    let count = entries.len();
    let heading_label = html_escape(heading_label);
    let heading = if glint_design {
        format!(
            r#"<div class="note-properties-title metadata-properties-title">{heading_label} <span class="note-properties-count">({count})</span></div>"#
        )
    } else {
        format!(
            r#"<div class="note-properties-title metadata-properties-title">{heading_label}</div><span class="note-properties-count">{count}</span>"#
        )
    };
    let inner = format!(
        r#"<summary class="note-properties-header metadata-properties-heading"><div class="collapse-indicator collapse-icon"><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="0" stroke-linecap="round" stroke-linejoin="round" class="svg-icon right-triangle" aria-hidden="true"><path d="M3 8L12 17L21 8"></path></svg></div>{heading}</summary><div class="metadata-content"><div class="metadata-properties">{rows_html}</div></div>"#
    );
    let mut props = Map::new();
    props.insert("className".into(), json!(cls));
    if !collapsed {
        props.insert("open".into(), json!(true));
    }
    props.insert(
        "data-collapsed".into(),
        json!(if collapsed { "true" } else { "false" }),
    );
    props.insert("data-property-count".into(), json!(count.to_string()));
    props.insert("dangerouslySetInnerHTML".into(), json!({"__html": inner}));
    Some(with_attr(
        json!({"t": "details", "p": Value::Object(props)}),
        "note-properties",
        "NotePropertiesComponent",
    ))
}
