# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| default branch (`main`) | yes |
| latest 0.x minor, once released | yes |
| anything else | no |

Security fixes ship in a patch release of the latest minor version.

## Reporting a vulnerability

Please report privately, not in a public issue: open a private security advisory at
<https://github.com/Avarok-Cybersecurity/swath/security/advisories/new>.

Include the swath version or commit, the Rust version, and the input that shows the problem (or
a way to generate it). Expect an acknowledgement within a few days. Fixes are developed privately
and disclosed with the patched release, crediting the reporter unless you prefer otherwise.

## Threat model

swath decodes untrusted images. Every input byte is attacker-controlled. The decoders and
operations contain no `unsafe` code (`#![forbid(unsafe_code)]` in every library crate, checked in
CI), and every parser is fuzzed.

**In scope:**

- memory unsafety of any kind, including in a dependency we rely on;
- a panic, abort or stack overflow on any input (every malformed input must return an error);
- unbounded memory or time: an input whose declared dimensions exceed the configured pixel limit
  must be rejected before allocation, and decoding time must stay proportional to input size;
- output that differs between the sequential and the parallel decoder for the same input.

**Out of scope:**

- Visual differences from libvips that are documented in `docs/COMPAT.md`.
- Denial of service through images within the configured pixel limit that are simply large.
