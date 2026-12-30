# Glint architecture decisions

This is the agreed target for the [refactoring roadmap](ROADMAP.md). Some
commands and formats described here are planned. See the [README](README.md)
for current usage. The Q numbers trace decisions back to the design review.

## Product boundaries

**Q1, Q4, Q8, Q9, Q16, Q30.** Glint publishes an Obsidian vault as a fast,
self-hostable static site with minimal setup. Ship a single Rust binary for
ordinary builds. Generate readable HTML and progressively enhance it. Keep
built-in processing native, including Markdown, search indexing, graph data,
Canvas and Bases. Preserve wikilinks, transclusion, callouts, backlinks and
Excalidraw. Evaluate even working features against reader benefit, build cost
and maintenance effort. Breaking changes are acceptable with migration guidance.

## Styles and themes

**Q2, Q3, Q5–Q7, Q17, Q18.** Use native CSS, including nesting, custom
properties, cascade layers and modern selectors. Glint assembles named CSS
sources directly, preserving bundling, minification and content hashing.
Each component has a source file. Assembly never needs to split packed CSS
by selector text or replace rules by byte range.

```css
@layer reset, base, components, plugins, theme, overrides;
```

For normal declarations, later layers win. Put project component rules in
the overrides layer before global custom rules. Keep unlayered rules and
`!important` in the cascade tests because they follow different precedence
rules. A local component stylesheet augments the built-in component. Users
should only need to write the rules they want to change.

**Q19, Q20, Q22, Q23.** Embed the default theme. Allow named themes under
`themes/<name>/` with `theme.yaml` and optional `style.css`. Use one shared
design system for light and dark modes. Expose semantic variables such as
`--color-background`, `--color-surface`, `--color-text`, `--color-text-muted`,
`--color-border`, `--color-accent`, `--color-link` and `--color-highlight`.
Migrate old color names according to their use in each component.

| Existing input | Migration target |
| --- | --- |
| `overrides/styles/` | Move project rules into `assets/styles/` |
| `overrides/static/` | Move files into `static/`, checking for collisions |
| `custom.scss` | Convert Sass syntax to CSS in `assets/styles/custom.css` |
| Component `style.scss` and `extra.scss` | Merge desired differences into `components/<name>/style.css` |
| Replaced internal base, syntax or popover sources | Express differences through theme variables and project CSS |

A file rename alone cannot convert Sass expressions, imports or mixins.
Preserve responsive thresholds and check both color modes. Diagnose obsolete
inputs with their replacement paths. Keep SCSS highlighting in code samples.

## Configuration

**Q13, Q21, Q24–Q26.** Generate minimal configuration by default. The full
English template includes comments, every built-in plugin (even disabled ones) and every
public option. Comment out examples for optional values without a default.
Keep minimal input valid. For the same project, both generated forms must
resolve to identical behavior, including publication filters.

| Planned command | Result |
| --- | --- |
| `glint create` | Only essential project settings |
| `glint create --full` | Complete commented configuration |
| `glint config migrate --dry-run` | Preview migration effects without writing files |
| `glint config show` | Effective project configuration |
| `glint config validate` | Diagnostics and a failing exit status on errors |
| `glint config defaults` | Complete default configuration |
| `glint config schema` | JSON Schema for editors |

**Q27–Q29.** Derive defaults, validation, schema and reference documentation
from one definition. Report unknown names, wrong types and invalid values
with the file, location where available, and a suggested correction. Avoid
printing secret values in diagnostics or configuration reports.

Use one public plugin mapping. Built-ins use short names and local plugins
use `./plugins/<name>`. Preserve explicit enablement, options, layout and
numeric execution order. When migrating lists, compare the effective plugin
set because omitted keys may inherit enabled defaults. The build parser
rejects legacy lists and prefixes. The migration reader retains them for
inspection. Migration tests cover disabled entries, equal priorities and
publication rules. The renderer indexes enabled entries after resolving
execution order. The ordered list remains the source for hook execution.

## Browser behavior

**Q10–Q12, Q15, Q33.** Keep SPA navigation and popovers enabled by default.
Links work with JavaScript disabled. Prefetch internal links on intent by
default, with an off switch. Deduplicate requests, cap concurrency and respect
data-saving preferences. Analytics requires explicit configuration.

Load search on interaction, graph on visibility or interaction, and document
viewers only when matching content appears. Cover initial loads, SPA transitions
and popovers. Clean up listeners between navigations. Disabled features ship
no dedicated browser scripts, styles or data. Keep shared dependencies when
another enabled feature needs them.

## Plugin boundaries and compatibility

**Q14.1–Q14.5, Q32.** Keep one `plugin.yaml` per plugin. Styles, browser
scripts and build modules are optional. Keep existing Node hooks working
during the transition. An embedded WebAssembly runtime and Rust SDK are optional
research for transformations, virtual pages and generated files. The first
compatibility target is `preMarkdown`, `transformMarkdownAst` and
`postMarkdown`.

Resolve the project and enabled local manifests once per build. Keep disabled
entries for asset selection. Widgets, browser modules and hooks share merged
options, with project values taking precedence. Use the same configuration
and manifest bytes for cache keys and retries. Resolve fresh inputs on the
next watch rebuild. Hook dispatch owns ordering, result validation and error
context. The Node runner owns subprocess execution and JSON transport.

The host must enforce permissions. A manifest requests access and the project
owner grants it. Deny filesystem and network access by default. Distinguish
generated output from vault writes. Protect unpublished content, reject
output collisions and path escapes, and bound execution time and memory.
These controls are requirements for WASM. Existing Node hooks run as trusted
local code. Retire Node hooks only after migration and parity tests pass.

**Q31, Q34, Q35.** Use Glint names internally. Preserve licenses, attribution
and the [baseline inventory](rust/app/baseline/README.md). Remove redundant
loaders, obsolete formats and proven dead code in reviewable phases. Keep
existing output locations and reader experience unless an approved change
explicitly affects them.
