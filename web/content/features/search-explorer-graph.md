---
title: Search, Explorer & Graph
description: Help visitors find notes using full-text search, the folder explorer, interactive graph view, backlinks, and listing pages.
publish: true
tags:
  - features
  - navigation
---

Glint generates everything readers need to browse your site like a living knowledge base — all statically, with no backend server required.

## Full-text search (`search`)

The `search` component builds an offline search index (`contentIndex.json`) so readers can press `/` or `Ctrl+K` / `Cmd+K` (or click the search bar) to search note titles, content, and `#tags` with instant result previews.

## Folder explorer (`explorer`)

The `explorer` component displays your `content/` folder hierarchy in the sidebar, using each note's `title` (or `index.md` title for folders). Visitors can expand and collapse folders or jump straight to folder overview pages.

## Graph view (`graph`)

The `graph` component renders an interactive visualization of how your notes connect:

- **Local graph** — shows notes directly linked to or from the current page.
- **Global graph** — click the expand icon to view and pan across every note and tag connection on your site.

## Backlinks (`backlinks`)

The `backlinks` component automatically lists every other note that links to the page you are reading, making it easy to discover related ideas without maintaining manual "See also" lists.

## Automatic folder and tag pages (`folder-page`, `tag-page`)

- **`folder-page`** — generates a dedicated page for every subfolder in `content/` listing its notes. Add an `index.md` inside any folder to customize its title and introduction (like [[start/index|Start Here]]).
- **`tag-page`** — generates a page for every tag across your notes (plus nested tag hierarchies like `#guides/markdown`), listing all matching pages.
