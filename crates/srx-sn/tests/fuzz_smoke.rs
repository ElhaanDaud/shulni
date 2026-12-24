//! Deterministic pure-Rust fuzz-smoke harness for `srx-sn` frontend, IR, C11, WASM, and DWARF v5.

use srx_sn::c11::{self, C11Options};
use srx_sn::dwarf;
use srx_sn::frontend;
use srx_sn::wasm::{self, WasmOptions};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

const SEEDS: &[&str] = &[
    "pub fn add(a: U64, b: U64) -> U64 ! {} { a + b }\n",
    "pub struct Pair { x: U32, y: U32 }\npub fn sum(p: &Pair) -> U32 ! {} { p.x + p.y }\n",
    "pub enum Opt { None, Some(U64) }\npub fn f(o: Opt) -> U64 ! {} { match o { Opt::None => 0, Opt::Some(v) => v } }\n",
    "pub fn loop_sum(n: U64) -> U64 ! {} { let s = 0\n for i in 0..n { s += i }\n s }\n",
    "pub fn guard(x: U64) -> U64 ! {} requires x < 10 ensures result > 0 { x + 1 }\n",
    "@no_trap\npub fn safe_div(a: U64, b: U64) -> U64 ! {} requires b > 0 else 7 ensures result >= 0 { a / b }\n",
    "@no_trap\n@trusted_extern\nextern fn hw_step(x: U64) -> U64 ! {}\n@no_trap\npub fn call_hw(x: U64) -> U64 ! {} requires x > 0 else 1 { hw_step(x) }\n",
    "@no_trap\npub fn mask_idx(buf: [U8; 8], i: U64) -> U8 ! {} { let k: U8 = i & 7\n buf[k] }\n",
];

const TOKENS: &[&str] = &[
    "pub ",
    "fn ",
    "let ",
    "if ",
    "else ",
    "match ",
    "struct ",
    "enum ",
    "const ",
    "return ",
    "while ",
    "for ",
    "in ",
    "@no_trap ",
    "@trusted_extern ",
    "@allow_secret ",
    "@crypto_leaf ",
    "requires ",
    "ensures ",
    "0",
    "1",
    "42",
    "x",
    "y",
    "a",
    "b",
    "U32",
    "U64",
    "Bool",
    "Unit",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "<",
    ">",
    ",",
    ":",
    ";",
    "->",
    "=>",
    "!",
    "==",
    "!=",
    "+",
    "-",
    "*",
    "/",
    "%",
    "&",
    "|",
    "^",
    "<<",
    ">>",
    "?",
    "::",
    "\n",
    " ",
];

#[test]
fn srx_sn_deterministic_fuzz_smoke_500_inputs() -> Result<(), String> {
    let mut rng = Rng(0x5EED_5A17_C0DE_0001);
    let mut parsed_ok = 0usize;

    for i in 0..500usize {
        let src = if i < SEEDS.len() {
            SEEDS[i].to_owned()
        } else if i % 2 == 0 {
            let mut mutated = SEEDS[i % SEEDS.len()].as_bytes().to_vec();
            let flips = (rng.next() % 4) + 1;
            for _ in 0..flips {
                if !mutated.is_empty() {
                    let idx = usize::try_from(rng.next()).unwrap_or(0) % mutated.len();
                    let choice = rng.next() % 4;
                    if choice == 0 {
                        mutated[idx] = b' ';
                    } else if choice == 1 {
                        mutated[idx] = (rng.next() & 0x7F) as u8;
                    } else if choice == 2 {
                        mutated.remove(idx);
                    } else {
                        mutated.insert(idx, b'(');
                    }
                }
            }
            String::from_utf8_lossy(&mutated).into_owned()
        } else {
            let n = usize::try_from(rng.next() % 28).unwrap_or(4);
            let mut s = String::new();
            for _ in 0..n {
                let tok = TOKENS[usize::try_from(rng.next()).unwrap_or(0) % TOKENS.len()];
                s.push_str(tok);
            }
            s
        };

        if let Ok(ast) = frontend::parse_module("fuzz.sn", &src) {
            let once = frontend::format_module(&ast);
            if let Ok(ast2) = frontend::parse_module("fuzz.sn", &once) {
                let twice = frontend::format_module(&ast2);
                assert_eq!(once, twice, "formatter not idempotent on iter {i}:\n{src}");
                parsed_ok += 1;
            }
        }
        if let Ok(ir) = srx_sn::check_source("fuzz.sn", &src) {
            let _ = c11::emit_c11_with_options(
                &ir,
                "fuzz_mod",
                C11Options {
                    emit_line_directives: true,
                    emit_dwarf: true,
                    ..C11Options::default()
                },
            );
            if let Ok(plat) = c11::emit_c11_with_options(
                &ir,
                "fuzz_mod",
                C11Options {
                    trap_sink: c11::TrapSink::Platform,
                    ..C11Options::default()
                },
            ) {
                let _ = c11::parse_source_map_v2_yaml(&plat.source_map_yaml);
            }
            if let Ok(w) = wasm::emit_wasm_with_options(
                &ir,
                "fuzz_mod",
                WasmOptions {
                    emit_debug: true,
                    ..WasmOptions::default()
                },
            ) {
                let _ = dwarf::parse_wasm_source_map_yaml(&w.source_map_yaml);
            }
        }
        let _ = dwarf::parse_wasm_source_map_yaml(&src);
        let _ = c11::parse_source_map_v2_yaml(&src);
    }
    assert!(parsed_ok >= SEEDS.len(), "expected valid seeds to parse");
    Ok(())
}
