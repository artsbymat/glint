---
title: CLI & Extending Glint
description: Complete command reference for build, create, info, completion, component, and plugin, plus how to customize built-in components.
publish: true
tags:
  - customize
  - cli
---

## `glint completion`

Prints a completion script for Glint commands, options, and shell values. You
can generate it from any directory that has `glint` on its `PATH`.

| Shell      | Enable for the current session                                   |
| :--------- | :--------------------------------------------------------------- |
| Bash       | `eval "$(glint completion bash)"`                                |
| Zsh        | `eval "$(glint completion zsh)"` after `compinit`                |
| Fish       | `glint completion fish \| source`                                |
| PowerShell | `glint completion powershell \| Out-String \| Invoke-Expression` |

For Bash and Zsh, add the command to `~/.bashrc` or `~/.zshrc` to enable
completion in future sessions. If Zsh completion is not already initialized,
add `autoload -Uz compinit && compinit` before the `eval` command.

For Fish, save the generated script where Fish loads completions:

```fish
mkdir -p ~/.config/fish/completions
glint completion fish > ~/.config/fish/completions/glint.fish
```

Elvish scripts are available through `glint completion elvish`.

## `glint build`

Compiles your notes and config into static HTML files in `public/`.

```sh
glint build [OPTIONS]
```

| Flag                     | Default                    | Description                                                                               |
| :----------------------- | :------------------------- | :---------------------------------------------------------------------------------------- |
| `-d, --directory <DIR>`  | `content`                  | Folder containing your notes and media.                                                   |
| `-c, --config <FILE>`    | `glint.config.yaml`        | Path to the site configuration. |
| `-o, --output <DIR>`     | `public`                   | Output directory for the generated site.                                                  |
| `-j, --jobs <N>`         | CPUs (up to 4)             | Number of parallel build workers.                                                         |
| `--serve`                | off                        | Start a local HTTP preview server with live reload.                                       |
| `--watch`                | off                        | Watch content and config files and rebuild automatically.                                 |
| `--port <PORT>`          | `8080`                     | HTTP server port for `--serve`.                                                           |
| `--wsPort <PORT>`        | `3001`                     | WebSocket port for live-reload notifications.                                             |
| `--base-url <URL>`       | `GLINT_BASE_URL` or config | Set the public deployment URL, including any subpath.                                     |
| `--baseDir <PATH>`       | `""`                       | Serve the preview under a URL subpath (e.g. `/glint`).                                    |
| `--remoteDevHost <HOST>` | `""`                       | Hostname used by the live-reload WebSocket in remote previews.                            |
| `--check-links`          | off                        | Print warnings for broken internal wikilinks and embeds.                                  |
| `--strict-links`         | off                        | Fail the build if any broken internal links are found.                                    |
| `--no-og`                | off                        | Skip Open Graph image generation for faster builds.                                       |
| `--overrides <DIR>`      | auto-detected              | Directory containing custom `styles/` or `static/`.                                       |
| `--static <DIR>`         | embedded                   | Custom static assets folder overriding embedded assets.                                   |
| `-v, --verbose`          | off                        | Print extra diagnostic details about paths and config.                                    |

## `glint create`

Initializes a new Glint project in the current directory.

```sh
glint create [OPTIONS]
```

| Flag                    | Default             | Description                                             |
| :---------------------- | :------------------ | :------------------------------------------------------ |
| `--no-interactive`      | off                 | Skip the interactive wizard and apply defaults.         |
| `-d, --directory <DIR>` | `content`           | Target content directory to create or link.             |
| `-c, --config <FILE>`   | `glint.config.yaml` | Path for the generated config file.                     |
| `--title <TITLE>`       | `"Glint"` / prompt  | Sets `pageTitle` in the generated config.               |
| `--baseUrl <URL>`       | `example.com`       | Sets `baseUrl` in the generated config.                 |
| `--force`               | off                 | Overwrite an existing `glint.config.yaml`.              |

## `glint info`

Prints the Glint version, OS/architecture, active config path, enabled plugins, and any configuration warnings.

```sh
glint info
glint info -c glint.config.yaml --json
```

## `glint component`

Inspect or customize built-in UI components (such as `search`, `explorer`, `graph`, `footer`, `breadcrumbs`, `note-properties`, or `og`).

```sh
# List all components, showing whether they use built-in or local files
glint component list

# Eject a component’s stylesheet or JavaScript into ./components/<name>/
glint component eject search
glint component eject footer --style
glint component eject graph --script
glint component eject explorer --style

# Eject HTML used during a site build
glint component eject article-title --html
glint component eject page-shell --html
glint component eject 404 --html

# Eject the Open Graph card template into themes/<theme>/og.yaml and themes/<theme>/og/
glint component eject og
glint component eject og --html

# Restore a component back to built-in defaults (backs up local files to .quartz/backups/)
glint component reset search
glint component reset search -y
```

Ejected styles and scripts match the active theme. Glint preserves existing local
files. See [[markup-and-widgets|HTML templates and local widgets]] for available
templates, template fields, and the markup expected by built-in scripts.

## `glint plugin`

Create a local browser plugin with `glint plugin create`.

```sh
glint plugin create my-widget
```

This creates `./plugins/my-widget/` containing:

- `plugin.yaml`. Plugin metadata and asset declarations.
- `style.scss`. Component styles.
- `script.js`. Client-side JavaScript.

Activate it in `glint.config.yaml` under `plugins`:

```yaml
plugins:
  ./plugins/my-widget: true
```

Use `glint plugin create my-widget --widget` to add an HTML template and default
placement to the scaffold. Glint renders the HTML during the build and loads
the declared browser assets on the generated site.

Use `glint plugin create my-plugin --build` to scaffold the three Markdown
hooks. See [[build-hooks|Markdown Build Hooks]] for installation, execution,
and indexing behavior.
