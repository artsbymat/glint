# Glint build and browser baseline

The reference binary was built at `f6df4ac` with rustc 1.100.0 on Linux
x86-64 using the locked release profile. It occupied 41,301,608 bytes.
Use the same filesystem, hardware and build options for comparisons.
Keep generated reports and screenshots outside the checkout.

## Reproduce the measurements

Run from the repository root. The Linux build harness uses Python 3 and
`wait4` for per-process peak resident memory. Run benchmarks separately
from tests and other workloads.

```sh
cargo build --locked --release --manifest-path rust/app/Cargo.toml --bin glint
bin="$PWD/rust/app/target/release/glint"
python3 tests/publication-baseline.py "$bin"
python3 tests/build-baseline.py "$bin" --sizes 100 1000 --compare
python3 tests/build-baseline.py "$bin" --sizes 10000
mkdir -p rust/.test-output
TMPDIR="$PWD/rust/.test-output" python3 tests/build-baseline.py "$bin" --sizes 50000
```

Each trial creates a fresh vault from [the benchmark configuration](../fixtures/benchmark/glint.config.yaml).
Each note has three distinct outgoing wikilinks, seed 42, fixed dates and no
attachments. The cold build starts with an empty Glint cache and destination.
The warm build reuses both, then the edit appends one line to the first note.
OS filesystem caches are left intact. Timings include process startup and
exclude input generation and inventory. Social previews are skipped for
timing and enabled for publication checks. For binaries supporting
`create --full`, add `--templates` to the publication check to compare the
two generated sites byte for byte with a fixed clock. The JSON lines report minimum,
median and maximum for seconds, peak KiB and output bytes over five trials.

## Build results

Times are median seconds with the observed range in parentheses. Peak memory
and output size are cold medians. The first three sizes used tmpfs. The stress
test uses a disk-backed directory because of the larger cache.

| Notes | Cold | Warm | One edit | Peak KiB | Output bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.118 (0.089–0.125) | 0.089 (0.087–0.090) | 0.063 (0.062–0.095) | 51,660 | 2,994,701 |
| 1,000 | 0.425 (0.421–0.441) | 0.241 (0.215–0.246) | 0.224 (0.216–0.250) | 90,532 | 19,614,998 |
| 10,000 | 3.425 (3.338–3.470) | 1.828 (1.799–1.844) | 1.823 (1.788–1.832) | 272,028 | 186,322,508 |

The 50,000-note stress run overlapped other tests. Its cold median was
22.624 seconds (18.874–52.585), warm median 22.202 (16.678–30.609)
and edit median 26.206 (11.477–44.789). Cold peak memory was 1,141,768 KiB
and output occupied 929,526,478 bytes. Use these results for capacity
planning only. Repeat on an idle disk before attributing delays to Glint.

At 1,000 notes, disabling backlinks, search or graph individually yielded
cold medians of 0.428, 0.407 and 0.418 seconds. Their output sizes fell by
355,737, 1,128,118 and 2,679,843 bytes respectively. The time ranges overlap.
Use the 10,000-note case for the provisional 5% regression check and repeat
noisy comparisons before drawing conclusions.

## Browser measurements

Install the locked development dependencies and Playwright Chromium.
In one terminal, start a loopback server from a temporary project.

```sh
bin="$PWD/rust/app/target/release/glint"
project=$(mktemp -d)
cp fixtures/benchmark/glint.config.yaml "$project/"
cp -R fixtures/layout-and-spa "$project/content"
(cd "$project" && "$bin" build --serve --port 18234 --no-og -o layout)
```

In a second terminal at the repository root, run the browser harness.

```sh
node tests/browser-baseline.mjs http://127.0.0.1:18234/ "$(mktemp -d)"
```

Each viewport and color mode gets five fresh Chromium contexts with external
requests blocked. Keep the same Glint server and browser version for consistent
compression. Transfer sizes come from same-origin Resource Timing entries at
network idle, including headers. Navigation measures the interval from a link
click to observing the destination heading, including Playwright polling.

| Width | Mode | Median total bytes | Median JS bytes | Navigation ms (median and range) |
| ---: | --- | ---: | ---: | ---: |
| 1440 | light | 374,880 | 256,552 | 29.6 (28.4–43.4) |
| 1440 | dark | 374,880 | 256,552 | 24.5 (20.8–32.0) |
| 390 | light | 374,880 | 256,552 | 40.4 (28.5–41.7) |
| 390 | dark | 374,880 | 256,552 | 30.0 (28.6–33.5) |

## Phase 3 comparison

Five release trials on the same 10,000-note tmpfs workload gave the following
times. These cumulative measurements include phase 2 CLI changes. The workload
uses built-ins only, so it checks general build cost without measuring the
benefit of sharing local plugin manifests.

| Build | Median seconds | Range | Change from phase 1 |
| --- | ---: | ---: | ---: |
| Cold | 3.527 | 3.376–3.589 | +3.0% |
| Warm | 1.852 | 1.852–1.865 | +1.3% |
| One edit | 1.857 | 1.840–1.880 | +1.9% |

The release binary occupied 41,576,408 bytes. Cold peak memory was 272,332 KiB
and output size remained 186,322,508 bytes. All three medians stayed within
the provisional 5% budget.

## Phase 4a audit at b8609e0

Repeating the browser procedure before edits gave 374,880 bytes total,
256,552 JS and 76,396 CSS in every trial. No resource URL repeated before
network idle. Median click times were 32.4 and 27.0 ms on desktop and
34.5 and 30.7 ms on mobile (light then dark).

The postscript imports search (108,048 source bytes) and graph (23,792)
before SPA startup even when untouched. Search binds initialization to
both nav and render. Graph starts immediately, resets on prenav and replaces
document handlers but binds buttons again on render. Inspect repeated
renders separately from initial network counts. Analytics is absent.
Excalidraw runtime files are conditional on plugin enablement, while its
bootstrap and CSS join shared bundles when enabled. Diagram toolbar handling
is present even without a diagram. Viewport prefetch scans all anchors and
reads the index. Its two-request limit and data-saving check do not cover
focus, hover or pointerdown. Per-feature CPU times, viewer transitions and
disabled CSS isolation still need separate verification.

## Phase 4 browser comparison

With the same server settings, fixture, cache isolation and five contexts per
row, the release candidate after sharing popover requests measured 248,450
bytes total, 152,287 JS (40.6% less), 76,396 CSS and zero repeated initial
URLs in each trial. The binary was 41,619,272 bytes.

| Width | Mode | Phase 4a median ms | Intent median ms | Intent range ms |
| ---: | --- | ---: | ---: | ---: |
| 1440 | light | 32.4 | 37.7 | 30.8–67.0 |
| 1440 | dark | 27.0 | 34.6 | 32.0–41.7 |
| 390 | light | 34.5 | 35.2 | 33.2–40.8 |
| 390 | dark | 30.7 | 33.8 | 30.9–42.6 |

The original viewport mode had already fetched the destination before the
click. An immediate click with intent mode includes the network round trip.
Tracing also found that mouseenter started a preview request before focus.
Waiting for sustained hover and sharing the request reduced desktop medians
from 51.7 and 56.3 ms in the first lazy build. Instant clicks remain slower.
All four screenshots matched phase 4a byte for byte.

Run these additional checks with the served fixture and release executable.

```sh
node tests/intent.mjs http://127.0.0.1:18234/
node tests/lazy-widgets.mjs http://127.0.0.1:18234/
node tests/subpath.mjs "$bin"
```

Playwright also covered responsive layout, tag and text search, SPA, nested
popovers, graph tags, mobile TOC, Bases, Canvas movement (default theme),
Excalidraw embeds, viewer and interaction, Lightbox, Explorer, page index
and multilingual navigation. The graph test substitutes rendering libraries.
The transfer measurements exclude external traffic and do not measure CPU
time or prove disabled CSS isolation.

## Native styles and themes

Run `node tests/theme.mjs rust/app/target/release/glint` for the default
and a synthetic named theme, plugin and project precedence, unlayered and
important rules, both modes, and overflow at 390, 799–801, 1199–1201 and
1440 pixels. The four browser captures had zero differing pixels against
the pre-refactor captures. Phase 6 measured 254,683 bytes total, 152,364 JS
and 82,552 CSS with no repeated initial URLs. The more explicit CSS and
semantic names cost 6,156 bytes over phase 4. Desktop navigation medians
were 35.5 and 38.0 ms and mobile medians 35.4 and 36.6 ms (light then dark).

## Phase 7 verification

Five isolated runs on the original 10,000-note workload first measured
3.7595 s cold, 1.8060 s warm and 1.8310 s after one edit. Cold time exceeded
the original budget. Rebuilding `f6df4ac` on the same host and repeating
both measurements gave the following medians in seconds.

| Revision or change | Cold | Warm | One edit |
| --- | ---: | ---: | ---: |
| Original phase 1 reference | 3.4250 | 1.8280 | 1.8230 |
| Phase 1 rerun | 3.7717 | 1.8427 | 1.8537 |
| Phase 7 before cache changes, rerun | 3.8057 | 1.8179 | 1.8394 |
| Parallel output checksums | 3.6576 | 1.6649 | 1.6808 |
| Parallel input checksums and output copies | 3.6248 | 1.5467 | 1.5598 |
| Indexed plugin lookup, `310c831` | 3.4409 | 1.5597 | 1.5591 |
| Final release build, `9368d0d` | 3.4234 | 1.5605 | 1.5746 |

The final runs used the original fixture and tmpfs. The original phase 1
reference remains the basis for the 5% budget.

| Build | Range (s) | Median change | Median peak KiB | Output bytes |
| --- | ---: | ---: | ---: | ---: |
| Cold | 3.4139–3.4636 | -0.05% | 278,504 | 186,323,568 |
| Warm | 1.5353–1.5767 | -14.6% | 260,820 | 186,323,568 |
| One edit | 1.5337–1.5834 | -13.6% | 272,260 | 186,323,660 |

Cold median peak memory changed by +6,476 KiB and output by +1,060 bytes.
The highest cold peak was 279,700 KiB. The Linux release binary measured
40,694,136 bytes before stripping, down 882,272 bytes from phase 3.
The local packaging test produced a 33,199,224-byte stripped executable
and a 15,196,360-byte archive including the notices. No release was published.

### Browser results

Five new Chromium contexts per row used the phase 4a fixture and settings.
Initial JS fell from 256,552 to 152,364 bytes (40.6%). CSS rose from
76,396 to 82,552 bytes. Total transfer fell from 374,880 to 254,683 bytes
(32.1%). No initial URL repeated. ImageMagick reported zero different
pixels in all four desktop and mobile comparisons.

| Viewport | Mode | Phase 4a median ms | Final median ms |
| --- | --- | ---: | ---: |
| 1440 × 900 | Light | 32.4 | 36.4 |
| 1440 × 900 | Dark | 27.0 | 33.5 |
| 390 × 844 | Light | 34.5 | 37.9 |
| 390 × 844 | Dark | 30.7 | 37.2 |

Immediate clicks can arrive before intent prefetch starts. The default
saves speculative transfers at the cost of latency on these clicks.
Run `node tests/browser-lifecycle.mjs URL` alongside the browser harness.
After six search and navigation round trips the global listener totals
stayed at 6 on window and 51 on document. This check does not measure
detached elements, individual handler identity or per-widget CPU cost.

Run `python3 tests/disabled-assets.py "$bin"` to verify a cached rebuild
with seven features switched off, including shared metadata retention.

Five runs of `tests/lazy-widgets.mjs` measured median Chromium script time
of 13.4 ms from the search shortcut to the active dialog and 4.4 ms from
viewport expansion through graph import and network idle. These are page
script time deltas during the interactions. External rendering libraries
were blocked, so this excludes full graph drawing and simulation.
