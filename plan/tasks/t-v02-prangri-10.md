<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v02-prangri-10"
kind = "task"
title = "Host all 10 Prangri pn-* runtime crates in Shulni"
status = "in_progress"
priority = "p1"
epic = "e-v02-prangri-host"
depends_on = ["t-v02-sn-stdlib", "t-v01-hw-probes"]

[ext]
milestone = "v0.2.0"
satisfies_gates = ["G4", "G6", "G13", "G14", "G16"]
```

# Host all 10 Prangri pn-* runtime crates in Shulni

Migrate `pn-core`, `pn-diff`, `pn-layout`, `pn-platform`, `pn-render`, `pn-sbc`, `pn-seam`, `pn-shell`, `pn-web`, and `pn-widgets`.

* **Completed:** `SharbhDev/prangri` (`f614fe9`) hosts all `10/10` Prangri runtime crates as multi-module Wave 3 `.sn` packages (`pn_seam`, `pn_core`, `pn_widgets`, `pn_layout`, `pn_render`, `pn_platform`, `pn_diff`, `pn_web`, `pn_sbc`, and `pn_shell`). All `20` C11 ABI headers (`SRX_ABI_VERSION=1u`) match byte-for-byte. The `10`-package `pn-wave3-soak` reports `0` mismatches (`p99_us=134 < 8,333`), and the `20`-target `wasm32` gate measures `121,074 B` gzip with zero `wgpu` or `naga`. Headless `G13` and `G14` SBC probes pass in CI.
* **Remaining:** Run physical Raspberry Pi Zero 2 W (`G4`, `G14`) and KMS/DRM (`G13`) checks, then retire duplicate Rust oracle crates after soak sign-off.
