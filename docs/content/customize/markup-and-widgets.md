---
title: HTML Templates & Local Widgets
description: Override built-in HTML and render a local plugin widget during a Glint build.
publish: true
tags:
  - customize
---

## Override built-in HTML

Run `glint component eject <name> --html`. Edit
`components/<name>/template.html` and run `glint build`. The CLI preserves any
existing file. `glint component reset <name>` backs up the local component
directory, including its styles, scripts, icons, and template.

The template targets include the shell (`page-shell`), the error page (`404`),
the main page bodies (`content-page`, `folder-page`, `tag-page`, `canvas-page`,
and `bases-page`), and `canvas-controls`. Available widget targets are
`article-title`, `backlinks`, `breadcrumbs`, `comments`, `content-meta`,
`darkmode`, `explorer`, `footer`, `graph`, `language-switcher`,
`mobile-toc-panel`, `mobile-toc-toggle`, `note-properties`, `page-title`,
`reader-mode`, `recent-notes`, `search`, `short-permalinks`, `spacer`,
`table-of-contents`, and `tag-list`. Open Graph has its own theme template.

Ordinary expressions such as `{{title}}` escape HTML characters for plain text
and quoted HTML attributes. A field that is missing or contains a collection
renders as empty text. Use expressions in HTML text or quoted attributes.
URL-bearing attributes should use a Glint-generated URL or a trusted project
option. Template files and SVG overrides are project source and can contain
literal HTML. Triple braces are reserved for the generated HTML slots below.

| Field                   | Value                                                                          |
| ----------------------- | ------------------------------------------------------------------------------ |
| `title`, `siteTitle`    | Page title before the site title suffix and the configured site title          |
| `slug`, `pageType`      | Output slug and one of `content`, `folder`, `tag`, `canvas`, `bases`, or `404` |
| `locale`, `lang`, `dir` | Locale, document language, and text direction                                  |
| `base`, `homeHref`      | Deployment base path and page-relative home link                               |
| `frameKind`             | `default`, `canvas`, or `minimal` for 404                                      |
| `labels.<key>`          | Localized labels and configured label overrides                                |
| `options.<key>`         | Merged manifest and site configuration options for a local widget              |

Most built-in components export a template that reassembles the generated root.
`{{{open}}}` contains its opening tag and attributes, `{{{content}}}` its inner
HTML, and `{{{close}}}` its closing tag. Use `{{{default}}}` for the complete
original component. Folder and tag templates also receive `{{{article}}}` and
`{{{listing}}}` separately. The 404 page keeps its generated route recovery script
when a template replaces the visible error message.

For example, this article title template wraps the original heading and adds
the page slug.

```html
<div class="custom-heading" data-note="{{slug}}">{{{default}}}</div>
```

The page shell receives `{{{head}}}`, `{{{scripts}}}`, `{{{frame}}}`, and the
individual HTML regions `header`, `left`, `right`, `beforeBody`, `body`,
`afterBody`, and `footer`. The shell must include the generated head and scripts
and use either the complete frame or the individual body. The ejected example
uses `{{{frame}}}` to retain Glint's layout and hooks across all page types.

### Labels and icons

Set shared label overrides under `configuration.labels`. Supported built-in
keys include `search`, `searchPlaceholder`, `explorer`, `graph`,
`globalGraph`, `dark`, `light`, `reader`, `toc`, `backlinks`, `properties`,
`copy`, `copied`, `footer`, `title` (404 document title), `notFound`, and
`home` (404 link). Additional keys are available to your templates through
`labels.<key>`.

To replace an inline SVG in a built-in widget or in `canvas-controls`, put an SVG
in `components/<name>/icons/1.svg` for the first icon, `2.svg` for the second,
and so on. Numbering follows the generated component markup. Keep any classes
used to select or show the icon, particularly the light and dark mode states.
For the mobile ToC toggle, the stock icon is styled with CSS. Override its
stylesheet or replace the icon in the HTML template.

### Markup used by built-in scripts

Keep the generated markup via `{{{default}}}` or retain the applicable hooks
when rebuilding a component.

| Feature                       | Markup to retain                                                                                                                                  |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| SPA and navigation            | The body `data-slug` and `data-basepath`, `#glint-root`, `#glint-body`, frame attributes, and generated head and scripts                          |
| Sidebar and responsive layout | `.left.sidebar`, `.right.sidebar`, `.center`, and sidebar mode attributes where applicable                                                        |
| Search and popovers           | `.search-button`, `.search-container`, `.search-bar`, `.search-layout`, and page `.popover-hint` roots                                            |
| Explorer and graph            | Explorer toggle buttons, matching controls and list IDs, `.graph-container` with its data attributes, and the global graph controls               |
| Outline and reading controls  | ToC buttons, lists and matching ARIA IDs, mobile toggle and panel IDs, and `.darkmode` / `.readermode` buttons                                    |
| Canvas                        | `.canvas-container`, its data attributes, viewport, nodes, edges, and control classes. Keep the Canvas frame for the sidebar toggle and frame CSS |
| Bases                         | `.bases-page`, its initial-view data attribute, and generated view controls, rows, and data attributes                                            |

## Render a local widget during the build

```sh
glint plugin create banner --widget
```

This scaffolds the browser assets and `plugins/banner/widget.html`. A
widget-only manifest can omit `assets`.

```yaml
name: banner
version: 1.0.0
options:
  message: Welcome
widget:
  template: widget.html
  layout:
    position: afterBody
    priority: 50
```

The template path is relative to the plugin directory. Use the same escaped
fields as built-in templates. Widgets receive their own configured options and
do not have raw HTML slots.

```html
<aside class="site-banner">{{options.message}}</aside>
```

Enable the plugin and override its default layout in `glint.config.yaml`.
A per-page assignment can use the full plugin source.

```yaml
plugins:
  ./plugins/banner:
    message: Welcome to the garden
    layout:
      position: beforeBody
layout:
  byPageType:
    "404":
      positions:
        footer: [./plugins/banner]
```

The site configuration takes precedence over the widget's manifest layout.
The resolver applies the same priority, grouping, visibility, conditions, and
per-page rules as for built-in widgets. HTML is visible in the generated
document before browser scripts run.
