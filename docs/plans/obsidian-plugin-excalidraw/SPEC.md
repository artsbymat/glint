# Obsidian Excalidraw viewer for Glint

Approved design, pending implementation. Q numbers trace the design interview. Later decisions take precedence. Use [TODO](TODO.md) for delivery gates and [PROMPT](PROMPT.md) to start work.

## Q1–Q8 · Scope

Use the [Obsidian Excalidraw plugin](https://github.com/zsviczian/obsidian-excalidraw-plugin) as the visual and behavioral reference. Compare the local Quartz community plugin for static integration. Verify upstream versions, file semantics and licenses before choosing libraries. Aim for maximum fidelity including edge cases. Ship in tested milestones.

Read raw .excalidraw, .excalidraw.md, metadata-identified Markdown drawings, JSON, LZ-String compressed-json and legacy formats still readable upstream. Support standalone pages, embedding drawings and rendering content within drawings. Build an independent static site. Bundle core dependencies locally. Never require Obsidian or a CDN to use the viewer.

Allow navigation, text copying, media controls and camera movement only. Exclude editing tools, element movement, resizing, creation, deletion, persistence of drawing changes, paste/drop insertion and editing shortcuts. Enforce this at the interaction layer across mouse, keyboard and touch.

## Q9–Q23 · Viewer

- Standalone pages fill the viewport with a collapsible Glint Canvas-style sidebar. Start at a URL target, otherwise restore valid per-drawing sessionStorage state on return, then use drawing-specific initial view or fit content. Keep embedded cameras independent and reset on reload.
- Offer pan, wheel/pinch zoom, zoom buttons and percentage, reset/fit, fullscreen, keyboard controls and auto-dimming controls that remain accessible on focus. Provide contextual copy element link, copy text, open permitted link in new tab, zoom to element, fit and fullscreen. Omit download and export controls. Browser-visible data remains copyable.
- Inline drawings fit article width and intrinsic aspect ratio, capped at 70vh by default. Respect explicit dimensions and mobile constraints. Allow links immediately. Require click/tap before capturing pan or zoom. Release focus and page scrolling on exit. Offer fullscreen with scroll restoration and a separate authorized standalone link. Support Quartz static and interactive modifiers where unambiguous. Popovers use lightweight fitted previews without live heavy embeds.
- Follow notes, headings, blocks and drawings through Glint. Animate camera focus and briefly highlight same-page or cross-page element, frame, group and area targets. Preserve shareable deep links. Support Ctrl/Cmd-click, external browser tabs, pointer cursor, subtle hover, destination tooltip and Glint note previews. Mark unavailable links safely. Q71 governs all destinations.
- Add read-only presentation playback using upstream slide metadata, camera transitions, previous/next, keyboard and fullscreen. No authoring.

## Q24–Q41 · Source compatibility

Preserve existing vault syntax. Verify semantics against upstream with fixtures such as

```md
![[Plan.excalidraw]]
![[Plan.excalidraw.md]]
![[Plan.excalidraw#^elementID]]
![[Plan.excalidraw#^group=elementID]]
![[Plan.excalidraw#^area=elementID]]
![[Plan.excalidraw#area=Section heading]]
![[Plan.excalidraw#^frame=frameID]]
![[Plan.excalidraw#^clippedframe=frameID]]
![[Plan.excalidraw|600x400]]
![[Plan.excalidraw|300|left]]
![[Plan.excalidraw|right-wrap]]
![[Plan.excalidraw|static]]
![[Plan.excalidraw|interactive]]
![[Note#^blockref]]{40}
![[Note#Section]]
```

- Distinguish text references from graphical selections. Match upstream bounds, padding overrides, wrapping, clipping, groups and camera constraints. Offer full drawing navigation only when authorized.
- Resolve transcluded text at build time with source wrapping and formatting. Preserve Markdown image, text, interactive scrollable HTML and link representations. Reuse Glint rendering for nested callouts, tables, read-only tasks, code highlighting, footnotes, math, Mermaid, wikilinks, blocks, headings, media and enabled plugin output.
- Resolve inline base64, Embedded Files, attachments, vault-relative and relative paths, remote references, SVG resources and nested targets with fragments, aliases and parameters. Match upstream precedence and Obsidian resolution in source context. Prefer explicit paths. Warn deterministically on ambiguity. Never silently take the first basename. Keep sources unchanged.
- For missing assets retain position, size and rotation with a placeholder. Warn with source and element ID in local diagnostics. Strict mode can fail the build. Use a shared resolver with branch-local cycle detection and configurable depth 8. Stop only affected branches, retain authorized links and report the chain safely.
- Keep image embeds still. Activate interactive nested viewers individually with independent cameras. Escape returns focus to parent. Support both Canvas directions, images, GIF, SVG, audio, video, PDF, nested drawings, sites and provider-specific media such as YouTube and Vimeo. Match thumbnails versus players. Lazy-load without autoplay. Offer safe external fallback for blocked frames.
- Preserve PDF pages, crops, transforms, drawing overlays and interactive navigation where applicable. Use local PDF support as needed. Prefer valid saved math and Mermaid visuals, regenerate from source safely when required. Honor verified viewer frontmatter and metadata, including export, font, link, embed, theme, frame and slide options. Ignore editor settings. Never execute vault scripts, macros or automation.

## Q42–Q61 · Visual fidelity

- Evaluate the exact upstream fork and dependencies. Pin compatible versions. Choose SVG, Canvas, HTML and CSS by measured fidelity. Preserve coordinates, dimensions, origins, rotation, seeds, randomness, roughness, strokes, fills, rounded corners, arrows, bindings, elbows, pressure, nested groups, frames, clipping, stacking, opacity, cropping and flipping. Preserve required binding data. Exclude deleted and editor-only content.
- Auto theme honors explicit drawing settings then site theme. Match upstream dark conversion for custom colors and image exceptions. Avoid blanket inversion. Retain explicit and image backgrounds, use container for transparency, follow upstream defaults and omit editor grids unless intended. Offer Auto, Light, Dark and Original locally in standalone/fullscreen. Switch live without losing camera, focus, fullscreen or scroll. Preserve media state where possible.
- Inventory modern and legacy fonts. Bundle permitted fonts with notices. Allow configured and discovered custom fonts only from publication-approved locations. Never scan system or private settings. Wait for fonts, match upstream measurement, bound and rotated text, arrow labels, multiline layout, alignment, line height, wrapping, Unicode, emoji, RTL and CJK. Warn on substitution and preserve bounds.
- Preserve original image resolution by default. Make lossy optimization opt-in. Support safe GIF, animated WebP, SVG and video with reduced motion preferences. Keep vectors sharp and adapt Canvas resolution to pixel ratio and zoom within memory limits.
- Reproduce link indicators and embedded note appearance. Isolate viewer styles from Glint CSS and use Glint styling as fallback. For unknown elements try saved visuals, compatible rendering, then placeholder with warning. For drawing failures optionally use a matching authorized sanitized SVG export, then PNG, then placeholder. Disclose lost interactivity.

## Q62–Q78 · Publication and safety

- Apply Glint publish, draft, exclusions, indexing, embedding and password rules before rendering, copying, caching or indexing. Use appropriate asset/document policy for raw files. Include eligible dependencies automatically. Never promote private notes through references. Use Glint's authorized access flow for protected content. Omit denied titles, paths, metadata and content everywhere, including previews. Show generic placeholders.
- Enforce known private provenance even for inline assets. Treat untraceable self-contained data as part of its public drawing and document this limitation. For separately authorized partial publication emit only permitted subset data. Clipping alone cannot enforce access. Otherwise deny the embed.
- Sanitize HTML, SVG, handlers, resource URLs and active content. Use explicit activation and restrictive sandbox permissions for HTTPS websites. Support optional allowlists. Restrict forms, downloads, popups, parent access, navigation and device permissions. External sites may still perform their own actions. Offer browser navigation for full interaction.
- Load local content normally and remote HTTPS images lazily with restricted referrers. Load eligible third-party frames and players when an interactive drawing opens and external embeds are enabled. Disable remote fonts, remote viewer scripts and remote drawings by default. Offer a switch disabling external embeds. Add no telemetry, fingerprinting or remote error reporting. Preserve site analytics policy.
- **Q71 revision** Keep internal navigation and HTTP(S) browser links. Never invoke Obsidian or offer an app-launch fallback. Resolve recognized obsidian://open and safe advanced-uri document targets into authorized Glint routes only. Never run commands. Mark other Obsidian targets unresolved. Block file, javascript, data navigation and unknown custom schemes. Permit validated internal data assets. Preserve explicit mailto and tel links under normal site policy. Apply checks to decoded destinations, nested content, context menus and new tabs.
- Confine reads to approved roots including symlink resolution. Bound input, decompression, elements, pixels, dependency count, recursion and processing time with configurable benchmark-informed limits. Isolate failures unless strict. Remote fetching is off by default. Any explicit opt-in requires destination and redirect validation, allowlists, size limits, timeouts and cache.
- Emit sanitized viewer data by default. Exclude original source files, editing history, deleted payloads, collaboration, session, device, user, absolute paths and unrelated metadata. Retain only necessary IDs, seeds, bindings and custom data. Index permitted visible text, titles and descriptions with element destinations where possible. Exclude hidden data and raw JSON.

## Q79–Q96 · Glint integration

- **Q80 revision** Register obsidian-plugin-excalidraw as opt-in only. Absent or disabled means no viewer assets or new processing. Preserve existing behavior. Prevent accidental raw drawing publication through this integration. If existing disabled behavior exposes raw data, flag the conflict before changing unrelated defaults. When enabled, handle unavailable viewers with authorized previews or placeholders.
- Preserve Glint slug/base path conventions. Drawings/Architecture.excalidraw.md maps to /Drawings/Architecture.excalidraw before site-specific transformations. Prefer Markdown for equivalent compatibility pairs. Report differing collisions before overwriting. Support aliases, redirects, title labels, dedicated explorer icons, folders and tags. Avoid duplicate auto-export entries.
- Integrate graph nodes, deduplicated outgoing links and backlinks for elements, text links, transclusions, drawings and Canvas. Search with icons, snippets, optional previews and target links. Apply sitemap, canonical, description and SEO rules. Prefer explicit Open Graph images. Generate safe cached thumbnails on demand for search, listings, popovers, sharing, loading and no-script fallback.
- Respect locale routing, translations, language switching and base paths. Localize controls and messages while preserving authored content. Reuse the viewer across Canvas nodes, callouts, tables, transclusions, popovers, Bases and other supported contexts. On SPA navigation dispose listeners, workers, media and resources and reinitialize without duplication.

## Q97–Q117 · Architecture and offline operation

- Rust owns detection, parsing, decompression, validation, sanitization, dependency resolution, publication, metadata, indexing, caching and generation. Follow existing unit conventions in rust/obsidian-plugin-excalidraw-rs/src/port.rs and integrate through rust/app. Share validated data across previews, metadata, search and viewer. Browser code owns rendering, composition, interactions, themes, slides and lifecycle. Isolate React if justified.
- A distributed Glint executable must build a synthetic local site offline from empty caches without Node, npm, Obsidian, external browser, reference checkout, DNS, HTTP or downloads. Include required frontend artifacts, fonts and preview capability locally. Development and release tooling may prepare bundles. Treat external URLs as references during normal builds. Offline viewing covers local content. Document network-only resources and explicit build fetch opt-in separately.
- Load standalone immediately, prepare previews near viewport and defer interactive runtime until needed. Avoid initializing 50 embeds at once. Share resources and release idle instances. Deduplicate assets, thumbnails, styles, fonts, data and bundles by content within authorization boundaries. Use separate cacheable files for large/reused data, small safe inline data only when justified.
- Measure culling, adaptive quality during movement and optional workers with fallback. Restore full quality when idle. Preserve layering, bindings, clipping, search and navigation. Track transitive changes through incremental build and live reload. Preserve camera when feasible. Invalidate for source, dependencies, fonts, build theme, config, renderer and permission changes. Remove stale unauthorized output. Preserve seeds, stable ordering and deterministic hashes.
- Target modern Chromium/Chrome, Firefox, Safari, Edge, iOS Safari and Android Chrome. Offer safe static previews and links where available without JavaScript. Audit licenses and preserve notices and version provenance for redistributed code, assets and fonts.

## Q118–Q131 · Configuration and delivery

Proposed minimal configuration following existing Glint mappings, subject to parser verification

```yaml
plugins:
  obsidian-plugin-excalidraw: true
```

Expose advanced options following the actual schema. Default to auto theme, interaction, fullscreen, presentation, click activation, 70vh, depth 8, sandboxed external embeds, lazy loading, thumbnails, non-strict builds and no remote build fetches. Never enable Obsidian launch. Apply security and privacy first, then administrator policy, explicit embed parameters, drawing frontmatter, visual metadata and defaults. Reject invalid options with safe context and accepted values.

[Delivery checklist](TODO.md) defines mandatory testing, evidence and English documentation. Keep SPEC.md, TODO.md and PROMPT.md together. No implementation is implied by this plan.
