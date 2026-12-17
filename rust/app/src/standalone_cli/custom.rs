use super::*;
use crate::units::assets::local::PALETTES;
use crate::units::assets::local::{check_name, component_names, og_files, og_path, safe_dir};
use std::io::{IsTerminal, Write};

fn named(cmd: &'static str) -> Command {
    Command::new(cmd).arg(Arg::new("name").required(true))
}
pub(super) fn commands(cli: Command) -> Command {
    cli.subcommand(
        Command::new("component")
            .about("Manage editable components")
            .subcommand_required(true)
            .subcommand(Command::new("list"))
            .subcommand(
                named("eject")
                    .about("Export readable source without overwriting local changes")
                    .arg(
                        Arg::new("html")
                            .long("html")
                            .action(ArgAction::SetTrue)
                            .help("Export native OG HTML and CSS")
                            .conflicts_with_all(["style", "script"]),
                    )
                    .arg(Arg::new("script").long("script").action(ArgAction::SetTrue))
                    .arg(Arg::new("style").long("style").action(ArgAction::SetTrue)),
            )
            .subcommand(
                named("reset")
                    .about("Move local component files into .quartz/backups")
                    .arg(
                        Arg::new("yes")
                            .short('y')
                            .long("yes")
                            .action(ArgAction::SetTrue),
                    ),
            ),
    )
    .subcommand(
        Command::new("plugin")
            .about("Manage local browser plugins")
            .subcommand_required(true)
            .subcommand(named("create").about("Scaffold a local browser plugin")),
    )
}

fn prompt(msg: &str) -> io::Result<String> {
    eprint!("{msg} ");
    io::stderr().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(line.trim().into())
}
fn input(msg: &str, default: &str) -> io::Result<String> {
    let answer = prompt(&format!("{msg} [{default}]"))?;
    Ok(if answer.is_empty() {
        default.into()
    } else {
        answer
    })
}
fn choice(msg: &str, options: &[&str]) -> io::Result<usize> {
    loop {
        eprintln!("{msg}");
        for (i, s) in options.iter().enumerate() {
            eprintln!("  {}. {s}", i + 1);
        }
        if let Ok(n) = input("Choose", "1")?.parse::<usize>()
            && (1..=options.len()).contains(&n)
        {
            return Ok(n - 1);
        }
    }
}

pub(super) fn template(m: &ArgMatches, root: &Path) -> io::Result<String> {
    let mut cfg: serde_json::Value =
        serde_yaml::from_str(embedded::DEFAULT_CONFIG_YAML).map_err(io::Error::other)?;
    let base = root.join("themes");
    safe_dir(&base)?;
    let default = base.join("default");
    safe_dir(&default)?;
    write_if_absent(
        &default.join("theme.yaml"),
        embedded::DEFAULT_PALETTE.as_bytes(),
    )?;
    let mut title = m.get_one::<String>("title").cloned();
    if m.get_flag("interactive")
        || (io::stdin().is_terminal()
            && io::stderr().is_terminal()
            && !m.get_flag("no-interactive")
            && title.is_none()
            && !m.get_flag("force"))
    {
        if title.is_none() {
            title = Some(input("Site title", "Quartz 5")?);
        }
        let preset = choice(
            "Preset",
            &[
                "Digital Garden",
                "Documentation",
                "Personal Blog",
                "Minimal",
                "Blank",
            ],
        )?;
        let mut themes: Vec<_> = PALETTES.iter().map(|(id, _)| id.to_string()).collect();
        if root.join("themes").is_dir() {
            for entry in fs::read_dir(root.join("themes"))? {
                let e = entry?;
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type()?.is_dir()
                    && e.path().join("theme.yaml").is_file()
                    && check_name(&name).is_ok()
                    && !themes.contains(&name)
                {
                    themes.push(name);
                }
            }
            themes[PALETTES.len()..].sort();
        }
        let theme = choice(
            "Theme",
            &themes.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
        let explicit = choice(
            "Publishing",
            &["Only notes with publish: true", "All notes except drafts"],
        )? == 0;
        if theme > 0 {
            let selected = &themes[theme];
            if let Some((_, data)) = PALETTES.iter().find(|(id, _)| *id == selected) {
                let dir = base.join(selected);
                safe_dir(&dir)?;
                write_if_absent(&dir.join("theme.yaml"), data.as_bytes())?;
                write_if_absent(&dir.join("style.scss"), b"// Theme styles\n")?;
            }
            cfg["configuration"]["theme"]["name"] = selected.clone().into();
        }
        for entry in cfg["plugins"].as_array_mut().unwrap() {
            let name = entry["source"]
                .as_str()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap();
            let enabled = match (preset, name) {
                (_, "explicit-publish") => explicit,
                (1, "graph" | "backlinks" | "note-properties") => false,
                (2, "recent-notes") => true,
                (2, "explorer" | "graph") => false,
                (
                    3 | 4,
                    "graph" | "explorer" | "backlinks" | "comments" | "reader-mode"
                    | "table-of-contents" | "note-properties" | "breadcrumbs",
                ) => false,
                (
                    4,
                    "search" | "darkmode" | "footer" | "content-meta" | "page-title" | "tag-list"
                    | "article-title",
                ) => false,
                _ => continue,
            };
            entry["enabled"] = enabled.into();
        }
    }
    if let Some(t) = title {
        cfg["configuration"]["pageTitle"] = t.into();
    }
    if let Some(url) = m.get_one::<String>("baseUrl") {
        cfg["configuration"]["baseUrl"] = url.clone().into();
    }
    let switches = cfg["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                entry["source"].as_str().unwrap().to_owned(),
                entry["enabled"].clone(),
            )
        })
        .collect();
    cfg["plugins"] = serde_json::Value::Object(switches);
    cfg.as_object_mut().unwrap().remove("layout");
    serde_yaml::to_string(&cfg).map_err(io::Error::other)
}

pub(super) fn run(root: &Path, cmd: &ArgMatches) -> io::Result<()> {
    let (action, m) = cmd.subcommand().unwrap();
    let mut names = component_names();
    names.insert("og");
    if action == "list" {
        let config = root.join("quartz.config.yaml");
        let cfg = if config.is_file() {
            Some(PipelineConfig::load_from(&config, None, None)?)
        } else {
            None
        };
        for name in names {
            let local = if name == "og" {
                if let Some(c) = &cfg {
                    !og_files(&og_path(root, &c.raw_config)?)?.is_empty()
                } else {
                    false
                }
            } else {
                root.join("components").join(name).is_dir()
            };
            let source = if local { "local" } else { "built-in" };
            let status = match &cfg {
                None => "-",
                Some(c)
                    if c.plugin_options(if name == "og" { "og-image" } else { name })
                        .is_some() =>
                {
                    "enabled"
                }
                _ => "disabled",
            };
            println!("{name:<24} {source:<10} {status}");
        }
        return Ok(());
    }
    let name = m.get_one::<String>("name").unwrap();
    check_name(name)?;
    if action == "create" {
        let parent = root.join("plugins");
        safe_dir(&parent)?;
        let dir = parent.join(name);
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("plugin.yaml"),
            format!(
                "name: \"{name}\"\nversion: 1.0.0\nassets:\n  styles: [style.scss]\n  scripts: [script.js]\noptions: {{}}\n"
            ),
        )?;
        fs::write(dir.join("style.scss"), "/* Plugin styles */\n")?;
        fs::write(
            dir.join("script.js"),
            "// pluginOptions contains the merged YAML options.\ndocument.addEventListener('nav', () => {\n  // Initialize on each page. Register cleanup via window.addCleanup.\n})\n",
        )?;
        println!("Add under plugins in quartz.config.yaml\n  ./plugins/{name}: true");
        return Ok(());
    }
    if !names.contains(name.as_str()) {
        return Err(io::Error::other(
            "Unknown component. Run quartz-rs component list",
        ));
    }
    if action == "eject" && m.get_flag("html") && name != "og" {
        return Err(io::Error::other("--html requires og"));
    }
    let dir = if name == "og" {
        let cfg = PipelineConfig::load_from(&root.join("quartz.config.yaml"), None, None)?;
        let path = og_path(root, &cfg.raw_config)?;
        if action == "eject" {
            if m.get_flag("style") || m.get_flag("script") {
                return Err(io::Error::other(
                    "Use component eject og without --style or --script",
                ));
            }
            safe_dir(&root.join("themes"))?;
            safe_dir(path.parent().unwrap())?;
            if m.get_flag("html") {
                let dir = path.parent().unwrap().join("og");
                safe_dir(&dir)?;
                for (name, source) in [
                    ("template.html", include_str!("../units/og/template.html")),
                    ("style.css", include_str!("../units/og/style.css")),
                ] {
                    let file = dir.join(name);
                    if !file.try_exists()? {
                        fs::File::create_new(file)?.write_all(source.as_bytes())?;
                    }
                }

                println!("HTML and CSS in {}", dir.display());
                return Ok(());
            } else {
                fs::File::create_new(&path)?.write_all(include_bytes!("../units/og.yaml"))?;
            }
            println!("Exported {}", path.display());
            return Ok(());
        }
        if og_files(&path)?.is_empty() {
            return Err(io::Error::other("No local OG template to reset"));
        }
        path
    } else {
        let parent = root.join("components");
        safe_dir(&parent)?;
        parent.join(name)
    };
    if action == "reset" {
        if name != "og" && !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !m.get_flag("yes")
            && (!io::stdin().is_terminal()
                || !prompt("Move the entire local component to backups? [y/N]")?
                    .eq_ignore_ascii_case("y"))
        {
            return Err(io::Error::other("Reset cancelled. Use --yes to confirm"));
        }
        let base = root.join(".quartz");
        safe_dir(&base)?;
        let backups = base.join("backups");
        safe_dir(&backups)?;
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let dest = backups.join(format!("{name}-{id}"));
        if name == "og" {
            let files = og_files(&dir)?;
            fs::create_dir(&dest)?;
            for file in files {
                let relative = file.strip_prefix(dir.parent().unwrap()).unwrap();
                let target = dest.join(relative);
                fs::create_dir_all(target.parent().unwrap())?;
                fs::rename(file, target)?;
            }
        } else {
            fs::rename(dir, &dest)?;
        }
        println!("Restored built-in component. Backup at {}", dest.display());
        return Ok(());
    }
    let mut exports = vec![];
    for (flag, file) in [("style", "style.scss"), ("script", "script.js")] {
        if (m.get_flag("style") || m.get_flag("script")) && !m.get_flag(flag) {
            continue;
        }
        if let Some(bytes) =
            embedded::lookup(embedded::COMPONENT_SOURCES, &format!("{name}/{file}"))
        {
            let target = dir.join(file);
            if target.try_exists()? {
                return Err(io::Error::other(
                    "Local source already exists. Use --style or --script to export only missing files",
                ));
            }
            exports.push((target, bytes));
        } else if m.get_flag(flag) {
            return Err(io::Error::other(format!(
                "No built-in {flag} for this component"
            )));
        }
    }
    safe_dir(&dir)?;
    for (path, data) in exports {
        fs::File::create_new(&path)?.write_all(data)?;
        println!("Exported {}", path.display());
    }
    Ok(())
}
