//! `SYN_NEST_DEPTH` regression tests: deep untrusted `.sn` input yields a
//! diagnostic with exit code `1` instead of a stack-overflow abort, and input
//! at `MAX_TREE_DEPTH` still passes every command.
//!
//! Depth rule (`specs/sn.md`): each expression node, statement, type node, and
//! pair of parentheses adds one level; a function-body statement or an
//! item-level type starts at level 1; each `else if` adds 2 levels.

use srx_sn::frontend::MAX_TREE_DEPTH;
use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FAR_PAST_OLD_CRASH: usize = 50_000;
const SCRATCH_DIR: &str = "<scratch-dir>";
const CHECK: &[&str] = &["check"];
const FMT: &[&str] = &["fmt"];
const EMIT_C11: &[&str] = &[
    "emit-c11",
    "--out-dir",
    SCRATCH_DIR,
    "--abi-dir",
    SCRATCH_DIR,
];
const EMIT_WASM: &[&str] = &["emit-wasm", "--out-dir", SCRATCH_DIR];

fn run_cli(args: &[&str], label: &str, src: &str) -> Result<Output, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "srx-sn-nest-{label}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path: PathBuf = dir.join("deep.sn");
    fs::write(&path, src).map_err(|e| e.to_string())?;
    let out = Command::new(env!("CARGO_BIN_EXE_srx-sn"))
        .args(args.iter().map(|a| {
            if *a == SCRATCH_DIR {
                dir.as_os_str()
            } else {
                OsStr::new(a)
            }
        }))
        .arg(&path)
        .output()
        .map_err(|e| e.to_string());
    let _ = fs::remove_dir_all(&dir);
    out
}

/// Emit commands report a failed check without the diagnostic code, so they
/// only prove exit code `1` (a diagnostic, not a stack-overflow abort).
fn assert_diagnostic_exit(args: &[&str], label: &str, src: &str) -> Result<String, String> {
    let out = run_cli(args, label, src)?;
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        out.status.code(),
        Some(1),
        "{label} {args:?}: expected diagnostic exit 1, got {:?}: {stderr}",
        out.status
    );
    Ok(stderr)
}

fn assert_rejected(args: &[&str], label: &str, src: &str) -> Result<(), String> {
    let stderr = assert_diagnostic_exit(args, label, src)?;
    assert!(
        stderr.contains("[SYN_NEST_DEPTH]"),
        "{label} {args:?}: missing SYN_NEST_DEPTH: {stderr}"
    );
    Ok(())
}

fn assert_accepted(args: &[&str], label: &str, src: &str) -> Result<(), String> {
    let out = run_cli(args, label, src)?;
    assert!(
        out.status.success(),
        "{label} {args:?}: expected success, got {:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}

fn in_fn(body: &str) -> String {
    format!("pub fn f() -> U32 ! {{}} {{\n    {body}\n}}\n")
}

/// Depth `terms + 1`: the statement plus a left-deep `+` chain.
fn binary_chain(terms: usize) -> String {
    in_fn(&vec!["1"; terms].join(" + "))
}

/// Depth `n + 2`: the statement, `n` parentheses, and the literal.
fn parens(n: usize) -> String {
    in_fn(&format!("{}1{}", "(".repeat(n), ")".repeat(n)))
}

/// Depth `n + 2`: the `let` statement, `n` postfix `?`, and the identifier.
fn try_chain(n: usize) -> String {
    format!(
        "fn f() -> Unit ! {{}} {{\n    let y = x{}\n}}\n",
        "?".repeat(n)
    )
}

/// Depth `2n + 2`: `n` pairs of statement and `if`, and the inner `1;`.
fn nested_if(n: usize) -> String {
    let mut body = "1;".to_owned();
    for _ in 0..n {
        body = format!("if true {{ {body} }}");
    }
    format!("pub fn f() -> Unit ! {{}} {{\n    {body}\n}}\n")
}

/// Depth `n + 1`: `n` `while` statements and the inner condition literal.
fn nested_while(n: usize) -> String {
    let mut body = String::new();
    for _ in 0..n {
        body = format!("while false {{ {body} }}");
    }
    format!("pub fn f() -> Unit ! {{}} {{\n    {body}\n}}\n")
}

/// Depth `n + 2`: the statement, `n` `match` expressions, and the inner `1`.
fn nested_match(n: usize) -> String {
    let mut expr = "1".to_owned();
    for _ in 0..n {
        expr = format!("match x {{ 0 => {expr}, _ => 0 }}");
    }
    format!("pub fn f(x: U32) -> U32 ! {{}} {{\n    {expr}\n}}\n")
}

/// Depth `2 * ifs + 2`: 1 `if`, `ifs - 1` `else if` arms, and a final `else`.
fn else_if_ladder(ifs: usize) -> String {
    let arms: Vec<String> = (0..ifs).map(|i| format!("if x == {i} {{ {i} }}")).collect();
    format!(
        "pub fn f(x: U32) -> U32 ! {{}} {{\n    {} else {{ 0 }}\n}}\n",
        arms.join(" else ")
    )
}

/// Depth `n + 1`: `n` reference types and the named type.
fn ref_type(n: usize) -> String {
    format!(
        "pub fn f(x: {}U32) -> U32 ! {{}} {{\n    1\n}}\n",
        "& ".repeat(n)
    )
}

/// Depth `n + 1`: `n` array types with const generic length `N` and the
/// named element type.
fn const_len_array_type(n: usize) -> String {
    format!(
        "pub fn f<const N: U32>(x: {}U32{}) -> U32 ! {{}} {{\n    1\n}}\n",
        "[".repeat(n),
        "; N]".repeat(n)
    )
}

/// Depth `n + 2`: `n` reference types, the generic type, and its integer
/// const argument.
fn const_type_arg(n: usize) -> String {
    format!(
        "pub struct S<const N: U32> {{\n    data: [U8; N],\n}}\npub fn f(x: {}S<4>) -> U32 ! {{}} {{\n    1\n}}\n",
        "& ".repeat(n)
    )
}

/// Depth `n + 3`: the statement, the `[_; N]` repeat, `n` parentheses, and
/// the literal.
fn const_len_repeat(n: usize) -> String {
    format!(
        "pub fn f<const N: U32>() -> [U32; N] ! {{}} {{\n    [{}1{}; N]\n}}\n",
        "(".repeat(n),
        ")".repeat(n)
    )
}

#[test]
fn const_generic_trees_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    for args in [CHECK, FMT] {
        assert_accepted(
            args,
            "cg-arr-limit",
            &const_len_array_type(MAX_TREE_DEPTH - 1),
        )?;
        assert_accepted(args, "cg-arg-limit", &const_type_arg(MAX_TREE_DEPTH - 2))?;
        assert_accepted(args, "cg-rep-limit", &const_len_repeat(MAX_TREE_DEPTH - 3))?;
    }
    assert_rejected(CHECK, "cg-arr-over", &const_len_array_type(MAX_TREE_DEPTH))?;
    assert_rejected(CHECK, "cg-arg-over", &const_type_arg(MAX_TREE_DEPTH - 1))?;
    assert_rejected(CHECK, "cg-rep-over", &const_len_repeat(MAX_TREE_DEPTH - 2))?;
    assert_rejected(
        CHECK,
        "cg-arr-far",
        &const_len_array_type(FAR_PAST_OLD_CRASH),
    )
}

#[test]
fn binary_chain_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    let at_limit = binary_chain(MAX_TREE_DEPTH - 1);
    for args in [CHECK, FMT, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "bin-limit", &at_limit)?;
    }
    assert_rejected(CHECK, "bin-over", &binary_chain(MAX_TREE_DEPTH))?;
    assert_rejected(FMT, "bin-over-fmt", &binary_chain(MAX_TREE_DEPTH))?;
    assert_rejected(CHECK, "bin-far", &binary_chain(FAR_PAST_OLD_CRASH))
}

#[test]
fn paren_nesting_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    let at_limit = parens(MAX_TREE_DEPTH - 2);
    for args in [CHECK, EMIT_C11] {
        assert_accepted(args, "paren-limit", &at_limit)?;
    }
    assert_rejected(CHECK, "paren-over", &parens(MAX_TREE_DEPTH - 1))?;
    assert_rejected(CHECK, "paren-far", &parens(FAR_PAST_OLD_CRASH))
}

#[test]
fn postfix_try_chain_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    assert_accepted(FMT, "try-limit", &try_chain(MAX_TREE_DEPTH - 2))?;
    assert_rejected(FMT, "try-over", &try_chain(MAX_TREE_DEPTH - 1))?;
    assert_rejected(CHECK, "try-far", &try_chain(200_000))
}

#[test]
fn reference_type_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    assert_accepted(CHECK, "ty-limit", &ref_type(MAX_TREE_DEPTH - 1))?;
    assert_rejected(CHECK, "ty-over", &ref_type(MAX_TREE_DEPTH))?;
    assert_rejected(CHECK, "ty-far", &ref_type(FAR_PAST_OLD_CRASH))
}

#[test]
fn prefix_chain_rejected_far_past_limit() -> Result<(), String> {
    let src = in_fn(&format!("{}true", "!".repeat(FAR_PAST_OLD_CRASH)));
    assert_rejected(CHECK, "unary-far", &src)
}

/// Paren level `k` wraps `levels - k` postfix `?`, so each paren adds little
/// parser recursion but the AST grows to about `levels^2 / 2` levels.
#[test]
fn shallow_parser_recursion_with_deep_tree_rejected() -> Result<(), String> {
    let levels = 60;
    let mut expr = "x".to_owned();
    for k in 0..levels {
        expr = format!("({expr}{})", "?".repeat(levels - k));
    }
    let src = format!("fn f() -> Unit ! {{}} {{\n    let y = {expr}\n}}\n");
    assert_rejected(CHECK, "composite", &src)?;
    assert_rejected(FMT, "composite-fmt", &src)?;
    for args in [EMIT_C11, EMIT_WASM] {
        assert_diagnostic_exit(args, "composite-emit", &src)?;
    }
    Ok(())
}

#[test]
fn long_member_chain_at_limit_accepted() -> Result<(), String> {
    let chain = ".a.b()".repeat((MAX_TREE_DEPTH - 2) / 2);
    let src = format!("fn f() -> Unit ! {{}} {{\n    let y = s{chain}\n}}\n");
    assert_accepted(FMT, "member-chain", &src)
}

#[test]
fn nested_calls_at_limit_pass_check_and_emit() -> Result<(), String> {
    let calls = MAX_TREE_DEPTH - 2;
    let src = format!(
        "fn g(x: U32) -> U32 ! {{}} {{\n    x\n}}\n{}",
        in_fn(&format!("{}1{}", "g(".repeat(calls), ")".repeat(calls)))
    );
    for args in [CHECK, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "call-limit", &src)?;
    }
    Ok(())
}

/// The longest accepted else-if ladder has 255 `if` keywords (1 `if` and 254
/// `else if`), because each `else if` costs 2 levels.
const MAX_LADDER_IFS: usize = (MAX_TREE_DEPTH - 2) / 2;

#[test]
fn else_if_ladder_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    assert_eq!(MAX_LADDER_IFS, 255);
    let at_limit = else_if_ladder(MAX_LADDER_IFS);
    for args in [CHECK, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "elif-limit", &at_limit)?;
    }
    assert_rejected(CHECK, "elif-over", &else_if_ladder(MAX_LADDER_IFS + 1))
}

#[test]
fn nested_if_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    let n = (MAX_TREE_DEPTH - 2) / 2;
    for args in [CHECK, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "if-limit", &nested_if(n))?;
    }
    assert_rejected(CHECK, "if-over", &nested_if(n + 1))
}

#[test]
fn nested_while_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    let n = MAX_TREE_DEPTH - 1;
    for args in [CHECK, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "while-limit", &nested_while(n))?;
    }
    assert_rejected(CHECK, "while-over", &nested_while(n + 1))
}

#[test]
fn nested_match_accepted_at_limit_and_rejected_past_it() -> Result<(), String> {
    let n = MAX_TREE_DEPTH - 2;
    for args in [CHECK, EMIT_C11, EMIT_WASM] {
        assert_accepted(args, "match-limit", &nested_match(n))?;
    }
    assert_rejected(CHECK, "match-over", &nested_match(n + 1))
}
