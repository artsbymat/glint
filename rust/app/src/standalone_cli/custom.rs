use super::*;
use crate::units::assets::local::PALETTES;
use crate::units::assets::local::{check_name, component_names, safe_dir};
use std::io::{IsTerminal, Write};

fn named(cmd: &'static str) -> Command {
    Command::new(cmd).arg(Arg::new("name").required(true))
}
pub(super) fn commands(cli: Command) -> Command {
    cli.subcommand(
        Command::new("component")
            .about("Manage editable browser components")
            .subcommand_required(true)
            .subcommand(Command::new("list"))
            .subcommand(
                named("eject")
                    .about("Export readable source without overwriting local changes")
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
    let mut text = embedded::DEFAULT_CONFIG_YAML.to_string();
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
        let mut themes = vec!["Quartz Default".to_string()];
        themes.extend(PALETTES.iter().map(|(id, _)| id.to_string()));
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
            themes[1 + PALETTES.len()..].sort();
        }
        let theme = choice(
            "Theme",
            &themes.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
        let explicit = choice(
            "Publishing",
            &["Only notes with publish: true", "All notes except drafts"],
        )? == 0;
        let mut cfg: serde_json::Value = serde_yaml::from_str(&text).map_err(io::Error::other)?;
        if theme > 0 {
            let selected = &themes[theme];
            if let Some((_, data)) = PALETTES.iter().find(|(id, _)| *id == selected) {
                let base = root.join("themes");
                safe_dir(&base)?;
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
        if let Some(t) = title {
            cfg["configuration"]["pageTitle"] = t.into();
        }
        if let Some(url) = m.get_one::<String>("baseUrl") {
            cfg["configuration"]["baseUrl"] = url.clone().into();
        }
        return serde_yaml::to_string(&cfg).map_err(io::Error::other);
    }
    for (key, old, value) in [
        ("pageTitle", "Quartz 5", title.as_ref()),
        (
            "baseUrl",
            "quartz.jzhao.xyz",
            m.get_one::<String>("baseUrl"),
        ),
    ] {
        if let Some(v) = value {
            text = text.replacen(
                &format!("  {key}: {old}"),
                &format!("  {key}: {}", serde_json::to_string(v)?),
                1,
            );
        }
    }
    Ok(text)
}

pub(super) fn run(root: &Path, cmd: &ArgMatches) -> io::Result<()> {
    let (action, m) = cmd.subcommand().unwrap();
    let names = component_names();
    if action == "list" {
        let config = root.join("quartz.config.yaml");
        let cfg = if config.is_file() {
            Some(PipelineConfig::load_from(&config, None, None)?)
        } else {
            None
        };
        for name in names {
            let source = if root.join("components").join(name).is_dir() {
                "local"
            } else {
                "built-in"
            };
            let status = match &cfg {
                None => "-",
                Some(c) if c.plugin_options(name).is_some() => "enabled",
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
        println!(
            "Add under plugins in quartz.config.yaml\n  - source: \"./plugins/{name}\"\n    enabled: true"
        );
        return Ok(());
    }
    if !names.contains(name.as_str()) {
        return Err(io::Error::other(
            "Unknown component. Run quartz-rs component list",
        ));
    }
    let parent = root.join("components");
    safe_dir(&parent)?;
    let dir = parent.join(name);
    if action == "reset" {
        if !fs::symlink_metadata(&dir)?.is_dir() {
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
        fs::rename(dir, &dest)?;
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
