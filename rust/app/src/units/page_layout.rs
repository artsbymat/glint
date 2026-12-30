use super::pipeline::PipelineConfig;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io};

pub(crate) const REGIONS: [&str; 6] = [
    "header",
    "left",
    "right",
    "beforeBody",
    "afterBody",
    "footer",
];
pub(crate) const PAGE_TYPES: [&str; 6] = ["content", "folder", "tag", "canvas", "bases", "404"];

fn component(name: &str) -> &str {
    name.strip_prefix("@quartz-community/").unwrap_or(name)
}

pub(crate) fn defaults(name: &str) -> (&'static str, i64) {
    match name {
        "page-title" => ("left", 10),
        "spacer" => ("left", 25),
        "search" => ("left", 20),
        "darkmode" => ("left", 30),
        "reader-mode" => ("left", 35),
        "mobile-toc-toggle" => ("left", 40),
        "language-switcher" => ("left", 45),
        "explorer" => ("left", 50),
        "table-of-contents" => ("right", 30),
        "graph" | "backlinks" => ("right", 50),
        "breadcrumbs" => ("beforeBody", 5),
        "article-title" => ("beforeBody", 10),
        "mobile-toc-panel" => ("beforeBody", 12),
        "note-properties" => ("beforeBody", 15),
        "content-meta" => ("beforeBody", 20),
        "short-permalinks" => ("beforeBody", 25),
        "tag-list" => ("beforeBody", 30),
        "reading-order" => ("afterBody", 5),
        "comments" => ("afterBody", 10),
        "recent-notes" => ("afterBody", 20),
        "footer" => ("footer", 50),
        _ if name.starts_with("./plugins/") => ("beforeBody", 50),
        _ => ("", 50),
    }
}

fn available(page: &str, region: &str) -> bool {
    match page {
        "canvas" => region == "left",
        "404" => region == "footer",
        _ => REGIONS.contains(&region),
    }
}

fn invalid(key: &str, message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("{key}: {message}"))
}

pub(super) fn validate(config: &Value) -> io::Result<()> {
    let layout = &config["layout"];
    if config.get("layout").is_some() && !layout.is_object() {
        return Err(invalid("layout", "expected a mapping"));
    }
    for key in ["groups", "byPageType"] {
        if let Some(value) = layout.get(key)
            && !value.is_object()
        {
            return Err(invalid(&format!("layout.{key}"), "expected a mapping"));
        }
    }
    for plugin in config["plugins"].as_array().into_iter().flatten() {
        let name = component(plugin["source"].as_str().unwrap_or_default());
        let layout = &plugin["layout"];
        let key = format!("plugins.{name}.layout");
        if !layout.is_null() && !layout.is_object() {
            return Err(invalid(&key, "expected a mapping"));
        }
        if layout.as_object().is_some_and(|fields| !fields.is_empty())
            && defaults(name).0.is_empty()
            && !name.starts_with("./plugins/")
        {
            return Err(invalid(&key, "plugin has no placeable component"));
        }
        for (field, valid, expected) in [
            ("priority", layout["priority"].is_i64(), "an integer"),
            (
                "group",
                layout["group"].is_string() || layout["group"].is_null(),
                "a name or null",
            ),
            (
                "groupOptions",
                layout["groupOptions"].is_object(),
                "a mapping",
            ),
            (
                "condition",
                matches!(
                    layout["condition"].as_str(),
                    Some("all" | "index" | "not-index")
                ),
                "all, index, or not-index",
            ),
        ] {
            if layout.get(field).is_some() && !valid {
                return Err(invalid(
                    &format!("{key}.{field}"),
                    &format!("expected {expected}"),
                ));
            }
        }
        if let Some(position) = layout.get("position")
            && !position
                .as_str()
                .is_some_and(|region| REGIONS.contains(&region))
        {
            return Err(invalid(&format!("{key}.position"), "unknown region"));
        }
        if let Some(display) = layout.get("display")
            && !matches!(
                display.as_str(),
                Some("all" | "desktop-only" | "mobile-only")
            )
        {
            return Err(invalid(
                &format!("{key}.display"),
                "expected all, desktop-only, or mobile-only",
            ));
        }
    }
    if let Some(groups) = config["layout"]["groups"].as_object() {
        for (group, settings) in groups {
            let key = format!("layout.groups.{group}");
            if !settings.is_object() {
                return Err(invalid(&key, "expected a mapping"));
            }
            for (field, valid) in [
                ("priority", settings["priority"].is_i64()),
                ("gap", settings["gap"].is_string()),
                (
                    "wrap",
                    matches!(
                        settings["wrap"].as_str(),
                        Some("nowrap" | "wrap" | "wrap-reverse")
                    ),
                ),
            ] {
                if settings.get(field).is_some() && !valid {
                    return Err(invalid(&format!("{key}.{field}"), "invalid group setting"));
                }
            }
            if let Some(direction) = settings.get("direction")
                && !matches!(
                    direction.as_str(),
                    Some("row" | "column" | "row-reverse" | "column-reverse")
                )
            {
                return Err(invalid(
                    &format!("layout.groups.{group}.direction"),
                    "invalid flex direction",
                ));
            }
        }
    }
    if let Some(pages) = config["layout"]["byPageType"].as_object() {
        for (page, settings) in pages {
            let key = format!("layout.byPageType.{page}");
            if !PAGE_TYPES.contains(&page.as_str()) {
                return Err(invalid(&key, "unknown page type"));
            }
            if !settings.is_object() {
                return Err(invalid(&key, "expected a mapping"));
            }
            if let Some(exclude) = settings.get("exclude")
                && !exclude
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string))
            {
                return Err(invalid(
                    &format!("{key}.exclude"),
                    "expected a component list",
                ));
            }
            if let Some(positions) = settings.get("positions") {
                let positions = positions
                    .as_object()
                    .ok_or_else(|| invalid(&format!("{key}.positions"), "expected a mapping"))?;
                let mut assigned = std::collections::BTreeSet::new();
                for (region, items) in positions {
                    let key = format!("{key}.positions.{region}");
                    let items = items
                        .as_array()
                        .ok_or_else(|| invalid(&key, "expected a component list"))?;
                    if !REGIONS.contains(&region.as_str())
                        || (!items.is_empty() && !available(page, region))
                    {
                        return Err(invalid(
                            &key,
                            &format!("region unavailable for {page}: {items:?}"),
                        ));
                    }
                    for item in items {
                        let name = item
                            .as_str()
                            .map(component)
                            .filter(|name| {
                                !defaults(name).0.is_empty()
                                    && (!name.starts_with("./plugins/")
                                        || config["plugins"].as_array().is_some_and(|plugins| {
                                            plugins.iter().any(|plugin| plugin["source"] == *name)
                                        }))
                            })
                            .ok_or_else(|| invalid(&key, &format!("unknown component {item}")))?;
                        if page == "404" && name != "footer" && !name.starts_with("./plugins/") {
                            return Err(invalid(
                                &key,
                                &format!("{name} is unavailable on 404 pages"),
                            ));
                        }
                        if !assigned.insert(name) {
                            return Err(invalid(
                                &key,
                                &format!("{name} already has a position on {page}"),
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) struct PageLayout<'a> {
    cfg: &'a PipelineConfig,
    page: &'a str,
    left_only: bool,
}

impl<'a> PageLayout<'a> {
    pub(super) fn new(cfg: &'a PipelineConfig, page: &'a str) -> Self {
        Self {
            cfg,
            page,
            left_only: false,
        }
    }

    pub(super) fn left_only(mut self, left_only: bool) -> Self {
        self.left_only = left_only;
        self
    }

    fn available(&self, region: &str) -> bool {
        if self.left_only {
            region == "left"
        } else {
            available(self.page, region)
        }
    }

    fn page_settings(&self) -> &Value {
        &self.cfg.raw_config["layout"]["byPageType"][self.page]
    }

    fn placement(&self, name: &str, is_index: bool) -> Option<(&str, Option<usize>)> {
        let condition = self.cfg.plugin_layout(name)["condition"]
            .as_str()
            .or((name == "breadcrumbs").then_some("not-index"));
        if matches!(
            (condition, is_index),
            (Some("not-index"), true) | (Some("index"), false)
        ) {
            return None;
        }
        let settings = self.page_settings();
        let contains = |item: &Value| item.as_str().map(component) == Some(name);
        if settings["exclude"]
            .as_array()
            .is_some_and(|items| items.iter().any(contains))
        {
            return None;
        }
        if let Some(positions) = settings["positions"].as_object() {
            for (region, items) in positions {
                if let Some(index) = items
                    .as_array()
                    .and_then(|items| items.iter().position(contains))
                {
                    return self.available(region).then_some((region, Some(index)));
                }
            }
        }
        if matches!(self.page, "folder" | "tag")
            && matches!(name, "reader-mode" | "graph" | "backlinks")
            && settings.get("exclude").is_none()
        {
            return None;
        }
        let region = self.cfg.plugin_layout(name)["position"]
            .as_str()
            .unwrap_or(defaults(name).0);
        if !self.available(region)
            || settings["positions"][region]
                .as_array()
                .is_some_and(Vec::is_empty)
        {
            return None;
        }
        Some((region, None))
    }

    pub(super) fn shows(&self, name: &str, is_index: bool) -> bool {
        self.placement(name, is_index).is_some()
    }

    pub(super) fn render(
        &self,
        nodes: Vec<(&str, Value)>,
        is_index: bool,
    ) -> BTreeMap<&str, Vec<Value>> {
        let mut regions: BTreeMap<_, Vec<_>> =
            REGIONS.into_iter().map(|name| (name, Vec::new())).collect();
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (name, mut node) in nodes {
            let Some((region, index)) = self.placement(name, is_index) else {
                continue;
            };
            let layout = self.cfg.plugin_layout(name);
            let priority = layout["priority"].as_i64().unwrap_or(defaults(name).1);
            let display = layout["display"].as_str().unwrap_or(if name == "spacer" {
                "mobile-only"
            } else {
                "all"
            });
            let display = (display != "all").then_some(display);
            let group = if layout.get("group").is_some() {
                layout["group"].as_str().filter(|s| !s.is_empty())
            } else if matches!(
                name,
                "search" | "darkmode" | "reader-mode" | "mobile-toc-toggle"
            ) {
                Some("toolbar")
            } else {
                None
            };
            if let Some(group) = group {
                let options = &layout["groupOptions"];
                if name != "mobile-toc-toggle" {
                    let flex = |key: &str, default: &str| match &options[key] {
                        Value::Bool(value) => u8::from(*value).to_string(),
                        Value::Number(value) => value.to_string(),
                        Value::String(value) => value.to_owned(),
                        _ => default.to_owned(),
                    };
                    let grow = flex("grow", if name == "search" { "1" } else { "0" });
                    let style = format!(
                        "flex-grow: {grow}; flex-shrink: {}; flex-basis: {}; order: {}; align-self: {}; justify-self: {};",
                        flex("shrink", "1"),
                        flex("basis", "auto"),
                        flex("order", "0"),
                        flex("alignSelf", "center"),
                        flex("justifySelf", "center")
                    );
                    if let Some(display) = display {
                        // The visibility wrapper must remove the entire flex item when hidden.
                        node = json!({"t":"div","p":{"className":format!("flex-component {display}"),"style":style},"c":node});
                    } else {
                        node = json!({"t":"div","p":{"style":style},"c":node});
                    }
                }
                groups
                    .entry((region, group))
                    .or_default()
                    .push((index, priority, name, node));
            } else {
                if let Some(display) = display {
                    node = json!({"t":"div","p":{"className":display},"c":node});
                }
                regions
                    .get_mut(region)
                    .unwrap()
                    .push((index, priority, node));
            }
        }
        for ((region, group), mut entries) in groups {
            entries.sort_by_key(|(index, priority, _, _)| (index.is_none(), *index, *priority));
            let settings = &self.cfg.raw_config["layout"]["groups"][group];
            let direction = settings["direction"].as_str().unwrap_or("row");
            let gap = settings["gap"].as_str().unwrap_or("0.5rem");
            let wrap = settings["wrap"].as_str().unwrap_or("nowrap");
            let priority = settings["priority"].as_i64().unwrap_or(25);
            let mobile_toc = entries
                .iter()
                .any(|(_, _, name, _)| *name == "mobile-toc-toggle");
            let class = match (mobile_toc, entries.len()) {
                (true, 1) => "flex-component mobile-only mobile-toc-toolbar",
                (true, _) => "flex-component mobile-toc-toolbar",
                _ => "flex-component",
            };
            let index = entries[0].0;
            let children: Vec<_> = entries.into_iter().map(|(_, _, _, node)| node).collect();
            let style = format!("flex-direction: {direction}; flex-wrap: {wrap}; gap: {gap};");
            regions.get_mut(region).unwrap().push((
                index,
                priority,
                json!({"t":"div","p":{"className":class,"style":style},"c":children}),
            ));
        }
        regions
            .into_iter()
            .map(|(region, mut nodes)| {
                nodes.sort_by_key(|(index, priority, _)| (index.is_none(), *index, *priority));
                (region, nodes.into_iter().map(|(_, _, node)| node).collect())
            })
            .collect()
    }
}
