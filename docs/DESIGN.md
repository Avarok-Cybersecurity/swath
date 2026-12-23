# swath: design

swath is a pure-Rust image-processing library whose public interface is a drop-in for the
`libvips` crate 2.3.0 (the Rust binding of libvips) for the thumbnail and resize pipeline and the
operations most used around it, and whose behaviour follows libvips 8.19.0. It is an independent
implementation written from a clean-room behavioural specification (`docs/spec/`) and the
published standards (ITU-T T.81, JFIF, PNG, RFC 9649, IEC 61966-2-1); see `NOTICE`.

## Chapters

1. [The interface swath matches](design/01-interface.md): why the `libvips` crate and not a
   sharp-shaped JS API, the migration line, the MVP surface, and every place where matching the
   crate exactly is questionable, with the choice made.
2. [Architecture](design/02-architecture.md): crates, SBIO layering, the injected executor, the
   data model, the `unsafe` policy.
3. [Where the speed comes from](design/03-speed.md): a black-box probe of libvips first, then
   the mechanisms (parallel entropy decoding of one JPEG, DCT-domain downscaling,
   segment-parallel encoding, band-parallel kernels), predicted numbers, limits and the stopping
   rule.
4. [Proof plan](design/05-proof.md): oracle replay, differential tests against libvips,
   sequential-versus-parallel identity, fuzzing.
5. [Benchmark method](design/06-bench.md): contenders, workloads, harness and outputs.

Behaviour differences, item by item: [COMPAT.md](COMPAT.md).
