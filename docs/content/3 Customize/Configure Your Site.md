---
description: Change the title, address, footer and homepage in glint.config.yaml, one edit at a time.
aliases:
  - customize/index
  - customize/configuration
  - features/index
  - features/navigation-and-reading
  - features/social-and-comments
tags:
  - customize
---

The site is online, but it still says "Created with Glint" at the bottom and shows nothing new on the homepage. All of that is in one file, `glint.config.yaml`.

Keep `glint build --serve --watch` running while you read. Each time you save the file, the preview updates. If you started with Glint Publish, clone your repository first. The file is at the top level.

Glint inherits plugin switches and layout settings when you leave them out.
The default template records your publishing choice under `plugins`. To see
the built-in switches and layout in a new project, use `glint create --full`.

Run `glint config defaults` to inspect the full starter file without changing
your site. The commented examples are optional. Merge the fields you need
into your existing sections and run `glint config validate`. See
[[Plugin Settings]] for the available switches and option keys.

These are the three top-level sections you can edit.

```yaml title="glint.config.yaml"
configuration:   # the site: title, address, language, theme
plugins:         # the parts of a page: search, graph, footer
layout:          # how those parts are arranged
```

Change only the lines shown below and keep the rest.

## Inspect the active settings

Run `glint config show` from your project folder. The YAML report includes
inherited plugin switches, execution order, widget positions and publication
rules. Look under `publication` to check draft filtering, explicit publishing,
unlisted pages and encryption. The report describes project settings before
any build-specific URL override.

Some fields are omitted. For example, Glint leaves out analytics identifiers,
local plugin options and free-form plugin text. The `redactedOptions` flag
marks plugins whose options are withheld. The report still contains public
site details, plugin names and ignore patterns. Review it before sharing.

## Preview a plugin migration

If your file uses a list of plugins, run this command before converting
the list to a mapping.

```sh
glint config migrate --dry-run
```

Use `-c path/to/glint.config.yaml` to inspect another project. Both this
command and `glint config show` leave your files untouched. Use the report
for review only. Pasting it over your configuration would lose settings.

For an old list, remove each `source` field and use its short name as the
mapping key. Drop the `@quartz-community/` prefix. Keep `./plugins/name`
for local plugins. Keep each explicit switch, layout and numeric order.
Compare a clean build of both versions using the same input timestamps.

Remove the old `crawl-links` and `content-index` plugin entries, even if
disabled. Use `configuration.links` for link behavior and
`configuration.contentIndex` for RSS and sitemap settings. The old switches
had no effect on these features. Check generated feeds before deployment.

A list selects plugins individually. A mapping inherits defaults for missing
entries. The preview explicitly disables omitted plugins that would otherwise
turn on. Review these fields before making changes.

- `explicitlyDisabled` lists switches to keep off in the mapping.
- `enabledAdded` and `enabledRemoved` compare the active plugin names.
- `executionOrder` shows the sequence before and after conversion. Plugins
  with equal priorities can change places. Give them distinct numeric
  `order` values if their relative order matters.
- `publication` compares the publication rules. Build a test copy and verify
  the published files separately. The preview does not scan your notes.
- `optionsChanged`, `layoutChanged` and `pageLayoutChanged` flag inherited
  differences, including settings omitted from the redacted report.

For example, a list containing only `content-page` will need additional
disabled switches when converted. Start with the report's `explicitlyDisabled`
list, then copy your original plugin options and layout into the mapping.
Run `glint config validate` after editing.

## Name the site and set its address

```yaml
configuration:
  pageTitle: Travel Notes
  baseUrl: travel.example.com
  locale: en-US
```

Glint uses `baseUrl` for link previews, the sitemap and the RSS feed. If the site is in a folder, include it: `<your-name>.github.io/travel-notes`.

`locale` sets the language of buttons and labels. With `id-ID`, the search button is in Indonesian. Your notes stay as you wrote them.

## Decide about visitor statistics

New projects have analytics turned off. To count visits with a [Plausible](https://plausible.io) account, add `analytics` under the existing `configuration` key.

```yaml
configuration:
  analytics:
    provider: plausible
```

Upgrading Glint keeps existing analytics settings. To turn off tracking, remove the `analytics` block and keep the rest of `configuration`.

## Write your own footer

```yaml
plugins:
  footer:
    message: Written on trains
    links:
      Email me: mailto:hello@example.com
```

If you want to change more than the words, see [[Customize a Component]].

## Show recent notes on the homepage

Readers who come back want to see what changed. Replace `recent-notes: false` with:

```yaml
plugins:
  recent-notes:
    title: Latest from the road
    limit: 3
    layout:
      position: afterBody
      condition: index
```

`condition: index` keeps the list on the homepage. Without it, the list is on every page.

## Lead readers from one note to the next

Some notes belong in a fixed order, like the pages of this guide. Turn on the links first:

```yaml
plugins:
  reading-order: true
```

Then list the notes in one place. Any note can hold the list, for example the one that introduces the series:

```yaml title="content/index.md"
---
reading-order:
  - "[[Packing List]]"
  - "[[Kyoto]]"
  - "[[Street Food]]"
---
```

Each note in the list now ends with links to the previous and the next one. To change the order, move a line. Keep the quotes, and put each note in one list only.

Drafts and unlisted notes are skipped.

## Let readers follow by RSS

Readers with a feed reader can subscribe to `https://travel.example.com/index.xml`. It holds the ten newest notes. To change the number and add smaller feeds:

```yaml
configuration:
  contentIndex:
    rssLimit: 20
    rssFeeds: [tags, folders]
```

Each tag and folder now has its own feed:

| Feed | Contains |
| :--- | :--- |
| `/tags/travel/index.xml` | Notes with the tag `travel` or a tag below it, such as `travel/asia` |
| `/places/index.xml` | Notes in `Places` and its subfolders |

Feed readers also find these addresses from the tag or folder page.

A site in more than one language can add `languages` to the list. Then `/index.xml` holds only the default language, and each other language has its own feed, such as `/en/index.xml`.

## Let readers reply

Comments use [Giscus](https://giscus.app), which stores them as discussions in a public GitHub repository. Turn on **Discussions** in that repository and enter its name on the Giscus website. It gives you the two IDs:

```yaml
plugins:
  comments:
    options:
      optIn: true
      options:
        provider: giscus
        repo: your-name/travel-notes
        repoId: R_kgDO...
        category: Announcements
        categoryId: DIC_kwDO...
        mapping: pathname
```

With `optIn: true`, comments appear only on notes with `comments: true` at the top.

## Something is off?

A wrong indent is the usual cause. `glint info` reads the file and prints the active plugins and any warnings.
