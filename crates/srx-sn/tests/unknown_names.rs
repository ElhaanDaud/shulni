//! Regression tests for name resolution (`IR_UNKNOWN_IDENT`, `IR_UNKNOWN_FN`)
//! and implicit `Bool` to integer conversion (`IR_BOOL_TO_INT`) in bodies.

use srx_sn::check_source;

const PRELUDE: &str = "\
const LIMIT: I32 = 9
pub enum Mode {
    Off,
    On,
}
pub enum Shape {
    Empty,
    Circle(I32),
}
pub struct P {
    x: I32,
}
extern fn ext(v: I32) -> I32 ! {}
fn g(x: I32) -> I32 ! {} {
    x
}
";

fn src_fn(body: &str) -> String {
    format!("{PRELUDE}pub fn f(a: I32, ok: Bool) -> I32 ! {{}} {{\n    {body}\n}}\n")
}

fn codes(name: &str, src: &str) -> Vec<String> {
    check_source(&format!("{name}.sn"), src)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn unknown_callee_identifier_and_assignment_target_are_rejected() {
    for (name, body, code) in [
        ("callee", "chekced_len(a)", "IR_UNKNOWN_FN"),
        (
            "callee_in_let",
            "let t: I32 = nope(a)\n    t",
            "IR_UNKNOWN_FN",
        ),
        (
            "qualified_callee",
            "Shape::Square(a)\n    a",
            "IR_UNKNOWN_FN",
        ),
        ("ident", "a + undefined_var", "IR_UNKNOWN_IDENT"),
        (
            "qualified_ident",
            "let m = Mode::High\n    a",
            "IR_UNKNOWN_IDENT",
        ),
        ("assign", "totl = 5\n    a", "IR_UNKNOWN_IDENT"),
        ("index_assign", "arr[0] = 5\n    a", "IR_UNKNOWN_IDENT"),
        ("use_before_let", "let t = t + 1\n    t", "IR_UNKNOWN_IDENT"),
        (
            "let_out_of_block",
            "if ok {\n        let t: I32 = 1\n    }\n    t",
            "IR_UNKNOWN_IDENT",
        ),
        (
            "for_var_after_loop",
            "for k in 0..3 {\n        g(a)\n    }\n    k",
            "IR_UNKNOWN_IDENT",
        ),
        (
            "arm_binding_in_other_arm",
            "match Shape::Circle(a) {\n        Circle(r) => r,\n        Empty => r,\n    }",
            "IR_UNKNOWN_IDENT",
        ),
    ] {
        let found = codes(name, &src_fn(body));
        assert_eq!(found, vec![code.to_owned()], "{name}");
    }
}

#[test]
fn bool_into_integer_sink_or_arithmetic_is_rejected() {
    for (name, body) in [
        ("call_arg", "g(true)"),
        ("extern_arg", "ext(ok)"),
        ("tail", "ok"),
        ("let", "let t: I32 = a < 3\n    t"),
        ("assign", "let t: I32 = 0\n    t = ok\n    t"),
        ("compound_assign", "let t: I32 = 0\n    t += ok\n    t"),
        ("operand", "a + true"),
        ("struct_field", "let p = P { x: ok }\n    a"),
        ("return", "return !ok"),
    ] {
        let found = codes(name, &src_fn(body));
        assert_eq!(found, vec!["IR_BOOL_TO_INT".to_owned()], "{name}");
    }
}

#[test]
fn resolved_names_and_integer_values_pass() {
    for (name, body) in [
        ("param_const", "a + LIMIT"),
        ("call", "g(ext(a))"),
        ("unit_variant", "let m = On\n    let n = Mode::Off\n    a"),
        (
            "tagged_variant",
            "let s = Circle(a)\n    let t = Shape::Circle(a)\n    a",
        ),
        (
            "option",
            "let o: Option<I32> = None\n    let p = Some(a)\n    a",
        ),
        ("let_then_assign", "let t: I32 = 0\n    t = t + 1\n    t"),
        (
            "for_var",
            "let t: I32 = 0\n    for k in 0..3 {\n        t += 1\n    }\n    t",
        ),
        (
            "arm_binding",
            "match Shape::Circle(a) {\n        Circle(r) => r,\n        Empty => 0,\n    }",
        ),
        (
            "bool_select",
            "if ok {\n        1\n    } else {\n        0\n    }",
        ),
        ("bool_compare", "let b: Bool = a < 3 && ok\n    a"),
    ] {
        let found = codes(name, &src_fn(body));
        assert!(found.is_empty(), "{name}: {found:?}");
    }
}

#[test]
fn name_bound_by_use_is_left_to_the_package_build() {
    // Given: a module file that imports a function and an enum from a sibling module.
    let src = "\
use util::helper
use util::Kind
pub fn f(a: I32) -> I32 ! {} {
    let k = Kind::Big
    helper(a)
}
";

    // When: the file is checked on its own.
    let found = codes("module", src);

    // Then: the imported names give no name diagnostic.
    assert!(
        !found.iter().any(|c| c.starts_with("IR_UNKNOWN_")),
        "{found:?}"
    );
}
