---
title: Search, Explorer & Graph
description: Help visitors find notes using full-text search, the folder explorer, interactive graph view, backlinks, and listing pages.
publish: true
tags:
  - features
  - navigation
---

## Full-text search (`search`)

Search finds note titles, content, and tags. The first search downloads the static `contentIndex.json` file, which holds the text of every note. Open it with `/`, `Ctrl+K`, `Cmd+K`, or the search button.

Type `#` to browse tag suggestions, or open Search in tag mode with `Ctrl+Shift+K` or `Cmd+Shift+K`. Enter a tag such as `#navigation` to find notes with that tag. Combine a tag with text, such as `explorer #navigation`, to narrow the results.

## Folder explorer (`explorer`)

The `explorer` component displays your `content/` folder hierarchy in the sidebar, using each note's `title` (or `index.md` title for folders). Visitors can expand and collapse folders or jump straight to folder overview pages.

## Graph view (`graph`)

The `graph` component renders an interactive visualization of how your notes connect:

- **Local graph**. Show notes directly linked to or from the current page.
- **Global graph**. Click the expand icon to view and pan across every note and tag connection on your site.

## Backlinks (`backlinks`)

The `backlinks` component lists notes that link to the current page.

## Automatic folder and tag pages (`folder-page`, `tag-page`)

- **`folder-page`**. Generate a dedicated page for every subfolder in `content/` listing its notes. Add an `index.md` inside any folder to customize its title and introduction (like [[start/index|Start Here]]).
- **`tag-page`**. Generate a page for every tag across your notes (plus nested tag hierarchies like `#guides/markdown`), listing all matching pages.
