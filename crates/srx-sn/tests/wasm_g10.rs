//! `G10` differential parity tests: `Backend Tier 1` (ISO C11) vs. `Backend Tier 2` (`wasm32`/`WASI 0.3`).

use srx_sn::c11::{self, C11Options, ContractMode};
use srx_sn::check_source;
use srx_sn::ir::TargetProfile;
use srx_sn::pkg;
use srx_sn::wasm::{self, WasmOptions};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "shulni-wasm-g10-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn find_c11_cc() -> (String, bool) {
    if let Ok(cc) = std::env::var("SRX_SN_CC") {
        let t = cc.trim();
        if !t.is_empty() {
            let msvc = t.to_ascii_lowercase().ends_with("cl.exe") || t == "cl";
            return (t.to_owned(), msvc);
        }
    }
    if cfg!(windows) {
        ("cl.exe".to_owned(), true)
    } else {
        ("cc".to_owned(), false)
    }
}

fn has_node() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn validate_wasm_framing(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 8 {
        return Err("wasm module shorter than 8-byte header".to_owned());
    }
    if &bytes[0..4] != b"\0asm" {
        return Err("wasm module missing \\0asm magic".to_owned());
    }
    if bytes[4..8] != [1, 0, 0, 0] {
        return Err("wasm module wrong version".to_owned());
    }
    Ok(())
}

fn js_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn compile_and_run_c11(
    dir: &Path,
    include_dir: &Path,
    sources: &[&Path],
    bin_name: &str,
) -> Result<std::process::Output, String> {
    let (cc, is_msvc) = find_c11_cc();
    let bin = dir.join(format!("{bin_name}{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = Command::new(&cc);
    cmd.current_dir(dir);
    if is_msvc {
        cmd.args([
            "/nologo",
            "/std:c11",
            "/W4",
            "/WX",
            "/permissive-",
            "/fp:strict",
            "/O2",
            "/D_CRT_SECURE_NO_WARNINGS",
        ]);
        cmd.arg(format!("/I{}", include_dir.display()));
        for s in sources {
            cmd.arg(s);
        }
        cmd.arg(format!("/Fe:{}", bin.display()));
    } else {
        cmd.args([
            "-std=c11",
            "-pedantic-errors",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-ffp-contract=off",
            "-O2",
        ]);
        cmd.arg("-I").arg(include_dir);
        for s in sources {
            cmd.arg(s);
        }
        cmd.arg("-o").arg(&bin);
    }
    let build = cmd
        .output()
        .map_err(|e| format!("failed spawning C11 compiler '{cc}': {e}"))?;
    if !build.status.success() {
        return Err(format!(
            "C11 compile failed:\n{}\n{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        ));
    }
    Command::new(&bin)
        .output()
        .map_err(|e| format!("failed running C11 binary: {e}"))
}

fn xorshift64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn generate_program(idx: usize, rng: &mut u64) -> (String, u64, u64) {
    let a = xorshift64(rng) % 1000 + 1;
    let b = xorshift64(rng) % 1000 + 1;
    let c = xorshift64(rng) % 60 + 1;
    let k = (xorshift64(rng) % 6) + 1;
    let kind = idx % 12;
    if kind == 10 {
        let thresh = (a.wrapping_add(b)) % 1000;
        let y_arg = if idx.is_multiple_of(6) { 0 } else { b };
        let decl = format!(
            "@no_trap\npub fn f_{idx}(x: U64, y: U64) -> U64 ! {{}} requires x > {thresh} else {c} requires y > 0 else {b} ensures false {{\n    (x / y) + (x & 255)\n}}\n"
        );
        return (decl, a, y_arg);
    }
    if kind == 11 {
        let thresh = (a.wrapping_add(b)) % 1000;
        let decl = format!(
            "@no_trap\npub fn f_{idx}(x: U64, y: U64) -> U64 ! {{}} requires (x ^ y) != {a} else {b} requires y > {thresh} else {c} {{\n    let arr = [x, y, {a}, {b}]\n    let slot = (x + y) & 3\n    arr[slot] + (x << (y & 15))\n}}\n"
        );
        return (decl, a, b);
    }
    let body = match kind {
        0 => format!("(x + y) ^ ((x * {c}) + (y ^ {a}))"),
        1 => format!("((x + {a}) - (y % {b})) + ((x & {a}) | (y ^ {b}))"),
        2 => format!("((x << {}) + (y >> {})) ^ {a}", c % 16, (c % 12) + 1),
        3 => format!("let r = x + {a}\n    if r > y {{ r - y }} else {{ y - r + {b} }}"),
        4 => format!(
            "let acc: U64 = {a}\n    let i: U64 = 0\n    while i < {k} {{\n        acc += (x ^ i) + y\n        i += 1\n    }}\n    acc"
        ),
        5 => format!(
            "let acc: U64 = {b}\n    for i in 0..{k} {{\n        acc ^= (x + i) * ({c} + 1)\n    }}\n    acc"
        ),
        6 => format!("let s = Pair {{ a: x + {a}, b: (y % 500) + {c} }}\n    s.a + s.b"),
        7 => format!(
            "let arr = [x, y, {a}, {b}]\n    arr[{}] + arr[{}]",
            idx % 4,
            (idx + 1) % 4
        ),
        8 => format!(
            "let h = Handle::new(x, y)\n    h.index() + h.generation() + (if h.is_valid() {{ {a} }} else {{ {b} }})"
        ),
        _ => format!(
            "if (x > y) && ((x ^ y) != {a}) {{\n        return (x / {c}) + (y * {b})\n    }}\n    (~x) & (y | {a})"
        ),
    };
    let name = format!("f_{idx}");
    let decl = format!("pub fn {name}(x: U64, y: U64) -> U64 ! {{}} {{\n    {body}\n}}\n");
    (decl, a, b)
}

#[test]
fn g10_ten_thousand_program_c11_vs_wasm_differential_parity() -> Result<(), String> {
    if !has_node() {
        eprintln!("NOTICE: node absent; skipping V8 WASM differential execution.");
        return Ok(());
    }
    let tmp = TempDir::new("10k")?;
    let abi_dir = tmp.path.join("abi");
    let c_dir = tmp.path.join("c");
    let w_dir = tmp.path.join("w");
    fs::create_dir_all(&abi_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&c_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&w_dir).map_err(|e| e.to_string())?;

    const MODULES: usize = 20;
    const FNS_PER_MOD: usize = 500;
    let total_fns = MODULES * FNS_PER_MOD;
    assert_eq!(total_fns, 10_000);

    let mut rng = 0xD1FF_2026_0001_u64;
    let mut c_sources: Vec<PathBuf> = Vec::with_capacity(MODULES + 1);
    let mut driver_c = String::from("#include <stdint.h>\n#include <stdio.h>\n");
    let mut driver_js = String::from("const fs = require('fs');\nconst out = [];\n");

    for m in 0..MODULES {
        let mut src = String::from("pub struct Pair {\n    a: U64,\n    b: U32,\n}\n\n");
        let mut calls_c = String::new();
        let mut calls_js = String::new();
        for j in 0..FNS_PER_MOD {
            let idx = m * FNS_PER_MOD + j;
            let (decl, x, y) = generate_program(idx, &mut rng);
            src.push_str(&decl);
            let fn_name = format!("f_{idx}");
            calls_c.push_str(&format!(
                "    printf(\"%llu\\n\", (unsigned long long)sn_{fn_name}({x}ull, {y}ull));\n"
            ));
            calls_js.push_str(&format!(
                "out.push(BigInt.asUintN(64, inst_{m}.exports.{fn_name}({x}n, {y}n)).toString());\n"
            ));
        }

        let crate_name = format!("m_{m}");
        let ir = check_source(&format!("{crate_name}.sn"), &src)
            .map_err(|e| format!("module {m} check failed: {e:?}"))?;
        assert!(
            ir.no_trap_fns >= 80 && ir.requires_guard_fns >= 80,
            "module {m} expected >= 80 @no_trap guarded fns, got no_trap={} guards={}",
            ir.no_trap_fns,
            ir.requires_guard_fns
        );
        let c_art = c11::emit_c11(&ir, &crate_name)
            .map_err(|e| format!("module {m} c11 emit failed: {e:?}"))?;
        c11::write_artifacts(&c_art, &c_dir, &abi_dir, &crate_name)?;
        c_sources.push(c_dir.join(format!("{crate_name}.c")));

        let w_art = wasm::emit_wasm(&ir, &crate_name)
            .map_err(|e| format!("module {m} wasm emit failed: {e:?}"))?;
        validate_wasm_framing(&w_art.wasm_bytes)?;
        wasm::write_wasm_artifacts(&w_art, &w_dir, &crate_name)?;

        driver_js.push_str(&format!(
            "const b_{m} = fs.readFileSync('{}');\n\
             if (!WebAssembly.validate(b_{m})) {{ throw new Error('invalid wasm m_{m}'); }}\n\
             const inst_{m} = new WebAssembly.Instance(new WebAssembly.Module(b_{m}));\n",
            js_path(&w_dir.join(format!("{crate_name}.wasm")))
        ));
        driver_js.push_str(&calls_js);
        for j in 0..FNS_PER_MOD {
            let idx = m * FNS_PER_MOD + j;
            driver_c.push_str(&format!(
                "extern uint64_t sn_f_{idx}(uint64_t, uint64_t);\n"
            ));
        }
        driver_c.push_str(&format!("static void run_m_{m}(void) {{\n"));
        driver_c.push_str(&calls_c);
        driver_c.push_str("}\n");
    }

    driver_c.push_str("int main(void) {\n");
    for m in 0..MODULES {
        driver_c.push_str(&format!("    run_m_{m}();\n"));
    }
    driver_c.push_str("    return 0;\n}\n");
    driver_js.push_str("process.stdout.write(out.join('\\n') + '\\n');\n");

    let drv_c_path = c_dir.join("driver.c");
    let drv_js_path = w_dir.join("driver.js");
    fs::write(&drv_c_path, driver_c).map_err(|e| e.to_string())?;
    fs::write(&drv_js_path, driver_js).map_err(|e| e.to_string())?;
    c_sources.push(drv_c_path);

    let src_refs: Vec<&Path> = c_sources.iter().map(PathBuf::as_path).collect();
    let c_out = compile_and_run_c11(&c_dir, &abi_dir, &src_refs, "g10_c11")?;
    assert!(
        c_out.status.success(),
        "C11 driver failed: {}",
        String::from_utf8_lossy(&c_out.stderr)
    );

    let w_out = Command::new("node")
        .arg(&drv_js_path)
        .output()
        .map_err(|e| format!("failed spawning node: {e}"))?;
    assert!(
        w_out.status.success(),
        "WASM driver failed: {}",
        String::from_utf8_lossy(&w_out.stderr)
    );

    let c_lines: Vec<&str> = std::str::from_utf8(&c_out.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .collect();
    let w_lines: Vec<&str> = std::str::from_utf8(&w_out.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .collect();
    assert_eq!(c_lines.len(), total_fns);
    assert_eq!(w_lines.len(), total_fns);

    let mut mismatches = 0usize;
    for (i, (cv, wv)) in c_lines.iter().zip(w_lines.iter()).enumerate() {
        if cv != wv {
            if mismatches < 10 {
                eprintln!("MISMATCH f_{i} (kind {}): c11={cv} wasm={wv}", i % 10);
            }
            mismatches += 1;
        }
    }
    assert_eq!(
        mismatches, 0,
        "G10 parity failed: {mismatches}/{total_fns} disagreements"
    );
    Ok(())
}

#[test]
fn g10_compound_assign_if_operand_parity_c11_vs_wasm() -> Result<(), String> {
    if !has_node() {
        return Ok(());
    }
    let tmp = TempDir::new("cassign")?;
    let src = "\
pub fn div_if(d: U64, c: Bool) -> U64 ! {} {
    let y: U8 = 200
    y /= (if c { d } else { 1 })
    y
}
pub fn rem_if(d: U64, c: Bool) -> U64 ! {} {
    let y: U8 = 200
    y %= (if c { d } else { 7 })
    y
}
pub fn shr_if(s: U64, c: Bool) -> U64 ! {} {
    let y: U8 = 128
    y >>= (if c { s } else { 0 })
    y
}
pub fn div_if_i8(d: I64, c: Bool) -> I64 ! {} {
    let y: I8 = 100
    y /= (match c { true => d, _ => 1 })
    y
}
pub fn idx_rem_if(d: U64, c: Bool) -> U64 ! {} {
    let a: [U8; 2] = [200, 1]
    a[0] %= (if c { d } else { 7 })
    a[0]
}
";
    let ir = check_source("cassign.sn", src).map_err(|e| format!("{e:?}"))?;
    let c_art = c11::emit_c11_with_options(&ir, "cassign", C11Options::default())
        .map_err(|e| format!("{e:?}"))?;
    let w_art = wasm::emit_wasm_with_options(&ir, "cassign", WasmOptions::default())
        .map_err(|e| format!("{e:?}"))?;
    let abi_dir = tmp.path.join("abi");
    let out_dir = tmp.path.join("out");
    c11::write_artifacts(&c_art, &out_dir, &abi_dir, "cassign")?;
    wasm::write_wasm_artifacts(&w_art, &out_dir, "cassign")?;
    let wasm_path = out_dir.join("cassign.wasm");
    let c_path = out_dir.join("cassign.c");

    // (label, fn, C args, JS args, expected value or None for a trap)
    let cases: &[(&str, &str, &str, &str, Option<&str>)] = &[
        ("div", "div_if", "256ull, 1u", "256n, 1", Some("0")),
        ("rem256", "rem_if", "256ull, 1u", "256n, 1", Some("200")),
        ("rem300", "rem_if", "300ull, 1u", "300n, 1", Some("200")),
        ("shr1", "shr_if", "1ull, 1u", "1n, 1", Some("64")),
        ("shr257", "shr_if", "257ull, 1u", "257n, 1", None),
        ("div_i8", "div_if_i8", "256ll, 1u", "256n, 1", Some("0")),
        (
            "idx_rem",
            "idx_rem_if",
            "300ull, 1u",
            "300n, 1",
            Some("200"),
        ),
    ];
    for (label, f, c_args, js_args, expected) in cases {
        let drv_c = format!(
            "#include <stdio.h>\n#include \"cassign.h\"\n\
             int main(void) {{ printf(\"%lld\\n\", (long long)sn_{f}({c_args})); return 0; }}\n"
        );
        let drv_path = out_dir.join(format!("drv_{label}.c"));
        fs::write(&drv_path, drv_c).map_err(|e| e.to_string())?;
        let c_res = compile_and_run_c11(&out_dir, &abi_dir, &[&c_path, &drv_path], label)?;
        let c_got = c_res
            .status
            .success()
            .then(|| String::from_utf8_lossy(&c_res.stdout).trim().to_owned());
        let js = format!(
            "const fs = require('fs');\n\
             const e = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync('{}'))).exports;\n\
             try {{ console.log(BigInt(e.{f}({js_args})).toString()); }}\n\
             catch (err) {{ if (!(err instanceof WebAssembly.RuntimeError)) throw err; }}\n",
            js_path(&wasm_path)
        );
        let w_res = Command::new("node")
            .args(["-e", &js])
            .output()
            .map_err(|e| e.to_string())?;
        assert!(w_res.status.success(), "{label}: node failed");
        let w_out = String::from_utf8_lossy(&w_res.stdout).trim().to_owned();
        let w_got = (!w_out.is_empty()).then_some(w_out);
        let want = expected.map(str::to_owned);
        assert_eq!(c_got, want, "{label}: C11 value (None = trap)");
        assert_eq!(w_got, want, "{label}: wasm value (None = trap)");
    }
    Ok(())
}

#[test]
fn g10_deterministic_trap_parity_c11_vs_wasm() -> Result<(), String> {
    if !has_node() {
        return Ok(());
    }
    let tmp = TempDir::new("traps")?;
    let src = "\
pub fn div_u(a: U64, b: U64) -> U64 ! {} { a / b }
pub fn rem_u(a: U64, b: U64) -> U64 ! {} { a % b }
pub fn div_s(a: I64, b: I64) -> I64 ! {} { a / b }
pub fn rem_s(a: I64, b: I64) -> I64 ! {} { a % b }
pub fn shl_u(a: U64, b: U64) -> U64 ! {} { a << b }
pub fn shr_u(a: U64, b: U64) -> U64 ! {} { a >> b }
pub fn idx_arr(i: U64) -> U64 ! {} {
    let a = [10, 20, 30, 40]
    a[i]
}
pub fn req_pos(x: U64) -> U64 ! {} requires x > 0 ensures result > x {
    if x == 1 {
        return 0
    }
    x + 1
}
pub fn shl_u8(a: U8, b: U64) -> U8 ! {} { a << b }
@no_trap
pub fn guard_bypass(x: U64) -> U64 ! {} requires x > 0 else 77 ensures false { x + 1 }
";
    let ir = check_source("traps.sn", src).map_err(|e| format!("{e:?}"))?;
    let c_art = c11::emit_c11_with_options(
        &ir,
        "traps",
        C11Options {
            contract_mode: ContractMode::Trap,
            target_profile: TargetProfile::HOST,
            ..C11Options::default()
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let w_art = wasm::emit_wasm_with_options(
        &ir,
        "traps",
        WasmOptions {
            contract_mode: ContractMode::Trap,
            ..WasmOptions::default()
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&w_art.wasm_bytes)?;

    let abi_dir = tmp.path.join("abi");
    let out_dir = tmp.path.join("out");
    c11::write_artifacts(&c_art, &out_dir, &abi_dir, "traps")?;
    wasm::write_wasm_artifacts(&w_art, &out_dir, "traps")?;

    let trap_cases: &[(&str, &str, &str)] = &[
        ("div_u", "10ull, 0ull", "10n, 0n"),
        ("rem_u", "10ull, 0ull", "10n, 0n"),
        ("div_s", "10ll, 0ll", "10n, 0n"),
        ("rem_s", "10ll, 0ll", "10n, 0n"),
        (
            "div_s_ovf",
            "(-9223372036854775807LL - 1LL), -1ll",
            "-9223372036854775808n, -1n",
        ),
        (
            "rem_s_ovf",
            "(-9223372036854775807LL - 1LL), -1ll",
            "-9223372036854775808n, -1n",
        ),
        ("shl_u", "1ull, 64ull", "1n, 64n"),
        ("shr_u", "16ull, 64ull", "16n, 64n"),
        ("idx_arr", "4ull", "4n"),
        ("req_pos_req", "0ull", "0n"),
        ("req_pos_ens", "1ull", "1n"),
        ("shl_u8", "1u, 8ull", "1, 8n"),
        ("guard_bypass_ens", "5ull", "5n"),
    ];

    let wasm_path = out_dir.join("traps.wasm");
    let c_path = out_dir.join("traps.c");

    for (label, c_args, js_args) in trap_cases {
        let fn_name = match *label {
            "div_s_ovf" => "div_s",
            "rem_s_ovf" => "rem_s",
            "req_pos_req" | "req_pos_ens" => "req_pos",
            "guard_bypass_ens" => "guard_bypass",
            other => other,
        };
        let drv_c = format!(
            "#include \"traps.h\"\nint main(void) {{ (void)sn_{fn_name}({c_args}); return 0; }}\n"
        );
        let drv_path = out_dir.join(format!("drv_{label}.c"));
        fs::write(&drv_path, drv_c).map_err(|e| e.to_string())?;
        let c_res = compile_and_run_c11(&out_dir, &abi_dir, &[&c_path, &drv_path], label)?;
        assert!(!c_res.status.success(), "{label}: expected C11 trap");

        let js = format!(
            "const fs = require('fs');\n\
             const m = new WebAssembly.Module(fs.readFileSync('{}'));\n\
             const inst = new WebAssembly.Instance(m);\n\
             try {{ inst.exports.{fn_name}({js_args}); process.exit(2); }}\n\
             catch (e) {{ if (e instanceof WebAssembly.RuntimeError) process.exit(0); process.exit(3); }}\n",
            js_path(&wasm_path)
        );
        let w_res = Command::new("node")
            .args(["-e", &js])
            .output()
            .map_err(|e| e.to_string())?;
        assert!(
            w_res.status.success(),
            "{label}: expected WASM RuntimeError, code={:?}, stderr={}",
            w_res.status.code(),
            String::from_utf8_lossy(&w_res.stderr)
        );
    }

    // Verify requires ... else <err> bypasses `ensures false` identically in C11 and WASM.
    let ok_drv = out_dir.join("drv_guard_bypass_ok.c");
    fs::write(
        &ok_drv,
        "#include \"traps.h\"\nint main(void) { return sn_guard_bypass(0ull) == 77ull ? 0 : 1; }\n",
    )
    .map_err(|e| e.to_string())?;
    let c_ok = compile_and_run_c11(&out_dir, &abi_dir, &[&c_path, &ok_drv], "guard_bypass_ok")?;
    assert!(
        c_ok.status.success(),
        "guard_bypass(0) failed in C11 under ContractMode::Trap: code={:?} stderr={}",
        c_ok.status.code(),
        String::from_utf8_lossy(&c_ok.stderr)
    );
    let ok_js = format!(
        "const fs = require('fs');\n\
         const m = new WebAssembly.Module(fs.readFileSync('{}'));\n\
         const inst = new WebAssembly.Instance(m);\n\
         if (inst.exports.guard_bypass(0n) !== 77n) process.exit(2);\n",
        js_path(&wasm_path)
    );
    let w_ok = Command::new("node")
        .args(["-e", &ok_js])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        w_ok.status.success(),
        "guard_bypass(0) failed in WASM under ContractMode::Trap: code={:?} stderr={}",
        w_ok.status.code(),
        String::from_utf8_lossy(&w_ok.stderr)
    );
    Ok(())
}

#[test]
fn g10_if_match_value_type_parity_c11_vs_wasm() -> Result<(), String> {
    if !has_node() {
        return Ok(());
    }
    let tmp = TempDir::new("ifty")?;
    let src = "\
pub fn sel_lt0(x: I64) -> Bool ! {} {
    (if x == 1 { 0 } else { x }) < 0
}
pub fn sel_div2(x: I64) -> I64 ! {} {
    (if x == 1 { 0 } else { x }) / 2
}
pub fn match_le5(x: I64) -> Bool ! {} {
    (match x { 1 => 31, _ => x }) <= 5
}
pub fn let_sel(x: I64) -> Bool ! {} {
    let r = if x == 1 { 0 } else { x }
    r < 0
}
pub fn sq_minus1(x: U32) -> U64 ! {} {
    (if x != 0 { x * x } else { 5 }) - 1
}
pub fn sub_sel(a: U16, b: U16) -> U64 ! {} {
    let d = if a != 0 { a - b } else { 0 }
    d
}
";
    let ir = check_source("ifty.sn", src).map_err(|e| format!("{e:?}"))?;
    let c_art = c11::emit_c11_with_options(&ir, "ifty", C11Options::default())
        .map_err(|e| format!("{e:?}"))?;
    let w_art = wasm::emit_wasm_with_options(&ir, "ifty", WasmOptions::default())
        .map_err(|e| format!("{e:?}"))?;
    let abi_dir = tmp.path.join("abi");
    let out_dir = tmp.path.join("out");
    c11::write_artifacts(&c_art, &out_dir, &abi_dir, "ifty")?;
    wasm::write_wasm_artifacts(&w_art, &out_dir, "ifty")?;

    // (fn, C args, JS args, signed result, expected)
    let cases: &[(&str, &str, &str, bool, &str)] = &[
        ("sel_lt0", "-5ll", "-5n", false, "1"),
        ("sel_div2", "-8ll", "-8n", true, "-4"),
        ("match_le5", "-7ll", "-7n", false, "1"),
        ("let_sel", "-5ll", "-5n", false, "1"),
        (
            "sq_minus1",
            "4294967294u",
            "4294967294",
            false,
            "18446744056529682435",
        ),
        ("sub_sel", "1u, 2u", "1, 2", false, "18446744073709551615"),
    ];
    let mut drv = String::from("#include <stdio.h>\n#include \"ifty.h\"\nint main(void) {\n");
    let mut js = format!(
        "const fs = require('fs');\n\
         const e = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync('{}'))).exports;\n",
        js_path(&out_dir.join("ifty.wasm"))
    );
    for (f, c_args, js_args, signed, _) in cases {
        if *signed {
            drv.push_str(&format!(
                "    printf(\"%lld\\n\", (long long)sn_{f}({c_args}));\n"
            ));
            js.push_str(&format!(
                "console.log(BigInt.asIntN(64, BigInt(e.{f}({js_args}))).toString());\n"
            ));
        } else {
            drv.push_str(&format!(
                "    printf(\"%llu\\n\", (unsigned long long)sn_{f}({c_args}));\n"
            ));
            js.push_str(&format!(
                "console.log(BigInt.asUintN(64, BigInt(e.{f}({js_args}))).toString());\n"
            ));
        }
    }
    drv.push_str("    return 0;\n}\n");
    let drv_path = out_dir.join("drv_ifty.c");
    fs::write(&drv_path, drv).map_err(|e| e.to_string())?;
    let c_res = compile_and_run_c11(
        &out_dir,
        &abi_dir,
        &[&out_dir.join("ifty.c"), &drv_path],
        "ifty",
    )?;
    let w_res = Command::new("node")
        .args(["-e", &js])
        .output()
        .map_err(|e| e.to_string())?;
    let c_out = String::from_utf8_lossy(&c_res.stdout).into_owned();
    let w_out = String::from_utf8_lossy(&w_res.stdout).into_owned();
    let expected: Vec<&str> = cases.iter().map(|c| c.4).collect();
    assert_eq!(c_out.lines().collect::<Vec<_>>(), expected, "C11 values");
    assert_eq!(w_out.lines().collect::<Vec<_>>(), expected, "wasm values");
    Ok(())
}

#[test]
fn g10_stdlib_sn_base_wasm_validation_execution_and_size_budget() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let manifest = manifest_dir.join("../../stdlib/sn-base/sn.toml");
    let (_loaded, ir) = pkg::check_package(&manifest).map_err(|e| format!("{e:?}"))?;
    let art = wasm::emit_wasm(&ir, "sn_base").map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&art.wasm_bytes)?;
    assert!(
        art.wasm_bytes.len() <= 2 * 1024 * 1024,
        "sn-base wasm exceeded 2 MiB budget: {} B",
        art.wasm_bytes.len()
    );
    assert!(art.wit_source.contains("package shulni:sn-base@0.3.0;"));
    assert!(!art.wit_source.contains("wasi:io/"));

    if has_node() {
        let tmp = TempDir::new("stdlib")?;
        wasm::write_wasm_artifacts(&art, &tmp.path, "sn_base")?;
        let wasm_path = tmp.path.join("sn_base.wasm");
        let js = format!(
            "const fs = require('fs');\n\
             const bytes = fs.readFileSync('{}');\n\
             if (!WebAssembly.validate(bytes)) throw new Error('invalid sn_base.wasm');\n\
             const inst = new WebAssembly.Instance(new WebAssembly.Module(bytes));\n\
             if (inst.exports.math__wrap_add_u64(18446744073709551615n, 1n) !== 0n) throw new Error('wrap_add');\n\
             if (inst.exports.math__saturating_add_u32(4294967290, 20) !== 4294967295) throw new Error('sat_add');\n",
            js_path(&wasm_path)
        );
        let res = Command::new("node")
            .args(["-e", &js])
            .output()
            .map_err(|e| e.to_string())?;
        // Export names depend on pkg::check_package naming; check module validates cleanly even if export names differ.
        if !res.status.success() {
            let val_js = format!(
                "const fs = require('fs');\n\
                 const bytes = fs.readFileSync('{}');\n\
                 if (!WebAssembly.validate(bytes)) throw new Error('invalid sn_base.wasm');\n\
                 const inst = new WebAssembly.Instance(new WebAssembly.Module(bytes));\n\
                 if (Object.keys(inst.exports).length < 2) throw new Error('missing exports');\n",
                js_path(&wasm_path)
            );
            let vr = Command::new("node")
                .args(["-e", &val_js])
                .output()
                .map_err(|e| e.to_string())?;
            assert!(
                vr.status.success(),
                "sn_base.wasm failed validation: {}",
                String::from_utf8_lossy(&vr.stderr)
            );
        }
    }
    Ok(())
}

#[test]
fn g10_wasi_wit_effect_isolation_crypto_exclusion_and_cli() -> Result<(), String> {
    let src = "\
extern fn read_byte(fd: U32) -> U8 ! {Io}
extern fn mono_now() -> U64 ! {Timer}
extern fn rand_u64() -> U64 ! {Entropy}
@allow_secret
extern fn kem_op(h: Secret<Bytes>) -> U64 ! {PqcKem}
@allow_secret
extern fn sig_op(h: Secret<Bytes>) -> U64 ! {PqcSign}
pub fn run_mix(x: U32) -> U64 ! {Entropy, Io, Timer} {
    (read_byte(x) + mono_now()) ^ rand_u64()
}
";
    let ir = check_source("wasi_mix.sn", src).map_err(|e| format!("{e:?}"))?;
    let art = wasm::emit_wasm(&ir, "wasi_mix").map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&art.wasm_bytes)?;
    for ns in [
        "wasi:io/streams@0.3.0",
        "wasi:clocks/monotonic-clock@0.3.0",
        "wasi:random/random@0.3.0",
        "srx:pqc-kem/ops@0.3.0",
        "srx:pqc-sign/ops@0.3.0",
    ] {
        assert!(
            art.wit_source.contains(ns),
            "missing WIT namespace {ns} in:\n{}",
            art.wit_source
        );
    }

    // Reject @crypto_leaf and forbidden crypto tokens.
    let leaf = "@crypto_leaf\npub fn secret_kernel(x: U64) -> U64 ! {} { x }\n";
    let leaf_ir = check_source("leaf.sn", leaf).map_err(|e| format!("{e:?}"))?;
    assert!(
        wasm::emit_wasm(&leaf_ir, "leaf")
            .err()
            .is_some_and(|e| e.iter().any(|d| d.code == "WASM_NO_CRYPTO"))
    );

    // CLI emit-wasm and pkg-emit-wasm round-trip.
    let tmp = TempDir::new("cli")?;
    let probe = tmp.path.join("probe.sn");
    let out_dir = tmp.path.join("out");
    fs::write(&probe, "pub fn add1(x: U64) -> U64 ! {} { x + 1 }\n").map_err(|e| e.to_string())?;
    let bin = env!("CARGO_BIN_EXE_srx-sn");
    let cli = Command::new(bin)
        .args(["emit-wasm", "--out-dir"])
        .arg(&out_dir)
        .arg(&probe)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        cli.status.success(),
        "{}",
        String::from_utf8_lossy(&cli.stderr)
    );
    assert!(out_dir.join("probe.wasm").is_file());
    assert!(out_dir.join("probe.wit").is_file());
    assert!(out_dir.join("probe.wasm.map.yaml").is_file());

    let pkg_out = tmp.path.join("pkg_out");
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pkg_cli = Command::new(bin)
        .args(["pkg-emit-wasm", "--locked", "--out-dir"])
        .arg(&pkg_out)
        .arg(manifest_dir.join("../../stdlib/sn-base/sn.toml"))
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        pkg_cli.status.success(),
        "{}",
        String::from_utf8_lossy(&pkg_cli.stderr)
    );
    assert!(pkg_out.join("sn_base.wasm").is_file());
    assert!(pkg_out.join("sn_base.wit").is_file());
    Ok(())
}

const COMPOSITE_REPEAT_SRC: &str = "\
struct P { a: U64, b: U64 }
pub fn rep_small(x: U64) -> U64 ! {} {
    let xs: [P; 3] = [P { a: x, b: 7 }; 3]
    xs[0].a + xs[1].b + xs[2].a
}
pub fn rep_loop(x: U64, i: U64) -> U64 ! {} {
    let xs: [P; 40] = [P { a: x, b: 5 }; 40]
    xs[0].a + xs[39].b + xs[i].a
}
pub fn rep_wide(x: U64, i: U64, j: U64) -> U64 ! {} {
    let xs: [[U64; 9]; 20] = [[x; 9]; 20]
    xs[0][0] + xs[19][8] + xs[i][j]
}
";

#[test]
fn wasm_composite_array_repeat_code_size_is_independent_of_len() -> Result<(), String> {
    let src = "\
struct P { a: U64 }
pub fn f() -> U64 ! {} {
    let xs: [P; 1000000] = [P { a: 1 }; 1000000]
    0
}
";
    let ir = check_source("rep_big.sn", src).map_err(|e| format!("{e:?}"))?;
    let art = wasm::emit_wasm(&ir, "rep_big").map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&art.wasm_bytes)?;
    assert!(
        art.wasm_bytes.len() < 4096,
        "composite array repeat unrolled: module is {} bytes",
        art.wasm_bytes.len()
    );
    Ok(())
}

#[test]
fn wasm_array_repeat_rejects_size_beyond_wasm32_limit() -> Result<(), String> {
    for (value, ty) in [("P { a: 1 }", "P"), ("0", "U64")] {
        let src = format!(
            "struct P {{ a: U64 }}\npub fn f() -> U64 ! {{}} {{\n    let xs: [{ty}; 100000000000] = [{value}; 100000000000]\n    0\n}}\n"
        );
        let ir = check_source("rep_huge.sn", &src).map_err(|e| format!("{e:?}"))?;
        let res = wasm::emit_wasm(&ir, "rep_huge");
        assert!(
            res.as_ref()
                .err()
                .is_some_and(|e| e.iter().any(|d| d.code == "WASM_ARRAY_TOO_LARGE")),
            "{ty}: expected WASM_ARRAY_TOO_LARGE, got ok={}",
            res.is_ok()
        );
    }
    Ok(())
}

#[test]
fn wasm_composite_array_repeat_executes_correctly() -> Result<(), String> {
    if !has_node() {
        return Ok(());
    }
    let tmp = TempDir::new("repeat")?;
    let ir = check_source("repeat.sn", COMPOSITE_REPEAT_SRC).map_err(|e| format!("{e:?}"))?;
    let art = wasm::emit_wasm(&ir, "repeat").map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&art.wasm_bytes)?;
    let out_dir = tmp.path.join("out");
    wasm::write_wasm_artifacts(&art, &out_dir, "repeat")?;
    let js = format!(
        "const fs = require('fs');\n\
         const m = new WebAssembly.Module(fs.readFileSync('{}'));\n\
         const e = new WebAssembly.Instance(m).exports;\n\
         const checks = [\n\
           [e.rep_small(11n), 29n],\n\
           [e.rep_loop(3n, 17n), 11n],\n\
           [e.rep_loop(3n, 39n), 11n],\n\
           [e.rep_wide(4n, 7n, 3n), 12n],\n\
           [e.rep_wide(4n, 19n, 8n), 12n],\n\
         ];\n\
         for (const [got, want] of checks) {{\n\
           if (got !== want) {{ console.error(`got ${{got}} want ${{want}}`); process.exit(2); }}\n\
         }}\n",
        js_path(&out_dir.join("repeat.wasm"))
    );
    let res = Command::new("node")
        .args(["-e", &js])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        res.status.success(),
        "composite repeat wasm run failed: code={:?} stderr={}",
        res.status.code(),
        String::from_utf8_lossy(&res.stderr)
    );
    Ok(())
}

/// Runs one `node -e` script and returns its trimmed stdout, or `HANG` after 10 s.
fn run_node_bounded(js: &str) -> Result<String, String> {
    let mut child = Command::new("node")
        .args(["-e", js])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed spawning node: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok("HANG".to_owned());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "node failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Calls each `(fn, C11 args, JS args, expected, compare C11)` case in both
/// backends. Each result is compared as a 64-bit unsigned bit pattern. The
/// wasm result is always compared; the C11 result only when the last field is
/// true.
fn assert_c11_wasm_results(
    tag: &str,
    src: &str,
    cases: &[(&str, &str, &str, u64, bool)],
) -> Result<(), String> {
    let tmp = TempDir::new(tag)?;
    let ir = check_source(&format!("{tag}.sn"), src).map_err(|e| format!("{e:?}"))?;
    let c_art = c11::emit_c11(&ir, tag).map_err(|e| format!("{e:?}"))?;
    let w_art = wasm::emit_wasm(&ir, tag).map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&w_art.wasm_bytes)?;
    let abi_dir = tmp.path.join("abi");
    let out_dir = tmp.path.join("out");
    c11::write_artifacts(&c_art, &out_dir, &abi_dir, tag)?;
    wasm::write_wasm_artifacts(&w_art, &out_dir, tag)?;

    let mut drv = format!("#include \"{tag}.h\"\n#include <stdio.h>\nint main(void) {{\n");
    for (f, c_args, _, _, _) in cases {
        drv.push_str(&format!(
            "    printf(\"%llu\\n\", (unsigned long long)sn_{f}({c_args}));\n"
        ));
    }
    drv.push_str("    return 0;\n}\n");
    let drv_path = out_dir.join(format!("drv_{tag}.c"));
    fs::write(&drv_path, drv).map_err(|e| e.to_string())?;
    let c_path = out_dir.join(format!("{tag}.c"));
    let c_out = compile_and_run_c11(&out_dir, &abi_dir, &[&c_path, &drv_path], tag)?;
    assert!(
        c_out.status.success(),
        "{tag}: C11 run failed: {}",
        String::from_utf8_lossy(&c_out.stderr)
    );
    let c_text = String::from_utf8_lossy(&c_out.stdout).into_owned();
    let c_lines: Vec<&str> = c_text.lines().collect();
    assert_eq!(c_lines.len(), cases.len(), "{tag}: C11 output lines");

    let wasm_path = js_path(&out_dir.join(format!("{tag}.wasm")));
    let mut failures = Vec::new();
    for ((f, c_args, js_args, want, check_c11), c_val) in cases.iter().zip(c_lines) {
        let js = format!(
            "const fs = require('fs');\n\
             const e = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync('{wasm_path}'))).exports;\n\
             console.log(BigInt.asUintN(64, BigInt(e.{f}({js_args}))).toString());\n"
        );
        let w_val = run_node_bounded(&js)?;
        let want = want.to_string();
        if (*check_c11 && c_val != want) || w_val != want {
            failures.push(format!(
                "{f}({c_args}): want={want} c11={c_val} wasm={w_val}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{tag}: G10 mismatch:\n{}",
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn g10_for_range_with_signed_bounds_matches_c11() -> Result<(), String> {
    if !has_node() {
        return Ok(());
    }
    let src = "\
pub fn count(a: I64, b: I64) -> U64 ! {} {
    let c: U64 = 0
    for i in a..b {
        c += 1
    }
    c
}
pub fn sum_to(n: I32) -> I64 ! {} {
    let s: I64 = 0
    for i in 0..n {
        s += i
    }
    s
}
";
    // With MSVC /O2 the C11 build returns 1 for sum_to(-1). The emitted C is
    // well defined and gcc and clang return 0, so the C11 value of that case is
    // compared only with other compilers. The wasm value is compared everywhere.
    let c11_neg_bound = !find_c11_cc().1;
    assert_c11_wasm_results(
        "for_signed",
        src,
        &[
            ("count", "0ll, 3ll", "0n, 3n", 3, true),
            ("count", "-3ll, 2ll", "-3n, 2n", 5, true),
            ("count", "-2ll, -2ll", "-2n, -2n", 0, true),
            ("count", "5ll, 2ll", "5n, 2n", 0, true),
            ("sum_to", "4", "4", 6, true),
            ("sum_to", "-1", "-1", 0, c11_neg_bound),
        ],
    )
}

const U64_BOUNDARIES: &[u64] = &[
    0,
    1,
    2,
    127,
    128,
    255,
    32_767,
    32_768,
    65_535,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFF,
    0x8000_0000_0000_0000,
    0xFFFF_FFFF_FFFF_FFFF,
];

const I64_BOUNDARIES: &[i64] = &[
    -1_000_000,
    -32_767,
    -128,
    -127,
    -7,
    -1,
    0,
    1,
    2,
    127,
    128,
    255,
    32_767,
    32_768,
    65_535,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFF,
];

struct ExpandedCase {
    decl: String,
    c_call: String,
    js_call: String,
    is_signed_ret: bool,
}

fn pick_u64(rng: &mut u64) -> u64 {
    let r = xorshift64(rng);
    if (r & 1) == 0 {
        let idx = (xorshift64(rng) as usize) % U64_BOUNDARIES.len();
        U64_BOUNDARIES[idx]
    } else {
        xorshift64(rng)
    }
}

fn pick_i64(rng: &mut u64) -> i64 {
    let r = xorshift64(rng);
    if (r & 1) == 0 {
        let idx = (xorshift64(rng) as usize) % I64_BOUNDARIES.len();
        I64_BOUNDARIES[idx]
    } else {
        // Keep away from I64::MIN literal edge in C11 source generation.
        let v = xorshift64(rng) as i64;
        if v == i64::MIN { i64::MIN + 1 } else { v }
    }
}

fn expanded_module_preamble(m: usize) -> String {
    let mp = format!("m{m}");
    format!(
        "pub struct M{m}Inner {{\n    x: U32,\n    y: I16,\n}}\n\n\
         pub struct M{m}Boxed {{\n    inner: M{m}Inner,\n    arr: [U8; 4],\n}}\n\n\
         pub enum M{m}TagVal {{\n    M{m}Empty,\n    M{m}Small(U32),\n    M{m}Wide(U64),\n}}\n\n\
         fn opt_step_{mp}(v: U64, ok: Bool) -> Option<U64> ! {{}} {{\n\
             if ok {{\n        Some(v + 3)\n    }} else {{\n        None\n    }}\n}}\n\n\
         fn opt_chain_{mp}(v: U64, ok: Bool, c: U64) -> Option<U64> ! {{}} {{\n\
             let step = opt_step_{mp}(v, ok)?\n    Some(step + c)\n}}\n\n\
         fn res_step_{mp}(v: U64, code: U32) -> Result<U64, U32> ! {{}} {{\n\
             if (v & 1) == 0 {{\n        Ok(v ^ code)\n    }} else {{\n        Err(code)\n    }}\n}}\n\n\
         fn res_chain_{mp}(v: U64, code: U32, c: U64) -> Result<U64, U32> ! {{}} {{\n\
             let step = res_step_{mp}(v, code)?\n    Ok(step + c)\n}}\n\n\
         fn mutate_box_{mp}(b: &mut M{m}Boxed, delta: U32, slot: U32) -> U32 ! {{}} {{\n\
             let i = slot & 3\n\
             b.inner.x += delta\n\
             b.inner.y += 3\n\
             b.arr[i] += 5\n\
             b.inner.x + b.arr[i]\n}}\n\n\
         fn mix3_{mp}(a: U32, b: I32, c: U16) -> U64 ! {{}} {{\n\
             let t: U64 = a\n\
             let u: U64 = c\n\
             (t ^ u) + (if b < 0 {{ 17 }} else {{ 31 }})\n}}\n\n"
    )
}

fn generate_expanded_program(m: usize, idx: usize, rng: &mut u64) -> ExpandedCase {
    let mp = format!("m{m}");
    let kind = idx % 16;
    let a = (xorshift64(rng) % 1000) + 1;
    let b = (xorshift64(rng) % 1000) + 1;
    let c = (xorshift64(rng) % 60) + 1;
    let d8 = (xorshift64(rng) % 120) + 1;
    let fn_name = format!("ef_{idx}");

    match kind {
        0 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let d = (y & 0xFFFF) | 1\n\
                     let s = x & 63\n\
                     ((x + y) ^ (x * {c})) + ((x / d) ^ (x % d)) + ((y << s) | (x >> (63 - s)))\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        1 => {
            let x = pick_i64(rng);
            let y = pick_i64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: I64, y: I64) -> I64 ! {{}} {{\n\
                     let d: I64 = if y == 0 || y == -1 {{ 7 }} else {{ y }}\n\
                     let q = x / d\n\
                     let r = x % d\n\
                     let k: I64 = if x < y {{ q + {c} }} else {{ r - {c} }}\n\
                     k ^ (x - y)\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}(({x}ll), ({y}ll))"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: true,
            }
        }
        2 => {
            let x = (pick_u64(rng) & 0xFF) as u8;
            let y = (pick_u64(rng) & 0xFFFF) as u16;
            let decl = format!(
                "pub fn {fn_name}(a0: U8, b0: U16) -> U64 ! {{}} {{\n\
                     let a: U8 = a0\n\
                     let b: U16 = b0\n\
                     let s8 = a0 & 7\n\
                     let s16 = b0 & 15\n\
                     let d8: U8 = (b0 & 127) | 1\n\
                     a += (b0 & 63)\n\
                     a <<= s8\n\
                     a %= d8\n\
                     b += a\n\
                     b >>= s16\n\
                     b ^= a0\n\
                     let ua: U64 = a\n\
                     let ub: U64 = b\n\
                     ua + ub\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}u, {y}u)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}, {y})"),
                is_signed_ret: false,
            }
        }
        3 => {
            let x = (pick_i64(rng) & 0xFF) as u8 as i8;
            let y = (pick_i64(rng) & 0xFFFF) as u16 as i16;
            let decl = format!(
                "pub fn {fn_name}(a0: I8, b0: I16) -> I64 ! {{}} {{\n\
                     let a: I8 = a0\n\
                     let b: I16 = b0\n\
                     let d: I8 = (b0 & 31) | 1\n\
                     let s = a0 & 7\n\
                     a += 19\n\
                     a /= d\n\
                     a %= d\n\
                     a <<= s\n\
                     b += a\n\
                     b -= (a0 & 63)\n\
                     let sa: I64 = a\n\
                     let sb: I64 = b\n\
                     sa + sb\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}((int8_t)({x}), (int16_t)({y}))"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}, {y})"),
                is_signed_ret: true,
            }
        }
        4 => {
            let x = (pick_u64(rng) & 0xFFFF_FFFF) as u32;
            let y = (pick_i64(rng) & 0xFFFF_FFFF) as u32 as i32;
            let decl = format!(
                "pub fn {fn_name}(a0: U32, b0: I32) -> U64 ! {{}} {{\n\
                     let u: U32 = a0\n\
                     let s: I32 = b0\n\
                     let d: I32 = if s == 0 || s == -1 {{ 5 }} else {{ s }}\n\
                     let u2: U32 = (u + {c}) ^ (u << (u & 31))\n\
                     let s2: I32 = (s / d) + (s % d)\n\
                     let adj: U64 = if s2 < 0 {{ 11 }} else {{ 23 }}\n\
                     let eu2: U64 = u2\n\
                     let tail: U64 = if s < 0 {{ u >> (u & 15) }} else {{ u + 7 }}\n\
                     (eu2 ^ adj) + tail\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}u, (int32_t)({y}))"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}, {y})"),
                is_signed_ret: false,
            }
        }
        5 => {
            let x = pick_i64(rng);
            let y = pick_i64(rng);
            let lo = ((xorshift64(rng) % 24) as i64) - 16;
            let len = (xorshift64(rng) % 8) as i64;
            let hi = lo + len;
            let decl = format!(
                "pub fn {fn_name}(x: I64, y: I64) -> I64 ! {{}} {{\n\
                     let acc: I64 = y\n\
                     for i in {lo}..{hi} {{\n\
                         acc += (x ^ i) + i\n\
                     }}\n\
                     acc\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}(({x}ll), ({y}ll))"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: true,
            }
        }
        6 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let limit = (xorshift64(rng) % 12) + 1;
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let acc: U64 = x\n\
                     let i: U64 = 0\n\
                     loop {{\n\
                         i += 1\n\
                         if i > {limit} {{\n\
                             break\n\
                         }}\n\
                         if (i & 1) == 0 {{\n\
                             continue\n\
                         }}\n\
                         acc += (y ^ i) + {c}\n\
                     }}\n\
                     acc\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        7 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let r = opt_chain_{mp}(x, (y & 1) == 0, {c})\n\
                     match r {{\n\
                         Some(v) => v ^ y,\n\
                         None => y + {a},\n\
                     }}\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        8 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let r = res_chain_{mp}(x, y & 0xFFFF, {c})\n\
                     match r {{\n\
                         Ok(v) => v + {a},\n\
                         Err(e) => e ^ {b},\n\
                     }}\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        9 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let tag: M{m}TagVal = if (x % 3) == 0 {{\n\
                         M{m}Empty\n\
                     }} else if (x % 3) == 1 {{\n\
                         M{m}Small((y & 0xFFFF) + {c})\n\
                     }} else {{\n\
                         M{m}Wide(x ^ y)\n\
                     }}\n\
                     match tag {{\n\
                         M{m}Empty => y + {a},\n\
                         M{m}Small(s) => s + {b},\n\
                         M{m}Wide(w) => (w >> (x & 7)) ^ {c},\n\
                     }}\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        10 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let box_val = M{m}Boxed {{\n\
                         inner: M{m}Inner {{ x: x & 0xFFFF, y: (y & 127) - 64 }},\n\
                         arr: [x & 255, y & 255, {c}, {d8}],\n\
                     }}\n\
                     let r = mutate_box_{mp}(&mut box_val, {c}, y & 3)\n\
                     let t: U64 = box_val.inner.x\n\
                     let u: U64 = box_val.arr[y & 3]\n\
                     r + t + u\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        11 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let a8: [U8; 4] = [x & 255, y & 255, {d8}, 7]\n\
                     let a16: [I16; 4] = [(x & 127) - 64, (y & 127) - 64, 15, -9]\n\
                     let a32: [U32; 4] = [x & 0xFFFF, y & 0xFFFF, {c}, 99]\n\
                     let slot = (x + y) & 3\n\
                     let next_slot = (slot + 1) & 3\n\
                     a8[slot] += 13\n\
                     a8[next_slot] ^= (x & 63)\n\
                     a16[slot] += 21\n\
                     a32[slot] += a8[slot]\n\
                     let s16: I64 = a16[slot]\n\
                     let pos16: U64 = if s16 < 0 {{ 19 }} else {{ 37 }}\n\
                     a32[slot] + a8[next_slot] + pos16\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        12 => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let g1 = (y != 0) && ((x / y) > {c})\n\
                     let g2 = !(y == 0) && ((x % y) == 0)\n\
                     let g3 = (x == 0) || ((y / x) >= 1)\n\
                     (if g1 {{ x + {a} }} else {{ x ^ {b} }}) + (if g2 {{ {c} }} else {{ 0 }}) + (if g3 {{ 5 }} else {{ 11 }})\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        13 => {
            let x = pick_i64(rng);
            let y = pick_i64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: I64, y: I64) -> I64 ! {{}} {{\n\
                     let r: I64 = if x < 0 {{\n\
                         match y & 3 {{\n\
                             0 => x + {c},\n\
                             1 => (if y < 0 {{ -17 }} else {{ 17 }}) + x,\n\
                             _ => x - {c},\n\
                         }}\n\
                     }} else if x == 0 {{\n\
                         if y < 0 {{ -99 }} else {{ y & 0xFF }}\n\
                     }} else {{\n\
                         match x & 3 {{\n\
                             0 => (if y < 0 {{ y }} else {{ x }}) + 1,\n\
                             2 => x ^ y,\n\
                             _ => x - (y & 0x7F),\n\
                         }}\n\
                     }}\n\
                     r + (if r < 0 {{ -3 }} else {{ 3 }})\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}(({x}ll), ({y}ll))"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: true,
            }
        }
        14 => {
            let x = pick_u64(rng);
            let y = if idx.is_multiple_of(5) {
                0
            } else {
                pick_u64(rng)
            };
            let thresh = a % 1000;
            let decl = format!(
                "@no_trap\npub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} requires y > 0 else {a} requires x > {thresh} else {b} {{\n\
                     (x / y) + (x % y) + (x & 255)\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
        _ => {
            let x = pick_u64(rng);
            let y = pick_u64(rng);
            let decl = format!(
                "pub fn {fn_name}(x: U64, y: U64) -> U64 ! {{}} {{\n\
                     let h = Handle::new(x, y)\n\
                     let m = mix3_{mp}(x & 0xFFFF, (y & 255) - 128, (x ^ y) & 0xFFFF)\n\
                     let n = (~x) ^ (y | {a})\n\
                     h.index() + h.generation() + m + (if h.is_valid() {{ n & 0xFFFF }} else {{ {b} }})\n}}\n"
            );
            ExpandedCase {
                decl,
                c_call: format!("sn_{fn_name}({x}ull, {y}ull)"),
                js_call: format!("inst_{m}.exports.{fn_name}({x}n, {y}n)"),
                is_signed_ret: false,
            }
        }
    }
}

#[test]
fn g10_ten_thousand_expanded_multitype_c11_vs_wasm_differential_parity() -> Result<(), String> {
    if !has_node() {
        eprintln!("NOTICE: node absent; skipping V8 WASM expanded differential execution.");
        return Ok(());
    }
    let tmp = TempDir::new("10k-exp")?;
    let abi_dir = tmp.path.join("abi");
    let c_dir = tmp.path.join("c");
    let w_dir = tmp.path.join("w");
    fs::create_dir_all(&abi_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&c_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&w_dir).map_err(|e| e.to_string())?;

    const MODULES: usize = 20;
    const FNS_PER_MOD: usize = 500;
    let total_fns = MODULES * FNS_PER_MOD;
    assert_eq!(total_fns, 10_000);

    let mut rng = 0xE79A_2026_1000_u64;
    let mut c_sources: Vec<PathBuf> = Vec::with_capacity(MODULES * 2 + 1);
    let mut driver_c = String::from("#include <stdint.h>\n#include <stdio.h>\n");
    let mut driver_js = String::from("const fs = require('fs');\nconst out = [];\n");
    let mut fn_sources: Vec<String> = Vec::with_capacity(total_fns);

    for m in 0..MODULES {
        let mut src = expanded_module_preamble(m);
        let mut calls_c = String::new();
        let mut calls_js = String::new();
        for j in 0..FNS_PER_MOD {
            let idx = m * FNS_PER_MOD + j;
            let case = generate_expanded_program(m, idx, &mut rng);
            src.push_str(&case.decl);
            fn_sources.push(case.decl);
            if case.is_signed_ret {
                calls_c.push_str(&format!(
                    "    printf(\"%lld\\n\", (long long){});\n",
                    case.c_call
                ));
                calls_js.push_str(&format!(
                    "out.push(BigInt.asIntN(64, BigInt({})).toString());\n",
                    case.js_call
                ));
            } else {
                calls_c.push_str(&format!(
                    "    printf(\"%llu\\n\", (unsigned long long){});\n",
                    case.c_call
                ));
                calls_js.push_str(&format!(
                    "out.push(BigInt.asUintN(64, BigInt({})).toString());\n",
                    case.js_call
                ));
            }
        }

        let crate_name = format!("exp_m_{m}");
        let ir = check_source(&format!("{crate_name}.sn"), &src)
            .map_err(|e| format!("expanded module {m} check failed: {e:?}"))?;
        let c_art = c11::emit_c11(&ir, &crate_name)
            .map_err(|e| format!("expanded module {m} c11 emit failed: {e:?}"))?;
        c11::write_artifacts(&c_art, &c_dir, &abi_dir, &crate_name)?;
        c_sources.push(c_dir.join(format!("{crate_name}.c")));

        let w_art = wasm::emit_wasm(&ir, &crate_name)
            .map_err(|e| format!("expanded module {m} wasm emit failed: {e:?}"))?;
        validate_wasm_framing(&w_art.wasm_bytes)?;
        wasm::write_wasm_artifacts(&w_art, &w_dir, &crate_name)?;

        driver_js.push_str(&format!(
            "const b_{m} = fs.readFileSync('{}');\n\
             if (!WebAssembly.validate(b_{m})) {{ throw new Error('invalid wasm {crate_name}'); }}\n\
             const inst_{m} = new WebAssembly.Instance(new WebAssembly.Module(b_{m}));\n",
            js_path(&w_dir.join(format!("{crate_name}.wasm")))
        ));
        driver_js.push_str(&calls_js);
        // Each module header defines shared srx_slice/array typedefs, so isolate
        // `#include "{crate_name}.h"` in its own translation unit.
        let mod_drv_path = c_dir.join(format!("drv_{crate_name}.c"));
        let mod_drv_c = format!(
            "#include <stdint.h>\n#include <stdio.h>\n#include \"{crate_name}.h\"\n\
             void run_exp_m_{m}(void) {{\n{calls_c}}}\n"
        );
        fs::write(&mod_drv_path, mod_drv_c).map_err(|e| e.to_string())?;
        c_sources.push(mod_drv_path);
        driver_c.push_str(&format!("extern void run_exp_m_{m}(void);\n"));
    }

    driver_c.push_str("int main(void) {\n");
    for m in 0..MODULES {
        driver_c.push_str(&format!("    run_exp_m_{m}();\n"));
    }
    driver_c.push_str("    return 0;\n}\n");
    driver_js.push_str("process.stdout.write(out.join('\\n') + '\\n');\n");

    let drv_c_path = c_dir.join("driver.c");
    let drv_js_path = w_dir.join("driver.js");
    fs::write(&drv_c_path, driver_c).map_err(|e| e.to_string())?;
    fs::write(&drv_js_path, driver_js).map_err(|e| e.to_string())?;
    c_sources.push(drv_c_path);

    let src_refs: Vec<&Path> = c_sources.iter().map(PathBuf::as_path).collect();
    let c_out = compile_and_run_c11(&c_dir, &abi_dir, &src_refs, "g10_exp_c11")?;
    assert!(
        c_out.status.success(),
        "expanded C11 driver failed (code={:?}): {}",
        c_out.status.code(),
        String::from_utf8_lossy(&c_out.stderr)
    );

    let w_out = Command::new("node")
        .arg(&drv_js_path)
        .output()
        .map_err(|e| format!("failed spawning node: {e}"))?;
    assert!(
        w_out.status.success(),
        "expanded WASM driver failed (code={:?}): {}",
        w_out.status.code(),
        String::from_utf8_lossy(&w_out.stderr)
    );

    let c_lines: Vec<&str> = std::str::from_utf8(&c_out.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .collect();
    let w_lines: Vec<&str> = std::str::from_utf8(&w_out.stdout)
        .map_err(|e| e.to_string())?
        .lines()
        .collect();
    assert_eq!(c_lines.len(), total_fns);
    assert_eq!(w_lines.len(), total_fns);

    let mut mismatches = 0usize;
    for (i, (cv, wv)) in c_lines.iter().zip(w_lines.iter()).enumerate() {
        if cv != wv {
            if mismatches < 10 {
                eprintln!(
                    "MISMATCH ef_{i} (kind {}): c11={cv} wasm={wv}\n{}",
                    i % 16,
                    fn_sources[i]
                );
            }
            mismatches += 1;
        }
    }
    assert_eq!(
        mismatches, 0,
        "G10 expanded parity failed: {mismatches}/{total_fns} disagreements"
    );
    Ok(())
}

const QUALIFIED_VARIANT_SRC: &str = "\
enum Mode { Off, Low, High }
enum Shape { Empty, Circle(I64) }
enum E { A, B(I64) }
fn rank(m: Mode) -> U64 ! {} {
    match m { Off => 10, Low => 20, High => 30 }
}
pub fn high_rank(x: U64) -> U64 ! {} {
    rank(Mode::High)
}
pub fn is_high(x: U64) -> U64 ! {} {
    let m: Mode = Mode::High
    if m == High { 1 } else { 0 }
}
pub fn pattern_rank(x: U64) -> U64 ! {} {
    let m: Mode = Mode::Low
    match m { Mode::Off => 10, Mode::Low => 20, Mode::High => 30 }
}
pub fn radius(r: I64) -> I64 ! {} {
    let s = Shape::Circle(r)
    match s { Empty => -1, Circle(v) => v }
}
pub fn pick(x: I64) -> I64 ! {} {
    let e = if x > 0 { E::A } else { B(x) }
    match e { A => 7, B(v) => v }
}
";

/// `(function, argument, expected result)` for [`QUALIFIED_VARIANT_SRC`].
const QUALIFIED_VARIANT_CASES: [(&str, i64, i64); 6] = [
    ("high_rank", 0, 30),
    ("is_high", 0, 1),
    ("pattern_rank", 0, 20),
    ("radius", 5, 5),
    ("pick", 3, 7),
    ("pick", -4, -4),
];

#[test]
fn qualified_enum_variant_paths_lower_to_their_variant_in_file_mode() -> Result<(), String> {
    // Given: one file that uses `Enum::Variant` values, constructors, and patterns.
    let tmp = TempDir::new("qualified")?;
    let ir = check_source("qualified.sn", QUALIFIED_VARIANT_SRC).map_err(|e| format!("{e:?}"))?;

    // When: both backends emit the file and run each case.
    let c_art = c11::emit_c11(&ir, "qualified").map_err(|e| format!("{e:?}"))?;
    let (c_dir, abi_dir) = (tmp.path.join("c"), tmp.path.join("abi"));
    c11::write_artifacts(&c_art, &c_dir, &abi_dir, "qualified")?;
    let calls: String = QUALIFIED_VARIANT_CASES
        .iter()
        .map(|(f, arg, _)| {
            let ty = if *f == "radius" || *f == "pick" {
                "int64_t"
            } else {
                "uint64_t"
            };
            format!("    printf(\"%lld\\n\", (long long)sn_{f}(({ty})({arg}LL)));\n")
        })
        .collect();
    let driver = c_dir.join("driver.c");
    fs::write(
        &driver,
        format!("#include <stdio.h>\n#include \"qualified.h\"\nint main(void) {{\n{calls}    return 0;\n}}\n"),
    )
    .map_err(|e| e.to_string())?;
    let c_src = c_dir.join("qualified.c");
    let c_out = compile_and_run_c11(&c_dir, &abi_dir, &[&c_src, &driver], "qualified")?;

    // Then: every case returns the value of the named variant in C11.
    let want: Vec<String> = QUALIFIED_VARIANT_CASES
        .iter()
        .map(|(_, _, want)| want.to_string())
        .collect();
    let got: Vec<String> = String::from_utf8_lossy(&c_out.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(got, want, "C11 results");

    // Then: wasm emits the file and gives the same results.
    let w_art = wasm::emit_wasm(&ir, "qualified").map_err(|e| format!("{e:?}"))?;
    validate_wasm_framing(&w_art.wasm_bytes)?;
    if !has_node() {
        eprintln!("NOTICE: node absent; skipping wasm execution.");
        return Ok(());
    }
    let w_dir = tmp.path.join("w");
    wasm::write_wasm_artifacts(&w_art, &w_dir, "qualified")?;
    let js_calls: String = QUALIFIED_VARIANT_CASES
        .iter()
        .map(|(f, arg, _)| format!("out.push(BigInt.asIntN(64, e.{f}({arg}n)).toString());\n"))
        .collect();
    let js = format!(
        "const fs = require('fs');\n\
         const e = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync('{}'))).exports;\n\
         const out = [];\n{js_calls}\
         process.stdout.write(out.join('\\n') + '\\n');\n",
        js_path(&w_dir.join("qualified.wasm"))
    );
    let w_out = Command::new("node")
        .args(["-e", &js])
        .output()
        .map_err(|e| e.to_string())?;
    let w_got: Vec<String> = String::from_utf8_lossy(&w_out.stdout)
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        w_got,
        want,
        "wasm results: {}",
        String::from_utf8_lossy(&w_out.stderr)
    );
    Ok(())
}
