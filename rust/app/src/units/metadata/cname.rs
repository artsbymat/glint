#[cfg(test)]
use serde_json::Value;
use std::{fs, io, path::Path};

#[cfg(test)]
fn take_emitter(config: &mut Value) -> io::Result<Option<String>> {
    let Some(base) = config["configuration"]["baseUrl"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
    else {
        return Ok(None);
    };
    let plugins = config["plugins"]
        .as_array_mut()
        .ok_or(io::ErrorKind::InvalidData)?;
    let Some(index) = plugins
        .iter()
        .position(|p| p["source"] == "@quartz-community/cname" && p["enabled"] == true)
    else {
        return Ok(None);
    };
    let host = cname_rs::port::extract_domain_from_base_url(base).map_err(io::Error::other)?;
    plugins.remove(index);
    Ok(Some(host))
}

pub fn write(output: &str, host: &str) -> io::Result<()> {
    let output = Path::new(output);
    fs::create_dir_all(output)?;
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join("CNAME"))
        .and_then(|mut file| std::io::Write::write_all(&mut file, host.as_bytes()))
}

#[test]
fn emits_exact_bytes_only_for_active_plugin() {
    let mut config = serde_json::json!({"configuration":{"baseUrl":"Example.ORG:443/docs"},"plugins":[{"source":"@quartz-community/cname","enabled":false}]});
    assert_eq!(take_emitter(&mut config).unwrap(), None);
    config["plugins"][0]["enabled"] = true.into();
    let host = take_emitter(&mut config).unwrap().unwrap();
    assert!(config["plugins"].as_array().unwrap().is_empty());
    let dir = std::env::temp_dir().join(format!("quartz-cname-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    // Canonical Windows paths use the `\\?\` prefix, which rejects `/` separators.
    let dir = dir.canonicalize().unwrap();
    write(dir.to_str().unwrap(), &host).unwrap();
    assert_eq!(fs::read(dir.join("CNAME")).unwrap(), b"example.org");
    fs::remove_file(dir.join("CNAME")).unwrap();
    fs::remove_dir(dir).unwrap();
}
