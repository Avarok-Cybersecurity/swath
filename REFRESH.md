# REFRESH — crates:libvips (C library; Rust bindings crate `libvips`)

Project name **swath** (crate `swath`, repo Avarok-Cybersecurity/swath, site swath.avarok.net).
Chosen by the owner on 2026-12-23; run by a software-refresher agent started 2026-12-23.

## Status
- [x] Phase 2 name (2026-12-23)
- [ ] Phase 0 recon / Phase 1 provenance (spec agent running)
- [ ] Phase 2 brand
- [ ] Phase 3 design
- [ ] Phase 4 build
- [ ] Phase 5 benchmark
- [ ] Phase 6 repo
- [ ] Phase 7 site
- [ ] Phase 8 release
- [ ] Phase 9 portfolio
- [ ] Phase 10 launch

## Licence verdict (phase 1, provisional until the spec agent confirms the file)
libvips: LGPL-2.1-or-later (weak copyleft) → **full clean room** (references/clean-room.md §1).
- Implementer: this software-refresher agent and every implementation subagent it spawns. None
  opens libvips' source (GitHub, tarballs, Homebrew sources, wasm-vips sources, the `libvips`
  crate's generated bindings beyond its public docs.rs signatures). The installed `vips` binary
  and sharp's prebuilt libvips are used only as black-box oracles.
- Spec agent: a separate Opus agent briefed with clean-room.md §2; writes `docs/spec/` and
  `docs/spec/SOURCES.md`, committed before any implementation.
- Standards and papers are fair for everyone: ITU-T T.81 (JPEG), JFIF, W3C PNG 3rd ed. / RFC 2083,
  RFC 9649 (WebP), ICC.1, IEC 61966-2-1 (sRGB), CIE 15 (Lab), Lanczos/Keys (1981) bicubic.

## Phase 2 — name (2026-12-23)
crates.io API answered 429 for every query (other agents); checked the sparse index instead
(`index.crates.io`, 404 = free).
| Candidate | crates index | Avarok-Cybersecurity/<n> | <n>.avarok.net | npm @avarok/<n> | note |
|---|---|---|---|---|---|
| tessera, tesserae, tessel, pixelflow, mosaica, imgflow, scanline, stipple, loupe, vitrail, sluice, weir, runnel, tessellate | taken | free | empty | free | |
| tilewise, tilery, pixflow, tilepipe, swathe, tilework | free | free | empty | free | weaker |
| **swath** | free | free | empty | free (unscoped `swath` unpublished 2023) | chosen: a strip of an image processed at a time; evokes the demand-driven region pipeline. Web search "swath rust crate image processing": no crate of that name. PyPI `swath`: free |
No libvips-, vips- or sharp-like names (clean-room.md §3).

## Phase 0 / 1 — recon and provenance (2026-12-23)
Spec agent (separate Opus agent, clean-room.md §2 brief) finished; its files are `docs/spec/`
(13 Markdown files, `ops-list.txt` with 472 op names, `oracle/` with 288 black-box cases) and
`docs/spec/SOURCES.md`. Committed as the repository's first commit, before any implementation.
- libvips 8.19.0 (commit 1379056), LICENSE at tag v8.19.0 = LGPL-2.1 text, README "LGPL-2.1-or-later"
  → weak copyleft → **full clean room**. `libvips` crate 2.3.0: MIT (generated wrapper).
  vips-bench: no licence (commands re-described only).
- Reach: `libvips` crate 509,820 downloads / 90 days (1.54M all time); sharp 192M npm downloads /
  week (bundles libvips 8.18.8); pyvips 358k / week; wasm-vips 236k / week.
- Speed claim: "demand-driven, horizontally threaded"; vips-bench on a 16-core Threadripper,
  10k×10k tiled TIFF: 0.57 s (JPEG I/O variant 0.82 s).
- Test suite: pytest through pyvips + shell/C tests (LGPL). Cannot run against a Rust crate
  without a pyvips-compatible binding; replaced by the black-box differential suite against the
  installed libvips (oracle/ + live CI runs of `vips`), recorded as a COMPAT.md limitation.
- **Phase 0 gate: GO.** Mechanism (docs/design/03-speed.md): libvips decodes one JPEG on one
  thread (`--vips-concurrency=1` gives the same time) and the time is in entropy decoding, so
  speculative parallel Huffman decoding + DCT-domain downscaling + segment-parallel encoding.
  Early honesty: ≥2× over libvips natively is plausible for single-image latency on a multi-core
  machine, NOT for batch throughput with all cores busy; the README will say so.
