### Added

* Add `sn_bridge::pqc_mtu` for multi-segment `1,280 B` and `1,500 B` MTU `X25519MLKEM768` `ClientHello` framing and `K-INV-12` telemetry canary redaction (`G17.7`).
* Track zero-drift `G16` C11 headers for `sn-base`, `sn-sys`, and `prangri-core` under `stdlib/*/abi/` so all four stdlib packages match `emit_c11`.
* Add `G16` zero-drift tests for `sn-base`, `sn-sys`, and `prangri-core`, `G7` platform trap-sink verification for `prangri-core`, and `G17.7` MTU and canary tests.
