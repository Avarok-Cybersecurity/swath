# 07 — How libvips is benchmarked, and what it does on this machine

## 1. The published benchmark (vips-bench)

Repository `github.com/libvips/vips-bench` (no licence file; scripts read only to learn the
recipe, nothing copied), results on the wiki page "Speed and memory use" (00-recon.md).

Test image: built by the driver from a sample image: converted to sRGB, tiled 40 x 30 times
with `replicate`, the top-left **10,000 x 10,000** cut out and written as an **uncompressed tiled
TIFF**, 8-bit RGB (~300 MB). Copies are also written as JPEG, PPM and strip TIFF for the programs
that need them (`jpg-*`, `ppm-*` rows).

Workload per program (input path, output path):

1. load the image;
2. crop **100 px from every edge** → 9800 x 9800;
3. shrink by 10 %: libvips `reduce` with horizontal and vertical shrink **1.111** (≈ 1/0.9;
   pyvips version uses exactly 1/0.9) and **kernel linear** ("bilinear, poor quality but available
   everywhere") → 8820 x 8820;
4. sharpen with a **3x3 convolution**: centre 16, the eight neighbours −1, **scale 8**, offset 0,
   `precision integer`;
5. save (TIFF for the main rows).

Timing: wall clock of the whole process, **fastest of 5 runs**, 2 s sleep between runs, disc
cache not dropped. Memory: peak RSS sampled with `ps` every 10 ms. Threads: libvips' default
(one worker per core; 16 on the Threadripper) plus a separate `1thr-vips-c` row with one worker.

The `vips-cli` row runs three separate `vips` processes that pass `.v` temporaries — this is why
it is 2.2x slower than the C program in the same table. Command shape (our wording of it):

```
w=$(vipsheader -f width in.tif); h=$(vipsheader -f height in.tif)
vips crop  in.tif t1.v 100 100 $((w-200)) $((h-200))
vips reduce t1.v  t2.v 1.111 1.111 --kernel linear
vips conv   t2.v  out.tif mask.con --precision integer     # mask.con: "3 3 8 0" header + 3 rows
```

The library-level programs (vips.c, vips.py, ruby-vips, …) build the same pipeline in one process,
which streams without temporaries.

## 2. The thumbnail benchmark shape people use

- CLI: `vipsthumbnail in.jpg -s 200` (box 200x200, output `tn_<name>.jpg` by default;
  `-s WxH`, `-s 300x` (width only: 4000x3000 → 300x225) / `-s x100` (height only → 133x100),
  `-s 10000@` (8.19: pixel-count target → 115x86), `-m attention` smartcrop, `-a` linear,
  `--vips-concurrency=N`, `-o` / `--path` for output naming, `--no-rotate`, `--vips-profile`),
  or `vips thumbnail in.jpg out.jpg 200`.
- The "libvips is fast" claim for thumbnails rests on shrink-on-load (02 §3): a 5000x5000 JPEG
  is decoded at 1/8 (625x625) then reduced by 3.125, so most of the cost is a partial JPEG decode.
- sharp's published benchmark (sharp docs "Performance", sharp 0.35.0 / libvips 8.18.2, Node 24,
  AWS c8a.xlarge 4x EPYC 9R45 and c8g.xlarge 4x Graviton4, libvips cache off):
  JPEG task = decode 2725x2225 JPEG, lanczos3 resize to 720x588, encode quality 80 —
  sharp 88–90 ops/s (AMD64) / 52–54 (ARM64) vs gm ~21 / ~14, imagemagick 16 / 5.9, jimp 3.4 / 2.2;
  PNG task = 2048x1536 RGBA PNG, premultiply, lanczos3 to 720x540, unpremultiply, PNG level 6 no
  adaptive filtering — sharp ~47 / ~28 ops/s vs jimp ~17 / ~10, gm 13 / 9.5, imagemagick 10 / 4.4.
  This is the benchmark a JS binding of swath would be judged on.

## 3. Reproduction on this machine

Machine: Apple **M3 Max**, 16 cores (`hw.ncpu`), 64 GB, macOS (Darwin 27.2). Shared with other
agents — load average given per run set. Tools: `vips` 8.19.0 (Homebrew), sharp 0.35.6 (libvips
8.18.8, called from node; each timing includes ~50 ms node start-up).

Input generated (scratch only, deleted afterwards): 5000 x 5000 x 3 uchar sRGB, band 0 = band 2
= `0.05 * x`, band 1 = Gaussian noise mean 128 σ 30 (`vips gaussnoise`, `xyz`, `linear`,
`bandjoin`, `cast uchar`), saved as `x.jpg` (`[Q=90]`, 25.6 MB) and `x.tif` (`[tile]`,
uncompressed, 78.7 MB).

Commands (each run 5 times, 1 s sleep between, wall time via `time.time()` around the process):

| id | command |
|---|---|
| cli-bench-jpg / -tif | the three-command recipe above on x.jpg → out.jpg / x.tif → out.tif |
| sharp-bench | `sharp(in).extract({left:100,top:100,width:W-200,height:H-200}).resize(round((W-200)*0.9), null, {kernel:'linear'}).convolve({width:3,height:3,kernel:[-1,-1,-1,-1,16,-1,-1,-1,-1],scale:8}).toFile(out)` |
| thumbnail | `vips thumbnail x.jpg th.jpg 200`; `vipsthumbnail x.jpg -s 200 -o vt_%s.jpg`; `vips thumbnail x.tif th2.jpg 200` |
| resize | `vips resize x.jpg r.jpg 0.5` |
| sharpen | `vips sharpen x.jpg sh.jpg` |
| gaussblur | `vips gaussblur x.jpg gb.jpg 2` |
| codecs | `vips copy x.jpg c.jpg` / `c.png` / `c.webp`; `vips copy x.jpg o.v` (decode only); `vips copy x.tif o.v` |

Results, seconds, **median of 5** (second, quieter session: load 2.87 before / 4.72 after;
first session at load 7.35–10.77 in brackets):

| id | median | (busy session) |
|---|---|---|
| cli-bench-jpg | **0.644** | (0.843) |
| cli-bench-tif | **0.444** | (0.455) |
| sharp-bench-jpg | **0.372** | (0.385) |
| sharp-bench-tif | **0.153** | (0.162) |
| vips thumbnail x.jpg 200 | **0.260** | (0.262) |
| vipsthumbnail -s 200 | **0.262** | (0.263) |
| vips thumbnail x.tif 200 | **0.110** | (0.118) |
| vips resize x.jpg 0.5 → jpg | **0.325** | (0.331) |
| vips sharpen x.jpg → jpg | **0.441** | (0.456) |
| vips gaussblur σ2 x.jpg → jpg | **0.333** | (0.526) |
| jpg → jpg (decode + Q75 encode) | **0.299** | (0.303) |
| jpg → png (compression 6) | **1.563** | (1.579) |
| jpg → webp (Q75, effort 4) | **2.556** | (2.452) |
| jpg decode only → .v | 0.299 | |
| tif decode only → .v | 0.121 | |

Single worker (`VIPS_CONCURRENCY=1`, load ≈ 2.6–3.0): cli-bench-tif 0.516, cli-bench-jpg 0.679,
thumbnail jpg 0.263, resize jpg 0.343 — barely slower, i.e. at this size these jobs are bound by
the single-threaded JPEG/TIFF codec and process start-up, not by the resampler.
Peak RSS (`/usr/bin/time -l`): cli-bench-tif largest child 129 MB; `vips thumbnail x.jpg` 55 MB.

## 4. What swath must beat (suggested headline benchmarks)

1. vips-bench recipe, in-process (crop → reduce 1/0.9 linear → 3x3 integer conv) on a 10k x 10k
   tiled TIFF and on JPEG; compare with sharp (in-process libvips) — 0.153 s for 5k² TIFF here.
2. Thumbnail 5000² JPEG → 200 (0.26 s) — dominated by DCT-scaled decode; a fast scaled IDCT is
   the key.
3. Resize 0.5 lanczos3 and gaussblur σ2 on decoded pixels (exclude codec time to measure the
   kernels), single- and multi-threaded, plus wasm32 single-thread.
4. Encode PNG/WebP are slow in libvips too (1.6 s / 2.6 s for 25 MP) — codec choice matters more
   than pipeline design there.
