# Quartz documentation parity

| Baseline | Configuration |
| --- | --- |
| Primary | Quartz's public `docs/` and `quartz.config.default.yaml` |
| Secondary | The same docs using `quartz/cli/templates/docs.yaml` |

[`quartz.env`](quartz.env) pins version 5.5.0 at
[`ec550518`](https://github.com/jackyzha0/quartz/commit/ec55051880c91264d6fa1627448aee2d827b83e8).
Setup fetches Quartz and its locked dependencies into ignored paths, then
generates the browser assets, locale data, and reference adapters.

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
