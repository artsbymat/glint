---
description: Write a small JavaScript plugin that adds text to notes from their properties.
aliases:
  - customize/build-hooks
tags:
  - customize
  - plugins
---

Each city note has a property such as `days: 3`. You want readers to see it as a box at the top of the page, and you do not want to type that box in every note.

A widget cannot do this, because it does not see your text. A build plugin can. It gets each note while Glint builds the site and returns a changed version. Your files stay as they are.

![[Markdown Hooks.excalidraw|static]]

You need [Node.js](https://nodejs.org) 20 or later, on your computer and on the machine that builds the site. The `ubuntu-24.04` runner on GitHub already has it.

## 1. Create the plugin

```sh
glint plugin create days --build
```

## 2. Write the hook

Replace the content of `hooks.mjs`:

```js title="plugins/days/hooks.mjs"
export function preMarkdown(markdown, { page, options }) {
  const days = page.frontmatter.days;
  if (!days) return markdown;
  return `> [!info] ${options.label}: ${days} days\n\n${markdown}`;
}
```

The function gets the text of a note and its properties. A note without `days` goes back unchanged.

The plugin uses one hook, so say that in `plugin.yaml`:

```yaml title="plugins/days/plugin.yaml"
name: days
version: 1.0.0
options:
  label: Planned stay
build:
  apiVersion: 1
  module: hooks.mjs
  hooks: [preMarkdown]
```

## 3. Turn it on

```yaml title="glint.config.yaml"
plugins:
  ./plugins/days: true
```

Build the site and open Kyoto. The box is there, and nothing changed in `Kyoto.md`:

![[hook-planned-stay.webp]]

## Override a plugin setting

Replace the switch above with a mapping to change the label for this site.

```yaml title="glint.config.yaml"
plugins:
  ./plugins/days:
    label: Time in town
```

Glint combines the defaults in `plugin.yaml` with your project settings once
per build. A plugin's hooks, widget and browser scripts share those settings.
Keep secrets out of plugin options because Glint includes them in any browser
script the plugin supplies.

Saving the manifest during a watched build applies the change on the next
rebuild. When Markdown hooks are enabled, Glint runs a clean build even
with `--cache-dir`. A hook can read files outside the inputs Glint tracks.

## Which hook to use

Start with `preMarkdown`. You work with plain text, and readers can find what you add with search. Use `transformMarkdownAst` when you need to handle headings or links one by one. Use `postMarkdown` for HTML that search and the outline can ignore.

> [!warning] Plugins run on your computer
> A build plugin can read your files and use the network, like any other program you start. Read the code before you use one from somebody else.
