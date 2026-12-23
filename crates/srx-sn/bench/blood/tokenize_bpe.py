#!/usr/bin/env python3
"""Out-of-process Qwen2.5-Coder BPE token counter (zero network access)."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path


def try_load_tokenizer(tokenizer_path: Path | None):
    if tokenizer_path is None or not tokenizer_path.is_file():
        return None
    try:
        from tokenizers import Tokenizer  # type: ignore[import-not-found]
    except ImportError:
        return None
    return Tokenizer.from_file(str(tokenizer_path))


def check_budget(token_count: int, max_tokens: int) -> tuple[bool, dict[str, object]]:
    ok = token_count <= max_tokens
    return ok, {
        "status": "ok" if ok else "exceeded",
        "tokens": token_count,
        "max_tokens": max_tokens,
    }


def run_self_test() -> int:
    ok_pass, rep_pass = check_budget(1800, 2000)
    ok_fail, rep_fail = check_budget(2050, 2000)
    if not ok_pass or rep_pass["status"] != "ok":
        print(f"self-test failed: {rep_pass}", file=sys.stderr)
        return 1
    if ok_fail or rep_fail["status"] != "exceeded":
        print(f"self-test failed: {rep_fail}", file=sys.stderr)
        return 1
    print(json.dumps({"status": "ok", "self_test": "passed"}))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Count exact Qwen2.5-Coder BPE tokens locally.")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--tokenizer", type=Path, help="Path to cached Qwen2.5-Coder tokenizer.json.")
    parser.add_argument("--input", type=Path, help="UTF-8 text file to count.")
    parser.add_argument("--max-tokens", type=int, default=2000)
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    tok = try_load_tokenizer(args.tokenizer)
    if tok is None or args.input is None:
        print(
            json.dumps(
                {
                    "status": "unmeasured",
                    "reason": "tokenizers or cached Qwen2.5-Coder tokenizer.json not found",
                    "max_tokens": args.max_tokens,
                }
            )
        )
        return 0

    text = args.input.read_text(encoding="utf-8")
    encoded = tok.encode(text)
    ok, report = check_budget(len(encoded.ids), args.max_tokens)
    print(json.dumps(report))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
