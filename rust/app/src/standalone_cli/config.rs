//! Editor hints and type checks for fields in the starter configuration.
use super::{PipelineConfig, absolutize, custom};
use crate::units::pipeline::{
    OPTIONAL_PLUGINS, parse_config, project_defaults, validate_config_warnings,
};
use clap::{Arg, ArgMatches, Command, ValueHint};

mod report;
use serde_json::{Value, json};
use std::{io, path::Path};

fn examples() -> io::Result<Value> {
    serde_yaml::from_str(include_str!("config-examples.yaml")).map_err(io::Error::other)
}

fn plugin_reference(glint: bool) -> io::Result<Value> {
    let mut registry = project_defaults(glint)?;
    let mut plugins = json!({});
    for entry in registry["plugins"].as_array_mut().unwrap() {
        let name = entry.as_object_mut().unwrap().remove("source").unwrap();
        plugins[name.as_str().unwrap()] = entry.take();
    }
    Ok(plugins)
}

fn comment(output: &mut String, value: &Value) -> io::Result<()> {
    for line in serde_yaml::to_string(value)
        .map_err(io::Error::other)?
        .lines()
    {
        output.push_str("# ");
        output.push_str(line);
        output.push('\n');
    }
    Ok(())
}

pub(super) fn append_reference(output: &mut String, glint: bool) -> io::Result<()> {
    output.push_str(
        "\n# Inherited plugin settings. Replace the matching switch above to customize it.\n",
    );
    comment(output, &json!({"plugins": plugin_reference(glint)?}))?;
    output.push_str(
        "\n# Additional plugins. Omitted entries keep their existing publication behavior.\n",
    );
    for name in OPTIONAL_PLUGINS {
        output.push_str(&format!("#   {name}: false\n"));
    }
    output.push_str("\n# Optional examples. Merge individual fields into the sections above.\n# Put plugin fields under options when using the expanded form.\n");
    comment(output, &examples()?)
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::String(_) => "string",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::Null => "null",
    }
}

fn fields(value: &Value, defaults: bool) -> Value {
    if let Some(map) = value.as_object() {
        let properties: serde_json::Map<_, _> = map
            .iter()
            .map(|(name, value)| (name.clone(), fields(value, defaults)))
            .collect();
        json!({"type":"object", "properties": properties})
    } else if defaults {
        json!({"type":kind(value), "default":value})
    } else {
        json!({"type":kind(value), "examples":[value]})
    }
}

fn schema() -> io::Result<Value> {
    use crate::units::assets::local::merge;
    let defaults = custom::starter()?;
    let examples = examples()?;
    let mut root = fields(&defaults, true);
    merge(
        &mut root["properties"]["configuration"],
        fields(&examples["configuration"], false),
    );
    root["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
    root["title"] = json!("Glint project");
    root["required"] = json!(["configuration"]);
    let settings = &mut root["properties"]["configuration"]["properties"];
    settings["prefetch"] =
        json!({"type":["boolean","string"],"enum": [true, false, "hover", "viewport", "off"]});
    settings["drafts"]["type"] = json!(["boolean", "object"]);
    settings["ignorePatterns"]["items"] = json!({"type":"string"});
    settings["fonts"] = json!({"type":["boolean","object"],"properties":{
        "enabled":{"type":"boolean"},
        "fontOrigin":{"type":"string","enum":["googleFonts","local","selfHosted"]}
    }});
    settings["theme"]["properties"]["fontOrigin"]["enum"] = json!(["googleFonts", "local"]);
    settings["contentIndex"]["properties"]["rssFeeds"]["items"] =
        json!({"type":"string","enum":["tags","folders","languages"]});
    settings["multilingual"]["properties"]["languages"]["items"] = fields(
        &examples["configuration"]["multilingual"]["languages"][0],
        false,
    );
    let font_rule = json!({"type":["string","object"],"properties":{
        "name":{"type":"string"}, "includeItalic":{"type":"boolean"},
        "weights":{"type":"array","items":{"type":"number"}}
    }});
    for role in ["title", "header", "body", "code"] {
        merge(
            &mut settings["theme"]["properties"]["typography"]["properties"][role],
            font_rule.clone(),
        );
    }
    for role in crate::units::assets::FONT_ROLES {
        settings["fonts"]["properties"][role] = font_rule.clone();
    }
    let mut font_options = settings["fonts"]["properties"].clone();
    font_options.as_object_mut().unwrap().remove("enabled");
    settings["analytics"] = json!({"type":["object","boolean"], "properties":{
        "provider":{"type":"string","enum":["google","plausible"]}, "host":{"type":"string"}, "tagId":{"type":"string"}
    }});
    use crate::units::page_layout;
    let list = json!({"type":"array","items":{"type":"string"}});
    let positions = json!({"type":"object","propertyNames":{"enum":page_layout::REGIONS},"additionalProperties":list});
    let page = json!({"type":"object","properties":{"positions":positions,"exclude":list}});
    let group = json!({"type":"object","properties":{
        "priority":{"type":"integer"}, "gap":{"type":"string"},
        "direction":{"enum":["row","column","row-reverse","column-reverse"]},
        "wrap":{"enum":["nowrap","wrap","wrap-reverse"]}
    }});
    root["properties"]["layout"] = json!({"type":"object","properties":{
        "groups":{"type":"object","additionalProperties":group},
        "byPageType":{"type":"object","propertyNames":{"enum":page_layout::PAGE_TYPES},"additionalProperties":page}
    }});
    let plugin = json!({"oneOf":[{"type":"boolean"}, {"type":"object","properties":{
        "enabled":{"type":"boolean"}, "order":{"type":"number"},
        "layout":{"type":"object","properties":{
            "priority":{"type":"integer"}, "position":{"type":"string","enum":page_layout::REGIONS},
            "group":{"type":["string","null"]}, "groupOptions":{"type":"object"},
            "display":{"type":"string"}, "condition":{"type":"string"}
        }}, "options":{"type":"object"}
    }}]});
    let mut names = json!({});
    let registry = plugin_reference(true)?;
    for name in registry
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .chain(OPTIONAL_PLUGINS.iter().copied())
    {
        let mut rule = plugin.clone();
        let object = &mut rule["oneOf"][1];
        let mut options = json!({"type":"object","properties":{}});
        if let Some(value) = registry[name].get("options") {
            merge(&mut options, fields(value, true));
        }
        if let Some(value) = examples["plugins"].get(name) {
            merge(&mut options, fields(value, false));
        }
        match name {
            "fonts" => options["properties"] = font_options.clone(),
            "syntax-highlighting" => {
                options["properties"]["theme"]["type"] = json!(["string", "object"])
            }
            "short-permalinks" => {
                options["properties"]["property"]["type"] = json!(["string", "boolean"])
            }
            _ => {}
        }
        let props = &mut object["properties"];
        // A plugin can use inline settings or an options mapping. Reserved
        // names like comments.options are only expressible inside the latter.
        for (key, field) in options["properties"].as_object().unwrap() {
            if props.get(key).is_none() {
                props[key] = field.clone();
            }
        }
        props["options"] = options;
        if let Some(layout) = registry[name].get("layout") {
            merge(&mut props["layout"], fields(layout, true));
            props["layout"]["properties"]["priority"]["type"] = json!("integer");
        }
        if page_layout::defaults(name).0.is_empty() {
            props["layout"] = json!({"type":"object","maxProperties":0});
        }
        if let Some(value) = defaults["plugins"].get(name) {
            rule["default"] = value.clone();
        }
        names[name] = rule;
    }
    root["$defs"] = json!({"plugin":plugin});
    root["properties"]["plugins"] = json!({
        "type":"object","properties":names,
        "patternProperties":{"^\\./plugins/[a-zA-Z0-9_-]+$":{"$ref":"#/$defs/plugin"}},
        "additionalProperties":false
    });
    Ok(root)
}

// Check only the starter fields. The pipeline validates plugin options and
// local manifests, including fields outside this editor schema.
fn check_fields(path: &str, actual: &Value, rule: &Value) -> io::Result<()> {
    let expected = &rule["type"];
    let valid = match expected.as_array() {
        Some(types) => types.iter().any(|t| t == kind(actual)),
        None => expected == kind(actual),
    };
    if !valid {
        return Err(io::Error::other(format!(
            "Invalid type for {path}, expected {expected}"
        )));
    }
    if let Some(choices) = rule["enum"].as_array()
        && !choices.contains(actual)
    {
        return Err(io::Error::other(format!(
            "Invalid {path}, expected one of {}",
            rule["enum"]
        )));
    }
    if let Some(map) = rule["properties"].as_object() {
        for (name, field) in map {
            if let Some(value) = actual.get(name) {
                check_fields(&format!("{path}.{name}"), value, field)?;
            }
        }
    }
    if let Some(item) = rule.get("items")
        && let Some(values) = actual.as_array()
    {
        for (index, value) in values.iter().enumerate() {
            check_fields(&format!("{path}[{index}]"), value, item)?;
        }
    }
    Ok(())
}

fn validate(path: &Path) -> io::Result<()> {
    let raw = std::fs::read(path)?;
    let parsed = parse_config(&raw)?;
    let schema = schema()?;
    let fields = &schema["properties"];
    check_fields(
        "configuration",
        &parsed["configuration"],
        &fields["configuration"],
    )?;
    // Validate before filtering disabled plugins so a later switch cannot
    // silently activate an incorrectly typed setting.
    let plugins = &fields["plugins"]["properties"];
    for entry in parsed["plugins"].as_array().into_iter().flatten() {
        let Some(name) = entry["source"]
            .as_str()
            .and_then(|s| s.strip_prefix("@quartz-community/"))
        else {
            continue;
        };
        let Some(rule) = plugins.get(name) else {
            continue;
        };
        if let Some(options) = entry.get("options").filter(|v| !v.is_null()) {
            let option_rule = &rule["oneOf"][1]["properties"]["options"];
            check_fields(&format!("plugins.{name}"), options, option_rule)?;
        }
    }
    let cfg = PipelineConfig::from_parsed(parsed, &raw, path, None, None, None, None)?;
    let warnings = validate_config_warnings(&cfg.raw_config, path.parent());
    if !warnings.is_empty() {
        return Err(io::Error::other(warnings.join("\n")));
    }
    Ok(())
}

pub(super) fn project_command(name: &'static str, help: &'static str) -> Command {
    Command::new(name).about(help).arg(
        Arg::new("config")
            .short('c')
            .long("config")
            .value_name("FILE")
            .value_hint(ValueHint::FilePath)
            .default_value(super::CONFIG_NAMES[0]),
    )
}

pub(super) fn run(cwd: &Path, m: &ArgMatches) -> io::Result<()> {
    match m.subcommand() {
        Some(("defaults", _)) => print!("{}", custom::format_template(&custom::starter()?, true)?),
        Some(("schema", _)) => println!("{}", serde_json::to_string_pretty(&schema()?)?),
        Some((action @ ("show" | "migrate"), sub)) => {
            let path = absolutize(cwd, sub.get_one::<String>("config").unwrap());
            let result = report::inspect(&path, action == "migrate")
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            print!(
                "{}",
                serde_yaml::to_string(&result).map_err(io::Error::other)?
            );
        }
        Some(("validate", sub)) => {
            let path = absolutize(cwd, sub.get_one::<String>("config").unwrap());
            validate(&path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            println!("Configuration valid: {}", path.display());
        }
        _ => unreachable!("clap requires a config subcommand"),
    }
    Ok(())
}
