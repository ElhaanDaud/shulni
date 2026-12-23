#!/usr/bin/env python3
"""G5 RP2350 dual-core static SRAM and zero-heap symbol checker."""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

RP2350_LIMIT_BYTES = 262_144
CRYPTO_ARENA_BYTES = 24_576
DUAL_ISR_BYTES = 4_096
DEFAULT_SPSC_RING_BYTES = 8_200
FORBIDDEN_HEAP_SYMBOLS = ("malloc", "free", "_sbrk", "sbrk", "calloc", "realloc")


def parse_stack_usage(su_text: str) -> dict[str, int]:
    """Parse GCC -fstack-usage (.su) output into {func_name: bytes}."""
    usage: dict[str, int] = {}
    for line in su_text.splitlines():
        parts = line.strip().split("\t")
        if len(parts) < 2:
            continue
        loc_and_fn = parts[0]
        if ":" not in loc_and_fn:
            continue
        fn_name = loc_and_fn.rsplit(":", 1)[-1].strip()
        try:
            frame_bytes = int(parts[1].strip())
        except ValueError:
            continue
        usage[fn_name] = max(usage.get(fn_name, 0), frame_bytes)
    return usage


def check_forbidden_symbols(nm_text: str) -> list[str]:
    """Return sorted forbidden heap symbols present in nm output."""
    found: set[str] = set()
    for line in nm_text.splitlines():
        tokens = line.strip().split()
        if not tokens:
            continue
        sym = tokens[-1].lstrip("_")
        if sym in FORBIDDEN_HEAP_SYMBOLS or tokens[-1] in FORBIDDEN_HEAP_SYMBOLS:
            found.add(tokens[-1])
    return sorted(found)


def parse_size_data_bss(size_text: str) -> int:
    """Sum .data and .bss from `arm-none-eabi-size` Berkeley format output."""
    lines = [ln.strip() for ln in size_text.splitlines() if ln.strip()]
    if len(lines) < 2:
        return 0
    cols = lines[1].split()
    if len(cols) < 3:
        return 0
    try:
        return int(cols[1]) + int(cols[2])
    except ValueError:
        return 0


def evaluate_budget(
    *,
    core0_bytes: int,
    core1_bytes: int,
    spsc_ring_bytes: int,
    data_bss_bytes: int,
    dual_isr_bytes: int,
    crypto_arena_bytes: int,
    nm_text: str,
) -> tuple[bool, dict[str, object]]:
    """Evaluate total static SRAM against 256 KiB ceiling and zero-heap rule."""
    total_bytes = (
        core0_bytes
        + core1_bytes
        + spsc_ring_bytes
        + data_bss_bytes
        + dual_isr_bytes
        + crypto_arena_bytes
    )
    forbidden = check_forbidden_symbols(nm_text)
    within_limit = total_bytes <= RP2350_LIMIT_BYTES
    ok = within_limit and not forbidden
    report: dict[str, object] = {
        "status": "ok" if ok else "fail",
        "limit_bytes": RP2350_LIMIT_BYTES,
        "core0_bytes": core0_bytes,
        "core1_bytes": core1_bytes,
        "spsc_ring_bytes": spsc_ring_bytes,
        "data_bss_bytes": data_bss_bytes,
        "dual_isr_bytes": dual_isr_bytes,
        "crypto_arena_bytes": crypto_arena_bytes,
        "total_bytes": total_bytes,
        "within_limit": within_limit,
        "forbidden_symbols": forbidden,
    }
    return ok, report


def run_self_test() -> int:
    """Verify pass, over-budget failure, and forbidden-symbol failure paths."""
    su_sample = (
        "rp2350.c:10:1:sn_core0_step\t128\tstatic\n"
        "rp2350.c:30:1:sn_core1_drain\t96\tstatic\n"
    )
    usage = parse_stack_usage(su_sample)
    if usage.get("sn_core0_step") != 128 or usage.get("sn_core1_drain") != 96:
        print("self-test failed: parse_stack_usage mismatch", file=sys.stderr)
        return 1

    ok_pass, rep_pass = evaluate_budget(
        core0_bytes=usage["sn_core0_step"],
        core1_bytes=usage["sn_core1_drain"],
        spsc_ring_bytes=DEFAULT_SPSC_RING_BYTES,
        data_bss_bytes=512,
        dual_isr_bytes=DUAL_ISR_BYTES,
        crypto_arena_bytes=CRYPTO_ARENA_BYTES,
        nm_text="00000000 T sn_core0_step\n00000040 T sn_core1_drain\n",
    )
    if not ok_pass or rep_pass["status"] != "ok":
        print(f"self-test failed: expected pass, got {rep_pass}", file=sys.stderr)
        return 1

    ok_over, rep_over = evaluate_budget(
        core0_bytes=200_000,
        core1_bytes=60_000,
        spsc_ring_bytes=DEFAULT_SPSC_RING_BYTES,
        data_bss_bytes=0,
        dual_isr_bytes=DUAL_ISR_BYTES,
        crypto_arena_bytes=CRYPTO_ARENA_BYTES,
        nm_text="00000000 T sn_core0_step\n",
    )
    if ok_over or rep_over["within_limit"]:
        print(f"self-test failed: expected over-budget fail, got {rep_over}", file=sys.stderr)
        return 1

    ok_sym, rep_sym = evaluate_budget(
        core0_bytes=128,
        core1_bytes=96,
        spsc_ring_bytes=DEFAULT_SPSC_RING_BYTES,
        data_bss_bytes=0,
        dual_isr_bytes=DUAL_ISR_BYTES,
        crypto_arena_bytes=CRYPTO_ARENA_BYTES,
        nm_text="         U malloc\n00000000 T sn_core0_step\n",
    )
    if ok_sym or "malloc" not in rep_sym["forbidden_symbols"]:  # type: ignore[operator]
        print(f"self-test failed: expected malloc rejection, got {rep_sym}", file=sys.stderr)
        return 1

    print(json.dumps({"status": "ok", "self_test": "passed"}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Check RP2350 static SRAM budget and heap symbols.")
    parser.add_argument("--self-test", action="store_true", help="Run built-in unit self-test.")
    parser.add_argument("--c-file", type=Path, help="Emitted ISO C11 file to compile for RP2350.")
    parser.add_argument("--abi-dir", type=Path, help="Include directory holding generated header.")
    parser.add_argument("--spsc-ring-bytes", type=int, default=DEFAULT_SPSC_RING_BYTES)
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    gcc = shutil.which("arm-none-eabi-gcc")
    nm = shutil.which("arm-none-eabi-nm")
    size_tool = shutil.which("arm-none-eabi-size")
    if gcc is None or nm is None:
        print(
            json.dumps(
                {
                    "status": "unmeasured",
                    "reason": "arm-none-eabi-gcc not found",
                    "limit_bytes": RP2350_LIMIT_BYTES,
                    "crypto_arena_bytes": CRYPTO_ARENA_BYTES,
                    "dual_isr_bytes": DUAL_ISR_BYTES,
                }
            )
        )
        return 0

    if args.c_file is None:
        print(
            json.dumps(
                {
                    "status": "unmeasured",
                    "reason": "no --c-file provided",
                    "limit_bytes": RP2350_LIMIT_BYTES,
                }
            )
        )
        return 0

    with tempfile.TemporaryDirectory(prefix="rp2350-sram-") as tmp:
        tmp_path = Path(tmp)
        obj_path = tmp_path / "probe.o"
        su_path = tmp_path / "probe.su"
        cmd = [
            gcc,
            "-mcpu=cortex-m33",
            "-mthumb",
            "-std=c11",
            "-ffreestanding",
            "-fstack-usage",
            "-O2",
            "-c",
            str(args.c_file),
            "-o",
            str(obj_path),
        ]
        if args.abi_dir is not None:
            cmd.extend(["-I", str(args.abi_dir)])
        res = subprocess.run(cmd, cwd=tmp_path, capture_output=True, text=True, check=False)
        if res.returncode != 0:
            print(res.stderr, file=sys.stderr)
            return 1

        nm_res = subprocess.run([nm, str(obj_path)], capture_output=True, text=True, check=False)
        if nm_res.returncode != 0:
            print(nm_res.stderr, file=sys.stderr)
            return 1

        su_text = ""
        if su_path.is_file():
            su_text = su_path.read_text(encoding="utf-8")
        else:
            for cand in tmp_path.glob("*.su"):
                su_text += cand.read_text(encoding="utf-8") + "\n"
        usage = parse_stack_usage(su_text)
        core0_bytes = usage.get("sn_core0_step", max(usage.values(), default=0))
        core1_bytes = usage.get("sn_core1_drain", max(usage.values(), default=0))

        data_bss_bytes = 0
        if size_tool is not None:
            sz_res = subprocess.run([size_tool, str(obj_path)], capture_output=True, text=True, check=False)
            if sz_res.returncode == 0:
                data_bss_bytes = parse_size_data_bss(sz_res.stdout)

        ok, report = evaluate_budget(
            core0_bytes=core0_bytes,
            core1_bytes=core1_bytes,
            spsc_ring_bytes=args.spsc_ring_bytes,
            data_bss_bytes=data_bss_bytes,
            dual_isr_bytes=DUAL_ISR_BYTES,
            crypto_arena_bytes=CRYPTO_ARENA_BYTES,
            nm_text=nm_res.stdout,
        )
        print(json.dumps(report))
        return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
