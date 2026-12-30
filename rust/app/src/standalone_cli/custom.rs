use super::*;
use crate::terminal as ui;
use crate::units::assets::local::PALETTES;
use crate::units::assets::local::{check_name, component_names, og_files, og_path, safe_dir};
use crate::units::pipeline::{glint_defaults, glint_design};
use std::io::{IsTerminal, Write};

fn named(cmd: &'static str) -> Command {
    Command::new(cmd).arg(Arg::new("name").required(true))
}
pub(super) fn commands(cli: Command) -> Command {
    cli.subcommand(
        Command::new("component")
            .about("Manage editable Glint components")
            .subcommand_required(true)
            .subcommand(Command::new("list"))
            .subcommand(
                named("eject")
                    .about("Export readable source without overwriting local changes")
                    .arg(
                        Arg::new("html")
                            .long("html")
                            .action(ArgAction::SetTrue)
                            .help("Export the component HTML template")
                            .conflicts_with_all(["style", "script"]),
                    )
                    .arg(Arg::new("script").long("script").action(ArgAction::SetTrue))
                    .arg(Arg::new("style").long("style").action(ArgAction::SetTrue)),
            )
            .subcommand(
                named("reset")
                    .about("Back up local component files and restore the defaults")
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
            .about("Manage local Glint plugins")
            .subcommand_required(true)
            .subcommand(
                named("create")
                    .about("Scaffold a local plugin")
                    .arg(
                        Arg::new("widget")
                            .long("widget")
                            .action(ArgAction::SetTrue)
                            .help("Include an HTML widget rendered at build time"),
                    )
                    .arg(
                        Arg::new("build")
                            .long("build")
                            .action(ArgAction::SetTrue)
                            .help("Include Markdown build hooks for Node.js"),
                    ),
            ),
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

pub(super) enum ContentInit {
    Empty,
    Copy(PathBuf),
    Symlink(PathBuf),
}

pub(super) fn content_choice(cwd: &Path, destination: &Path) -> io::Result<ContentInit> {
    let mode = choice(
        &format!(
            "Choose how to initialize the content in `{}`",
            destination.display()
        ),
        &[
            "Empty Glint",
            "Copy an existing folder",
            "Symlink an existing folder",
        ],
    )?;
    if mode == 0 {
        return Ok(ContentInit::Empty);
    }
    let source = prompt("Existing folder:")?;
    if source.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter an existing folder",
        ));
    }
    let source_path = absolutize(cwd, &source);
    let source = source_path.canonicalize().map_err(|err| {
        io::Error::new(
            err.kind(),
            format!("Cannot open {}: {err}", source_path.display()),
        )
    })?;
    if !source.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Source is not a directory: {}", source.display()),
        ));
    }
    match fs::symlink_metadata(destination) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "Content destination already exists: {}",
                    destination.display()
                ),
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    let parent = destination.parent().ok_or(io::ErrorKind::InvalidInput)?;
    for ancestor in parent.ancestors() {
        match ancestor.canonicalize() {
            Ok(resolved) => {
                if resolved.starts_with(&source) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Content destination cannot be inside the source folder",
                    ));
                }
                break;
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(if mode == 1 {
        ContentInit::Copy(source)
    } else {
        ContentInit::Symlink(source)
    })
}

impl ContentInit {
    pub(super) fn initialize(self, destination: &Path) -> io::Result<()> {
        let (source, copy) = match self {
            Self::Empty => {
                if fs::symlink_metadata(destination).is_ok_and(|metadata| metadata.is_symlink())
                    && destination.is_dir()
                {
                    return Ok(());
                }
                fs::create_dir_all(destination)?;
                return write_if_absent(
                    &destination.join("index.md"),
                    b"---\ntitle: Welcome to Glint\npublish: true\n---\n\nThis is a blank Glint installation created with `glint`.\n",
                );
            }
            Self::Copy(source) => (source, true),
            Self::Symlink(source) => (source, false),
        };

        let parent = destination.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        if parent.canonicalize()?.starts_with(&source) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Content destination cannot be inside the source folder",
            ));
        }
        if !copy {
            return create_symlink(&source, destination, true);
        }
        fs::create_dir(destination)?;
        if let Err(err) = copy_content(&source, destination) {
            return match fs::remove_dir_all(destination) {
                Ok(()) => Err(err),
                Err(cleanup) => Err(io::Error::new(
                    err.kind(),
                    format!(
                        "{err}. Could not remove incomplete copy at {}: {cleanup}",
                        destination.display()
                    ),
                )),
            };
        }
        Ok(())
    }
}

fn copy_content(source: &Path, destination: &Path) -> io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            fs::create_dir(&to)?;
            copy_content(&from, &to)?;
        } else if kind.is_file() {
            fs::copy(&from, &to)?;
        } else if kind.is_symlink() {
            #[cfg(windows)]
            let directory = std::os::windows::fs::FileTypeExt::is_symlink_dir(&kind);
            #[cfg(not(windows))]
            let directory = false;
            create_symlink(&fs::read_link(&from)?, &to, directory)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("Unsupported file type: {}", from.display()),
            ));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn create_symlink(source: &Path, destination: &Path, _: bool) -> io::Result<()> {
    std::os::unix::fs::symlink(source, destination)
}

#[cfg(windows)]
fn create_symlink(source: &Path, destination: &Path, directory: bool) -> io::Result<()> {
    if directory {
        std::os::windows::fs::symlink_dir(source, destination)
    } else {
        std::os::windows::fs::symlink_file(source, destination)
    }
}

#[cfg(not(any(unix, windows)))]
fn create_symlink(_: &Path, _: &Path, _: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub(super) fn template(m: &ArgMatches, root: &Path, interactive: bool) -> io::Result<String> {
    let mut cfg: serde_json::Value =
        serde_yaml::from_str(embedded::DEFAULT_CONFIG_YAML).map_err(io::Error::other)?;
    let base = root.join("themes");
    let mut selected = "default".to_owned();
    let mut title = m.get_one::<String>("title").cloned();
    if interactive {
        if title.is_none() {
            title = Some(input("Site title", "Glint")?);
        }
        let mut themes: Vec<_> = PALETTES.iter().map(|(id, _)| id.to_string()).collect();
        if root.join("themes").is_dir() {
            for entry in fs::read_dir(root.join("themes"))? {
                let e = entry?;
                let name = e.file_name().to_string_lossy().into_owned();
                if e.file_type()?.is_dir()
                    && e.path().join("theme.yaml").is_file()
                    && check_name(&name).is_ok()
                    && name != "quartz"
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
        selected = themes[theme].clone();
        if let Some(entry) = cfg["plugins"].as_array_mut().and_then(|entries| {
            entries
                .iter_mut()
                .find(|entry| entry["source"] == "explicit-publish")
        }) {
            entry["enabled"] = explicit.into();
        }
    }
    if let Some((_, data)) = PALETTES.iter().find(|(id, _)| *id == selected) {
        safe_dir(&base)?;
        let dir = base.join(&selected);
        safe_dir(&dir)?;
        write_if_absent(&dir.join("theme.yaml"), data.as_bytes())?;
    }
    let full = m.get_flag("full");
    let settings = template_values(
        cfg,
        selected,
        title,
        m.get_one::<String>("baseUrl").map(String::as_str),
        full,
    );
    format_template(&settings, full)
}

pub(super) fn starter() -> io::Result<serde_json::Value> {
    let cfg = serde_yaml::from_str(embedded::DEFAULT_CONFIG_YAML).map_err(io::Error::other)?;
    Ok(template_values(cfg, "default".into(), None, None, true))
}

fn template_values(
    mut cfg: serde_json::Value,
    selected: String,
    title: Option<String>,
    base_url: Option<&str>,
    full: bool,
) -> serde_json::Value {
    cfg["configuration"]["theme"]["name"] = selected.into();
    cfg.as_object_mut().unwrap().remove("layout");
    if glint_design(&cfg) {
        cfg["configuration"]["theme"]["typography"] = glint_defaults()["typography"].clone();
        if full {
            cfg["layout"] = glint_defaults()["layout"].clone();
        }
    }
    if let Some(t) = title {
        cfg["configuration"]["pageTitle"] = t.into();
    }
    if let Some(url) = base_url {
        cfg["configuration"]["baseUrl"] = url.into();
    }
    if !full {
        let settings = &mut cfg["configuration"];
        settings.as_object_mut().unwrap().retain(|name, _| {
            matches!(
                name.as_str(),
                "pageTitle" | "locale" | "baseUrl" | "ignorePatterns" | "theme"
            )
        });
        settings["theme"]
            .as_object_mut()
            .unwrap()
            .retain(|name, _| name == "name");
    }
    let switches = cfg["plugins"]
        .as_array()
        .unwrap()
        .iter()
        // Keep the publication choice explicit even when it matches the default.
        .filter(|entry| full || entry["source"] == "explicit-publish")
        .map(|entry| {
            (entry["source"].as_str().unwrap().to_owned(), {
                let enabled = entry["enabled"].clone();
                let layout = &glint_defaults()["plugins"][entry["source"].as_str().unwrap()];
                if glint_design(&cfg) && !layout.is_null() {
                    serde_json::json!({"enabled": enabled, "layout": layout})
                } else {
                    enabled
                }
            })
        })
        .collect();
    cfg["plugins"] = serde_json::Value::Object(switches);
    cfg
}

pub(super) fn format_template(cfg: &serde_json::Value, full: bool) -> io::Result<String> {
    let yaml = serde_yaml::to_string(cfg).map_err(io::Error::other)?;
    let help = if full {
        "# Edit plugin switches and layout below. Analytics is disabled unless configured."
    } else {
        "# Unspecified plugins and layout settings inherit Glint defaults."
    };
    let mut output = format!("{help}\n{yaml}");
    if full {
        super::config::append_reference(&mut output, glint_design(cfg))?;
    }
    Ok(output)
}

pub(super) fn run(root: &Path, cmd: &ArgMatches) -> io::Result<()> {
    let (action, m) = cmd.subcommand().unwrap();
    let markup_names = crate::units::markup::names();
    let mut names = component_names();
    names.extend(markup_names.iter().copied());
    names.insert("og");
    if action == "list" {
        let cfg = if let Some(config) = find_config(root) {
            Some(PipelineConfig::load_from(&config, None, None)?)
        } else {
            None
        };
        if ui::out() {
            println!(
                "{}",
                ui::paint(
                    "1;36",
                    format_args!("{:<24} {:<10} Status", "Component", "Source")
                )
            );
        }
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
            let plugin = match name {
                "og" => "og-image",
                "canvas-controls" => "canvas-page",
                "mobile-toc-toggle" | "mobile-toc-panel" => "table-of-contents",
                _ => name,
            };
            let status = match &cfg {
                None => "-",
                Some(_) if matches!(name, "page-shell" | "404") => "available",
                Some(c) if name == "language-switcher" && c.multilingual.is_some() => "enabled",
                Some(c) if c.plugin_options(plugin).is_some() => "enabled",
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
        let mut manifest = format!(
            "name: \"{name}\"\nversion: 1.0.0\nassets:\n  styles: [style.scss]\n  scripts: [script.js]\n"
        );
        if m.get_flag("widget") {
            manifest.push_str("options:\n  message: Hello from Glint\nwidget:\n  template: widget.html\n  layout: {position: afterBody, priority: 50}\n");
            fs::write(
                dir.join("widget.html"),
                "<aside class=\"plugin-widget\">{{options.message}}</aside>\n",
            )?;
        } else {
            manifest.push_str("options: {}\n");
        }
        if m.get_flag("build") {
            manifest.push_str("build:\n  apiVersion: 1\n  module: hooks.mjs\n  hooks: [preMarkdown, transformMarkdownAst, postMarkdown]\n");
            fs::write(dir.join("hooks.mjs"), include_str!("plugin_hooks.mjs"))?;
        }
        fs::write(dir.join("plugin.yaml"), manifest)?;
        fs::write(dir.join("style.scss"), "/* Plugin styles */\n")?;
        fs::write(
            dir.join("script.js"),
            "// pluginOptions contains the merged YAML options.\ndocument.addEventListener('nav', () => {\n  // Initialize on each page. Register cleanup via window.addCleanup.\n})\n",
        )?;
        if ui::out() {
            ui::success(format_args!("Created plugin {name}"));
        }
        println!("Add under plugins in glint.config.yaml\n  ./plugins/{name}: true");
        return Ok(());
    }
    if !names.contains(name.as_str()) {
        return Err(io::Error::other(
            "Unknown component. Run glint component list",
        ));
    }
    let config = if name == "og" || action == "eject" {
        match find_config(root) {
            Some(path) => crate::units::pipeline::parse_config(&fs::read(path)?)?,
            None if name == "og" => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Config file not found: glint.config.yaml",
                ));
            }
            None => serde_json::Value::Null,
        }
    } else {
        serde_json::Value::Null
    };
    let glint = glint_design(&config);
    let dir = if name == "og" {
        let path = og_path(root, &config)?;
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
                for name in ["template.html", "style.css"] {
                    let file = dir.join(name);
                    if !file.try_exists()? {
                        let source = embedded::og_source(glint, &format!("og/{name}"));
                        fs::File::create_new(file)?.write_all(source.as_bytes())?;
                    }
                }

                ui::success(format_args!("HTML and CSS in {}", dir.display()));
                return Ok(());
            } else {
                fs::File::create_new(&path)?
                    .write_all(embedded::og_source(glint, "og.yaml").as_bytes())?;
            }
            ui::success(format_args!("Exported {}", path.display()));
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
        let base = root.join(".glint");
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
        ui::success(format_args!(
            "Restored built-in component. Backup at {}",
            dest.display()
        ));
        return Ok(());
    }
    let html = m.get_flag("html");
    if html
        || (!m.get_flag("style")
            && !m.get_flag("script")
            && !component_names().contains(name.as_str()))
    {
        if !markup_names.contains(name.as_str()) {
            return Err(io::Error::other(
                "No built-in HTML template for this component",
            ));
        }
        safe_dir(&dir)?;
        let path = dir.join("template.html");
        fs::File::create_new(&path)?.write_all(crate::units::markup::source(name).as_bytes())?;
        ui::success(format_args!("Exported {}", path.display()));
        return Ok(());
    }
    let mut exports = vec![];
    for (flag, file) in [
        (
            "style",
            if name == "tag-list" {
                "style.css"
            } else {
                "style.scss"
            },
        ),
        ("script", "script.js"),
        ("script", "extra.js"),
    ] {
        if (m.get_flag("style") || m.get_flag("script")) && !m.get_flag(flag) {
            continue;
        }
        let source = if file == "style.css" {
            Some(b"/* Add component rules here. */\n".as_slice())
        } else {
            embedded::component_source(glint, &format!("{name}/{file}"))
        };
        if let Some(bytes) = source {
            let target = dir.join(file);
            if target.try_exists()? {
                return Err(io::Error::other(
                    "Local source already exists. Use --style or --script to export only missing files",
                ));
            }
            exports.push((target, bytes));
        } else if file != "extra.js"
            && m.get_flag(flag)
            && !(flag == "script"
                && embedded::component_source(glint, &format!("{name}/extra.js")).is_some())
        {
            return Err(io::Error::other(format!(
                "No built-in {flag} for this component"
            )));
        }
    }
    safe_dir(&dir)?;
    for (path, data) in exports {
        fs::File::create_new(&path)?.write_all(data)?;
        ui::success(format_args!("Exported {}", path.display()));
    }
    Ok(())
}
