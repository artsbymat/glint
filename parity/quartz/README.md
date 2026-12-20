# Quartz documentation parity

| Baseline | Configuration |
| --- | --- |
| Primary | Quartz's public `docs/` and `quartz.config.default.yaml` |
| Secondary | The same docs using `quartz/cli/templates/docs.yaml` |

[`quartz.env`](quartz.env) pins version 5.5.0 at
[`ec550518`](https://github.com/jackyzha0/quartz/commit/ec55051880c91264d6fa1627448aee2d827b83e8).
Setup fetches Quartz and its locked dependencies into ignored paths, then
generates the browser assets, locale data, and reference adapters.

Glint's asset build backports the [popover event](https://github.com/jackyzha0/quartz/commit/200a13b0)
and [nested previews](https://github.com/jackyzha0/quartz/commit/1d7e5fac).
The pinned Quartz reference still uses its original popover script. The
backport changes the hashed filenames of Glint's popover module and postscript.
To check the new behavior, build and serve `fixtures/nested-popovers/` and run
`node rust/nested-popovers-test.mjs <base-url>`.

Glint also backports Quartz's [layout breakpoints](https://github.com/jackyzha0/quartz/commit/92c48e9f)
and [SPA head preservation](https://github.com/jackyzha0/quartz/commit/833b423b),
plus the [Search dialog breakpoint](https://github.com/quartz-community/search/blob/main/CHANGELOG.md)
from Search 1.1.6. These backports change the hashed CSS and SPA script
filenames relative to the pinned reference. Build and serve
`fixtures/layout-and-spa/` to run `node rust/layout-and-spa-test.mjs <base-url>`.

Glint also backports [description metadata for generated pages](https://github.com/jackyzha0/quartz/commit/0094f1de)
and [metric-adjusted fallback fonts](https://github.com/jackyzha0/quartz/commit/e56ac230).
Pages without a description omit the description tags and use the title for
`og:image:alt`. The fallback rules change the hashed font stylesheet filenames and
can change the layout before the web fonts load.

## Tweet embeds

A normal Glint build emits a `glint-tweet` element with a link and indexes the fallback label. The browser loads the X widget on demand. To test lazy loading, SPA navigation, transclusion and blocked widgets, serve `fixtures/tweets/content` with the default configuration and run `node rust/tweets-test.mjs <base-url>`. The browser test supplies a local widget stub.

`compare-docs.sh` enables the Cargo feature `quartz-html-parity` for the comparison build only. It keeps the pinned Quartz behavior of fetching oEmbed HTML before extracting text and omits the Glint widget loader. The comparison includes the resulting HTML and content index. Set `QUARTZ_OFFLINE=1` to exercise the fallback blockquote in the Rust comparison build. The upstream reference controls its own network requests.

## Compare the sites

The entry points under `rust/` also work during the migration. Assets,
generated oracle sources, and comparison output use their existing paths.
The setup script calls the asset generators in `rust/`, and the browser
commands below use the existing capture tools.

Install Python 3 and the comparison dependencies, then build both versions:

```sh
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r parity/quartz/requirements.txt
bash parity/quartz/setup-quartz.sh
bash parity/quartz/compare-docs.sh default
bash parity/quartz/compare-docs.sh docs
```

Open `comparison.json` in the run directory printed by the command. The report
covers the file inventory, page content, links, indexes, and social previews.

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

## Pull request checks and baseline promotion

The [PR workflow](../../.github/workflows/pr-checks.yml) checks changes
against the base commit of the pull request. Rust and port changes run the
application tests and tests for any changed port crates. Changes to shared
site code, fixtures, or Quartz tooling also build and compare both profiles.
Documentation-only and release-only changes keep their existing workflows.
The **Glint PR gate** reports success when the plan has no relevant checks.

On a pin change, both the base and the proposed merge build their own pinned
Quartz revision in separate checkouts. Both profiles must complete the
browser smoke scenarios for SPA navigation, search open/close, and dark-mode
persistence. The gate compares the base and proposed Glint-to-Quartz
differences by check and fixture. A newly different fixture is a regression.
Resolved and existing differences remain in the JSON report, and both raw
captures are available as workflow artifacts. Each result identifies the
profile, Glint commits, Quartz commits, and the evidence before and after.

Before promoting a revision:

1. Evaluate the candidate with the three-way report below and review upstream
   changes. Port the selected fixes and features, then open a separate PR for
   the pin change.
2. Review both profile captures, browser evidence, and the
   `quartz-regressions` artifact. Fix a regression or obtain explicit
   maintainer approval for the exact check and fixture.
3. Treat threshold changes as separate reviewed changes with explicit
   maintainer approval. An approval for a fixture does not approve a change
   to a parity threshold.

For a fixture exception, the PR gate uses the approval registry from the
base branch. Have the approval reviewed and merged separately before
re-running the affected PR against that base. Use the scope described below,
with `glint_revision` set to the PR head SHA for this gate, and add a
top-level `fixture` matching the reported fixture. Use direction
`glint-to-candidate` for a pin change and `glint-to-baseline` otherwise.
The approved regression is still recorded in the results.

Repository maintainers can require the **Glint PR gate** in the ruleset for
`main`. Require an independent review for changes to the PR workflow, gate,
comparator, thresholds, and approval registry.

### Run the PR checks locally

From the repository root, compare the selection for two commits:

```sh
python3 parity/quartz/classify-pr.py <base-commit> <head-commit>
cargo fmt --manifest-path rust/app/Cargo.toml --all -- --check
cargo test --locked --manifest-path rust/app/Cargo.toml
python3 parity/quartz/test-pr-checks.py
```

For each changed port crate listed by the classifier, run
`cargo test --locked --manifest-path rust/<unit>-rs/Cargo.toml` if it exists.

For the parity check, use separate Glint worktrees for the base commit and
proposed changes. Enable the comparison Python environment above and use the
capture script from the workspace containing this workflow. Run the following
from each worktree, with `output` set to a distinct directory under the
original workspace's `rust/.parity/`. Include `--browser` for pin promotions.

```sh
bash rust/setup-quartz.sh
npx --no-install playwright install chromium   # Browser smoke only
bash "$tooling/parity/quartz/capture-pr.sh" "$output" --browser
```

Set `tooling` to the absolute path of the workspace containing the capture
script. Then compare the captures from that workspace:

```sh
python3 parity/quartz/check-pr.py "$base_capture" "$head_capture" --browser \
  --out rust/.parity/pr-regressions.json
```

Omit `--browser` for both capture and review on a regular PR. Add
`--approvals` with the registry extracted from the base commit and
`--approval-revision` with the PR head SHA to reproduce the CI exception
review.

## Update Quartz and continue the port

Run the candidate evaluator from the Glint repository:

```sh
bash parity/quartz/evaluate-quartz.sh <full-quartz-commit-SHA> [glint-revision]
```

The evaluator defaults to Glint's current `HEAD`. Commit any Glint changes
you want to evaluate and pass their revision. The detached worktree uses that
revision's setup and comparison scripts. It gets its own Quartz checkout,
dependencies, generated assets, oracle data, and Rust build output.

The command prints the run directory and both revisions. The run directory
contains `revisions.env`, `worktree.log`, `setup.log`, and one log per profile
that ran. Each profile log identifies the directory containing its
`comparison.json`. After successful setup, both profiles are attempted even
if one fails. The evaluator exits nonzero if setup or either comparison
command fails. Logs and partial output remain available on failure. Review
the reports for parity differences even when the evaluator exits successfully.

To report all three comparisons, use the baseline pinned in this checkout
and a candidate SHA:

```sh
python3 parity/quartz/report-quartz.py <full-quartz-commit-SHA> [glint-revision]
```

The command builds the baseline and candidate in separate detached Glint
worktrees, using the same Glint revision for both. It reports Quartz baseline
against Quartz candidate, Glint against Quartz baseline, and Glint against
Quartz candidate, for both profiles. The official documentation remains the
input for these profiles. The synthetic input in `fixtures/parity-report/`
can be built by both generators to check an individual behavior separately.

The printed report directory contains `parity.json`, detailed upstream
comparisons, and evaluator logs. `parity.json` records revisions, profiles,
stable check IDs, status counts, and repository-relative paths to the detailed
reports. A check reports `match`, `different`, or `untested`. Incomplete
comparisons include a reason and the path to any available logs. The command
exits nonzero when an evaluator fails or a check is untested. Differences
remain visible in a completed report. The social preview check uses the
existing comparison's threshold.

Check definitions live in `report-quartz.py`. Add an entry to
`quartz-approved-differences.json` only after approval. Each entry records a
`scope` object containing the report's `direction`, `profile`,
`glint_revision`, `quartz_reference_revision`, `quartz_baseline_revision`,
and the row's `check_id`. Include the approval `reference` and a `reason`.
An approved difference keeps its `different` status.

Run the synthetic report checks with `python3 parity/quartz/test-report-quartz.py`.

Run Rust tests in the candidate worktree and use the profile output directories
for the browser checks above. Review those results before updating
`quartz.env` and this guide.

To clean up after reviewing the output, set `run` to the candidate run
directory printed by the evaluator. Run this from the original Glint checkout.
Removing the worktree deletes its generated assets and comparison output.

```sh
git worktree remove --force "$run/glint"
```

Copy out any reports you want to keep before removing the worktree. The
top-level logs and revision file remain in `run`, which can be deleted once
you no longer need them.

Each port crate retains its `rust-anything.json` bridge and Rust implementation.
Setup currently stages CNAME and path oracles. Other units need a fresh oracle
adapter against the pinned upstream before recording. Keep adapters under
`parity/quartz/oracle/adapters/` and generate extracted upstream code under
`rust/oracle/generated/`. Keep real notes and machine-specific data out of
inputs, recordings, and reports.

```sh
rust-anything brief rust/cname-rs
rust-anything record rust/cname-rs
rust-anything build rust/cname-rs
rust-anything diff rust/cname-rs
rust-anything gate rust/cname-rs
```

Use the unit diff for port mismatches and the documentation profiles for
site-wide differences.
