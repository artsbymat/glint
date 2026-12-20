use super::assets::local::{component_names, load_plugin, merge, validate};
use layout_rs::port::{layout, render_fragment, render_frame};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
};

const SHELL: &str = r#"<!DOCTYPE html>
<html lang="{{lang}}" dir="{{dir}}">
{{{head}}}
<body data-slug="{{slug}}" data-basepath="{{base}}">
{{{frame}}}
</body>
{{{scripts}}}
</html>
"#;
const COMPONENT: &str = "{{{open}}}{{{content}}}{{{close}}}";

pub(crate) fn names() -> BTreeSet<&'static str> {
    component_names()
        .into_iter()
        .filter(|name| *name != "encrypted-pages")
        .chain([
            "404",
            "canvas-controls",
            "page-shell",
            "content-page",
            "folder-page",
            "tag-page",
            "comments",
            "short-permalinks",
            "spacer",
            "language-switcher",
            "mobile-toc-toggle",
            "mobile-toc-panel",
        ])
        .collect()
}

pub(crate) fn source(name: &str) -> &'static str {
    match name {
        "page-shell" => SHELL,
        "canvas-controls" => include_str!("pipeline_emit/canvas-controls.html"),
        "404" => {
            r#"<article class="popover-hint"><h1>404</h1><p>{{labels.notFound}}</p><a href="{{homeHref}}">{{labels.home}}</a></article>"#
        }
        _ => COMPONENT,
    }
}

fn error(path: &Path, message: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{}: {message}", path.display()),
    )
}

fn read(root: &Path, path: &Path) -> io::Result<Option<String>> {
    validate(root, path)?;
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(error(path, err)),
    }
}

enum Part {
    Literal(String),
    Escaped(String),
    Html(String),
}

struct Template {
    path: PathBuf,
    parts: Vec<Part>,
}

impl Template {
    fn parse(path: PathBuf, mut source: &str, raw_fields: &[&str]) -> io::Result<Self> {
        let mut parts = Vec::new();
        while let Some((text, rest)) = source.split_once("{{") {
            parts.push(Part::Literal(text.to_owned()));
            let (expression, end, raw) = match rest.strip_prefix('{') {
                Some(raw) => (raw, "}}}", true),
                None => (rest, "}}", false),
            };
            let (name, remaining) = expression
                .split_once(end)
                .ok_or_else(|| error(&path, "unclosed template expression"))?;
            let name = name.trim();
            if !name.split('.').all(|key| {
                !key.is_empty()
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            }) {
                return Err(error(&path, format!("invalid template field {name:?}")));
            }
            if raw && !raw_fields.contains(&name) {
                return Err(error(&path, format!("{name} is not a trusted HTML slot")));
            }
            parts.push(if raw {
                Part::Html(name.into())
            } else {
                Part::Escaped(name.into())
            });
            source = remaining;
        }
        parts.push(Part::Literal(source.into()));
        Ok(Self { path, parts })
    }

    fn render(&self, state: &Value, html: &BTreeMap<&str, String>) -> String {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                Part::Literal(text) => out.push_str(text),
                Part::Html(key) => {
                    if let Some(value) = html.get(key.as_str()) {
                        out.push_str(value);
                    }
                }
                Part::Escaped(key) => {
                    let value = key.split('.').fold(state, |value, key| &value[key]);
                    if let Some(text) = value.as_str() {
                        escape_into(&mut out, text);
                    } else if value.is_boolean() || value.is_number() {
                        out.push_str(&value.to_string());
                    }
                }
            }
        }
        out
    }
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
}

struct Widget {
    template: Template,
    options: Value,
}

#[derive(Default)]
pub(super) struct Markup {
    templates: BTreeMap<String, Template>,
    widgets: BTreeMap<String, Widget>,
    icons: BTreeMap<String, BTreeMap<usize, String>>,
    pub(super) labels: Value,
}

const REGIONS: [&str; 7] = [
    "header",
    "left",
    "right",
    "beforeBody",
    "body",
    "afterBody",
    "footer",
];
const SHELL_SLOTS: &[&str] = &[
    "head",
    "frame",
    "scripts",
    "header",
    "left",
    "right",
    "beforeBody",
    "body",
    "afterBody",
    "footer",
];
const COMPONENT_SLOTS: &[&str] = &["default", "open", "content", "close"];
const LISTING_SLOTS: &[&str] = &["default", "open", "content", "close", "article", "listing"];

fn fragment(node: &Value) -> io::Result<String> {
    render_fragment(node).ok_or_else(|| io::Error::other("Invalid rendered HTML fragment"))
}

fn html_node(html: String) -> Value {
    json!({"glintRenderedHtml": html})
}

impl Markup {
    pub(super) fn load(root: &Path, config: &mut Value) -> io::Result<Self> {
        let mut markup = Self::default();
        if let Some(labels) = config["configuration"].get("labels") {
            if !labels
                .as_object()
                .is_some_and(|entries| entries.values().all(Value::is_string))
            {
                return Err(io::Error::other(
                    "configuration.labels must map label names to strings",
                ));
            }
            markup.labels = labels.clone();
        }
        for name in names() {
            let dir = root.join("components").join(name);
            let path = dir.join("template.html");
            if let Some(text) = read(root, &path)? {
                let allowed = match name {
                    "page-shell" => SHELL_SLOTS,
                    "folder-page" | "tag-page" => LISTING_SLOTS,
                    _ => COMPONENT_SLOTS,
                };
                let template = Template::parse(path, &text, allowed)?;
                if name == "page-shell" {
                    let uses = |slot: &str| {
                        template
                            .parts
                            .iter()
                            .any(|part| matches!(part, Part::Html(name) if name == slot))
                    };
                    if !uses("head") || !uses("scripts") || !(uses("frame") || uses("body")) {
                        return Err(error(
                            &template.path,
                            "page shell requires head, scripts, and frame or body HTML slots",
                        ));
                    }
                }
                markup.templates.insert(name.into(), template);
            }
            if matches!(
                name,
                "page-shell"
                    | "content-page"
                    | "folder-page"
                    | "tag-page"
                    | "canvas-page"
                    | "bases-page"
                    | "404"
            ) {
                continue;
            }
            let icons = dir.join("icons");
            validate(root, &icons)?;
            let files = match fs::read_dir(&icons) {
                Ok(files) => files,
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(error(&icons, err)),
            };
            for file in files {
                let path = file?.path();
                if path.extension().is_none_or(|ext| ext != "svg") {
                    continue;
                }
                let number = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.parse::<usize>().ok())
                    .filter(|n| *n > 0)
                    .ok_or_else(|| error(&path, "expected a positive SVG slot number"))?;
                let svg = read(root, &path)?.ok_or_else(|| error(&path, "icon is missing"))?;
                let svg = svg.trim();
                let doc = roxmltree::Document::parse(svg).map_err(|err| error(&path, err))?;
                let element = doc.root_element();
                if element.tag_name().name() != "svg" {
                    return Err(error(&path, "expected an SVG root element"));
                }
                let old = markup
                    .icons
                    .entry(name.into())
                    .or_default()
                    .insert(number, svg[element.range()].to_owned());
                if old.is_some() {
                    return Err(error(&path, "duplicate SVG slot"));
                }
            }
        }
        for plugin in config["plugins"].as_array_mut().into_iter().flatten() {
            let Some(source) = plugin["source"]
                .as_str()
                .filter(|s| s.starts_with("./plugins/"))
                .map(str::to_owned)
            else {
                continue;
            };
            if plugin["enabled"] != true {
                continue;
            }
            let (dir, spec, options) = load_plugin(root, &source["./plugins/".len()..], plugin)?;
            if spec["widget"].is_null() {
                continue;
            }
            let manifest = dir.join("plugin.yaml");
            let widget = &spec["widget"];
            let relative = widget["template"]
                .as_str()
                .filter(|name| !name.is_empty() && !name.contains('\\'))
                .ok_or_else(|| error(&manifest, "widget.template must be a relative HTML file"))?;
            let relative = Path::new(relative);
            if relative.extension().is_none_or(|ext| ext != "html")
                || !relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            {
                return Err(error(
                    &manifest,
                    "widget.template must be a relative HTML file",
                ));
            }
            let path = dir.join(relative);
            let text =
                read(root, &path)?.ok_or_else(|| error(&path, "widget template is missing"))?;
            let template = Template::parse(path, &text, &[])?;
            if let Some(layout) = widget.get("layout") {
                if !layout.is_object() {
                    return Err(error(&manifest, "widget.layout must be a mapping"));
                }
                let mut combined = layout.clone();
                if !plugin["layout"].is_null() {
                    merge(&mut combined, plugin["layout"].take());
                }
                plugin["layout"] = combined;
            }
            markup.widgets.insert(source, Widget { template, options });
        }
        Ok(markup)
    }

    pub(super) fn label<'a>(&'a self, locale: &str, key: &str) -> &'a str {
        self.labels[key]
            .as_str()
            .unwrap_or_else(|| super::locales::label(locale, key))
    }

    pub(super) fn state(&self, mut state: Value) -> Value {
        let locale = state["locale"].as_str().unwrap_or("en-US");
        if self.templates.is_empty() && self.widgets.is_empty() && self.icons.is_empty() {
            return state;
        }
        let mut labels = super::locales::labels(locale).clone();
        if self.labels.is_object() {
            merge(&mut labels, self.labels.clone());
        }
        state["labels"] = labels;
        state
    }

    pub(super) fn widget_nodes<'a>(
        &'a self,
        placement: &super::page_layout::PageLayout<'_>,
        state: &Value,
        is_index: bool,
    ) -> impl Iterator<Item = (&'a str, Value)> {
        self.widgets
            .iter()
            .filter(move |(name, _)| placement.shows(name, is_index))
            .map(move |(name, widget)| {
                let mut state = state.clone();
                state["options"] = widget.options.clone();
                let html = widget.template.render(&state, &BTreeMap::new());
                (name.as_str(), html_node(html))
            })
    }

    pub(super) fn component(
        &self,
        name: &str,
        node: Value,
        state: &Value,
        extra: &[(&str, &str)],
    ) -> io::Result<Value> {
        let template = self.templates.get(name);
        let icons = self.icons.get(name);
        if template.is_none() && icons.is_none() {
            return Ok(node);
        }
        let mut default = fragment(&node)?;
        if let Some(icons) = icons {
            let mut rest = default.as_str();
            let mut out = String::new();
            let mut number = 0;
            while let Some((before, svg)) = rest.split_once("<svg") {
                let Some((inner, after)) = svg.split_once("</svg>") else {
                    break;
                };
                number += 1;
                out.push_str(before);
                if let Some(icon) = icons.get(&number) {
                    out.push_str(icon);
                } else {
                    out.push_str("<svg");
                    out.push_str(inner);
                    out.push_str("</svg>");
                }
                rest = after;
            }
            out.push_str(rest);
            default = out;
        }
        let Some(template) = template else {
            return Ok(html_node(default));
        };
        let (open, content, close) = default
            .find('>')
            .and_then(|end| {
                let close = default.rfind("</")?;
                (close > end).then(|| {
                    (
                        &default[..=end],
                        &default[end + 1..close],
                        &default[close..],
                    )
                })
            })
            .unwrap_or(("", default.as_str(), ""));
        let mut html: BTreeMap<_, _> = [
            ("open", open.to_owned()),
            ("content", content.to_owned()),
            ("close", close.to_owned()),
            ("default", default),
        ]
        .into();
        html.extend(extra.iter().map(|(key, value)| (*key, (*value).to_owned())));
        Ok(html_node(template.render(state, &html)))
    }

    pub(super) fn has_template(&self, name: &str) -> bool {
        self.templates.contains_key(name)
    }

    pub(super) fn canvas_controls(&self, html: &str, state: &Value) -> io::Result<String> {
        let node = self.component("canvas-controls", html_node(html.to_owned()), state, &[])?;
        fragment(&node)
    }

    pub(super) fn page(&self, page: Value, state: &Value) -> io::Result<String> {
        let Some(template) = self.templates.get("page-shell") else {
            let result = layout(json!(["page", page]).to_string()).map_err(io::Error::other)?;
            return Ok(serde_json::from_str(&result)?);
        };
        let frame =
            render_frame(&page).ok_or_else(|| error(&template.path, "cannot render page frame"))?;
        let mut html = BTreeMap::from([
            ("frame", frame),
            ("head", fragment(&page["head"])?),
            ("scripts", fragment(&page["scripts"])?),
        ]);
        for region in REGIONS {
            html.insert(region, fragment(&page[region])?);
        }
        Ok(template.render(state, &html))
    }
}
