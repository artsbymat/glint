use super::HookPage;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn run(
    module: &Path,
    hook: &str,
    page: &HookPage<'_>,
    options: &Value,
    input: Value,
) -> io::Result<Value> {
    let request = serde_json::to_vec(&json!({
        "hook": hook, "page": page, "options": options, "input": input,
    }))?;
    let mut child = Command::new("node")
        .arg("--input-type=commonjs")
        .arg("-e")
        .arg(include_str!("../build_hooks.cjs"))
        .arg("--")
        .arg(module)
        .current_dir(module.parent().unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            io::Error::new(error.kind(), format!("could not start Node.js: {error}"))
        })?;
    // The runner reads the complete request before loading plugin code.
    let sent = child.stdin.take().unwrap().write_all(&request);
    let response = child.wait_with_output()?;
    if !response.status.success() {
        return Err(io::Error::other(format!(
            "Node.js exited with {}: {}",
            response.status,
            String::from_utf8_lossy(&response.stderr).trim(),
        )));
    }
    sent?;
    let output = serde_json::from_slice(&response.stdout).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid hook JSON: {error}"),
        )
    })?;
    Ok(output)
}
