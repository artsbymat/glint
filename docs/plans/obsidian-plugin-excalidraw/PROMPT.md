# Codex implementation prompt

Implement the opt-in, read-only Obsidian Excalidraw viewer in this Glint repository. This prompt is for a future implementation session. Read AGENTS.md, [SPEC.md](SPEC.md) and [TODO.md](TODO.md) in docs/plans/obsidian-plugin-excalidraw before editing. The two companion documents are part of this instruction. Apply all approved decisions Q1–Q131. Work through M0–M6 in dependency order, update the checklist with evidence, and continue through verification and documentation. Preserve unrelated user changes.

## Start with evidence

Inspect the actual Rust workspace, baseline, fixtures/site/glint.config.yaml, rust/app/src/units/pipeline.rs, publication rules, Canvas viewer, SPA lifecycle, asset packaging and test conventions. Record existing behavior and paths. Resolve the supplied Quartz comparison checkout relative to the user's home at ~/.local/source/quartz/obsidian-plugin-excalidraw. Inspect src/parser.ts, src/pageType.ts, src/renderer.ts and src/components. Do not embed this development location in product code or require the checkout to build.

Use https://github.com/zsviczian/obsidian-excalidraw-plugin as the authoritative reference. Identify and pin its actual renderer and fonts. Verify semantics with upstream code and captured Obsidian output. Audit licenses before adoption. Prove offline previews and high-fidelity interactive rendering early. Record tradeoffs and limitations. Do not assume the Quartz SVG implementation or stock Excalidraw reproduces Obsidian.

## Deliver the feature

1. Preserve CLI behavior and existing paths. Put unit logic in rust/obsidian-plugin-excalidraw-rs/src/port.rs following repository conventions and CLI/site generation in rust/app. Validate configuration and inputs at boundaries. Enable only through explicit obsidian-plugin-excalidraw configuration. Verify minimal and advanced mappings. Avoid loading any viewer assets on unaffected pages.
2. Parse raw, Markdown, metadata-identified, compressed and legacy drawings. Resolve embedded files and nested dependencies in context. Honor publication and password boundaries before creating any artifact. Sanitize content and omit private or unnecessary data. Handle malformed, cyclic, missing and oversized inputs gracefully with contextual warnings and strict mode.
3. Match upstream geometry, fonts, colors, themes, frames, links, presentation and embedded content. Provide standalone and inline read-only experiences, partial references, popovers, fullscreen, deep links and independent cameras. Support note transclusions, Canvas, nested drawings, PDF, media, web embeds, math and Mermaid. Preserve intended image versus live representations. Forbid all editing and script execution from the vault.
4. Keep internal navigation and HTTP(S) browser links. Convert safe Obsidian document references to authorized Glint routes. Never invoke Obsidian, including on resolution failure. Apply the same restrictions inside nested content. Sandbox external sites and enforce the specified loading policy.
5. Integrate search, graph, backlinks, aliases, explorer, folder/tag pages, locale routing, previews, SEO, SPA cleanup and live reload. Track dependency and access changes. Remove stale output. Optimize lazy loading, cache sharing and large drawings without losing final fidelity.
6. Ship all core runtime dependencies locally. A normal first build must work offline without warm caches, Node, npm, external headless browsers, Obsidian, network requests or external source trees. Keep remote embeds as references. Separate release tooling from end-user requirements.

## Verify before reporting completion

Use English for code, fixtures and documentation. Keep synthetic cases under fixtures/excalidraw and generated artifacts outside tracked files. Run Cargo formatting and workspace tests, existing regression builds, Playwright interactions, real upstream visual comparisons, security checks, cold offline builds and all performance tiers in TODO.md. Preserve baseline notices. Review changes for secrets, identifiers and machine-specific paths.

Report files changed, working configuration, test commands and outcomes, visual differences, benchmark results, offline evidence, remaining risks and unchecked tasks. Do not substitute self-generated screenshots for verified upstream baselines. If a required environment is unavailable, complete independent work and identify exactly which gates remain unverified. Do not declare completion based on a basic drawing demo.
