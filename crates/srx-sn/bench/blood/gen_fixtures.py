#!/usr/bin/env python3
"""Deterministic seeded .sn corpus generator for G1 (10k LOC) and cache-cap (100k LOC)."""

from __future__ import annotations

import argparse
import json
import random
import sys
from pathlib import Path


def generate_corpus(target_loc: int, seed: int) -> str:
    rng = random.Random(seed)
    lines: list[str] = []
    fn_idx = 0
    while len(lines) < target_loc:
        c1 = rng.randint(1, 997)
        c2 = rng.randint(1, 991)
        lines.extend(
            [
                f"pub fn synth_{fn_idx}(a: U64, b: U64) -> U64 ! {{}} {{",
                f"    let t0: U64 = a + {c1}",
                f"    let t1: U64 = b + {c2}",
                "    t0 ^ t1",
                "}",
                "",
            ]
        )
        fn_idx += 1
    return "\n".join(lines) + "\n"


def run_self_test() -> int:
    a = generate_corpus(200, 42)
    b = generate_corpus(200, 42)
    if a != b:
        print("self-test failed: non-deterministic output", file=sys.stderr)
        return 1
    line_count = len(a.splitlines())
    if line_count < 200:
        print(f"self-test failed: expected >= 200 lines, got {line_count}", file=sys.stderr)
        return 1
    print(json.dumps({"status": "ok", "self_test": "passed", "lines": line_count}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate deterministic .sn benchmark fixtures.")
    parser.add_argument("--loc", type=int, default=10000)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    corpus = generate_corpus(args.loc, args.seed)
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(corpus, encoding="utf-8")
        print(json.dumps({"status": "ok", "out": str(args.out), "lines": len(corpus.splitlines()), "seed": args.seed}))
    else:
        sys.stdout.write(corpus)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
