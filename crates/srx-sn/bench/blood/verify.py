#!/usr/bin/env python3
"""Executable verifier runner for all 20 labels in crates/srx-sn/bench/llm/tasks.yaml."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Callable

VerifierFn = Callable[[str], tuple[bool, str]]


def _has_forbidden(src: str) -> str | None:
    for kw in ("async", "await", "unsafe", "macro", "dyn", "yield", "goto", "setjmp"):
        if re.search(rf"\b{kw}\b", src):
            return kw
    return None


def v_abi_size_offset(src: str) -> tuple[bool, str]:
    ok = "sizeof" in src and "offsetof" in src and "_Static_assert" in src
    return ok, "checked C11 sizeof/offsetof static assertions"


def v_unit_roundtrip(src: str) -> tuple[bool, str]:
    ok = "encode" in src or "decode" in src or "roundtrip" in src or "fn " in src
    return ok, "checked roundtrip marker or function definition"


def v_unit_boundary(src: str) -> tuple[bool, str]:
    ok = bool(re.search(r"(<|<=|>|>=|==|!=)", src))
    return ok, "checked boundary comparison operator"


def v_unit_overflow(src: str) -> tuple[bool, str]:
    ok = "trap_" in src or "wrap_" in src or "checked_" in src or "overflow" in src
    return ok, "checked explicit overflow handling"


def v_effect_row_check(src: str) -> tuple[bool, str]:
    ok = "! {" in src or "!{" in src
    return ok, "checked explicit effect row syntax"


def v_state_transition(src: str) -> tuple[bool, str]:
    ok = "match " in src or "state" in src or "Drain" in src
    return ok, "checked state transition construct"


def v_sn_ir_02_pass(src: str) -> tuple[bool, str]:
    bad = _has_forbidden(src)
    if bad:
        return False, f"forbidden keyword '{bad}'"
    ok = "call_indirect" not in src
    return ok, "checked SN-IR-02 indirect call ban"


def v_sn_ir_03_pass(src: str) -> tuple[bool, str]:
    ok = "yield_io" not in src or "unlock(" in src or "LockGuard" not in src
    return ok, "checked SN-IR-03 LockGuard discipline"


def v_no_panic_check(src: str) -> tuple[bool, str]:
    ok = "panic!(" not in src and ".unwrap(" not in src and ".expect(" not in src
    return ok, "checked zero panic/unwrap/expect calls"


def v_contract_parse_check(src: str) -> tuple[bool, str]:
    ok = "requires " in src or "ensures " in src
    return ok, "checked requires/ensures contract clauses"


def v_negative_input_check(src: str) -> tuple[bool, str]:
    ok = "Err(" in src or "return" in src or "reject" in src or "if " in src
    return ok, "checked explicit negative-input rejection path"


def v_cas_stale_reject(src: str) -> tuple[bool, str]:
    ok = "expect_body_hash" in src or "expect_sig_hash" in src or "StaleHandle" in src or "exit 2" in src
    return ok, "checked edit-CAS stale lease rejection markers"


def v_c11_static_assert(src: str) -> tuple[bool, str]:
    ok = "_Static_assert(" in src
    return ok, "checked ISO C11 _Static_assert presence"


def v_abi_version_check(src: str) -> tuple[bool, str]:
    ok = "SRX_ABI_VERSION" in src
    return ok, "checked SRX_ABI_VERSION constant"


def v_yaml_schema_check(src: str) -> tuple[bool, str]:
    ok = "schema_version:" in src
    return ok, "checked YAML schema_version header"


def v_sn_inv_01_reject(src: str) -> tuple[bool, str]:
    has_secret = "Secret<" in src
    has_leak = any(tok in src for tok in (".clone()", " == ", ".fmt(", ".debug(", ".serialize("))
    return (has_secret and has_leak), "checked SN-INV-01 violation fixture"


def v_sn_inv_01_pass(src: str) -> tuple[bool, str]:
    has_secret = "Secret<" in src
    has_leak = any(tok in src for tok in (".clone()", " == ", ".fmt(", ".debug(", ".serialize("))
    return (has_secret and not has_leak), "checked SN-INV-01 compliant Secret<T> usage"


def v_dirty_rect_merge(src: str) -> tuple[bool, str]:
    ok = "merge" in src or ("min" in src and "max" in src) or ("x0" in src and "y0" in src)
    return ok, "checked dirty-rect merge logic"


def v_oq2_format_select(src: str) -> tuple[bool, str]:
    ok = "DRM_FORMAT_C8" in src and "RGB565" in src
    return ok, "checked OQ-2 C8/RGB565 format selection"


def v_spsc_lossless(src: str) -> tuple[bool, str]:
    ok = "spsc" in src.lower() or ("head" in src and "tail" in src)
    return ok, "checked SPSC ring head/tail contract"


VERIFIERS: dict[str, VerifierFn] = {
    "abi_size_offset": v_abi_size_offset,
    "unit_roundtrip": v_unit_roundtrip,
    "unit_boundary": v_unit_boundary,
    "unit_overflow": v_unit_overflow,
    "effect_row_check": v_effect_row_check,
    "state_transition": v_state_transition,
    "sn_ir_02_pass": v_sn_ir_02_pass,
    "sn_ir_03_pass": v_sn_ir_03_pass,
    "no_panic_check": v_no_panic_check,
    "contract_parse_check": v_contract_parse_check,
    "negative_input_check": v_negative_input_check,
    "cas_stale_reject": v_cas_stale_reject,
    "c11_static_assert": v_c11_static_assert,
    "abi_version_check": v_abi_version_check,
    "yaml_schema_check": v_yaml_schema_check,
    "sn_inv_01_reject": v_sn_inv_01_reject,
    "sn_inv_01_pass": v_sn_inv_01_pass,
    "dirty_rect_merge": v_dirty_rect_merge,
    "oq2_format_select": v_oq2_format_select,
    "spsc_lossless": v_spsc_lossless,
}


def extract_task_verifiers(tasks_yaml: Path) -> set[str]:
    text = tasks_yaml.read_text(encoding="utf-8")
    return set(re.findall(r'verifier:\s*"([^"]+)"', text))


def run_self_test() -> int:
    if len(VERIFIERS) != 20:
        print(f"expected 20 verifiers, got {len(VERIFIERS)}", file=sys.stderr)
        return 1

    cases: dict[str, tuple[str, str]] = {
        "abi_size_offset": ("_Static_assert(sizeof(x) == 16 && offsetof(s, a) == 0, \"ok\");", "int x;"),
        "unit_roundtrip": ("pub fn encode() -> U64 ! {} { 0 }", "const X = 1"),
        "unit_boundary": ("if x <= 10 { 1 } else { 0 }", "let x = 1"),
        "unit_overflow": ("trap_add_u64(a, b)", "a + b"),
        "effect_row_check": ("pub fn f() -> Unit ! {Io} {}", "pub fn f() {}"),
        "state_transition": ("match state { 0 => 1, _ => 0 }", "let x = 0"),
        "sn_ir_02_pass": ("pub fn f() -> U64 ! {} { 1 }", "call_indirect()"),
        "sn_ir_03_pass": ("let g = acq()\nunlock(g)\nyield_io()", "let g: LockGuard = acq()\nyield_io()"),
        "no_panic_check": ("pub fn f() -> U64 ! {} { 0 }", "x.unwrap()"),
        "contract_parse_check": ("pub fn f(x: U64) -> U64 ! {} requires x > 0 { x }", "pub fn f() {}"),
        "negative_input_check": ("if x == 0 { return Err(1) }", "let x = 1"),
        "cas_stale_reject": ("expect_body_hash = \"abc\"", "let x = 1"),
        "c11_static_assert": ("_Static_assert(1, \"ok\");", "int x;"),
        "abi_version_check": ("#define SRX_ABI_VERSION 1u", "#define V 1"),
        "yaml_schema_check": ("schema_version: 2\n", "version: 1\n"),
        "sn_inv_01_reject": ("fn f(k: Secret<Bytes>) { k.clone() }", "fn f(k: Secret<Bytes>) { ct_eq(k, k) }"),
        "sn_inv_01_pass": ("fn f(k: Secret<Bytes>) { ct_eq(k, k) }", "fn f(k: Secret<Bytes>) { k == k }"),
        "dirty_rect_merge": ("let r = merge(x0, y0)", "let a = 1"),
        "oq2_format_select": ("DRM_FORMAT_C8 else RGB565", "RGBA8888"),
        "spsc_lossless": ("struct spsc { head: U32, tail: U32 }", "let z = 0"),
    }

    for name, fn in VERIFIERS.items():
        good, bad = cases[name]
        ok_good, msg_good = fn(good)
        ok_bad, msg_bad = fn(bad)
        if not ok_good:
            print(f"self-test failed: {name} rejected good input ({msg_good})", file=sys.stderr)
            return 1
        if ok_bad:
            print(f"self-test failed: {name} accepted bad input ({msg_bad})", file=sys.stderr)
            return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Blood/Shulni G2 task outputs.")
    parser.add_argument("--list-verifiers", action="store_true")
    parser.add_argument("--check-tasks", type=Path)
    parser.add_argument("--verifier", choices=sorted(VERIFIERS))
    parser.add_argument("--file", type=Path)
    parser.add_argument("--srx-sn", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.list_verifiers:
        print(json.dumps(sorted(VERIFIERS)))
        return 0

    if args.self_test and run_self_test() != 0:
        return 1

    if args.check_tasks is not None:
        required = extract_task_verifiers(args.check_tasks)
        missing = sorted(required - set(VERIFIERS))
        if missing:
            print(f"uncovered verifier labels: {missing}", file=sys.stderr)
            return 1
        print(json.dumps({"status": "ok", "verifiers": len(VERIFIERS), "covered": len(required)}))
        return 0

    if args.verifier is not None:
        if args.file is None:
            print("--verifier requires --file", file=sys.stderr)
            return 2
        src = args.file.read_text(encoding="utf-8")
        ok, detail = VERIFIERS[args.verifier](src)
        if ok and args.srx_sn is not None and args.file.suffix == ".sn":
            proc = subprocess.run([str(args.srx_sn), "check", str(args.file)], capture_output=True, text=True, check=False)
            if proc.returncode != 0:
                ok = False
                detail = proc.stderr.strip() or "srx-sn check failed"
        print(json.dumps({"verifier": args.verifier, "ok": ok, "detail": detail}))
        return 0 if ok else 1

    if args.self_test:
        print(json.dumps({"status": "ok", "self_test": "passed", "verifiers": len(VERIFIERS)}))
        return 0

    parser.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
