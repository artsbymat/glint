---
title: Quick Start
description: Create a new Glint site and preview it in your browser in under a minute.
publish: true
tags:
  - getting-started
---

With `glint` ready, you can create a new site folder and launch a live local preview in just two commands.

## 1. Create a new project

Create an empty directory for your site and run `glint create`:

```sh
mkdir my-notes-site
cd my-notes-site
glint create
```

The interactive setup wizard prompts for your content, site title, preset, theme, and publishing mode.

1. **Content source** — choose **Empty Glint** for a fresh welcome note, **copy** an existing folder/vault into `content/`, or **symlink** an existing folder in place so edits appear immediately.
2. **Site title** — press Enter at `Site title [Glint]` to accept the default.
3. **Site preset** — pick a starter setup tailored to how you publish:
   - `Digital Garden` — balanced setup with search, explorer, graph, backlinks, and popovers.
   - `Documentation` — structured layout suited for guides and manuals.
   - `Personal Blog` — focused reading setup with recent notes and clean navigation.
   - `Minimal` — lightweight layout with only the essentials.
   - `Blank` — clean slate with minimal plugins enabled.
4. **Theme** — choose `default` (Everforest Medium), `quartz` (upstream Quartz styling and fonts), `catppuccin`, `nord`, `tokyo-night`, or a local theme in `themes/`.
5. **Publishing mode** — choose between publishing **all notes except drafts** or **only notes marked `publish: true`**.

> [!tip] Skipping the wizard
> Prefer scripted or non-interactive setup? Pass `--no-interactive` along with optional flags:
>
> ```sh
> glint create --no-interactive --title "My Digital Garden" --baseUrl "example.com"
> ```
>
> Run `glint create --help` to see flags like `-d/--directory`, `-c/--config`, `--force`, and `--with-assets-pack`.

## 2. Build and preview locally

Start a local web server and watch your notes for changes:

```sh
glint build --serve --watch
```

Open `http://localhost:8080` in your browser. Whenever you edit a Markdown file or `glint.config.yaml`, Glint rebuilds automatically and refreshes the browser tab over WebSockets.

Useful preview flags:

- `--port 8080` — change the local HTTP port.
- `--wsPort 3001` — change the live-reload WebSocket port.
- `--baseDir /my-site` — preview under a subpath (useful when testing GitHub Pages project URLs).
- `--check-links` — print warnings if any `[[wikilink]]` or `![[embed]]` points to a missing page.
- `--strict-links` — fail the build when broken internal links exist.

## 3. Build for deployment

When you are ready to generate static HTML files without running a server:

```sh
glint build
```

Your complete static website is written to `public/`.

## Next step

Learn what each file and folder inside your project does in [[project-structure|Project Structure]].
