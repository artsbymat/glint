# Glint roadmap

## Open checks

- **Plugin options.** Compare the generated [settings index](docs/content/3%20Customize/Plugin%20Settings.md) with the options each built-in reads. Check default values, nested settings and validation errors.
- **Browser assets.** Extend `tests/disabled-assets.py` beyond its seven switches. Check that disabling one component keeps shared assets available to the others.
- **Graph performance.** Measure the time to display a working graph with the external libraries loaded. Record immediate navigation separately from navigation after hover or keyboard focus. Use the [browser baseline](tests/BASELINE.md) for comparison.
- **Release packages.** Run the packaged CLI on each supported platform. Create a project, preview it and check the bundled license files. Run the syntax highlighting comparison with the external Shiki corpus available.
- **Excalidraw.** Finish the [browser and device checks](docs/plans/obsidian-plugin-excalidraw/TODO.md).

## Regression checks

Compare clean and incremental builds when a public note becomes private.
Check direct URLs, search, graph, backlinks, RSS, sitemaps and social previews
for stale content. The [garden fixture](fixtures/garden/) covers drafts,
unlisted notes and encrypted pages.

Use the [baseline measurements](tests/BASELINE.md) to investigate changes
over 5% in cold or incremental build times. Compare release builds on the
same machine with the same fixture, toolchain and cache state.

## Optional research

Consider a WASM plugin runtime only if a concrete plugin exposes a measured
limitation in the Node runner. Before proposing a Rust SDK, compare Wasmi
and Wasmtime on a transformation and a page generator. Measure binary size,
startup time, memory and throughput. Test filesystem access, resource
limits, malformed results and deterministic output.
