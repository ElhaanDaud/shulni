//! End-to-end DWARF v5, WebAssembly `name`/custom debug sections, `#line` directives,
//! and `map-trap` source-map verification tests (`SN-FF-031`, `G7`).

use srx_sn::c11::{self, C11Options};
use srx_sn::check_source;
use srx_sn::dwarf;
use srx_sn::wasm::{self, WasmOptions};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "srx-sn-dwarf-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_uleb(bytes: &[u8], pos: &mut usize) -> Result<u64, String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        let b = *bytes.get(*pos).ok_or("truncated ULEB128")?;
        *pos += 1;
        result |= u64::from(b & 0x7F) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift = shift.saturating_add(7);
        if shift >= 64 {
            return Err("ULEB128 overflow".to_owned());
        }
    }
}

fn parse_wasm_custom_sections(wasm: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if !wasm.starts_with(b"\0asm\x01\0\0\0") {
        return Err("missing wasm magic/version".to_owned());
    }
    let mut pos = 8usize;
    let mut custom = BTreeMap::new();
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let len = usize::try_from(read_uleb(wasm, &mut pos)?).map_err(|_| "len overflow")?;
        let end = pos.saturating_add(len);
        let payload = wasm.get(pos..end).ok_or("truncated wasm section")?;
        if id == 0 {
            let mut sp = 0usize;
            let name_len =
                usize::try_from(read_uleb(payload, &mut sp)?).map_err(|_| "name len overflow")?;
            let name_end = sp.saturating_add(name_len);
            let name_bytes = payload.get(sp..name_end).ok_or("truncated custom name")?;
            let name = std::str::from_utf8(name_bytes)
                .map_err(|e| format!("invalid utf8 section name: {e}"))?
                .to_owned();
            custom.insert(name, payload[name_end..].to_vec());
        }
        pos = end;
    }
    Ok(custom)
}

#[test]
fn c11_emit_line_directives_and_dwarf_v5_sections_roundtrip() -> Result<(), String> {
    let src = "\
pub fn add_pair(a: U64, b: U64) -> U64 ! {} {
    a + b
}

pub fn triple(x: U64) -> U64 ! {} {
    add_pair(x, x) + x
}
";
    let ir = check_source("math_dbg.sn", src).map_err(|e| format!("{e:?}"))?;
    let opts = C11Options {
        emit_line_directives: true,
        emit_dwarf: true,
        ..C11Options::default()
    };
    let art = c11::emit_c11_with_options(&ir, "math_dbg", opts).map_err(|e| format!("{e:?}"))?;
    assert!(art.c_source.contains("#line 1 \"math_dbg.sn\""));
    assert!(art.c_source.contains("#line 5 \"math_dbg.sn\""));
    assert!(art.source_map_yaml.contains("target: \"c11\""));

    let dwarf_sec = art
        .dwarf_sections
        .as_ref()
        .ok_or("expected dwarf_sections when emit_dwarf=true")?;
    let summary = dwarf::parse_dwarf_v5_summary(dwarf_sec)?;
    assert_eq!(summary.version, 5);
    assert_eq!(summary.unit_type, 1);
    assert_eq!(summary.address_size, 4);
    assert_eq!(summary.subprogram_count, 2);
    assert_eq!(summary.line_sequences, 2);
    assert!(summary.string_bytes > 10);

    let dir = temp_dir("c11");
    let out_dir = dir.join("out");
    let abi_dir = dir.join("abi");
    c11::write_artifacts(&art, &out_dir, &abi_dir, "math_dbg")?;
    for ext in ["debug_str", "debug_abbrev", "debug_info", "debug_line"] {
        assert!(
            out_dir.join(format!("math_dbg.{ext}")).is_file(),
            "missing DWARF v5 sidecar math_dbg.{ext}"
        );
    }

    // Strict ISO C11 compilation confirms emitted #line directives stay valid.
    for cc in ["clang", "gcc", "cc"] {
        if Command::new(cc).arg("--version").output().is_ok() {
            let build = Command::new(cc)
                .current_dir(&out_dir)
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-c",
                    "-I",
                ])
                .arg(&abi_dir)
                .arg("math_dbg.c")
                .arg("-o")
                .arg(out_dir.join("math_dbg.o"))
                .output()
                .map_err(|e| format!("spawn {cc}: {e}"))?;
            assert!(
                build.status.success(),
                "C11 compile with #line failed:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            break;
        }
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn wasm_emit_debug_custom_sections_v8_validate_and_map_trap_cli() -> Result<(), String> {
    let src = "\
pub fn square(x: U64) -> U64 ! {} {
    x * x
}

pub fn sum_sq(a: U64, b: U64) -> U64 ! {} {
    square(a) + square(b)
}
";
    let ir = check_source("sq.sn", src).map_err(|e| format!("{e:?}"))?;
    let art = wasm::emit_wasm_with_options(
        &ir,
        "sq",
        WasmOptions {
            emit_debug: true,
            ..WasmOptions::default()
        },
    )
    .map_err(|e| format!("{e:?}"))?;

    let custom = parse_wasm_custom_sections(&art.wasm_bytes)?;
    for name in [
        "name",
        ".debug_str",
        ".debug_abbrev",
        ".debug_info",
        ".debug_line",
    ] {
        assert!(custom.contains_key(name), "missing custom section '{name}'");
    }
    let name_sec = custom.get("name").ok_or("missing name section")?;
    let name_text = String::from_utf8_lossy(name_sec);
    assert!(name_text.contains("square"));
    assert!(name_text.contains("sum_sq"));

    let embedded_dwarf = dwarf::DwarfSections {
        debug_str: custom
            .get(".debug_str")
            .cloned()
            .ok_or("missing .debug_str")?,
        debug_abbrev: custom
            .get(".debug_abbrev")
            .cloned()
            .ok_or("missing .debug_abbrev")?,
        debug_info: custom
            .get(".debug_info")
            .cloned()
            .ok_or("missing .debug_info")?,
        debug_line: custom
            .get(".debug_line")
            .cloned()
            .ok_or("missing .debug_line")?,
    };
    let summary = dwarf::parse_dwarf_v5_summary(&embedded_dwarf)?;
    assert_eq!(summary.version, 5);
    assert_eq!(summary.subprogram_count, 2);
    assert_eq!(summary.line_sequences, 2);

    // Check .wasm.map.yaml code offsets/lengths and lookup helpers.
    let entries = dwarf::parse_wasm_source_map_yaml(&art.source_map_yaml)?;
    assert_eq!(entries.len(), 2);
    assert!(entries[0].wasm_code_len > 0);
    assert!(entries[1].wasm_code_offset >= entries[0].wasm_code_offset + entries[0].wasm_code_len);
    let hit_off =
        dwarf::lookup_wasm_trap_by_code_offset(&art.source_map_yaml, entries[1].wasm_code_offset)?;
    assert_eq!(hit_off.fn_path, "sum_sq");
    let hit_idx =
        dwarf::lookup_wasm_trap_by_func_index(&art.source_map_yaml, entries[0].wasm_func_index)?;
    assert_eq!(hit_idx.fn_path, "square");

    let dir = temp_dir("wasm");
    let sn_path = dir.join("sq.sn");
    let out_dir = dir.join("out");
    fs::write(&sn_path, src).map_err(|e| e.to_string())?;

    // Verify CLI --debug-info + map-trap --func-index / --wasm-offset / --symbol.
    let bin = env!("CARGO_BIN_EXE_srx-sn");
    let emit_out = Command::new(bin)
        .args(["emit-wasm", "--debug-info", "--out-dir"])
        .arg(&out_dir)
        .arg(&sn_path)
        .output()
        .map_err(|e| e.to_string())?;
    assert!(
        emit_out.status.success(),
        "emit-wasm --debug-info failed: {}",
        String::from_utf8_lossy(&emit_out.stderr)
    );
    let map_path = out_dir.join("sq.wasm.map.yaml");
    let mt_idx = Command::new(bin)
        .args(["map-trap", "--map"])
        .arg(&map_path)
        .args(["--func-index", &entries[0].wasm_func_index.to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(mt_idx.status.success());
    assert!(String::from_utf8_lossy(&mt_idx.stdout).contains("fn_path=square"));

    let mt_off = Command::new(bin)
        .args(["map-trap", "--map"])
        .arg(&map_path)
        .args(["--wasm-offset", &entries[1].wasm_code_offset.to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(mt_off.status.success());
    assert!(String::from_utf8_lossy(&mt_off.stdout).contains("fn_path=sum_sq"));

    // Verify Node.js V8 accepts the binary with all 5 custom debug sections and executes cleanly.
    if Command::new("node").arg("--version").output().is_ok() {
        let wasm_path = out_dir.join("sq.wasm");
        let wasm_json_path = wasm_path
            .display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let js = format!(
            "const fs=require('fs');const b=fs.readFileSync(\"{wasm_json_path}\");if(!WebAssembly.validate(b))process.exit(2);const i=new WebAssembly.Instance(new WebAssembly.Module(b),{{}});process.exit(i.exports.sum_sq(3n,4n)===25n?0:1);"
        );
        let run = Command::new("node")
            .args(["-e", &js])
            .output()
            .map_err(|e| e.to_string())?;
        assert!(
            run.status.success(),
            "Node.js V8 debug wasm failed ({:?}): {}",
            run.status.code(),
            String::from_utf8_lossy(&run.stderr)
        );
    }

    // Verify K-INV-12 scrub blocks leaked secrets inside WASM source maps.
    let bad_map = dir.join("bad.wasm.map.yaml");
    fs::write(
        &bad_map,
        "schema_version: 1\ntarget: \"wasm32-wasi-0.3\"\nfile: \"sk_live_secret.sn\"\nentries: []\n",
    )
    .map_err(|e| e.to_string())?;
    let bad_res = Command::new(bin)
        .args(["map-trap", "--map"])
        .arg(&bad_map)
        .args(["--func-index", "0"])
        .output()
        .map_err(|e| e.to_string())?;
    assert_eq!(bad_res.status.code(), Some(1));

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
