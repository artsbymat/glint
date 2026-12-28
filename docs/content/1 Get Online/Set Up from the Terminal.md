---
description: Install the glint command, create a project and preview it on your computer.
aliases:
  - start/index
  - start/installation
  - start/project-structure
  - customize/cli-and-plugins
tags:
  - terminal
---

You want the site as a folder you control: notes, settings and theme side by side in Git. This page takes you from a download to a preview in your browser.

![[Terminal Steps.excalidraw|static]]

## 1. Install Glint

Download the archive for your computer from [GitHub Releases](https://github.com/artsbymat/glint/releases).

| Computer | Archive ends with |
| :--- | :--- |
| Windows, Intel or AMD | `x86_64-pc-windows-msvc.zip` |
| Windows, ARM | `aarch64-pc-windows-msvc.zip` |
| Mac, Apple Silicon | `aarch64-apple-darwin.tar.gz` |
| Mac, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux, Intel or AMD | `x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM | `aarch64-unknown-linux-musl.tar.gz` |

Extract it, open a terminal in that folder and check that it runs:

```sh
./glint --version
```

On Windows, use `.\glint.exe --version` in PowerShell. Move the file to a folder on your `PATH` so that you can type `glint` anywhere. Glint is one file and needs nothing else for the steps on this page.

## 2. Create the project

```sh
mkdir travel-notes
cd travel-notes
glint create
```

Glint asks four questions.

| Question | For the trip vault |
| :--- | :--- |
| Where do the notes come from? | **Copy an existing folder** if you have notes already, or **Empty Glint** to start with one welcome note. **Symlink** keeps using your folder where it is. |
| Site title | `Travel Notes` |
| Theme | `default`. You can change it later. |
| Publishing | **All notes except drafts**. The other choice publishes only notes with `publish: true`. |

You now have this:

```text
travel-notes/
├── content/             your notes, images, boards and Bases
├── themes/              color palettes
└── glint.config.yaml    title, address, theme and layout
```

The homepage is `content/index.md`. In a copied vault, you can also pick any other note by adding `permalink: /index` to it.

## 3. Preview it

```sh
glint build --serve --watch
```

Open `http://localhost:8080`. This is the trip vault with the default theme:

![[preview-first-site.webp]]

Leave the command running. Open `content/index.md` in your editor, change a sentence and save. The browser refreshes by itself. Press `Ctrl+C` in the terminal to stop.

## 4. Check the links

A renamed note leaves broken links behind. Ask Glint to look for them:

```sh
glint build --strict-links
```

The build stops and names each one:

```text
Broken links (1):
  places/kyoto -> kyoto-route.excalidraw
```

Glint also checks headings, blocks and files. A link to a heading that you renamed shows the part after `#`, as in `places/kyoto#day-2`.

Fix the link or add the missing file, then run the command again.

## 5. Build the site

```sh
glint build
```

The finished site is in `public/`. It is made again on every build, so edit the notes and never the files in `public/`.

> [!tip] When you forget an option
> `glint --help` lists the commands. `glint build --help` lists the options of one command.

Next: [[Deploy Your Site]] to put it online.
