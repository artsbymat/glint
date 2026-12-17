---
title: Glint
description: Turn a folder of Markdown notes into a fast, searchable website without Node.js.
publish: true
tags:
  - overview
---

**Glint** turns your folder of Markdown notes into a fast, searchable website you can host anywhere. Built in pure Rust with compatibility for the Quartz v5 configuration and ecosystem, Glint runs as a single self-contained binary — no Node.js required at runtime.

> [!tip] Ready to try it?
> Jump into [[quick-start|Quick Start]] to create a new site and preview it in your browser in less than a minute.

## Why Glint?

- **Write the way you already take notes.** Glint supports standard Markdown, GitHub Flavored Markdown, and Obsidian-style syntax like `[[wikilinks]]`, note embeds, callouts, highlights, and YAML frontmatter.
- **Publish rich content.** Render math equations, Mermaid diagrams, syntax-highlighted code blocks, interactive `.canvas` boards, and Obsidian `.base` database views straight to static HTML.
- **Help visitors explore.** Every site includes full-text search, a folder explorer, an interactive connection graph, backlinks, hover previews, table of contents, dark mode, and reader mode.
- **Choose what stays private.** Keep drafts hidden, publish only approved notes, hide pages from listings, lock sensitive notes behind a password, or create short shareable links.
- **Single binary, simple workflow.** One `glint` executable handles project creation, local live preview, link checking, component customization, and static builds.

## Explore the Docs

### [[start/index|Start Here]]

Get Glint installed, create your first site, understand your project folders, and publish online.

- [[installation|Installation]] — build `glint` from source and verify your setup.
- [[quick-start|Quick Start]] — run the setup wizard and preview locally.
- [[project-structure|Project Structure]] — learn what each file and folder does.
- [[publishing-online|Publishing Online]] — deploy to GitHub Pages or any static host.

### [[writing/index|Writing Notes]]

Everything you can put inside a note, from everyday Markdown to diagrams and interactive boards.

- [[markdown|Markdown & Formatting]] — headings, lists, tables, highlights, and tags.
- [[links-and-embeds|Links & Embeds]] — wikilinks, section links, images, audio, video, and PDFs.
- [[frontmatter|Frontmatter & Page Settings]] — titles, dates, tags, aliases, and per-page options.
- [[callouts|Callouts]] — info boxes, warnings, collapsible tips, and nested callouts.
- [[code-blocks|Code Blocks & Highlighting]] — syntax colors, titles, line numbers, and inline code.
- [[math-and-diagrams|Math & Diagrams]] — LaTeX formulas and Mermaid flowcharts.
- [[canvas-and-bases|Canvas & Bases]] — publish `.canvas` boards and `.base` views.

### [[features/index|Site Features]]

Built-in reader tools, discovery views, privacy controls, and sharing options.

- [[search-explorer-graph|Search, Explorer & Graph]] — help readers browse and discover connections.
- [[navigation-and-reading|Navigation & Reading]] — TOC, breadcrumbs, popovers, reader mode, and themes.
- [[privacy-and-sharing|Privacy & Sharing]] — drafts, explicit publishing, unlisted notes, passwords, and short links.
- [[social-and-comments|Social Previews, Feeds & Comments]] — OG cards, RSS, sitemaps, analytics, and Giscus.

### [[customize/index|Customizing Glint]]

Tailor colors, fonts, page layouts, plugins, and components to match your style.

- [[configuration|Configuration Guide]] — understand `glint.config.yaml` and plugin options.
- [[themes-and-colors|Themes & Colors]] — built-in palettes, Everforest colors, and custom typography.
- [[layout-and-components|Layout & Components]] — move sidebars, group controls, and customize page types.
- [[cli-and-plugins|CLI & Extending Glint]] — full command reference, ejecting components, and local plugins.
