# Glint refactoring roadmap

These phases implement the [architecture decisions](ARCHITECTURE.md).
All eight phases are planned. Land each phase separately with regression
tests and migration notes for user-facing changes. Keep intermediate builds
usable. Record any intentional output differences before updating fixtures.

## 1. Establish the baseline

Build the current CLI from the repository root and run the Rust suite.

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
caches and browser captures outside tracked files. Include draft, unlisted and
encrypted content checks in the baseline.

## 2. Convert styles to native CSS

Convert baseline, project, theme, plugin and component SCSS sources and
scaffolds. Replace Sass-only constructs and remove the compiler after its
callers migrate. Update watch mode, cache invalidation, tests and examples.
Verify minification preserves nesting, selector whitespace and media queries.
Confirm stylesheet changes invalidate content hashes.

## 3. Simplify themes and component customization

Assemble explicit CSS layers and embed the default palette. Replace packed
CSS slicing with additive component rules. Complete the path migration in
the architecture document. Test an uncustomized site, a named theme and
conflicting component and global rules. Check the existing layout boundaries
at 799–801 and 1199–1201 pixels with the layout and SPA browser test.

## 4. Unify configuration

Implement the shared definitions, complete and minimal templates, config
commands and editor schema. Make analytics opt-in. Compare resolved settings
and rendered output for both templates using identical project inputs.
Test typo suggestions, invalid types, disabled plugins and local options.
Verify the full template lists every registered built-in and public option.

## 5. Retire legacy interfaces

Migrate fixtures and documentation before removing list syntax, legacy
prefixes, obsolete override paths and compatibility code. Compare old and
new publication sets and plugin order. Ensure outdated projects receive
actionable errors. Review notices separately from internal renaming.

## 6. Optimize navigation and browser assets

Keep SPA fallback links working. Implement intent prefetch and lazy loading.
Run the SPA, nested popover, graph, mobile TOC, Bases and Excalidraw browser
tests against served synthetic fixtures. Navigate from a plain page to a page
with embeds and back. Check keyboard access, history, scroll position,
duplicate requests and disabled-feature assets. Compare transfers and
navigation latency against phase 1.

## 7. Simplify the plugin pipeline

Resolve effective configuration and validated manifests once per build.
Share plugin settings across assets, widgets and hooks. Preserve layout,
ordering, error context and watch reloads. Separate hook dispatch from the
Node runner. Exercise all three hooks with `fixtures/build-hooks`. Compare
incremental output against a clean build after plugin changes.

## 8. Prototype WASM and the Rust SDK

Compare Wasmi and Wasmtime on binary size, startup time, memory and build
throughput. Port a transformation and a page or file generator. Test denied
access, path traversal, resource limits, malformed results and deterministic
output. Document the SDK and migration path. Select the runtime from measured
results. Removing Node support requires a separate release decision after
compatibility and migration checks pass.
