pub mod cname;
pub mod discovery;
use build_plan_rs::port::resolve_path;
use clap::ArgMatches;
use std::{env, fs, io, path::Path, process::ExitCode};

fn resolve(root: &Path, name: &str) -> io::Result<String> {
    resolve_path(
        root.to_str().ok_or(io::ErrorKind::InvalidInput)?.into(),
        name.into(),
    )
    .map_err(io::Error::other)
}
fn count_files(dir: &Path) -> io::Result<usize> {
    let mut total = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            total += count_files(&entry.path())?;
        } else if kind.is_file() {
            total += 1;
        }
    }
    Ok(total)
}
fn build(stage: &str, matches: &ArgMatches) -> io::Result<ExitCode> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let fixture = repo.join("fixtures/site");
    let input = resolve(&fixture, "content")?;
    let output = resolve(
        &env::current_dir()?,
        matches.get_one::<String>("output").unwrap(),
    )?;
    if env::var_os("QUARTZ_NATIVE_BUILD").is_none_or(|v| v != "0") {
        let input = Path::new(&input);
        let output = Path::new(&output);
        let emit = |out: &Path, script: Option<String>| {
            let stats = super::pipeline_emit::build_site_end_to_end(&repo, input, out, script)?;
            println!("Parsed {} Markdown", stats.parsed_markdown);
            println!("Filtered out {} files", stats.filtered_out);
            println!("Emitted {} files", count_files(out)?);
            Ok(())
        };
        if matches.get_flag("serve") || matches.get_flag("watch") {
            super::serve::run(matches, &fixture, input, output, emit)?;
        } else {
            emit(output, None)?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    if env::args_os().len() > 2 {
        return Ok(crate::original::run(
            &env::args_os().skip(1).collect::<Vec<_>>(),
        ));
    }
    let raw = fs::read_to_string(resolve(&fixture, "quartz.config.yaml")?)?;
    let mut config = super::pipeline::parse_config(raw.as_bytes())?;
    // Keep YAML order across categories. Per-category manifest defaults are
    // resolved by the same port when Quartz has loaded each manifest.
    let entries = config["plugins"]
        .as_array_mut()
        .ok_or(io::ErrorKind::InvalidData)?;
    let rows: Vec<_> = entries
        .iter()
        .map(|entry| serde_json::json!({"entry":entry}))
        .collect();
    let plan =
        metadata_rs::port::plan_plugins(serde_json::to_string(&rows)?).map_err(io::Error::other)?;
    #[derive(serde::Deserialize)]
    struct Active {
        index: usize,
    }
    let active: Vec<Active> = serde_json::from_str(&plan)?;
    let mut enabled = vec![false; entries.len()];
    for item in active {
        enabled[item.index] = true;
    }
    let mut selected = enabled.into_iter();
    entries.retain(|_| selected.next().unwrap_or(false));
    let host = cname::take_emitter(&mut config)?;
    let private = repo.join("rust/.parity");
    fs::create_dir_all(&private)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700))?;
    }
    let manifest = discovery::discover(Path::new(&input), &config)?;
    fs::write(
        private.join("content-files.json"),
        serde_json::to_vec(&manifest)?,
    )?;
    fs::write(
        private.join("build-config.json"),
        serde_json::to_vec(&config)?,
    )?;
    let result = crate::original::run(&[
        "build".into(),
        stage.into(),
        input.into(),
        output.clone().into(),
    ]);
    if result != ExitCode::SUCCESS {
        return Ok(result);
    }
    if let Some(host) = host {
        cname::write(&output, &host)?;
    }
    println!("Emitted {} files", count_files(Path::new(&output))?);
    Ok(result)
}
pub fn run(_command: &str, matches: &ArgMatches, stage: &str) -> ExitCode {
    if env::var_os("RUST_ANYTHING_UNIT_METADATA").is_some_and(|v| v == "original")
        || env::var_os("RUST_ANYTHING_UNIT_PATHS").is_some_and(|v| v == "original")
        || env::var_os("RUST_ANYTHING_UNIT_BUILD_PLAN").is_some_and(|v| v == "original")
        || env::var_os("RUST_ANYTHING_UNIT_CNAME").is_some_and(|v| v == "original")
    {
        return crate::original::run(&env::args_os().skip(1).collect::<Vec<_>>());
    }
    build(stage, matches).unwrap_or_else(|e| {
        eprintln!("Fixture build failed ({:?})", e.kind());
        ExitCode::FAILURE
    })
}
