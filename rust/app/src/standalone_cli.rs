use crate::units::{
    embedded,
    pipeline::PipelineConfig,
    pipeline_emit::{OgCache, Preview, ProjectSpec, build_with_phases},
    serve,
};
use clap::{Arg, ArgAction, ArgMatches, Command, ValueHint, value_parser};
use clap_complete::{Generator, Shell};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod custom;
pub fn command() -> Command {
    let cli = Command::new("glint")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Glint static site generator in Rust")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(
            Command::new("completion")
                .about("Print a shell completion script")
                .arg(
                    Arg::new("shell")
                        .value_name("SHELL")
                        .value_parser(value_parser!(Shell))
                        .required(true)
                        .help("Shell to generate the script for"),
                ),
        )
        .subcommand(
            Command::new("build")
                .about("Build a Glint site into static HTML files")
                .arg(
                    Arg::new("jobs")
                        .short('j')
                        .long("jobs")
                        .value_name("N")
                        .value_parser(value_parser!(std::num::NonZeroUsize))
                        .help("Parallel build workers (default: available CPUs, up to 4)"),
                )
                .arg(
                    Arg::new("no-og")
                        .long("no-og")
                        .action(ArgAction::SetTrue)
                        .help("Skip Open Graph image generation"),
                )
                .arg(
                    Arg::new("directory")
                        .short('d')
                        .long("directory")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .help("Directory to look for content files (default: content)"),
                )
                .arg(
                    Arg::new("config")
                        .short('c')
                        .long("config")
                        .value_name("FILE")
                        .value_hint(ValueHint::FilePath)
                        .help("Config path (default: glint.config.yaml, with legacy filename fallback)"),
                )
                .arg(
                    Arg::new("output")
                        .short('o')
                        .long("output")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .default_value("public")
                        .help("Output folder for generated site"),
                )
                .arg(
                    Arg::new("cache-dir")
                        .long("cache-dir")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .value_parser(clap::builder::NonEmptyStringValueParser::new())
                        .conflicts_with_all(["watch", "serve"])
                        .help("Restore and save an incremental build cache"),
                )
                .arg(
                    Arg::new("overrides")
                        .long("overrides")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .help("Optional overrides directory (styles/ and static/)"),
                )
                .arg(
                    Arg::new("static")
                        .long("static")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .help("Optional static assets directory (overrides embedded assets)"),
                )
                .arg(
                    Arg::new("assets-pack")
                        .long("assets-pack")
                        .value_name("DIR")
                        .value_hint(ValueHint::DirPath)
                        .help("Optional local assets-pack directory (overrides embedded pack)"),
                )
                .arg(
                    Arg::new("base-url")
                        .long("base-url")
                        .value_name("URL")
                        .help("Override the public site URL (or set GLINT_BASE_URL)"),
                )
                .arg(
                    Arg::new("serve")
                        .long("serve")
                        .action(ArgAction::SetTrue)
                        .help("Run a local HTTP server with live reload"),
                )
                .arg(
                    Arg::new("watch")
                        .long("watch")
                        .action(ArgAction::SetTrue)
                        .help("Watch for changes and rebuild automatically"),
                )
                .arg(
                    Arg::new("port")
                        .long("port")
                        .value_parser(value_parser!(u16))
                        .default_value("8080")
                        .help("Port to serve HTTP on"),
                )
                .arg(
                    Arg::new("wsPort")
                        .long("wsPort")
                        .value_parser(value_parser!(u16))
                        .default_value("3001")
                        .help("Port for WebSocket live-reload notifications"),
                )
                .arg(
                    Arg::new("baseDir")
                        .long("baseDir")
                        .default_value("")
                        .help("Base path prefix to serve the local server on"),
                )
                .arg(
                    Arg::new("remoteDevHost")
                        .long("remoteDevHost")
                        .default_value("")
                        .help("Hostname for WebSocket connections in remote previews"),
                )
                .arg(
                    Arg::new("verbose")
                        .short('v')
                        .long("verbose")
                        .action(ArgAction::SetTrue)
                        .help("Print extra diagnostic output"),
                )
                .arg(
                    Arg::new("check-links")
                        .long("check-links")
                        .action(ArgAction::SetTrue)
                        .help("Report broken internal wikilinks and embeds"),
                )
                .arg(
                    Arg::new("strict-links")
                        .long("strict-links")
                        .action(ArgAction::SetTrue)
                        .help("Fail the build when broken internal links are found"),
                ),
        )
        .subcommand(
            Command::new("create")
                .arg(
                    Arg::new("no-interactive")
                        .long("no-interactive")
                        .action(ArgAction::SetTrue)
                        .help("Use defaults without prompting"),
                )
                .about("Initialize a new Glint project in the current directory")
                .arg(
                    Arg::new("directory")
                        .short('d')
                        .long("directory")
                        .value_hint(ValueHint::DirPath)
                        .default_value("content")
                        .help("Content directory to initialize"),
                )
                .arg(
                    Arg::new("config")
                        .short('c')
                        .long("config")
                        .value_hint(ValueHint::FilePath)
                        .default_value(CONFIG_NAMES[0])
                        .help("Config file path to create"),
                )
                .arg(
                    Arg::new("title")
                        .long("title")
                        .value_name("TITLE")
                        .help("Site pageTitle"),
                )
                .arg(
                    Arg::new("baseUrl")
                        .long("baseUrl")
                        .value_name("URL")
                        .help("Site baseUrl"),
                )
                .arg(
                    Arg::new("force")
                        .long("force")
                        .action(ArgAction::SetTrue)
                        .help("Overwrite an existing config file"),
                )
                .arg(
                    Arg::new("with-assets-pack")
                        .long("with-assets-pack")
                        .action(ArgAction::SetTrue)
                        .help("Export embedded assets-pack into ./assets-pack for diagnostics"),
                ),
        )
        .subcommand(
            Command::new("info")
                .about("Print Glint version, environment, and active plugins")
                .arg(
                    Arg::new("config")
                        .short('c')
                        .long("config")
                        .value_name("FILE")
                        .value_hint(ValueHint::FilePath)
                        .help("Config path (default: glint.config.yaml, with legacy filename fallback)"),
                )
                .arg(
                    Arg::new("json")
                        .long("json")
                        .action(ArgAction::SetTrue)
                        .help("Print JSON instead of text"),
                ),
        );
    custom::commands(cli)
}

fn absolutize(cwd: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

const CONFIG_NAMES: [&str; 3] = [
    "glint.config.yaml",
    "quartz.config.yaml",
    "quartz.config.default.yaml",
];

fn find_config(root: &Path) -> Option<PathBuf> {
    CONFIG_NAMES
        .iter()
        .map(|name| root.join(name))
        .find(|p| p.is_file())
}

fn resolve_build_spec(cwd: &Path, m: &ArgMatches) -> io::Result<ProjectSpec> {
    let explicit_dir = m.get_one::<String>("directory");
    let explicit_cfg = m.get_one::<String>("config");
    let config_path = match explicit_cfg {
        Some(c) => absolutize(cwd, c),
        None => find_config(cwd).unwrap_or_else(|| cwd.join(CONFIG_NAMES[0])),
    };
    if !config_path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Config file not found: {}", config_path.display()),
        ));
    }

    let project_root = config_path.parent().unwrap_or(cwd);
    let content_dir = match explicit_dir {
        Some(d) => absolutize(cwd, d),
        None => cwd.join("content"),
    };
    if !content_dir.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Content directory not found: {}", content_dir.display()),
        ));
    }

    let overrides_dir = match m.get_one::<String>("overrides") {
        Some(o) => Some(absolutize(cwd, o)),
        None => {
            let ovr = project_root.join("overrides");
            let qtz = project_root.join("quartz");
            if ovr.is_dir() {
                Some(ovr)
            } else if qtz.join("styles").is_dir() || qtz.join("static").is_dir() {
                Some(qtz)
            } else {
                (m.get_flag("serve") || m.get_flag("watch")).then_some(ovr)
            }
        }
    };

    let pack_dir = match m.get_one::<String>("assets-pack") {
        Some(p) => {
            let resolved = absolutize(cwd, p);
            if !resolved.join("manifest.json").is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "Assets pack manifest.json not found in: {}",
                        resolved.display()
                    ),
                ));
            }
            Some(resolved)
        }
        None => {
            let local = project_root.join("assets-pack");
            local.join("manifest.json").is_file().then_some(local)
        }
    };

    let static_dir = match m.get_one::<String>("static") {
        Some(p) => {
            let resolved = absolutize(cwd, p);
            if !resolved.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("Static assets directory not found: {}", resolved.display()),
                ));
            }
            Some(resolved)
        }
        None => None,
    };
    let icon_path = static_dir
        .as_ref()
        .map(|dir| dir.join("icon.png"))
        .filter(|path| path.is_file());

    let base_url_override = match m.get_one::<String>("base-url") {
        Some(value) => Some((value.clone(), "--base-url")),
        None => match std::env::var("GLINT_BASE_URL") {
            Ok(value) => Some((value, "GLINT_BASE_URL")),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "GLINT_BASE_URL must be valid Unicode",
                ));
            }
        },
    };
    let preview_base_path = m
        .get_flag("serve")
        .then(|| serve::preview_base_path(m))
        .transpose()?;

    Ok(ProjectSpec {
        base_url_override,
        preview_base_path,
        jobs: m.get_one::<std::num::NonZeroUsize>("jobs").map(|n| n.get()),
        no_og: m.get_flag("no-og"),
        check_links: m.get_flag("check-links") || m.get_flag("strict-links"),
        fixed_now_ms: None,
        config_path,
        content_dir,
        overrides_dir,
        pack_dir,
        static_dir,
        icon_path,
        pele_dir: None,
        repo_root: None,
    })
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

pub fn run_build(cwd: &Path, m: &ArgMatches) -> io::Result<()> {
    let spec = resolve_build_spec(cwd, m)?;
    let output = absolutize(cwd, m.get_one::<String>("output").unwrap());
    let verbose = m.get_flag("verbose");
    let strict_links = m.get_flag("strict-links");
    let watching = m.get_flag("serve") || m.get_flag("watch");
    if let Ok(cfg) = PipelineConfig::load_from(&spec.config_path, None, None) {
        for warning in crate::units::pipeline::validate_config_warnings(
            &cfg.raw_config,
            spec.config_path.parent(),
        ) {
            eprintln!("Warning: {warning}");
        }
    }
    let report = |out: &Path, stats: &crate::units::pipeline_emit::BuildStats, count: usize| {
        println!("Parsed {} Markdown", stats.parsed_markdown);
        println!("Filtered out {} files", stats.filtered_out);
        println!("Emitted {count} files");
        if spec.check_links {
            if stats.broken_links.is_empty() {
                eprintln!("Broken links: 0");
            } else {
                eprintln!("Broken links ({}):", stats.broken_links.len());
                for item in &stats.broken_links {
                    match &item.reason {
                        Some(reason) => {
                            eprintln!("  {} -> {} ({reason})", item.source_slug, item.target_slug)
                        }
                        None => eprintln!("  {} -> {}", item.source_slug, item.target_slug),
                    }
                }
                if strict_links {
                    return Err(io::Error::other(format!(
                        "Found {} broken internal link(s)",
                        stats.broken_links.len()
                    )));
                }
            }
        }
        if verbose {
            println!("Config: {}", spec.config_path.display());
            println!("Input: {}", spec.content_dir.display());
            println!("Output: {}", out.display());
            if let Some(pack) = &spec.pack_dir {
                println!("Assets pack: {}", pack.display());
            }
        }
        Ok(())
    };
    if let Some(path) = m.get_one::<String>("cache-dir") {
        let path = absolutize(cwd, path);
        return crate::progress::timed(false, || {
            crate::units::pipeline_emit::cache::run(&spec, &output, &path, report)
        });
    }
    let mut cache = (!spec.no_og).then(|| OgCache::new(&output));
    let mut session = watching.then(|| Preview::new(&output));
    let mut emit = |out: &Path, reload_script: Option<String>, changes: serve::ChangedPaths| {
        if let Some(state) = session.as_mut() {
            state.begin(changes);
        }
        let stats = crate::progress::phases(|phase| {
            let incremental = session.as_ref().is_some_and(|s| s.resources.is_some());
            let result = build_with_phases(
                &spec,
                out,
                reload_script.clone(),
                phase,
                cache.as_mut(),
                session.as_mut(),
            );
            if incremental && result.is_err() {
                // The published article may have disappeared or changed outside the watcher.
                session = Some(Preview::new(&output));
                cache = Some(OgCache::new(&output));
                build_with_phases(
                    &spec,
                    out,
                    reload_script,
                    phase,
                    cache.as_mut(),
                    session.as_mut(),
                )
            } else {
                result
            }
        })?;
        let keep = session
            .as_mut()
            .map(|s| std::mem::take(&mut s.keep))
            .unwrap_or_default();
        report(out, &stats, count_files(out)? + keep.len())?;
        Ok(keep)
    };
    if watching {
        serve::run_incremental(
            m,
            &spec.config_path,
            spec.overrides_dir.as_deref(),
            &spec.content_dir,
            &output,
            emit,
        )
    } else {
        crate::progress::timed(false, || {
            emit(&output, None, Default::default()).map(|_| ())
        })
    }
}

fn write_if_absent(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)
}

pub fn run_create(cwd: &Path, m: &ArgMatches) -> io::Result<()> {
    let content_dir = absolutize(cwd, m.get_one::<String>("directory").unwrap());
    let config_path = absolutize(cwd, m.get_one::<String>("config").unwrap());
    let force = m.get_flag("force");

    if config_path.exists() && !force {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "Config file already exists at {} (pass --force to overwrite)",
                config_path.display()
            ),
        ));
    }

    let interactive = !m.get_flag("no-interactive");
    let content = if interactive {
        custom::content_choice(cwd, &content_dir)?
    } else {
        custom::ContentInit::Empty
    };
    let project_root = config_path.parent().unwrap_or(cwd);
    let config_text = custom::template(m, project_root, interactive)?;
    content.initialize(&content_dir)?;
    fs::write(&config_path, config_text)?;

    write_if_absent(
        &project_root.join(".gitignore"),
        b"public/\n.quartz-preview-*/\n.quartz/\n",
    )?;

    let mut exported_pack: Option<PathBuf> = None;
    if m.get_flag("with-assets-pack") {
        let pack_root = project_root.join("assets-pack");
        for (rel, bytes) in embedded::PACKED_ASSETS {
            let dst = pack_root.join(rel);
            if force {
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(dst, bytes)?;
            } else {
                write_if_absent(&dst, bytes)?;
            }
        }
        exported_pack = Some(pack_root);
    }

    println!("Initialized Glint project in {}", project_root.display());
    println!("  Config:    {}", config_path.display());
    println!("  Content:   {}", content_dir.display());
    println!("Preview with glint build --serve");
    if let Some(pack) = exported_pack {
        println!("  Assets:    {}", pack.display());
    }
    Ok(())
}

pub fn run_info(cwd: &Path, m: &ArgMatches) -> io::Result<()> {
    let cfg_path = match m.get_one::<String>("config") {
        Some(c) => Some(absolutize(cwd, c)),
        None => find_config(cwd),
    };
    let (active_plugins, warnings): (Vec<String>, Vec<String>) = match &cfg_path {
        Some(p) => {
            let cfg = PipelineConfig::load_from(p, None, None)?;
            let plugins = cfg.raw_config["plugins"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| p["source"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let warnings =
                crate::units::pipeline::validate_config_warnings(&cfg.raw_config, p.parent());
            (plugins, warnings)
        }
        None => (Vec::new(), Vec::new()),
    };

    if m.get_flag("json") {
        let out = serde_json::json!({
            "name": "glint",
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "runtime": "pure-rust",
            "nodeRequired": false,
            "configPath": cfg_path.as_ref().map(|p| p.display().to_string()),
            "activePlugins": active_plugins,
            "warnings": warnings,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!(
            "glint v{} ({}/{}, pure-rust, zero Node.js)",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        if let Some(p) = &cfg_path {
            println!("Config: {}", p.display());
            println!("Active plugins ({}):", active_plugins.len());
            for name in &active_plugins {
                println!("  - {name}");
            }
            if !warnings.is_empty() {
                println!("Warnings ({}):", warnings.len());
                for warning in &warnings {
                    println!("  ! {warning}");
                }
            }
        } else {
            println!("Config: none found in current directory");
        }
    }
    Ok(())
}

fn run_completion(matches: &ArgMatches) -> io::Result<()> {
    let shell = matches
        .get_one::<Shell>("shell")
        .expect("Clap requires a shell");
    let mut cli = command().bin_name("glint");
    cli.build();
    shell.try_generate(&cli, &mut io::stdout().lock())
}

pub fn execute<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    let matches = match command().try_get_matches_from(args) {
        Ok(m) => m,
        Err(e) => {
            let is_clean = matches!(
                e.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            let _ = e.print();
            return if is_clean {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    let Ok(cwd) = std::env::current_dir() else {
        eprintln!("Failed to resolve current working directory");
        return ExitCode::FAILURE;
    };
    let res = match matches.subcommand() {
        Some(("build", sub)) => run_build(&cwd, sub),
        Some(("create", sub)) => run_create(&cwd, sub),
        Some(("component" | "plugin", sub)) => custom::run(&cwd, sub),
        Some(("info", sub)) => run_info(&cwd, sub),
        Some(("completion", sub)) => run_completion(sub),
        _ => Ok(()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("glint error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_positive_jobs_only() {
        for flag in ["-j", "--jobs"] {
            let args = command()
                .try_get_matches_from(["glint", "build", flag, "4"])
                .unwrap();
            let build = args.subcommand_matches("build").unwrap();
            assert_eq!(
                build
                    .get_one::<std::num::NonZeroUsize>("jobs")
                    .unwrap()
                    .get(),
                4
            );
            for value in ["0", "-1", "abc"] {
                assert!(
                    command()
                        .try_get_matches_from(["glint", "build", flag, value])
                        .is_err()
                );
            }
        }
    }

    #[test]
    fn parses_essential_subcommands_and_flags() {
        let b = command()
            .try_get_matches_from([
                "glint",
                "build",
                "-d",
                "notes",
                "-c",
                "site.yaml",
                "-o",
                "dist",
                "--serve",
                "--port",
                "9000",
                "--wsPort",
                "3100",
                "--baseDir",
                "/garden",
            ])
            .unwrap();
        let ("build", sub) = b.subcommand().unwrap() else {
            panic!("expected build");
        };
        assert_eq!(sub.get_one::<String>("directory").unwrap(), "notes");
        assert_eq!(sub.get_one::<String>("config").unwrap(), "site.yaml");
        assert_eq!(sub.get_one::<String>("output").unwrap(), "dist");
        assert!(sub.get_flag("serve"));
        assert_eq!(*sub.get_one::<u16>("port").unwrap(), 9000);

        let c = command()
            .try_get_matches_from([
                "glint",
                "create",
                "--title",
                "My Garden",
                "--force",
                "--with-assets-pack",
            ])
            .unwrap();
        let ("create", csub) = c.subcommand().unwrap() else {
            panic!("expected create");
        };
        assert_eq!(csub.get_one::<String>("title").unwrap(), "My Garden");
        assert!(csub.get_flag("force"));
        assert!(csub.get_flag("with-assets-pack"));
    }

    #[test]
    fn creates_and_builds_standalone_project_with_custom_scss_pure_rust() {
        let root = std::env::temp_dir().join(format!("glint-standalone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let cm = command()
            .try_get_matches_from([
                "glint",
                "create",
                "--no-interactive",
                "--title",
                "My Digital Garden",
            ])
            .unwrap();
        let ("create", csub) = cm.subcommand().unwrap() else {
            panic!("expected create");
        };
        run_create(&root, csub).unwrap();
        let brand = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/units/brand");
        let brand_icon = fs::read(brand.join("icon.png")).unwrap();
        assert!(root.join("glint.config.yaml").is_file());
        assert!(root.join("content/index.md").is_file());
        assert!(!root.join("assets").exists());
        fs::create_dir_all(root.join("assets/styles")).unwrap();
        assert!(!root.join("static").exists());
        assert!(!root.join("assets-pack").exists());
        let gi = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert!(gi.contains("public/") && gi.contains(".quartz-preview-*/"));

        let config: serde_json::Value =
            serde_yaml::from_str(&fs::read_to_string(root.join("glint.config.yaml")).unwrap())
                .unwrap();
        assert!(!embedded::DEFAULT_CONFIG_YAML.contains("@quartz-"));
        assert!(config["configuration"]["theme"]["colors"].is_null());
        assert_eq!(config["configuration"]["baseUrl"], "example.com");
        for removed in ["stacked-pages", "citations", "ox-hugo", "roam", "core"] {
            assert!(config["plugins"].get(removed).is_none());
        }
        assert!(root.join("themes/default/theme.yaml").is_file());
        assert_eq!(config["layout"]["groups"]["toolbar"]["priority"], 25);
        assert_eq!(config["plugins"]["tag-list"], false);
        assert_eq!(config["plugins"]["recent-notes"], false);
        fs::write(
            root.join("content/example.md"),
            "---\ntitle: Example\npublish: true\ntags: [rust]\n---\nDemo",
        )
        .unwrap();
        // Add custom SCSS override using variables, nesting, and & without Node.
        fs::write(
            root.join("assets/styles/custom.scss"),
            "@use \"./variables.scss\" as *;\n$brand: #123456;\narticle { & .custom-badge { color: $brand; font-weight: $boldWeight; } }\n",
        )
        .unwrap();

        let bm = command()
            .try_get_matches_from(["glint", "build", "-o", "out"])
            .unwrap();
        let ("build", bsub) = bm.subcommand().unwrap() else {
            panic!("expected build");
        };
        run_build(&root, bsub).unwrap();

        let im = command()
            .try_get_matches_from(["glint", "info", "--json"])
            .unwrap();
        let ("info", isub) = im.subcommand().unwrap() else {
            panic!("expected info");
        };
        run_info(&root, isub).unwrap();

        assert!(root.join("out/index.html").is_file());
        assert!(root.join("out/404.html").is_file());
        assert!(root.join("out/favicon.ico").is_file());
        assert!(root.join("out/static/contentIndex.json").is_file());
        assert_eq!(
            fs::read(root.join("out/static/icon.png")).unwrap(),
            brand_icon
        );
        assert_eq!(
            fs::read(root.join("out/static/og-image.png")).unwrap(),
            fs::read(brand.join("og-image.png")).unwrap()
        );
        assert_eq!(
            fs::read(root.join("out/static/glint.svg")).unwrap(),
            fs::read(brand.join("glint.svg")).unwrap()
        );

        let index_html = fs::read_to_string(root.join("out/index.html")).unwrap();
        assert!(index_html.contains("Welcome to Glint"));
        assert!(index_html.contains(r#"<meta name="generator" content="Glint"/>"#));
        assert!(index_html.contains("My Digital Garden"));
        let article = fs::read_to_string(root.join("out/example.html")).unwrap();
        assert!(!article.contains(r#"data-quartz-plugin="tag-list""#));
        assert!(!index_html.contains(r#"data-quartz-plugin="tag-list""#));
        assert!(!article.contains("stacked-pages-container") && !article.contains("recent-ul"));

        // Verify custom SCSS was compiled in pure Rust and reflected in output CSS.
        let mut css_contents = String::new();
        for entry in fs::read_dir(root.join("out")).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().is_some_and(|e| e == "css")
                && p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("component-")
            {
                css_contents = fs::read_to_string(p).unwrap();
            }
        }
        assert!(
            css_contents.contains("article .custom-badge{color:#123456;font-weight:700}"),
            "compiled custom SCSS missing from component stylesheet: {}",
            &css_contents[css_contents.len().saturating_sub(200)..]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_with_local_assets_pack_flag_and_optional_plugin_assets() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("glint-pack-override-{stamp}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("content")).unwrap();
        fs::create_dir_all(root.join("custom-pack/optional")).unwrap();

        let pack_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets-pack");
        let manifest_text = fs::read_to_string(pack_src.join("manifest.json")).unwrap();
        let manifest_val: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
        fs::write(root.join("custom-pack/manifest.json"), &manifest_text).unwrap();
        for rel in manifest_val["files"]
            .as_object()
            .unwrap()
            .keys()
            .chain(manifest_val["optionalFiles"].as_object().unwrap().keys())
        {
            let dst = root.join("custom-pack").join(rel);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            fs::copy(pack_src.join(rel), dst).unwrap();
        }

        let mut cfg: serde_json::Value =
            serde_yaml::from_str(embedded::DEFAULT_CONFIG_YAML).unwrap();
        for plugin in cfg["plugins"].as_array_mut().unwrap() {
            match plugin["source"].as_str().unwrap() {
                "tag-list" => plugin["enabled"] = false.into(),
                "recent-notes" => {
                    plugin["enabled"] = true.into();
                    plugin["options"] = serde_json::json!({"title":"Latest","limit":1,"hideFolderPages":true,"hideTagPages":true,"showTags":false,"linkToMore":"archive"});
                }
                _ => {}
            }
        }
        fs::write(
            root.join("quartz.config.yaml"),
            serde_yaml::to_string(&cfg).unwrap(),
        )
        .unwrap();
        for (name, year) in [("first", 2024), ("last", 2025)] {
            fs::write(root.join(format!("content/{name}.md")),format!("---\ntitle: {name}\npublish: true\ntags: [test]\nmodified: {year}-02-03\n---\nDemo")).unwrap();
        }
        fs::write(
            root.join("content/index.md"),
            "---\ntitle: Pack Test\npublish: true\n---\nHello.\n",
        )
        .unwrap();

        let bm = command()
            .try_get_matches_from([
                "glint",
                "build",
                "--assets-pack",
                "custom-pack",
                "-o",
                "out",
            ])
            .unwrap();
        let ("build", bsub) = bm.subcommand().unwrap() else {
            panic!("expected build");
        };
        assert_eq!(
            bsub.get_one::<String>("assets-pack").unwrap(),
            "custom-pack"
        );
        run_build(&root, bsub).unwrap();

        let comp_css = fs::read_dir(root.join("out"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with("component-") && n.ends_with(".css"))
            })
            .expect("component CSS emitted");
        let css = fs::read_to_string(comp_css).unwrap();
        assert!(css.contains(".recent-notes"));
        assert!(!css.contains("stacked-pages-container"));
        let html = fs::read_to_string(root.join("out/index.html")).unwrap();
        let recent = html
            .split_once("<h3>Latest</h3>")
            .unwrap()
            .1
            .split_once("</ul>")
            .unwrap()
            .0;
        assert!(
            recent.contains(">last</a>")
                && !recent.contains(">first</a>")
                && !recent.contains("tag-link")
        );
        assert!(html.contains(r#"href="./archive""#));
        assert!(
            !fs::read_to_string(root.join("out/last.html"))
                .unwrap()
                .contains(r#"data-quartz-plugin="tag-list""#)
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_project_with_assets_pack_and_auto_detects_on_build() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("glint-create-pack-{stamp}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let cm = command()
            .try_get_matches_from(["glint", "create", "--no-interactive", "--with-assets-pack"])
            .unwrap();
        let ("create", csub) = cm.subcommand().unwrap() else {
            panic!("expected create");
        };
        run_create(&root, csub).unwrap();
        assert!(root.join("assets-pack/manifest.json").is_file());
        assert!(!root.join("assets").exists());
        fs::create_dir_all(root.join("assets/styles")).unwrap();
        assert!(!root.join("static").exists());

        // Existing custom override must survive `create --force` config reset.
        fs::write(
            root.join("assets/styles/custom.scss"),
            ".keep-me{margin:4px}",
        )
        .unwrap();
        let cm2 = command()
            .try_get_matches_from(["glint", "create", "--no-interactive", "--force"])
            .unwrap();
        let ("create", csub2) = cm2.subcommand().unwrap() else {
            panic!("expected create");
        };
        run_create(&root, csub2).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("assets/styles/custom.scss")).unwrap(),
            ".keep-me{margin:4px}"
        );

        let bm = command()
            .try_get_matches_from(["glint", "build", "-o", "out"])
            .unwrap();
        let ("build", bsub) = bm.subcommand().unwrap() else {
            panic!("expected build");
        };
        let spec = resolve_build_spec(&root, bsub).unwrap();
        assert_eq!(
            spec.pack_dir.as_deref(),
            Some(root.join("assets-pack").as_path())
        );
        assert!(spec.overrides_dir.is_none());
        run_build(&root, bsub).unwrap();
        assert!(root.join("out/index.html").is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn check_links_and_strict_links_report_broken_wikilinks() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("glint-check-links-{stamp}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("content")).unwrap();

        let cm = command()
            .try_get_matches_from(["glint", "create", "--no-interactive"])
            .unwrap();
        let ("create", csub) = cm.subcommand().unwrap() else {
            panic!("expected create");
        };
        run_create(&root, csub).unwrap();
        fs::write(
            root.join("content/index.md"),
            "---\ntitle: Home\npublish: true\n---\n[[Missing Note]], [[Draft Target]], and [[images/quartz-layout-desktop.png]].\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("content/images")).unwrap();
        fs::write(
            root.join("content/images/quartz-layout-desktop.png"),
            b"image",
        )
        .unwrap();
        fs::write(
            root.join("content/Draft Target.md"),
            "---\ntitle: Draft Target\npublish: true\ndraft: true\n---\nHidden.\n",
        )
        .unwrap();

        let bm_check = command()
            .try_get_matches_from(["glint", "build", "--check-links", "-o", "out"])
            .unwrap();
        let ("build", bsub_check) = bm_check.subcommand().unwrap() else {
            panic!("expected build");
        };
        let spec_check = resolve_build_spec(&root, bsub_check).unwrap();
        assert!(spec_check.check_links);
        let stats = crate::units::pipeline_emit::build_with_phases(
            &spec_check,
            &root.join("out"),
            None,
            &|_| {},
            None,
            None,
        )
        .unwrap();
        assert_eq!(stats.broken_links.len(), 2);
        assert!(
            stats
                .broken_links
                .iter()
                .any(|b| b.target_slug.eq_ignore_ascii_case("missing-note") && b.reason.is_none()),
            "broken_links={:?}",
            stats.broken_links
        );
        assert!(
            stats.broken_links.iter().any(|b| {
                b.target_slug == "draft-target" && b.reason.as_deref() == Some("RemoveDraft")
            }),
            "broken_links={:?}",
            stats.broken_links
        );

        let bm_strict = command()
            .try_get_matches_from(["glint", "build", "--strict-links", "-o", "out-strict"])
            .unwrap();
        let ("build", bsub_strict) = bm_strict.subcommand().unwrap() else {
            panic!("expected build");
        };
        let err = run_build(&root, bsub_strict).unwrap_err();
        assert!(err.to_string().contains("broken internal link"));

        let _ = fs::remove_dir_all(&root);
    }
}
