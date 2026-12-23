<!-- srx:plan:meta -->
```toml
schema_version = 1
key = "t-v03-seam-contracts"
kind = "task"
title = "Implement seam contracts, @no_trap lint, and fault telemetry"
status = "done"
priority = "p1"
epic = "e-v03-sharbh-wasi"
depends_on = ["t-v01-compiler-hardening", "t-v02-sn-stdlib", "t-v03-wasm-backend"]

[ext]
milestone = "v0.3.0"
satisfies_gates = ["G1", "G2", "G5", "G7", "G8", "G9", "G10", "G15", "G16", "G17.6"]
```

# Implement seam contracts, `@no_trap` lint, and fault telemetry

Delivered `design/rfc-seam-contracts.md` Phases A–E: repeatable `@ident` attributes, executable `requires ... else <err>` guards, linear `O(AST)` `@no_trap` lint, `Sidecar` `schema v3` locking, `SnFaultKind` (`1..=11`), opt-in `--trap-sink=platform` telemetry with `.map.yaml` v2 and `map-trap --map-dir`, freestanding `RP2350` `.noinit` shim (`crates/srx-sn/probes/rp2350/sn_trap_rp2350.c`), `specs/` updates, and `ADR-0007`.
