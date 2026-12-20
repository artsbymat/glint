---
title: Markdown Build Hooks
description: Run local Node.js plugins before Markdown parsing, on the Markdown AST, or after rendering.
publish: true
tags:
  - customize
---

## Create or install a plugin

Glint needs Node.js 20 or later on `PATH` to run Markdown build hooks. Sites
without active hooks, including sites with browser-only plugins and local HTML
widgets, can build without Node.js.

```sh
glint plugin create annotate --build
```

Add `--widget` to the same command to scaffold an HTML widget alongside the
hooks. For a shared plugin, copy its complete directory into `plugins/<name>/`,
with `plugin.yaml` at the top. If it has npm dependencies, install them
according to the plugin's instructions in its directory before building.
Glint never installs packages. The repository's `fixtures/build-hooks`
directory contains a working site with two plugins and examples of all three
hooks.

Enable the plugin and configure its order and options in `glint.config.yaml`.

```yaml
plugins:
  ./plugins/annotate:
    order: 10
    prefix: Field notes
```

The directory name must match `name` in the manifest. The manifest's
`version` describes the plugin release. `build.apiVersion` selects the hook
contract and is currently `1`. Use a plugin-relative `.mjs` module and list
the hooks the module exports. `assets` and `widget` can coexist with
`build`. A plugin whose only contribution is build hooks can omit them.

```yaml
name: annotate
version: 1.0.0
options:
  prefix: Notes
build:
  apiVersion: 1
  module: hooks.mjs
  hooks: [preMarkdown, transformMarkdownAst, postMarkdown]
```

Each hook is a named ES module export. It receives its input and a context
object containing `page` and the merged manifest and site `options`. A hook
can return its result directly or as a promise. Return the input unchanged
when the hook has nothing to do.

```js
export function preMarkdown(markdown, { options }) {
  return markdown.replace("{{prefix}}", options.prefix);
}

export function transformMarkdownAst(ast, { page }) {
  if (page.slug !== "index") return ast;
  ast.children.push({
    type: "paragraph",
    children: [{ type: "text", value: "Added before indexing." }],
  });
  return ast;
}

export function postMarkdown(html) {
  return `${html}<aside class="build-note">Rendered by Glint</aside>`;
}
```

| Context field       | Value                                                                                 |
| ------------------- | ------------------------------------------------------------------------------------- |
| `page.slug`         | Assigned output slug after permalink and language routing                             |
| `page.relativePath` | Source path relative to the site's content directory                                  |
| `page.pageType`     | `content`, `folder`, or `tag` for the authored note                                   |
| `page.frontmatter`  | Parsed, normalized frontmatter. The HTML stage also sees tags collected from Markdown |
| `options`           | Plugin defaults merged with the options in site configuration                         |

## Choose a hook

| Hook                   | Input and result                                             | When it runs                                                                                                                 |
| ---------------------- | ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------- |
| `preMarkdown`          | Markdown body string -> Markdown body string                 | After frontmatter, publication filters and slug assignment, before Markdown parsing                                          |
| `transformMarkdownAst` | JSON Markdown AST root -> JSON Markdown AST root             | After Markdown parsing, before extracting headings, assigning anchors, resolving links, rendering, and collecting index text |
| `postMarkdown`         | Rendered article HTML string -> rendered article HTML string | After link resolution, transclusions, and inline Bases rendering, before the article is inserted in a page template          |

The first two hooks can change headings, resolved links, transclusions, and
the text used to build the search index. Use one of them to add a heading to
the ToC, create a backlink, or make text searchable. The AST hook can work
directly with a node's `type` and `children` and with Markdown fields such as
`depth`, `value`, and `url`. Return a `root` with a `children` array and
preserve unfamiliar dialect-specific nodes unless your plugin handles them.

The HTML hook is for final markup. Its changes do not feed the ToC, backlink
graph, Search, or transclusion copies of that note. A heading or link added
here needs its final anchor or URL. This hook returns HTML directly, so escape
any untrusted text before embedding it in markup. Preserve the generated
Markdown preview wrapper and existing classes and IDs if built-in scripts
need them. See [[markup-and-widgets|HTML Templates & Local Widgets]] for the
markup contract and how to place rendered widgets with YAML.

Hooks run for authored Markdown pages that pass publication filters.
Generated listings, embedded Canvas text nodes, standalone Canvas and Bases
pages, and password-protected notes keep their built-in processing.

## Execution and rebuilds

For each hook, Glint runs enabled plugins in ascending configured `order`
(default `50`) and breaks ties by plugin name. A plugin receives the previous
plugin's result for that hook. Markdown hook calls run serially even when
`--jobs` allows parallel work elsewhere in the build.

Glint starts a fresh Node.js process for each hook call, with the module's
directory as its working directory. JavaScript runs with the invoking
account's filesystem, network, environment, and subprocess access. Install
plugins as trusted code. Keep diagnostics on the console and return the
result from the function. Failures include the plugin name, hook and page.

Watch mode monitors the project config and files under `plugins/`, including
imported files stored there. Changes to inputs outside the watched project
require a manual rebuild. With an active build hook, Glint rebuilds the site
instead of restoring cached Markdown or HTML. This covers dependencies such
as external files and environment variables that Glint cannot fingerprint.

## Extending the contract

A future metadata, asset, or output hook can use the same manifest and
execution protocol. Each hook needs an explicit input and result, a named
pipeline boundary, and dependency and cache rules. Add hooks to a compatible
API version when existing input and output behavior can be preserved, and
use a new version for breaking changes.
