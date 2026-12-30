# Glint refactoring roadmap

These phases implement the [architecture decisions](ARCHITECTURE.md).
Seven phases are planned. WASM research is optional. Commands outside the
baseline that describe new CLI behavior are proposals until shipped.
Land changes in small, independently testable steps. Keep intermediate builds
usable and include migration notes for user-facing changes. Record intentional
output differences before updating fixtures.

## Checks for every phase

- Compare clean and incremental builds against expected publication rules.
  Test drafts, unlisted notes, encrypted notes and a previously public note
  made private. Check direct URLs separately from discovery through search,
  graph, backlinks, RSS and sitemaps. Inspect HTML, JSON, social previews and
  stale output for unintended disclosure. Never accept a privacy regression.
- Keep ordinary builds working with the Rust binary alone. Track release
  binary size and explain significant increases.
- Use provisional budgets of at most 5% slower cold and incremental builds
  relative to phase 1. Calibrate against measured variance in phase 1 and
  document any revisions. Investigate regressions before merging.

## 1. Establish the baseline

Build the current CLI from the repository root and run the Rust suite.
See the [baseline report](tests/BASELINE.md) for reproducible measurements
and publication checks.

```sh
cargo fmt --manifest-path rust/app/Cargo.toml --all -- --check
cargo test --locked --manifest-path rust/app/Cargo.toml
cargo build --locked --manifest-path rust/app/Cargo.toml --bin glint
bin="$PWD/rust/app/target/debug/glint"
out=$(mktemp -d)
(cd fixtures/site && "$bin" build --no-og --output "$out/site")
```

Record toolchain, build profile, fixture and cache state. Compare like-for-like
cold and warm builds, emitted bytes, browser transfers and navigation latency.
Capture desktop and mobile layouts in both color modes. Keep generated output,
caches and browser captures outside tracked files.

For performance measurements, use a locked release build on the same machine
and report medians and ranges across at least five runs. Generate reproducible
synthetic vaults of 100, 1,000 and 10,000 notes, plus a 50,000-note stress
case. Record the seed, link density and attachment mix. Measure elapsed time,
peak memory, output size and the cost of backlinks, search and graph generation.

Use a fresh output and empty `--cache-dir` for each cold run. Reuse that
cache for an unchanged build and a single-note edit. Restore the fixture
between trials. Record initial JavaScript transfer on a plain page with
a fresh browser cache and fixed compression settings.

## 2. Unify configuration

### 2a. Starter templates and validation

Keep the publishing choice explicit in the compact template and include
plugin switches and layout in `glint create --full`. Make analytics opt-in.
Check equivalent settings and rendered output with identical project inputs.
Expose the starter template through `glint config defaults`, editor hints
through `glint config schema` and project checks through `glint config validate`.

### 2b. Complete the option definitions

Extend the shared definitions to every registered built-in and public option.
Generate reference documentation, commented examples and editor hints.
Keep only essential settings in the minimal template. Test typo suggestions,
invalid types, disabled plugins and local options. Verify full coverage
against the plugin registry.

### 2c. Inspect and migrate existing projects

Add `glint config show` and `glint config migrate --dry-run` to inspect
resolved settings and preview changes without writing files. Report changes
to enabled plugins, execution order and publication rules. Redact secrets
from reports and diagnostics. Keep legacy inputs working through migration.

## 3. Simplify the plugin pipeline

Resolve effective configuration and validated manifests once per build.
Share plugin settings across assets, widgets and hooks. Preserve layout,
ordering, error context and watch reloads. Separate hook dispatch from the
Node runner. Exercise all three hooks with `fixtures/build-hooks`. Compare
incremental output against a clean build after plugin changes.

## 4. Optimize navigation and browser assets

Keep SPA fallback links working. Implement intent prefetch and lazy loading.
Run the SPA, nested popover, graph, mobile TOC, Bases and Excalidraw browser
tests against served synthetic fixtures. Navigate from a plain page to a page
with embeds and back. Check keyboard access, history, scroll position,
duplicate requests and disabled-feature assets. Compare transfers and
navigation latency against phase 1.

Measure existing prefetch and loading behavior before changing it. Target
at least 20% less initial JavaScript transfer on the phase 1 plain page,
subject to baseline calibration. Disabled features must ship zero dedicated
scripts, styles or data. Verify ordinary links with JavaScript disabled.

## 5. Convert styles to native CSS

Migrate one component end to end first, including bundling, overrides,
watch reloads and hashing. Use the verified approach for the remaining
sources. Convert baseline, project, theme, plugin and component SCSS sources and
scaffolds. Replace Sass-only constructs and retain the compiler while
legacy inputs still depend on it.
Update watch mode, cache invalidation, tests and examples.
Verify minification preserves nesting, selector whitespace and media queries.
Confirm stylesheet changes invalidate content hashes.

## 6. Simplify themes and component customization

Assemble explicit CSS layers and embed the default palette. Replace packed
CSS slicing with additive component rules. Complete the path migration in
the architecture document. Test an uncustomized site, a named theme and
conflicting component and global rules. Check the existing layout boundaries
at 799–801 and 1199–1201 pixels with the layout and SPA browser test.

## 7. Retire legacy interfaces

Migrate fixtures and documentation before removing list syntax, legacy
prefixes, obsolete override paths and compatibility code. Compare old and
new publication sets and plugin order. Ensure outdated projects receive
actionable errors. Review notices separately from internal renaming.

Require migration previews and equivalent publication sets, plugin order
and rendered layouts before removing each compatibility path. Remove the
Sass compiler once its last caller is gone. Rename internals as related
modules change and preserve attribution.

## Completion criteria

Finish the refactor when all seven phases pass their regression checks,
the calibrated budgets are met, migration instructions work on legacy
fixtures and ordinary builds require neither Node nor a Sass compiler.
Publish the before-and-after measurements with the migration notes.

## Optional research into WASM plugins and a Rust SDK

Start only when concrete plugin use cases and measurements of the Node
runner justify evaluating an embedded runtime. Define compatibility needs
and prototype one representative plugin before committing to an SDK.
Record a decision to proceed or stop based on benefits and maintenance cost.

Compare Wasmi and Wasmtime on binary size, startup time, memory and build
throughput. Port a transformation and a page or file generator. Test denied
access, path traversal, resource limits, malformed results and deterministic
output. If adopted, document the runtime choice, SDK and migration path.
Removing Node support requires a separate release decision after
compatibility and migration checks pass.

## Implementation checkpoints

- Parts 1–3 are in the history through `b8609e0`. Public option coverage
  remains a separate audit from basic plugin registry coverage.
- Parts 4a–4d introduced browser measurements, intent prefetch, conditional
  widget imports and regression tests. Immediate clicks still include a
  request. See the [measurements](tests/BASELINE.md) for the tradeoff.
- The synthetic [garden fixture](fixtures/garden/) exercises modern project
  inputs. Run `python3 tests/garden.py PATH_TO_GLINT` to check publishing.
- Parts 5 and 6 migrated the renderer to native CSS sources, additive
  component styles, semantic colors and named layers. The default palette
  is embedded. Browser checks through `461f2f6` include both modes and all
  prescribed layout boundaries.
- The site fixture migration assigns explicit execution orders and disables
  eleven omitted defaults. With identical source timestamps and a fixed
  clock, the list and mapping builds emitted 166 byte-identical files.
  Migration reports can still flag inherited option and layout differences
  in other projects. Check the effective publication rules before deployment.

- Part 7b restricts legacy plugin lists and prefixes to read-only migration
  and inspection. The editor schema covers the built-in registry, inline
  options, local plugins, font settings, layout groups and page regions.
  Project-specific plugin options remain open. The old inert plugin names
  `content-index` and `crawl-links` now produce migration instructions.
- Part 7c verified a clean Linux source build and a locally packaged archive
  with its license files. The extracted binary created and built a starter
  without a default theme directory. The full Rust suite passed 174 tests.
  The external Shiki corpus was unavailable. Documentation passed strict
  link checks with the two intended publication warnings.
- Run `python3 tests/disabled-assets.py PATH_TO_GLINT` to check removal of
  dedicated resources after disabling seven features. The shared page
  index remains available for Explorer. Use `node tests/browser-lifecycle.mjs URL`
  with the browser baseline fixture to check global listener counts.
  The [baseline report](tests/BASELINE.md) records the performance gates.

- The cache excludes private frontmatter and uses bounded parallel checksums
  and output copies. Indexed plugin lookup brought all three 10,000-note
  medians within the original 5% budget. Initial JS fell by 40.6%.
  Immediate SPA clicks took longer than with viewport prefetch.
- The generated draft 2020-12 schema validated the full defaults, documentation
  and top-level fixture configurations with Ajv 8. The CLI validated them too.

Remaining verification includes real external graph rendering costs,
cross-platform release smoke tests and an exhaustive review of optional
settings beyond the generated reference. The disabled-asset test covers
seven switches and does not establish isolation for every plugin combination.
