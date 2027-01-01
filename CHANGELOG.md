# Changelog

## Unreleased

## v0.1.17 · Slides, search previews and mobile navigation

- Fixed Slides spacing for double-digit list numbers and scaled callout icons
  and checkboxes with the presentation text.
- Added content-specific search previews, keyboard hints, and Explorer badges,
  including interactive Canvas and Bases previews.
- Made the mobile table of contents collapsible and gave the title more room
  on screens narrower than 360 pixels.

## v0.1.16 · Slides, plugin configuration and native CSS

- Added the built-in Slides plugin for Markdown presentations, with themed
  controls, progress, transitions and component overrides for CSS and JavaScript.

- `glint info` and the `activePlugins` array in `glint info --json` now use
  the same short built-in names as the configuration. Local plugin names
  keep their `./plugins/` prefix.

- Persistent build caches discard excluded note frontmatter. Treat cache
  directories as private, including backups created by older versions.
  Publish only the generated site directory.
- SPA navigation prefetches on hover and keyboard focus. Set
  `configuration.prefetch` to `false` to opt out. Search, graph and drawing
  modules load on demand.
- **Breaking change.** Builds require short plugin names in a mapping.
  Preview old lists with `glint config migrate --dry-run`. Review omitted
  plugin defaults, order and publication filters before applying the result.
  Replace inert `crawl-links` and `content-index` entries with settings in
  `configuration.links` and `configuration.contentIndex`.
- **Breaking change.** Project, theme and component styles use native CSS.
  Convert Sass syntax and replace legacy color variables with semantic
  properties. Component CSS augments the built-in style. Global project
  styles follow component overrides in the same cascade layer.
- The default theme is embedded. Named themes use `themes/<name>/theme.yaml`
  and `themes/<name>/style.css`. Local plugin build hooks still use Node.

## v0.1.15 · Link checks, RSS feeds, reading order and a lightbox

`--check-links` and `--strict-links` now find more broken references in notes:

- **Headings and blocks.** `[[Kyoto#Wrong heading]]` and `[[Kyoto#^wrong-block]]` are reported, also when the link points to the same page.
- **Files.** Missing images, PDFs, audio, and video are reported. Links to other published files, such as ZIP archives, no longer count as broken.
- **Embeds.** `![[Missing Note]]` and embeds of a missing heading or block are reported.

A build with `--strict-links` can fail on links that earlier versions did not check. Run `glint build --check-links` first to see them.

Both options also list links and embeds from public notes to unlisted or password-protected notes. These are warnings and never fail the build.

RSS has two new settings under `configuration.contentIndex`:

- **Limit.** `rssLimit` sets how many notes each feed holds. The default is still 10.
- **More feeds.** `rssFeeds: [tags, folders, languages]` adds a feed for each tag, folder, or language, such as `tags/travel/index.xml`. With `languages`, `index.xml` holds only the default language.

Without these settings, `index.xml` stays the same.

Set `configuration.assets.lightbox: true` to let readers click an image in a note to enlarge it. The option is off by default.

Turn on the `reading-order` plugin to link notes in a fixed order. List them once in the `reading-order` property of any note, and each one gets links to the previous and the next note.

Also fixed:

- Map and Canvas buttons no longer show through the mobile menu, the mobile header, or the search box.
- Icons in drawings, the lightbox, and Bases are now drawn as SVG, so they look the same on every device.

## v0.1.14 · Note properties

The properties panel now follows its options in `glint.config.yaml`. See Navigation and reading.

- **Show every property.** Set `includeAll: true` under `plugins.note-properties`. Use `includedProperties` and `excludedProperties` to choose fields.
- **Formatted values.** Dates, numbers, checkboxes, web addresses, and `[[wikilinks]]` are formatted by type.
- **Passwords.** The panel never shows the password field. A protected page lists only its tags and aliases.

Sites that do not set these options keep the same fields. Before you upgrade, check these changes:

- `hidePropertiesView: true` now hides the panel. Earlier versions ignored it.
- A `note-properties` option with the wrong type stops the build with an error.

## v0.1.13 · Windows fixes

This release fixes sites built on Windows.

- **Links and pages.** Links to notes inside folders resolve. Notes with capital letters in their path keep their page instead of redirecting to themselves.
- **Incremental builds.** `--cache-dir` works for sites that emit a `CNAME` file. See Incremental builds.
- **Git dates.** Modified dates come from Git history instead of the file on disk.
- **Code blocks.** Notes with Windows line endings get the same syntax colors as other notes. This fix applies on every platform.

A site built on Windows or macOS no longer includes redirects that differ from a page only in capital letters. Build on Linux if you rely on those URLs.

## v0.1.12 · Large vaults and polished Bases

This release makes sites with thousands of notes lighter to browse.

- **Search and Explorer.** Pages load a small index, and the full note text downloads when a reader first searches. Press `/` to open Search. Explorer renders folders as readers open them.
- **Bases.** Tables, cards, boards, and maps have a cleaner look. Click a map pin to open its card, then follow the card to the note. Hold `Ctrl` or `Cmd` over a card to preview its note.
- **Graph and backlinks.** Notes that appear in a Base no longer count as links from that Base, as in Obsidian.
- **Canvas and Excalidraw.** Canvas edge labels sit on their lines. Highlighter strokes fade evenly, and presentations move smoothly between frames.

If you customized your site, check these changes:

- Eject `search` and `encrypted-pages` again if you ejected them before.
- `fetchData` no longer includes note text. Custom scripts that need it must fetch `static/contentIndex.json`.
- Style `.canvas-edge-label` with `color` instead of `fill`.

## v0.1.11 · Publish Excalidraw drawings

Enable `obsidian-plugin-excalidraw` to publish local drawings as interactive SVG views. Readers can pan, zoom, follow links to individual elements, and present frames. Glint builds the drawing offline. The browser loads eligible YouTube and website embeds when readers open the drawing. See Excalidraw viewer preview.

## v0.1.10 · Incremental builds with protected notes

With `--cache-dir`, Glint now reuses unchanged public pages even when your site includes password-protected notes. It reparses and re-encrypts protected notes on every build and omits their source metadata and page summaries from the snapshot. See Incremental builds.

## v0.1.9 · Mermaid zoom and social previews

Open a Mermaid diagram and zoom in. The view now stays centered on the diagram even when the surrounding page is wider.

Glint uses the `fast` lossless WebP preset for Open Graph images by default. Set `plugins.og-image.webpPreset` to `compact` to spend more build time reducing file sizes. This setting is independent of WebP optimization for images in notes.

This release also restores the Explorer behavior from before the large-vault optimizations.

## v0.1.8 · Inline tags and tag search

Click #navigation to browse its tag page. Nested tags such as `#guides/markdown` also link to their own pages.

Open Search with `Ctrl+Shift+K` or `Cmd+Shift+K` to browse tags. Try `explorer #navigation` to find notes that match both the text and the tag.

On mobile, Explorer closes when you follow a link with SPA navigation enabled.

## v0.1.7 · Explorer navigation

In v0.1.7, Explorer began reusing its folder tree to preserve the scroll position between notes. Glint reverted this change in v0.1.9.

Search now waits until the first query to build its index in the browser.

## v0.1.6 · Publishing, navigation, and build tools

- **Multilingual sites.** Set `configuration.multilingual` in `glint.config.yaml`. Keep notes in the default language at their existing paths and put translations in language folders such as `content/en/`.
- **Mobile outline.** Tap the list icon in this page’s mobile toolbar to jump to a heading. Enable `mobile: true` on the `table-of-contents` plugin to add it to your site.
- **Incremental builds.** Run `glint build --cache-dir .glint-cache` to reuse unchanged work across builds. See Incremental builds for cache setup and limitations.
- **Custom layouts and HTML.** Choose where components appear in your layout and edit their HTML templates.
- **Markdown processing.** Use Markdown build hooks to change source text, transform the parsed document, or edit rendered HTML. For standard Markdown line wrapping, set `strictLineBreaks: true` under `plugins.obsidian-flavored-markdown`.

## v0.1.5 · Embedded posts and image optimization

Glint can build embedded posts from X offline. The browser loads the widget as the post approaches the viewport. If the widget is blocked, readers can still follow the original link.

### Optional WebP image optimization

Enable `configuration.assets.webp` to serve smaller WebP versions of JPEG and PNG images in Markdown and Obsidian embeds. Glint keeps the original files available at their published URLs. Encoding can substantially increase build time on sites with many or large images. See WebP image optimization for configuration and format details.

## Layout and Search at breakpoint widths

At 800 pixels, Glint uses the mobile layout. At 1200 pixels, the page and Search dialog still use the tablet layout. The desktop layout starts above 1200 pixels.

## SPA navigation preserves external head elements

Elements that a browser extension or script adds to the page head after the SPA router starts stay in place during navigation. Glint still updates page metadata such as the title and canonical link.

## Nested link previews

Hover over Navigation & Reading, then hover over the **frontmatter** link inside its preview. The second preview opens while the first stays visible. Move back to the first preview to close the second, or move away from both to close the entire chain.

The same `enablePopovers` setting controls both levels. Plugins can listen for the `popover` event on `document` and use `event.detail.element` to initialize content when a preview is added.

## Tables of contents on folder and tag pages

Glint now shows the headings from a folder or tag's introductory note in the right sidebar. Click a heading to jump to that section. The page still lists the notes in the folder or under the tag.

- Open the Site Features folder to see an outline built from `features/index.md`.
- Open the Features tag to see an outline built from `tags/features.md`.

### Set up an introductory note

For a folder, create an `index.md` inside the folder, such as `guides/index.md`. For a tag, create a note under `tags/` with the same name as the tag, such as `tags/guides.md` for notes tagged `guides`. Add headings such as `## Getting started` and `## Examples` to the introductory note.

Glint's default layout shows the outline when the table of contents plugin is enabled and the introductory note has eligible headings. A generated listing without an introductory note has no outline.

### Update an existing layout

If your configuration has `positions: { right: [] }` under `layout.byPageType.folder` or `layout.byPageType.tag`, remove the `right: []` override to show the outline. Keep `graph` and `backlinks` in the page type's `exclude` list if your configuration mirrors the default layout.
