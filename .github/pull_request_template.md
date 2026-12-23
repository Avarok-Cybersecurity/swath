## What this changes

<!-- One or two sentences. Link the issue if there is one. -->

## Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes
- [ ] `cargo test --workspace --all-features` passes
- [ ] Every tracked source file is still 250 lines or fewer (`bash scripts/guards.sh`)
- [ ] No `unsafe`; no I/O outside the `swath` facade crate
- [ ] New behaviour has a test, and the test was shown to fail without the change
- [ ] Differential tests against libvips still pass
- [ ] `CHANGELOG.md` updated under `[Unreleased]` if this changes observable behaviour

## Notes for the reviewer

<!-- Anything non-obvious: a spec citation, a tradeoff, a fixture that had to be regenerated. -->
