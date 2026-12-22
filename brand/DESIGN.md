---
schema_version: 1
version: "0.0.1"
brand_register_mode: "dual-register"
emblem_primary: "#059669"
emblem_pass_seal: "#4ADE80"
ui_theme_source: "brand/themes/shulni.toml"
default_dark: "shulni-dark"
default_light: "shulni-light"
min_delta_e_ok: 0.12
spacing_unit_px: 4
---
# Shulni Visual Design System (`./brand/`)

* **Author:** Sarvex ☠ Jatasra (`sarvex.jatasra@gmail.com`)
* **Version:** `0.0.1`
* **Status:** Active Specification
* **Standard:** ASD-STE100 Issue 9
* **References:** [Iconography](./ICONOGRAPHY.md) | [Tokens Manifest](./tokens.toml) | [Social Kit](./social/README.md) | [Theme Source](./themes/shulni.toml) | [Vision](../design/vision.md) | [SN-P12 Legibility](../principles/legibility.md)

This document defines the visual grammar, color tokens, typography rules, and accessibility floors for **Shulni (`sn` / `.sn`)** across CLI diagnostics, `shulni.sharbh.dev`, `Prangri` quantized `RGB565` / `DRM_FORMAT_C8` displays (`G13`), and code editors.

## 1. Dual-Register Brand Grammar

Shulni resolves its visual duality intentionally through two coordinated registers rather than changing `brand/themes/shulni.toml`:

| Register | Palette Anchors | Role & Surfaces |
| :--- | :--- | :--- |
| **Mythic Emblem Register** | Emerald wing (`#059669`), Verification seal (`#4ADE80`), Silver crescent (`#F8FAFC`), Trishula steel (`#94A3B8`) | Artwork (`hero.jpg`, `face.jpg`, `trinity-banner.jpg`, `emblem.jpg`, `icon.jpg`, `mark.svg`), badges, and `status_pass` / verified check seals. |
| **Editorial UI Register** | `shulni-dark` canvas (`#1A101E`), accent (`#F44F38`), info (`#9589F9`); `shulni-light` canvas (`#F8EDFB`), accent (`#A0004D`), info (`#562CA8`) | Low-fatigue editor surfaces, documentation portals, syntax highlighting, and `Sharbh` `brand/tokens.toml` byte-parity. |

**Parity rule:** `brand/themes/shulni.toml` remains strictly flat TOML 1.0 and byte-identical to `SharbhDev/sharbh/brand/themes/shulni.toml`. Shulni-specific mythic and CLI diagnostic tokens live separately in [tokens.toml](./tokens.toml).

## 2. Token Layers

* **`Primitive`:** Raw hex/OKLCH anchors (`emerald-wing`, `ash-violet`, `sindoor-vermilion`, `amethyst-indigo`, `silver-crescent`).
* **`Semantic`:** Elevation roles (`bg_canvas`, `bg_recessed`, `bg_elevated`, `bg_overlay`), borders, focus rings, status signals, and Mermaid tokens.
* **`Component`:** Diff tints, `ANSI-16` terminal palettes, `cvd_overlay` overrides, and 20 canonical Tree-sitter syntax roles (`SyntaxTokens`).

## 3. Canonical 20 `SyntaxTokens` Mapping for `.sn`

| Role | `.sn` Construct | `shulni-dark` | `shulni-light` |
| :--- | :--- | :--- | :--- |
| `keyword` | `pub`, `fn`, `struct`, `enum`, `let`, `const`, `extern` | `#F44F38` | `#A0004D` |
| `keyword_control` | `if`, `else`, `match`, `loop`, `while`, `return`, `continue` | `#F87171` | `#831843` |
| `type` | Nominal structs, enums, `Result`, `Option`, `Secret`, `Handle` | `#9589F9` | `#562CA8` |
| `type_builtin` | `Unit`, `Bool`, `U8`–`U64`, `I8`–`I64`, `F32`, `F64`, `Str`, `Bytes` | `#C4B5FD` | `#4C1D95` |
| `function` | User-defined functions and methods | `#7DD3FC` | `#075985` |
| `function_builtin` | `sn-base` / `sn-sys` core intrinsics and `ct_eq` | `#38BDF8` | `#0C4A6E` |
| `attribute` | Effect rows (`! {Io, Timer}`), `requires`, `ensures`, `@crypto_leaf` | `#FDE68A` | `#78350F` |
| `string` / `string_escape` | UTF-8 literals and escape sequences | `#86EFAC` / `#4ADE80` | `#14532D` / `#052E16` |
| `number` / `constant` | Integer/float literals and `const` items | `#FDBA74` / `#C4B5FD` | `#9A3412` / `#5B21B6` |
| `comment` / `comment_doc` | Line comments and doc comments | `#B0A7B4` / `#D8D1DB` | `#584F5A` / `#322B34` |
| `operator` / `punctuation` | `!`, `?`, `->`, `::`, bitwise ops, delimiters | `#DDD6E0` / `#B8AEB8` | `#2D1E35` / `#5D5260` |
| `variable` / `variable_parameter` | Locals and function parameters | `#F1EDF3` / `#FED7AA` | `#211528` / `#7C2D12` |
| `property` / `macro` / `tag` | Struct fields, reserved slots, `@fn:k` handles | `#93C5FD` / `#FB923C` / `#FCA5A5` | `#1E3A8A` / `#92400E` / `#991B1B` |

## 4. Accessibility, `CVD`, Quantization (`G13`), and CLI Output

* **Contrast floors:** `>= 4.5:1` for text, syntax, ANSI `0..=15`, and Mermaid; `>= 3.0:1` for borders, icons, focus rings, and disabled text.
* **`CVD` safety:** `cvd_overlay` enforces Machado (2009) `ΔE_OK >= 0.12` across protanopia, deuteranopia, and tritanopia.
* **`RGB565` & `DRM_FORMAT_C8` (`G13`):** Post-quantization LUTs validated by `Sharbh` `srx-docgen` preserve WCAG and `CVD` floors with zero tearing across `1,000` frames.
* **Typography:** Default to native OS stacks (`system-ui`, `ui-monospace`). Optional desktop sidecars use `Go Mono` (`BSD-3-Clause`) or `Sharbh Nerd Font` (`MIT`). Never bundle `OFL-1.1` fonts.
* **Terminal output (`NO_COLOR`):** Axis 3 precedence `NO_COLOR` or `TERM=dumb` > `TrueColor` > `ANSI-256` > `ANSI-16`. Bracketed text labels (`[PASS]`, `[ERR]`, `[STALE]`, `[PQC-SEAL]`) stay primary.
* **Motion:** `120 ms` fast / `200 ms` normal transitions, `<= 3 Hz` flash limit, `0 ms` under `reduced_motion`.
