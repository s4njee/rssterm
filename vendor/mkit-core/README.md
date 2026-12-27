# mkit-core

This copy comes from [mkit commit 7843ec5](https://github.com/s4njee/mkit/tree/7843ec5964d357328c94771c454a4423a7ebf85f/crates/mkit-core).
The manifest declares the inherited package settings locally and allows serde_json 1.0.157
or newer. That version includes the fixes for RUSTSEC-2026-0649, 0650, and 0659.
[serde_json advisories](https://crates.io/crates/serde_json/security)

Remove this Cargo patch when the upstream mkit pin accepts a fixed serde_json version.
