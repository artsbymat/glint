//! Editor hints and type checks for fields in the starter configuration.
use super::{PipelineConfig, absolutize, custom};
use crate::units::pipeline::validate_config_warnings;
use clap::ArgMatches;
use serde_json::{Value, json};
use std::{io, path::Path};

fn starter() -> io::Result<Value> {
    serde_yaml::from_str(&custom::defaults()?).map_err(io::Error::other)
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

fn fields(value: &Value) -> Value {
    if let Some(map) = value.as_object() {
        let properties: serde_json::Map<_, _> = map
            .iter()
            .map(|(name, value)| (name.clone(), fields(value)))
            .collect();
        json!({"type":"object", "properties": properties})
    } else {
        json!({"type":kind(value), "default":value})
    }
}

fn schema() -> io::Result<Value> {
    let defaults = starter()?;
    let mut root = fields(&defaults);
    root["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
    root["title"] = json!("Glint project");
    root["required"] = json!(["configuration"]);
    let settings = &mut root["properties"]["configuration"]["properties"];
    settings["ignorePatterns"]["items"] = json!({"type":"string"});
    for role in ["header", "body", "code"] {
        let font = &mut settings["theme"]["properties"]["typography"]["properties"][role];
        font["type"] = json!(["string", "object"]);
        font["properties"] = json!({"name":{"type":"string"}});
    }
    settings["analytics"] = json!({"type":["object","boolean"], "properties":{
        "provider":{"type":"string","enum":["google","plausible"]}, "host":{"type":"string"}, "tagId":{"type":"string"}
    }});
    let plugin = json!({"oneOf":[{"type":"boolean"}, {"type":"object","properties":{
        "enabled":{"type":"boolean"}, "order":{"type":"number"},
        "layout":{"type":"object"}, "options":{"type":"object"}
    }}]});
    let mut names = json!({});
    for (name, value) in defaults["plugins"].as_object().unwrap() {
        names[name] = json!({"$ref":"#/$defs/plugin","default":value});
    }
    root["$defs"] = json!({"plugin":plugin});
    root["properties"]["plugins"] = json!({"oneOf":[
        {"type":"object","properties":names,"additionalProperties":{"$ref":"#/$defs/plugin"}},
        {"type":"array","deprecated":true}
    ]});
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
    let cfg = PipelineConfig::load_from(path, None, None)?;
    check_fields(
        "configuration",
        &cfg.raw_config["configuration"],
        &schema()?["properties"]["configuration"],
    )?;
    let warnings = validate_config_warnings(&cfg.raw_config, path.parent());
    if !warnings.is_empty() {
        return Err(io::Error::other(warnings.join("\n")));
    }
    Ok(())
}

pub(super) fn run(cwd: &Path, m: &ArgMatches) -> io::Result<()> {
    match m.subcommand() {
        Some(("defaults", _)) => print!("{}", custom::defaults()?),
        Some(("schema", _)) => println!("{}", serde_json::to_string_pretty(&schema()?)?),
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
