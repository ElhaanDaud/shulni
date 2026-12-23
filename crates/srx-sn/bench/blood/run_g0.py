#!/usr/bin/env python3
"""Phase 1 G0 ARM64 effect-overhead and G1 10k LOC Check Tier 0 runner."""

from __future__ import annotations

import argparse
import json
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

BLOOD_PINNED_SHA = "5b22354522fbf5e11ea254f064f26bdf06eeab5a"


def percentile_ns(samples: list[int], pct: int) -> float:
    if not samples:
        return 0.0
    ordered = sorted(samples)
    idx = min(len(ordered) - 1, (len(ordered) * pct) // 100)
    return ordered[idx] / 1_000_000.0


def parse_blood_parity_line(line: str) -> dict[str, object] | None:
    pattern = (
        r"blood_parity ok checksum=(0x[0-9a-fA-F]+) rounds=(\d+) iters=(\d+) "
        r"c11_p50=(\d+)ns c11_p95=(\d+)ns c11_p99=(\d+)ns "
        r"switch_p50=(\d+)ns switch_p95=(\d+)ns switch_p99=(\d+)ns "
        r"sn_p50=(\d+)ns sn_p95=(\d+)ns sn_p99=(\d+)ns "
        r"overhead_pct=([+-]?\d+(?:\.\d+)?) overhead_vs_switch_pct=([+-]?\d+(?:\.\d+)?)"
    )
    match = re.search(pattern, line)
    if match is None:
        return None
    overhead_pct = float(match.group(13))
    overhead_vs_switch_pct = float(match.group(14))
    return {
        "status": "ok",
        "checksum": match.group(1),
        "rounds": int(match.group(2)),
        "iters": int(match.group(3)),
        "c11_p50_ns": int(match.group(4)),
        "c11_p95_ns": int(match.group(5)),
        "c11_p99_ns": int(match.group(6)),
        "switch_p50_ns": int(match.group(7)),
        "switch_p95_ns": int(match.group(8)),
        "switch_p99_ns": int(match.group(9)),
        "sn_p50_ns": int(match.group(10)),
        "sn_p95_ns": int(match.group(11)),
        "sn_p99_ns": int(match.group(12)),
        "overhead_pct": overhead_pct,
        "overhead_vs_switch_pct": overhead_vs_switch_pct,
        "within_10pct": overhead_pct <= 10.0,
        "within_10pct_vs_switch": overhead_vs_switch_pct <= 10.0,
    }


def run_cmd_first_line(cmd: list[str]) -> str:
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    except OSError:
        return "unknown"
    if res.returncode != 0:
        return "unknown"
    lines = res.stdout.strip().splitlines()
    return lines[0].strip() if lines else "unknown"


def find_srx_sn_binary(repo_root: Path) -> Path | None:
    candidates = [
        repo_root / "target" / "release" / "srx-sn",
        repo_root / "crates" / "srx-sn" / "target" / "release" / "srx-sn",
    ]
    for cand in candidates:
        if cand.is_file():
            return cand
    return None


def collect_host_metadata(repo_root: Path) -> dict[str, object]:
    cpu = "unknown"
    if platform.system() == "Darwin":
        cpu = run_cmd_first_line(["sysctl", "-n", "machdep.cpu.brand_string"])
    elif platform.system() == "Linux":
        cpu = platform.processor() or "unknown"
    return {
        "platform": platform.platform(),
        "machine": platform.machine(),
        "cpu": cpu,
        "cc": run_cmd_first_line(["clang", "--version"]),
        "rustc": run_cmd_first_line(["rustc", "--version"]),
        "shulni_sha": run_cmd_first_line(["git", "-C", str(repo_root), "rev-parse", "--short", "HEAD"]),
        "blood_pinned_sha": BLOOD_PINNED_SHA,
    }


def run_self_test() -> int:
    sample = (
        "blood_parity ok checksum=0x1234567890abcdef rounds=100000 iters=10000 "
        "c11_p50=120000ns c11_p95=125000ns c11_p99=130000ns "
        "switch_p50=210000ns switch_p95=220000ns switch_p99=230000ns "
        "sn_p50=123000ns sn_p95=129000ns sn_p99=134000ns "
        "overhead_pct=2.50 overhead_vs_switch_pct=-41.43"
    )
    parsed = parse_blood_parity_line(sample)
    if (
        parsed is None
        or parsed["overhead_pct"] != 2.5
        or parsed["rounds"] != 100000
        or parsed["switch_p50_ns"] != 210000
        or not parsed["within_10pct"]
        or not parsed["within_10pct_vs_switch"]
    ):
        print(f"self-test failed: parse mismatch {parsed}", file=sys.stderr)
        return 1
    p99 = percentile_ns([i * 1_000_000 for i in range(1, 101)], 99)
    if p99 < 99.0:
        print(f"self-test failed: percentile mismatch {p99}", file=sys.stderr)
        return 1
    print(json.dumps({"status": "ok", "self_test": "passed", "blood_pinned_sha": BLOOD_PINNED_SHA}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Run Phase 1 G0 and G1 measurements.")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--iters", type=int, default=10000)
    parser.add_argument("--rounds", type=int, default=100000)
    parser.add_argument("--check-iters", type=int, default=100)
    parser.add_argument("--check-warmup", type=int, default=10)
    parser.add_argument("--json-out", type=Path)
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    bench_dir = Path(__file__).resolve().parent
    srx_sn_dir = bench_dir.parent.parent
    repo_root = srx_sn_dir.parent.parent
    probes_blood = srx_sn_dir / "probes" / "blood"
    probes_rp2350 = srx_sn_dir / "probes" / "rp2350"

    build_res = subprocess.run(
        ["cargo", "build", "--release", "-p", "srx-sn"],
        cwd=repo_root,
        capture_output=True,
        text=True,
        check=False,
    )
    if build_res.returncode != 0:
        print(build_res.stderr, file=sys.stderr)
        return 1
    srx_sn_bin = find_srx_sn_binary(repo_root)
    if srx_sn_bin is None:
        print("failed locating release srx-sn binary", file=sys.stderr)
        return 1

    report: dict[str, object] = {
        "status": "ok",
        "metadata": collect_host_metadata(repo_root),
    }

    with tempfile.TemporaryDirectory(prefix="shulni-g0-") as tmp:
        tmp_path = Path(tmp)
        out_dir = tmp_path / "out"
        abi_dir = tmp_path / "abi"
        out_dir.mkdir()
        abi_dir.mkdir()

        emit_res = subprocess.run(
            [
                str(srx_sn_bin),
                "emit-c11",
                "--out-dir",
                str(out_dir),
                "--abi-dir",
                str(abi_dir),
                str(probes_blood / "main.sn"),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if emit_res.returncode != 0:
            print(emit_res.stderr, file=sys.stderr)
            return 1

        emitted_c = out_dir / "main.c"
        driver_bin = tmp_path / "blood_bench"
        cc = shutil.which("clang")
        if cc is None:
            report["g0_arm64_effect_overhead"] = {"status": "unmeasured", "reason": "clang not found"}
        else:
            cc_res = subprocess.run(
                [
                    cc,
                    "-std=c11",
                    "-O2",
                    "-pedantic-errors",
                    "-Werror",
                    "-ffp-contract=off",
                    '-DSRX_BLOOD_HEADER="main.h"',
                    f"-DSRX_BENCH_ITERS={args.iters}u",
                    f"-DSRX_BENCH_ROUNDS={args.rounds}u",
                    f"-I{abi_dir}",
                    str(emitted_c),
                    str(probes_blood / "baseline.c"),
                    str(probes_blood / "bench_driver.c"),
                    "-o",
                    str(driver_bin),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            if cc_res.returncode != 0:
                print(cc_res.stderr, file=sys.stderr)
                return 1
            run_res = subprocess.run([str(driver_bin)], capture_output=True, text=True, check=False)
            if run_res.returncode != 0:
                print(run_res.stderr, file=sys.stderr)
                return 1
            parsed = parse_blood_parity_line(run_res.stdout)
            if parsed is None:
                print(f"unexpected bench output: {run_res.stdout}", file=sys.stderr)
                return 1
            report["g0_arm64_effect_overhead"] = parsed

        fixture_path = tmp_path / "bench10k.sn"
        gen_res = subprocess.run(
            [
                sys.executable,
                str(bench_dir / "gen_fixtures.py"),
                "--loc",
                "10000",
                "--seed",
                "42",
                "--out",
                str(fixture_path),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if gen_res.returncode != 0:
            print(gen_res.stderr, file=sys.stderr)
            return 1

        for _ in range(args.check_warmup):
            w_res = subprocess.run([str(srx_sn_bin), "check", str(fixture_path)], capture_output=True, text=True, check=False)
            if w_res.returncode != 0:
                print(w_res.stderr, file=sys.stderr)
                return 1

        check_samples_ns: list[int] = []
        for _ in range(args.check_iters):
            t0 = time.perf_counter_ns()
            c_res = subprocess.run([str(srx_sn_bin), "check", str(fixture_path)], capture_output=True, text=True, check=False)
            t1 = time.perf_counter_ns()
            if c_res.returncode != 0:
                print(c_res.stderr, file=sys.stderr)
                return 1
            check_samples_ns.append(t1 - t0)

        p99_ms = round(percentile_ns(check_samples_ns, 99), 3)
        report["g1_check_10k_loc"] = {
            "status": "ok",
            "mode": "cold_cli_process",
            "warmup": args.check_warmup,
            "iters": args.check_iters,
            "p50_ms": round(percentile_ns(check_samples_ns, 50), 3),
            "p95_ms": round(percentile_ns(check_samples_ns, 95), 3),
            "p99_ms": p99_ms,
            "limit_p99_ms": 100.0,
            "within_100ms": p99_ms <= 100.0,
        }

    if shutil.which("blood") is None:
        report["blood_o3_reference"] = {"status": "unmeasured", "reason": "blood binary not found"}
    else:
        report["blood_o3_reference"] = {"status": "unmeasured", "reason": "blood runner not yet executed"}

    rp_res = subprocess.run(
        [sys.executable, str(probes_rp2350 / "check_sram.py")],
        capture_output=True,
        text=True,
        check=False,
    )
    report["rp2350_sram"] = json.loads(rp_res.stdout) if rp_res.returncode == 0 and rp_res.stdout.strip() else {"status": "unmeasured"}

    ver_res = subprocess.run(
        [
            sys.executable,
            str(bench_dir / "verify.py"),
            "--self-test",
            "--check-tasks",
            str(srx_sn_dir / "bench" / "llm" / "tasks.yaml"),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    report["g2_verifiers"] = json.loads(ver_res.stdout) if ver_res.returncode == 0 and ver_res.stdout.strip() else {"status": "fail"}

    tok_res = subprocess.run(
        [sys.executable, str(bench_dir / "tokenize_bpe.py")],
        capture_output=True,
        text=True,
        check=False,
    )
    report["bpe_tokenizer"] = json.loads(tok_res.stdout) if tok_res.returncode == 0 and tok_res.stdout.strip() else {"status": "unmeasured"}

    rendered = json.dumps(report, indent=2)
    if args.json_out is not None:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(rendered + "\n", encoding="utf-8")
    print(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
