//! Real pure-Shulni Stage 2 self-hosting compiler pipeline verification (`SN-DEF-008` progress).
//!
//! Compiles `wave4/selfhost` (pure `.sn` lex -> iterative parse -> effect/recursion check ->
//! iterative ISO C11 emitter) through BOTH `Backend Tier 1` (strict ISO C11 + UBSan) and
//! `Backend Tier 2` (`wasm32` / `WASI 0.3`), asserts identical `(code, out_len, m61_digest)`
//! across all 41 samples (16 valid programs + 25 static errors), and compiles & executes the
//! emitted ISO C11 output under strict `-std=c11 -pedantic-errors -Wall -Wextra -Werror`.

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
        "srx-sn-selfhost-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn detect_c11_cc() -> Option<(String, bool)> {
    if let Ok(explicit) = std::env::var("SRX_SN_CC")
        && !explicit.trim().is_empty()
    {
        let bin = explicit.trim().to_owned();
        let lower = bin.to_ascii_lowercase();
        return Some((bin, lower == "cl" || lower.ends_with("cl.exe")));
    }
    if cfg!(target_env = "msvc") && Command::new("cl").output().is_ok() {
        return Some(("cl".to_owned(), true));
    }
    for cand in ["clang", "gcc", "cc"] {
        if Command::new(cand).arg("--version").output().is_ok() {
            return Some((cand.to_owned(), false));
        }
    }
    None
}

fn compile_c11(
    cc: &str,
    is_msvc: bool,
    dir: &std::path::Path,
    abi_dir: &std::path::Path,
    sources: &[&str],
    out_bin: &std::path::Path,
    ubsan: bool,
) -> Result<(), String> {
    let mut cmd = Command::new(cc);
    cmd.current_dir(dir);
    if is_msvc {
        cmd.args([
            "/nologo",
            "/std:c11",
            "/W4",
            "/WX",
            "/permissive-",
            "/D_CRT_SECURE_NO_WARNINGS",
        ])
        .arg(format!("/I{}", abi_dir.display()));
        for s in sources {
            cmd.arg(s);
        }
        cmd.arg(format!("/Fe:{}", out_bin.display()));
    } else {
        cmd.args([
            "-std=c11",
            "-pedantic-errors",
            "-Wall",
            "-Wextra",
            "-Werror",
        ]);
        if ubsan {
            cmd.arg("-fsanitize=undefined");
        }
        cmd.arg("-I").arg(abi_dir);
        for s in sources {
            cmd.arg(s);
        }
        cmd.arg("-o").arg(out_bin);
    }
    let out = cmd.output().map_err(|e| format!("spawn {cc}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "C11 compile failed ({}):\n{}\n{}",
            sources.join(", "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

#[test]
fn selfhost_stage2_pure_sn_compiler_tier1_c11_exec_and_tier2_wasm_parity() -> Result<(), String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pkg_dir = manifest_dir.join("wave4/selfhost");
    let src_dir = pkg_dir.join("src");

    // 1. Canonical formatting idempotence across all 5 .sn files.
    let mut sn_count = 0usize;
    for entry in fs::read_dir(&src_dir).map_err(|e| format!("read {src_dir:?}: {e}"))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("sn") {
            continue;
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("read {path:?}: {e}"))?;
        let ast = srx_sn::frontend::parse_module(&path.display().to_string(), &raw)
            .map_err(|e| format!("parse {path:?}: {e:?}"))?;
        let formatted = srx_sn::frontend::format_module(&ast);
        assert_eq!(raw, formatted, "non-canonical formatting in {path:?}");
        sn_count += 1;
    }
    assert_eq!(sn_count, 5, "expected lex, parse, check, emit, and lib.sn");

    // 2. McuStaticVault (G5): zero Alloc, zero recursion, < 256 KiB SRAM, valid SHA-256 sn.lock.
    let manifest_path = pkg_dir.join("sn.toml");
    let (loaded, ir_mod) = srx_sn::pkg::check_package_with_profile(
        &manifest_path,
        srx_sn::ir::TargetProfile::McuStaticVault,
    )
    .map_err(|e| format!("check stage2_core mcu: {e:?}"))?;
    assert!(
        ir_mod.no_trap_fns >= 19,
        "stage2_core expected >= 19 @no_trap functions, got {}",
        ir_mod.no_trap_fns
    );
    for f in &ir_mod.functions {
        assert!(
            !f.inferred_effects.contains(srx_sn::frontend::Effect::Alloc),
            "stage2_core::{} unexpectedly requires Alloc",
            f.name
        );
    }
    let total_struct_bytes = ir_mod.structs.iter().map(|s| s.size).sum::<usize>();
    let max_frame_bytes = ir_mod
        .functions
        .iter()
        .map(|f| f.frame_layout.frame_bytes)
        .max()
        .unwrap_or(0);
    assert!(
        total_struct_bytes.saturating_add(max_frame_bytes) < 256 * 1024,
        "stage2_core exceeds 256 KiB SRAM budget: structs={total_struct_bytes} frame={max_frame_bytes}"
    );
    let lock_text =
        fs::read_to_string(pkg_dir.join("sn.lock")).map_err(|e| format!("read sn.lock: {e}"))?;
    srx_sn::pkg::verify_lockfile(&lock_text, &loaded.lock)?;

    let dir = temp_dir("stage2");
    let mut c11_digests: Vec<(u32, u32, u64)> = Vec::new();

    // 3. Backend Tier 1: compile stage2_core, run parity suite, dump & compile emitted ISO C11.
    if let Some((cc, is_msvc)) = detect_c11_cc() {
        let out_dir = dir.join("c11");
        let abi_dir = out_dir.join("abi");
        let c11_art = srx_sn::c11::emit_c11(&ir_mod, "stage2_core")
            .map_err(|e| format!("emit_c11 stage2_core: {e:?}"))?;
        srx_sn::c11::write_artifacts(&c11_art, &out_dir, &abi_dir, "stage2_core")?;

        let driver = out_dir.join("driver.c");
        let driver_src = r#"
#define _CRT_SECURE_NO_WARNINGS 1
#include "stage2_core.h"
#include <stdio.h>
#include <stdlib.h>

static int dump_sample(uint32_t id, const char *path) {
    srx_lex__SrcBuf_t *src = (srx_lex__SrcBuf_t *)calloc(1u, sizeof(*src));
    srx_lex__TokBuf_t *toks = (srx_lex__TokBuf_t *)calloc(1u, sizeof(*toks));
    srx_parse__AstBuf_t *ast = (srx_parse__AstBuf_t *)calloc(1u, sizeof(*ast));
    srx_emit__OutBuf_t *out = (srx_emit__OutBuf_t *)calloc(1u, sizeof(*out));
    FILE *fp = NULL;
    uint32_t rc = 0u;
    if (!src || !toks || !ast || !out) {
        free(src); free(toks); free(ast); free(out);
        return 1;
    }
    sn_stage2_load_sample(id, src);
    rc = sn_stage2_compile(src, toks, ast, out);
    if (rc != 0u) {
        fprintf(stderr, "sample %u compile failed: %u\n", id, rc);
        free(src); free(toks); free(ast); free(out);
        return 2;
    }
    fp = fopen(path, "wb");
    if (!fp) {
        free(src); free(toks); free(ast); free(out);
        return 3;
    }
    if (fwrite(out->bytes.data, 1u, (size_t)out->len, fp) != (size_t)out->len) {
        fclose(fp);
        free(src); free(toks); free(ast); free(out);
        return 4;
    }
    fclose(fp);
    free(src); free(toks); free(ast); free(out);
    return 0;
}

int main(int argc, char **argv) {
    uint32_t suite = sn_selfhost_parity_suite();
    if (suite != 0u) {
        fprintf(stderr, "selfhost_parity_suite failed: %u\n", suite);
        return 10;
    }
    if (argc == 20) {
        if (dump_sample(1u, argv[1]) != 0) return 11;
        if (dump_sample(2u, argv[2]) != 0) return 12;
        if (dump_sample(3u, argv[3]) != 0) return 13;
        if (dump_sample(8u, argv[4]) != 0) return 14;
        if (dump_sample(11u, argv[5]) != 0) return 15;
        if (dump_sample(14u, argv[6]) != 0) return 16;
        if (dump_sample(17u, argv[7]) != 0) return 17;
        if (dump_sample(21u, argv[8]) != 0) return 18;
        if (dump_sample(22u, argv[9]) != 0) return 19;
        if (dump_sample(26u, argv[10]) != 0) return 20;
        if (dump_sample(27u, argv[11]) != 0) return 21;
        if (dump_sample(31u, argv[12]) != 0) return 22;
        if (dump_sample(32u, argv[13]) != 0) return 23;
        if (dump_sample(33u, argv[14]) != 0) return 24;
        if (dump_sample(36u, argv[15]) != 0) return 25;
        if (dump_sample(37u, argv[16]) != 0) return 26;
        if (dump_sample(42u, argv[17]) != 0) return 27;
        if (dump_sample(43u, argv[18]) != 0) return 28;
        if (dump_sample(44u, argv[19]) != 0) return 29;
    }
    for (uint32_t id = 1u; id <= 46u; id += 1u) {
        uint32_t code = sn_stage2_sample_compile_code(id);
        uint32_t len = sn_stage2_sample_out_len(id);
        uint64_t dig = sn_stage2_sample_out_digest(id);
        printf("%u,%u,%llu\n", code, len, (unsigned long long)dig);
    }
    return 0;
}
"#;
        fs::write(&driver, driver_src).map_err(|e| e.to_string())?;
        let bin = out_dir.join(if is_msvc { "stage2.exe" } else { "stage2" });
        compile_c11(
            &cc,
            is_msvc,
            &out_dir,
            &abi_dir,
            &["stage2_core.c", "driver.c"],
            &bin,
            true,
        )?;

        let s1 = out_dir.join("emitted_add2.c");
        let s2 = out_dir.join("emitted_sum_to.c");
        let s3 = out_dir.join("emitted_run.c");
        let s8 = out_dir.join("emitted_safe_inc.c");
        let s11 = out_dir.join("emitted_score.c");
        let s14 = out_dir.join("emitted_run_arr.c");
        let s17 = out_dir.join("emitted_tally_odds.c");
        let s21 = out_dir.join("emitted_bit_mix.c");
        let s22 = out_dir.join("emitted_eval_wrap.c");
        let s26 = out_dir.join("emitted_ring_total.c");
        let s27 = out_dir.join("emitted_mod_eval.c");
        let s31 = out_dir.join("emitted_multi_arr_eval.c");
        let s32 = out_dir.join("emitted_grade_opt.c");
        let s33 = out_dir.join("emitted_reexport_eval.c");
        let s36 = out_dir.join("emitted_tail_calc.c");
        let s37 = out_dir.join("emitted_ext_step.c");
        let s42 = out_dir.join("emitted_frame_score.c");
        let s43 = out_dir.join("emitted_pkt_eval.c");
        let s44 = out_dir.join("emitted_compound_eval.c");
        let run = Command::new(&bin)
            .arg(&s1)
            .arg(&s2)
            .arg(&s3)
            .arg(&s8)
            .arg(&s11)
            .arg(&s14)
            .arg(&s17)
            .arg(&s21)
            .arg(&s22)
            .arg(&s26)
            .arg(&s27)
            .arg(&s31)
            .arg(&s32)
            .arg(&s33)
            .arg(&s36)
            .arg(&s37)
            .arg(&s42)
            .arg(&s43)
            .arg(&s44)
            .output()
            .map_err(|e| format!("run stage2 c11: {e}"))?;
        assert!(
            run.status.success(),
            "stage2 C11 failed ({:?}): {}",
            run.status.code(),
            String::from_utf8_lossy(&run.stderr)
        );
        let stdout = String::from_utf8_lossy(&run.stdout);
        for line in stdout.lines() {
            let mut parts = line.split(',');
            let code = parts
                .next()
                .ok_or("missing code")?
                .parse::<u32>()
                .map_err(|e| e.to_string())?;
            let len = parts
                .next()
                .ok_or("missing len")?
                .parse::<u32>()
                .map_err(|e| e.to_string())?;
            let dig = parts
                .next()
                .ok_or("missing digest")?
                .parse::<u64>()
                .map_err(|e| e.to_string())?;
            c11_digests.push((code, len, dig));
        }
        assert_eq!(c11_digests.len(), 46);

        // Compile & execute the actual ISO C11 emitted BY the pure-.sn Stage 2 compiler!
        let check_dir = dir.join("emitted_check");
        fs::create_dir_all(&check_dir).map_err(|e| e.to_string())?;
        let harness = check_dir.join("harness.c");
        let emitted_s1 = fs::read_to_string(&s1).map_err(|e| e.to_string())?;
        let emitted_s2 = fs::read_to_string(&s2).map_err(|e| e.to_string())?;
        let emitted_s3 = fs::read_to_string(&s3).map_err(|e| e.to_string())?;
        let emitted_s8 = fs::read_to_string(&s8).map_err(|e| e.to_string())?;
        let emitted_s11 = fs::read_to_string(&s11).map_err(|e| e.to_string())?;
        let emitted_s14 = fs::read_to_string(&s14).map_err(|e| e.to_string())?;
        let emitted_s17 = fs::read_to_string(&s17).map_err(|e| e.to_string())?;
        let emitted_s21 = fs::read_to_string(&s21).map_err(|e| e.to_string())?;
        let emitted_s22 = fs::read_to_string(&s22).map_err(|e| e.to_string())?;
        let emitted_s26 = fs::read_to_string(&s26).map_err(|e| e.to_string())?;
        let emitted_s27 = fs::read_to_string(&s27).map_err(|e| e.to_string())?;
        let emitted_s31 = fs::read_to_string(&s31).map_err(|e| e.to_string())?;
        let emitted_s32 = fs::read_to_string(&s32).map_err(|e| e.to_string())?;
        let emitted_s33 = fs::read_to_string(&s33).map_err(|e| e.to_string())?;
        let emitted_s36 = fs::read_to_string(&s36).map_err(|e| e.to_string())?;
        let emitted_s37 = fs::read_to_string(&s37).map_err(|e| e.to_string())?;
        let emitted_s42 = fs::read_to_string(&s42).map_err(|e| e.to_string())?;
        let emitted_s43 = fs::read_to_string(&s43).map_err(|e| e.to_string())?;
        let emitted_s44 = fs::read_to_string(&s44).map_err(|e| e.to_string())?;
        assert!(
            emitted_s1.contains("sn_add2")
                && emitted_s2.contains("sn_sum_to")
                && emitted_s3.contains("sn_dbl")
                && emitted_s8.contains("sn_safe_inc")
                && emitted_s11.contains("BASE")
                && emitted_s11.contains("typedef struct srx_Pair")
                && emitted_s11.contains("for (uint64_t i")
                && emitted_s11.contains("sn_score")
                && emitted_s14.contains("typedef uint32_t srx_Mode_t;")
                && emitted_s14.contains("#define SRX_Mode_Add 0u")
                && emitted_s14.contains("uint64_t buf[4] = { 0 };")
                && emitted_s14.contains("sn_run_arr")
                && emitted_s17.contains("srx_Counter_t *c")
                && emitted_s17.contains("c->total +=")
                && emitted_s17.contains("continue;")
                && emitted_s17.contains("break;")
                && emitted_s17.contains("sn_tally_odds")
                && emitted_s21.contains("for (;;)")
                && emitted_s21.contains("<<")
                && emitted_s21.contains(">>")
                && emitted_s21.contains("^")
                && emitted_s21.contains("sn_bit_mix")
                && emitted_s22.contains("srx_res_t")
                && emitted_s22.contains("srx_opt_t")
                && emitted_s22.contains("srx_try_")
                && emitted_s22.contains("sn_eval_wrap")
                && emitted_s26.contains("uint64_t data[4];")
                && emitted_s26.contains("void sn_push_val")
                && emitted_s26.contains("return;")
                && emitted_s26.contains("r->data[i] = v;")
                && emitted_s26.contains("const uint64_t *a")
                && emitted_s26.contains("sn_ring_total")
                && emitted_s27.contains("#define SRX_math__K 3ULL")
                && emitted_s27.contains("sn_math__scale")
                && emitted_s27.contains("sn_mod_eval")
                && emitted_s31.contains("uint64_t tbl[4] = { 16ULL, 10ULL, 100ULL, x };")
                && emitted_s31.contains("void sn_patch_arr")
                && emitted_s31.contains("sn_mix4")
                && emitted_s31.contains("sn_multi_arr_eval")
                && emitted_s32.contains("sn_pick")
                && emitted_s32.contains("1000ULL")
                && emitted_s32.contains("sn_grade_opt")
                && emitted_s33.contains("#define SRX_inner__STEP 5ULL")
                && emitted_s33.contains("sn_inner__bump")
                && emitted_s33.contains("sn_reexport_eval")
                && emitted_s36.contains("sn_tail_calc")
                && emitted_s37.contains("extern uint64_t host_bump(")
                && emitted_s37.contains("sn_ext_step")
                && emitted_s42.contains("uint8_t tag;")
                && emitted_s42.contains("uint32_t len;")
                && emitted_s42.contains("uint8_t buf[4];")
                && emitted_s42.contains("uint8_t sn_is_dig(uint8_t b)")
                && emitted_s42.contains("uint32_t sn_sum_u8(const uint8_t *a, uint32_t n)")
                && emitted_s42.contains("uint32_t sn_frame_score(uint8_t b)")
                && emitted_s43.contains("uint16_t ver;")
                && emitted_s43.contains("srx_Hdr_t hdr;")
                && emitted_s43.contains("srx_Op_t op;")
                && emitted_s43.contains("sn_pkt_eval")
                && emitted_s44.contains("sn_step_acc")
                && emitted_s44.contains("sn_compound_eval"),
            "missing expected emitted C11 functions; s42:\n{emitted_s42}\ns43:\n{emitted_s43}\ns44:\n{emitted_s44}"
        );
        fs::write(check_dir.join("s1.c"), &emitted_s1).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s2.c"), &emitted_s2).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s3.c"), &emitted_s3).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s8.c"), &emitted_s8).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s11.c"), &emitted_s11).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s14.c"), &emitted_s14).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s17.c"), &emitted_s17).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s21.c"), &emitted_s21).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s22.c"), &emitted_s22).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s26.c"), &emitted_s26).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s27.c"), &emitted_s27).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s31.c"), &emitted_s31).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s32.c"), &emitted_s32).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s33.c"), &emitted_s33).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s36.c"), &emitted_s36).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s37.c"), &emitted_s37).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s42.c"), &emitted_s42).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s43.c"), &emitted_s43).map_err(|e| e.to_string())?;
        fs::write(check_dir.join("s44.c"), &emitted_s44).map_err(|e| e.to_string())?;
        fs::write(
            &harness,
            r#"
#include <stdint.h>
uint64_t host_bump(uint64_t x) { return x + 10ULL; }
uint64_t sn_add2(uint64_t a, uint64_t b);
uint64_t sn_sum_to(uint64_t n);
uint64_t sn_run(uint64_t a);
uint64_t sn_safe_inc(uint64_t x);
uint64_t sn_score(uint64_t n);
uint64_t sn_run_arr(uint32_t m, uint64_t k);
uint64_t sn_tally_odds(uint64_t n);
uint64_t sn_bit_mix(uint64_t n);
uint64_t sn_eval_wrap(uint64_t a, uint64_t b);
uint64_t sn_ring_total(uint64_t x);
uint64_t sn_mod_eval(uint64_t x);
uint64_t sn_multi_arr_eval(uint64_t x);
uint64_t sn_grade_opt(uint64_t x);
uint64_t sn_reexport_eval(uint64_t x);
uint64_t sn_tail_calc(uint64_t a);
uint64_t sn_ext_step(uint64_t x);
uint32_t sn_frame_score(uint8_t b);
uint64_t sn_pkt_eval(uint32_t op, uint64_t v);
uint64_t sn_compound_eval(uint64_t x);
int main(void) {
    if (sn_add2(19ULL, 23ULL) != 42ULL) return 1;
    if (sn_sum_to(100ULL) != 5050ULL) return 2;
    if (sn_run(3ULL) != 6ULL) return 3;
    if (sn_run(7ULL) != 15ULL) return 4;
    if (sn_safe_inc(0ULL) != 7ULL) return 5;
    if (sn_safe_inc(5ULL) != 6ULL) return 6;
    if (sn_score(1ULL) != 10ULL) return 7;
    if (sn_score(5ULL) != 28ULL) return 8;
    if (sn_run_arr(0u, 10ULL) != 13ULL) return 9;
    if (sn_run_arr(1u, 10ULL) != 24ULL) return 10;
    if (sn_run_arr(9u, 10ULL) != 0ULL) return 11;
    if (sn_tally_odds(4ULL) != 42ULL) return 12;
    if (sn_tally_odds(10ULL) != 164ULL) return 13;
    if (sn_bit_mix(4ULL) != 15ULL) return 14;
    if (sn_bit_mix(6ULL) != 61ULL) return 15;
    if (sn_eval_wrap(20ULL, 4ULL) != 22ULL) return 16;
    if (sn_eval_wrap(20ULL, 0ULL) != 106ULL) return 17;
    if (sn_ring_total(10ULL) != 25ULL) return 18;
    if (sn_ring_total(7ULL) != 19ULL) return 19;
    if (sn_mod_eval(4ULL) != 18ULL) return 20;
    if (sn_mod_eval(9ULL) != 33ULL) return 21;
    if (sn_multi_arr_eval(5ULL) != 125ULL) return 22;
    if (sn_multi_arr_eval(30ULL) != 150ULL) return 23;
    if (sn_grade_opt(0ULL) != 7ULL) return 24;
    if (sn_grade_opt(3ULL) != 31ULL) return 25;
    if (sn_grade_opt(7ULL) != 108ULL) return 26;
    if (sn_grade_opt(12ULL) != 1001ULL) return 27;
    if (sn_reexport_eval(10ULL) != 22ULL) return 28;
    if (sn_reexport_eval(1ULL) != 13ULL) return 29;
    if (sn_tail_calc(5ULL) != 30ULL) return 30;
    if (sn_tail_calc(15ULL) != 26ULL) return 31;
    if (sn_ext_step(31ULL) != 42ULL) return 32;
    if (sn_frame_score(50u) != 156u) return 33;
    if (sn_frame_score(0u) != 0u) return 34;
    if (sn_frame_score(97u) != 6u) return 35;
    if (sn_pkt_eval(0u, 10ULL) != 12ULL) return 36;
    if (sn_pkt_eval(1u, 10ULL) != 22ULL) return 37;
    if (sn_compound_eval(4ULL) != 1ULL) return 38;
    if (sn_compound_eval(7ULL) != 6ULL) return 39;
    return 0;
}
"#,
        )
        .map_err(|e| e.to_string())?;
        let check_bin = check_dir.join(if is_msvc { "exec.exe" } else { "exec" });
        compile_c11(
            &cc,
            is_msvc,
            &check_dir,
            &check_dir,
            &[
                "s1.c",
                "s2.c",
                "s3.c",
                "s8.c",
                "s11.c",
                "s14.c",
                "s17.c",
                "s21.c",
                "s22.c",
                "s26.c",
                "s27.c",
                "s31.c",
                "s32.c",
                "s33.c",
                "s36.c",
                "s37.c",
                "s42.c",
                "s43.c",
                "s44.c",
                "harness.c",
            ],
            &check_bin,
            true,
        )?;
        let exec = Command::new(&check_bin)
            .output()
            .map_err(|e| format!("run emitted c11: {e}"))?;
        assert!(
            exec.status.success(),
            "emitted C11 execution failed ({:?}): {}",
            exec.status.code(),
            String::from_utf8_lossy(&exec.stderr)
        );
    }

    // 4. Backend Tier 2: wasm32 / WASI 0.3 parity & exact (code, len, m61_digest) match vs Tier 1.
    let wasm_art = srx_sn::wasm::emit_wasm(&ir_mod, "stage2_core")
        .map_err(|e| format!("emit_wasm stage2_core: {e:?}"))?;
    assert!(wasm_art.wasm_bytes.starts_with(b"\0asm\x01\0\0\0"));
    assert!(
        wasm_art.wasm_bytes.len() <= 256 * 1024,
        "stage2_core.wasm exceeded 256 KiB budget: {} B",
        wasm_art.wasm_bytes.len()
    );

    if Command::new("node").arg("--version").output().is_ok() {
        let wasm_path = dir.join("stage2_core.wasm");
        fs::write(&wasm_path, &wasm_art.wasm_bytes).map_err(|e| e.to_string())?;
        let wasm_json_path = wasm_path
            .display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let js = format!(
            "const fs=require('fs');const b=fs.readFileSync(\"{wasm_json_path}\");if(!WebAssembly.validate(b))process.exit(2);const i=new WebAssembly.Instance(new WebAssembly.Module(b),{{}});const e=i.exports;if(e.selfhost_parity_suite()!==0)process.exit(3);for(let id=1;id<=46;id++){{console.log(e.stage2_sample_compile_code(id)+','+e.stage2_sample_out_len(id)+','+e.stage2_sample_out_digest(id).toString());}}"
        );
        let out = Command::new("node")
            .args(["-e", &js])
            .output()
            .map_err(|e| format!("spawn node: {e}"))?;
        assert!(
            out.status.success(),
            "WASM stage2_core failed ({:?}): {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        if !c11_digests.is_empty() {
            let mut wasm_digests: Vec<(u32, u32, u64)> = Vec::new();
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let mut parts = line.split(',');
                let code = parts
                    .next()
                    .ok_or("missing wasm code")?
                    .parse::<u32>()
                    .map_err(|e| e.to_string())?;
                let len = parts
                    .next()
                    .ok_or("missing wasm len")?
                    .parse::<u32>()
                    .map_err(|e| e.to_string())?;
                let dig = parts
                    .next()
                    .ok_or("missing wasm digest")?
                    .parse::<u64>()
                    .map_err(|e| e.to_string())?;
                wasm_digests.push((code, len, dig));
            }
            assert_eq!(
                wasm_digests, c11_digests,
                "Stage 2a (C11) vs Stage 2b (WASM) emitted C11 parity mismatch"
            );
        }
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
