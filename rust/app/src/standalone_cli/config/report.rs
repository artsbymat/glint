//! Read-only reports. Only project fields with known public meanings are exposed.
use super::*;
use crate::units::assets::local::check_name;

fn short_name(source: &str) -> io::Result<&str> {
    let name = source.strip_prefix("@quartz-community/").unwrap_or(source);
    check_name(name.strip_prefix("./plugins/").unwrap_or(name)).map_err(|_| {
        io::Error::other("Unsupported plugin source. Use a built-in name or ./plugins/name")
    })?;
    Ok(name)
}

fn resolve(path: &Path, raw: &[u8]) -> io::Result<(Value, PipelineConfig)> {
    // Parser and manifest errors can quote arbitrary project values.
    let input = crate::units::pipeline::parse_project(raw, true).map_err(|_| {
        io::Error::other(
            "Invalid project configuration. Check YAML, plugin names and layout settings",
        )
    })?;
    let mut entries = input["plugins"].clone();
    let cfg = PipelineConfig::from_parsed(input, raw, path, None, None, None, None)
        .map_err(|_| io::Error::other("Cannot resolve project settings. Check the theme, plugin manifests and publication settings"))?;
    // The pipeline resolves widget layouts, then removes disabled entries.
    // Reinsert the resolved entries in their original sorted slots.
    let mut active = cfg.raw_config["plugins"].as_array().unwrap().iter();
    for entry in entries
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|e| e["enabled"] == true)
    {
        let resolved = active
            .next()
            .filter(|e| e["source"] == entry["source"])
            .ok_or_else(|| io::Error::other("Resolved plugin order differs from configuration"))?;
        entry.clone_from(resolved);
    }
    Ok((entries, cfg))
}

fn publication(cfg: &PipelineConfig) -> Value {
    let encryption = cfg.plugin_options("encrypted-pages");
    json!({
        "hideDrafts": cfg.hide_drafts,
        "explicitPublish": cfg.plugin_options("explicit-publish").is_some(),
        "unlistedPages": cfg.plugin_options("unlisted-pages").is_some(),
        "encryptedPages": encryption.is_some(),
        "unlistWhenEncrypted": encryption.is_some_and(|o| o["unlistWhenEncrypted"] == true),
    })
}

fn public_fields(input: &Value, fields: &[&str]) -> Value {
    let mut result = json!({});
    for &key in fields {
        if let Some(v) = input.get(key) {
            result[key] = if v.is_boolean()
                || v.is_number()
                || v.as_str()
                    .is_some_and(|text| !text.contains(['@', '?', '#', '\n']))
            {
                v.clone()
            } else {
                json!("[redacted]")
            };
        }
    }
    result
}

fn show(entries: &Value, cfg: &PipelineConfig) -> io::Result<Value> {
    let settings = &cfg.raw_config["configuration"];
    let links = &settings["links"];
    let index = &settings["contentIndex"];
    let assets = &settings["assets"];
    let provider = settings["analytics"]["provider"]
        .as_str()
        .filter(|name| matches!(*name, "google" | "plausible"));
    let prefetch = match &settings["prefetch"] {
        value if value == false || value == "off" => "off",
        value if value == "viewport" => "viewport",
        _ => "hover",
    };
    let site = json!({
        "pageTitle": cfg.page_title, "pageTitleSuffix": cfg.page_title_suffix,
        "baseUrl": cfg.base_url, "locale": cfg.locale,
        "enableSPA": settings["enableSPA"].as_bool().unwrap_or(true),
        "enablePopovers": settings["enablePopovers"].as_bool().unwrap_or(true),
        "prefetch": prefetch,
        "ignorePatterns": settings["ignorePatterns"].as_array().into_iter().flatten()
            .filter_map(Value::as_str).collect::<Vec<_>>(),
        "theme": public_fields(&settings["theme"], &["name","fontOrigin","cdnCaching"]),
        "analytics": {"enabled":provider.is_some(), "provider":provider},
        "assets": {"webp": assets["webp"] == true, "lightbox":assets["lightbox"] == true},
        "contentIndex": {"enableSiteMap": index["enableSiteMap"] != false,
            "enableRSS": index["enableRSS"] != false, "rssLimit":index["rssLimit"].as_u64().unwrap_or(10)},
        "links": {"markdownLinkResolution":links["markdownLinkResolution"].as_str().unwrap_or("shortest"),
            "lazyLoad":links["lazyLoad"] == true, "openLinksInNewTab":links["openLinksInNewTab"] == true,
            "externalLinkIcon":links["externalLinkIcon"] != false},
    });
    let mut layout = json!({"groups":{}});
    if let Some(pages) = cfg.raw_config["layout"]["byPageType"].as_object() {
        for (page, rules) in pages {
            if check_name(page).is_err() {
                continue;
            }
            let names = |v: &Value| {
                v.as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|name| short_name(name).ok().map(str::to_owned))
                    .collect::<Vec<_>>()
            };
            if let Some(exclude) = rules.get("exclude") {
                layout["byPageType"][page]["exclude"] = json!(names(exclude));
            }
            if let Some(positions) = rules["positions"].as_object() {
                for (slot, items) in positions {
                    if check_name(slot).is_ok() {
                        layout["byPageType"][page]["positions"][slot] = json!(names(items));
                    }
                }
            }
        }
    }
    if let Some(groups) = cfg.raw_config["layout"]["groups"].as_object() {
        for (name, group) in groups {
            if check_name(name).is_ok() {
                layout["groups"][name] = public_fields(group, &["priority", "direction", "gap"]);
            }
        }
    }
    Ok(
        json!({"configuration":site,"publication":publication(cfg),"plugins":plugin_report(entries)?,"layout":layout}),
    )
}

fn plugin_report(entries: &Value) -> io::Result<Value> {
    let schema = super::schema()?;
    let rules = &schema["properties"]["plugins"]["properties"];
    let mut plugins = json!({});
    for entry in entries.as_array().unwrap() {
        let name = short_name(entry["source"].as_str().unwrap_or(""))?;
        if plugins.get(name).is_some() {
            return Err(io::Error::other(
                "Duplicate plugin names cannot be represented in one mapping",
            ));
        }
        let mut plugin = json!({"enabled":entry["enabled"] == true, "order":entry["order"].as_f64().unwrap_or(50.0)});
        if let Some(layout) = entry.get("layout") {
            plugin["layout"] = public_fields(layout, &["position", "priority", "display", "group"]);
        }
        if let Some(group) = entry["layout"].get("groupOptions") {
            plugin["layout"]["groupOptions"] = public_fields(group, &["grow", "shrink"]);
        }
        if name.starts_with("./plugins/") {
            plugin["redactedOptions"] = true.into();
        }
        if let Some(options) = entry["options"].as_object().filter(|m| !m.is_empty()) {
            let mut visible = json!({});
            for (key, value) in options {
                let rule = &rules[name]["oneOf"][1]["properties"]["options"]["properties"][key];
                if (rule["type"] == "boolean" && value.is_boolean())
                    || (rule["type"] == "number" && value.is_number())
                {
                    visible[key] = value.clone();
                } else {
                    plugin["redactedOptions"] = true.into();
                }
            }
            if visible != json!({}) {
                plugin["options"] = visible;
            }
        }
        plugins[name] = plugin;
    }
    Ok(plugins)
}

fn enabled(cfg: &PipelineConfig) -> io::Result<serde_json::Map<String, Value>> {
    cfg.raw_config["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            Ok((
                short_name(entry["source"].as_str().unwrap_or(""))?.to_owned(),
                entry.clone(),
            ))
        })
        .collect()
}

fn candidate(input: &mut Value) -> io::Result<Vec<String>> {
    let list = input["plugins"].is_array();
    let mut mapping = json!({});
    let mut insert = |source: &str, value: Value| -> io::Result<()> {
        let name = short_name(source)?;
        if mapping.get(name).is_some() {
            return Err(io::Error::other(
                "Duplicate plugin names cannot be migrated safely",
            ));
        }
        mapping[name] = value;
        Ok(())
    };
    if let Some(entries) = input["plugins"].as_array_mut() {
        for entry in entries {
            let fields = entry
                .as_object_mut()
                .ok_or_else(|| io::Error::other("Expected a plugin entry"))?;
            let source = fields.remove("source").unwrap_or_default();
            if fields
                .keys()
                .any(|key| !matches!(key.as_str(), "enabled" | "layout" | "options" | "order"))
            {
                return Err(io::Error::other(
                    "Unsupported legacy plugin fields. Review the list before migrating",
                ));
            }
            fields.entry("enabled").or_insert(json!(false));
            fields.entry("order").or_insert(json!(50));
            insert(source.as_str().unwrap_or(""), entry.take())?;
        }
    } else if let Some(entries) = input["plugins"].as_object_mut() {
        for (source, value) in entries {
            insert(source, value.take())?;
        }
    }
    let mut disabled = Vec::new();
    if list {
        // A legacy list is exhaustive. Omitted mapping entries inherit defaults.
        for entry in project_defaults(false)?["plugins"].as_array().unwrap() {
            let name = entry["source"].as_str().unwrap();
            if entry["enabled"] == true && mapping.get(name).is_none() {
                mapping[name] = false.into();
                disabled.push(name.to_owned());
            }
        }
    }
    input["plugins"] = mapping;
    Ok(disabled)
}

pub(super) fn inspect(path: &Path, migrate: bool) -> io::Result<Value> {
    let raw = std::fs::read(path)?;
    let (entries, before) = resolve(path, &raw)?;
    if !migrate {
        return show(&entries, &before);
    }
    let mut target: Value =
        serde_yaml::from_slice(&raw).map_err(|_| io::Error::other("Invalid project YAML"))?;
    let list = target["plugins"].is_array();
    let disabled = candidate(&mut target)?;
    let preview = serde_yaml::to_string(&target)
        .map_err(|_| io::Error::other("Cannot serialize migration preview"))?;
    let (new_entries, after) = resolve(path, preview.as_bytes())?;
    let old = enabled(&before)?;
    let new = enabled(&after)?;
    let old_order: Vec<_> = old.keys().collect();
    let new_order: Vec<_> = new.keys().collect();
    let changed = |field: &str| {
        old.keys()
            .filter(|name| {
                new.get(*name)
                    .is_some_and(|entry| entry[field] != old[*name][field])
            })
            .collect::<Vec<_>>()
    };
    Ok(json!({
        "dryRun":true,
        "sourceFormat":if list {"list"} else {"mapping"},
        "explicitlyDisabled":disabled,
        "enabledAdded":new.keys().filter(|n| !old.contains_key(*n)).collect::<Vec<_>>(),
        "enabledRemoved":old.keys().filter(|n| !new.contains_key(*n)).collect::<Vec<_>>(),
        "executionOrder":{"changed":old_order != new_order, "before":old_order,"after":new_order},
        "publication":{
            "changed":publication(&before)!=publication(&after),
            "before":publication(&before),
            "after":publication(&after)
        },
        "optionsChanged":changed("options"),
        "layoutChanged":changed("layout"),
        "pageLayoutChanged":before.raw_config["layout"] != after.raw_config["layout"],
        "proposedPlugins":plugin_report(&new_entries)?
    }))
}
