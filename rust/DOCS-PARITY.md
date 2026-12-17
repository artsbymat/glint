# Quartz documentation parity

| Baseline | Configuration |
| --- | --- |
| Primary | Quartz's public `docs/` and `quartz.config.default.yaml` |
| Secondary | The same docs using `quartz/cli/templates/docs.yaml` |

[`quartz.env`](quartz.env) pins version 5.5.0 at
[`ec550518`](https://github.com/jackyzha0/quartz/commit/ec55051880c91264d6fa1627448aee2d827b83e8).
The setup command fetches Quartz and its locked dependencies into ignored
paths. It generates the browser and plugin assets, locale data, and the
reference adapters used by the Rust port.

## Compare the sites

Install Python 3 and the comparison dependencies, then build both versions:

```sh
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r rust/requirements.txt
bash rust/setup-quartz.sh
bash rust/compare-docs.sh default
bash rust/compare-docs.sh docs
```

Open `comparison.json` in the run directory printed by the command. The report
covers the file inventory, page content, links, indexes, and social previews.
A completed comparison can report differences.

For browser checks, install Chromium with `npx playwright install chromium`.
Set `run` to the comparison directory and use the same profile for the builds
and capture.

```sh
node rust/visual-regression.mjs --profile default \
  --js-dir "$run/js" --rs-dir "$run/rs" --out "$run/visual" \
  --pages index.html,base.base.html --repeat-pages base.base.html
python3 rust/visual-regression-compare.py \
  --capture-dir "$run/visual" --out "$run/visual-report"
node rust/browser-interaction.mjs --profile default \
  --js-dir "$run/js" --rs-dir "$run/rs" --out "$run/interaction"
```

Omit `--pages` for a full screenshot run. The capture stabilizes graphs using
D3's default initial positions and 300 synchronous force ticks. Browser checks
serve bundled fonts and libraries from local copies. Requests matching the
D3 7.9.2 URL use the locally installed D3 7.9.0 during capture.

## Baseline results

Both profiles compared 136 pages and 87 redirects. Each build returned 134
content-index entries, and the default profile matched the entire file
inventory. The `docs` preset differed by one stylesheet filename. The
comparison still found content DOM and encrypted-preview differences.

The default desktop light screenshot smoke test matched `index.html` and
`base.base.html` pixel for pixel. SPA navigation, search, and dark-mode persistence also passed
on both sides. An earlier full audit measured 136 of 136
default desktop light pages at or above 99% similarity and recorded 21
equivalent interaction scenarios and two improvements in Rust. The earlier
encrypted demo run passed seven checks.

## Update Quartz and continue the port

1. Run `bash rust/setup-quartz.sh <full-commit-SHA>` to try the new revision.
2. Run the Rust tests and both documentation profiles. Review the output
   differences and browser behavior.
3. Update `quartz.env` and this guide after verifying the new baseline.

Each port crate retains its `rust-anything.json` bridge and Rust implementation.
Setup currently stages CNAME and path oracles. Other units need a fresh oracle
adapter against the pinned upstream before recording. Keep adapters under
`rust/oracle/adapters/` and generate extracted upstream code under
`rust/oracle/generated/`. Keep real notes and machine-specific data out of
inputs, recordings, and reports.

```sh
rust-anything brief rust/cname-rs
rust-anything record rust/cname-rs
rust-anything build rust/cname-rs
rust-anything diff rust/cname-rs
rust-anything gate rust/cname-rs
```

Use the unit diff to diagnose mismatches and the documentation profiles to
measure site-level behavior.
