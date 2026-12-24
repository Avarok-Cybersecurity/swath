# 6. Benchmark method

How swath, libvips, fast_image_resize and image are timed on the same JPEG workloads. Numbers in the
README, the site and every post are generated from the committed JSON Lines, never typed.

## Contenders (pinned)

| name | what | version |
|---|---|---|
| `swath` | this crate, default thread pool | the commit under test |
| `libvips` | libvips through the `libvips` crate, in-process, its default threads | libvips 8.19.0 (Homebrew bottle), crate 2.3.0 |
| `fast_image_resize` | the fastest pure-Rust resizer (with its `rayon` feature), using `image`'s codecs | 6.2.0 + image 0.25.10 |
| `image` | the `image` crate alone, Lanczos3 / Triangle | 0.25.10 |

## Workloads

| id | what | why |
|---|---|---|
| `thumbnail-400` | file bytes → thumbnail into a 400×400 box → JPEG Q75 | the operation libvips is best known for; headline |
| `vips-bench` | crop 100 px from every edge → shrink 10% (linear) → 3×3 integer sharpen (16 / −1, scale 8) → JPEG Q75 | libvips' own published benchmark shape (`docs/spec/07-benchmarks.md`), with JPEG I/O as its `jpg-vips-c` row |
| `transcode` | decode → JPEG Q75 | codec cost on its own |

Inputs: three CC0 photographs from Wikimedia Commons, 4032×3024 to 5664×4248, pinned by SHA-1
in `bench/fixtures.json` and fetched by `bench/fetch-fixtures.mjs` (not committed). Each also
runs as a PNG made from it by `bench/make-png-fixtures.mjs` (vips 8.19 pngsave at its defaults:
8-bit RGB, zlib level 6, filter none, metadata kept; SHA-1 pinned): thumbnail and vips-bench
still write JPEG Q75 (libvips' benchmark keeps one output format), transcode writes PNG at the
saver's defaults. PNG cells are recorded as fixture `<id>-png` with `"input": "png"`.
Per-stage single-thread timings: `bench/stages.mjs`, see `07-single-thread.md`.

## Harness

`bench/` is a separate Cargo project (it links the system libvips; the library never does). One
process runs one cell: a warm-up, then five timed iterations, printing every sample.
`bench/drive.mjs` runs each cell as five cold processes in random order, takes the median of the
five process medians, records `uptime` before each cell, and writes one JSON line per cell with
the CPU, cores, RAM, OS, rustc and every version above to `bench/results/<run>.jsonl`.
`scripts/bench-charts.mjs` renders the light and dark SVG charts and the README table from the
JSON Lines; CI reruns it with `--check` and fails on any difference.

## Threads

Every contender uses its own default. A second run with one thread for every contender is
published next to it, so the share of the speed-up that comes from parallelism is visible.
