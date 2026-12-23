# Contributing to swath

Thanks for helping. Bug reports with an input file you are allowed to share, benchmark results
from other machines, and fixes are all welcome.

## Ground rules

- **Clean room.** swath is an independent implementation. Do not copy, paraphrase or consult the
  source code of libvips, wasm-vips, or any other copyleft image library when writing code here.
  Their public documentation and black-box behaviour are fine, as are the published standards
  (ITU-T T.81, JFIF, PNG, RFC 9649). If you have read libvips' source recently, say so in the PR
  and limit yourself to tests and documentation.
- **No `unsafe`.** Every library crate has `#![forbid(unsafe_code)]`; CI checks it.
- **Files stay at or under 250 lines.** Split along a real seam.
- **Tests first.** A bug fix starts with a failing test. A new check is shown to fail once
  (break the code, watch the test go red, restore) and the PR says how.
- **Compatibility.** Behaviour follows `docs/spec/` and `docs/COMPAT.md`. A deliberate
  difference from libvips needs a row in `docs/COMPAT.md` and a named test.
- **Test images.** Only images you made or that carry a licence allowing redistribution (CC0,
  public domain). Generated images are preferred.

## Before you open a pull request

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
bash scripts/guards.sh
```

If you claim a speed-up, include the JSON lines from `bench/` for before and after, run on the
same idle machine.

## Licence

swath is licensed under either of MIT or Apache-2.0 at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in swath by you, as defined in
the Apache-2.0 licence, shall be dual licensed as above, without any additional terms or
conditions.
