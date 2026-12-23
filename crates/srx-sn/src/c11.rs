//! Strict ISO C11 backend (`sn-emit-core`) and `ModuleSeam` header emitter (`specs/sn.md` §4).

use crate::frontend::{BinOp, Diagnostic, Expr, FixKind, Stmt, UnOp};
use crate::ir::{ConstIr, EnumIr, ExternIr, FnIr, IrTy, ModuleIr, StructIr};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// Generated source-map entry linking emitted ISO C11 spans back to `.sn` source (`G7`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceMapEntry {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub fn_path: String,
    pub c_symbol: String,
    pub c_start_line: u32,
    pub c_end_line: u32,
    pub body_hash: String,
    pub frame_bytes: u32,
}

/// `K-INV-12` secret prefix table used to fail closed on diagnostic leaks (`G7`).
const SECRET_DIAGNOSTIC_PREFIXES: &[&str] = &[
    "SRX-PQC-SK1:",
    "SRX-PQC-WRAP1:",
    "AKIA",
    "ASIA",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "ghr_",
    "github_pat_",
    "sk-ant-",
    "sk-proj-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxs-",
    "sk_live_",
    "rk_live_",
    "-----BEGIN ",
];

/// Generated artifacts for one `.sn` module.
#[derive(Clone, Debug)]
pub struct C11Artifacts {
    pub c_source: String,
    pub header_source: String,
    pub source_map_yaml: String,
}

/// Module-level lookup tables shared during C11 emission.
struct ModuleCtx<'a> {
    structs: BTreeMap<&'a str, &'a StructIr>,
    externs: BTreeMap<&'a str, &'a ExternIr>,
    functions: BTreeMap<&'a str, &'a FnIr>,
    consts: BTreeMap<&'a str, &'a ConstIr>,
    variant_tags: BTreeMap<&'a str, u64>,
}

/// Per-function C11 lowering state.
struct FnLowerCtx<'a, 'b> {
    mod_ctx: &'a ModuleCtx<'b>,
    out: String,
    scopes: Vec<BTreeMap<String, (String, IrTy)>>,
    next_tmp: u32,
    next_local: u32,
    loop_depth: u32,
    loop_saw_break: bool,
    const_depth: u32,
    ret_ty: IrTy,
}

/// Emits strict ISO C11 source, tracked `<crate>.h` header, and YAML source map.
pub fn emit_c11(module: &ModuleIr, crate_name: &str) -> Result<C11Artifacts, Vec<Diagnostic>> {
    let mut errs = Vec::new();
    for f in &module.functions {
        if f.is_crypto_leaf {
            errs.push(Diagnostic {
                code: "C11_NO_CRYPTO".to_owned(),
                file: module.module_path.clone(),
                span: f.span,
                fn_name: f.name.clone(),
                message: format!(
                    "Function '{}' is marked @crypto_leaf and cannot be compiled by Stage 1 ISO C11 (G9, G17.3).",
                    f.name
                ),
                fix_kind: FixKind::PqcUnsafe,
                delta: String::new(),
            });
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }

    let mut structs = BTreeMap::new();
    for s in &module.structs {
        structs.insert(s.name.as_str(), s);
    }
    let mut externs = BTreeMap::new();
    for ex in &module.externs {
        externs.insert(ex.name.as_str(), ex);
    }
    let mut functions = BTreeMap::new();
    for f in &module.functions {
        functions.insert(f.name.as_str(), f);
    }
    let mut consts = BTreeMap::new();
    for c in &module.consts {
        consts.insert(c.name.as_str(), c);
    }
    let mut variant_tags = BTreeMap::new();
    for en in &module.enums {
        for (i, v) in en.variants.iter().enumerate() {
            variant_tags
                .entry(v.as_str())
                .or_insert_with(|| u64::try_from(i).unwrap_or(0));
        }
    }
    let mod_ctx = ModuleCtx {
        structs,
        externs,
        functions,
        consts,
        variant_tags,
    };

    let guard = format!("SRX_ABI_{}_H", sanitize_upper(crate_name));

    let mut header = String::new();
    let _ = writeln!(header, "#ifndef {guard}");
    let _ = writeln!(header, "#define {guard}");
    let _ = writeln!(header);
    let _ = writeln!(header, "#include <stddef.h>");
    let _ = writeln!(header, "#include <stdint.h>");
    let _ = writeln!(header);
    let _ = writeln!(header, "#define SRX_ABI_VERSION 1u");
    let _ = writeln!(header);
    let _ = writeln!(header, "typedef struct srx_slice {{");
    let _ = writeln!(header, "    uint32_t arena_id;");
    let _ = writeln!(header, "    uint32_t offset;");
    let _ = writeln!(header, "    uint32_t len;");
    let _ = writeln!(header, "    uint32_t reserved;");
    let _ = writeln!(header, "}} srx_slice_t;");
    let _ = writeln!(
        header,
        "_Static_assert(sizeof(srx_slice_t) == 16u, \"srx_slice_t size\");"
    );
    let _ = writeln!(
        header,
        "_Static_assert(offsetof(srx_slice_t, offset) == 4u, \"srx_slice_t offset\");"
    );
    let _ = writeln!(header);

    for en in &module.enums {
        if en.is_pub {
            emit_enum_def(en, &mut header);
        }
    }
    let mut emitted_structs: BTreeMap<&str, &StructIr> = BTreeMap::new();
    for s in &module.structs {
        emit_struct_header(s, &emitted_structs, &mut header);
        emitted_structs.insert(s.name.as_str(), s);
    }
    for f in &module.functions {
        if f.is_pub {
            emit_fn_proto(f, &mod_ctx.structs, &mut header);
            let _ = writeln!(header, ";");
        }
    }
    let _ = writeln!(header);
    let _ = writeln!(header, "#endif /* {guard} */");

    let mut c_src = String::new();
    let _ = writeln!(
        c_src,
        "/* Generated by srx-sn Stage 1 (strict ISO C11). Do not edit. */"
    );
    let _ = writeln!(c_src, "#include \"{crate_name}.h\"");
    let _ = writeln!(c_src, "#include <string.h>");
    let _ = writeln!(c_src);

    if !module.functions.is_empty() {
        let _ = writeln!(
            c_src,
            "#if defined(__STDC_HOSTED__) && (__STDC_HOSTED__ == 1)"
        );
        let _ = writeln!(c_src, "#include <stdlib.h>");
        let _ = writeln!(c_src, "static void sn_trap(void) {{ abort(); }}");
        let _ = writeln!(c_src, "#else");
        let _ = writeln!(c_src, "static void sn_trap(void) {{");
        let _ = writeln!(c_src, "    volatile uint8_t sn_spin = 1u;");
        let _ = writeln!(c_src, "    while (sn_spin != 0u) {{}}");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src, "#endif");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_wrap_add_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    return (uint64_t)(a + b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_wrap_sub_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    return (uint64_t)(a - b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_wrap_mul_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    return (uint64_t)(a * b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_div_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    if (b == 0u) {{ sn_trap(); }}");
        let _ = writeln!(c_src, "    return (uint64_t)(a / b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_rem_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    if (b == 0u) {{ sn_trap(); }}");
        let _ = writeln!(c_src, "    return (uint64_t)(a % b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(c_src, "static int64_t sn_u64_to_i64(uint64_t u) {{");
        let _ = writeln!(c_src, "    int64_t s = 0;");
        let _ = writeln!(c_src, "    memcpy(&s, &u, sizeof(s));");
        let _ = writeln!(c_src, "    return s;");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(c_src, "static int64_t sn_div_i64(int64_t a, int64_t b) {{");
        let _ = writeln!(
            c_src,
            "    if (b == 0 || (a == (-9223372036854775807LL - 1LL) && b == -1)) {{ sn_trap(); return 0; }}"
        );
        let _ = writeln!(c_src, "    return (int64_t)(a / b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(c_src, "static int64_t sn_rem_i64(int64_t a, int64_t b) {{");
        let _ = writeln!(
            c_src,
            "    if (b == 0 || (a == (-9223372036854775807LL - 1LL) && b == -1)) {{ sn_trap(); return 0; }}"
        );
        let _ = writeln!(c_src, "    return (int64_t)(a % b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_shl_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    if (b >= 64u) {{ sn_trap(); return 0u; }}");
        let _ = writeln!(c_src, "    return (uint64_t)(a << (unsigned)b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_shr_u64(uint64_t a, uint64_t b) {{"
        );
        let _ = writeln!(c_src, "    if (b >= 64u) {{ sn_trap(); return 0u; }}");
        let _ = writeln!(c_src, "    return (uint64_t)(a >> (unsigned)b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_pun_u64(const void *src, size_t n) {{"
        );
        let _ = writeln!(c_src, "    uint64_t out = 0u;");
        let _ = writeln!(c_src, "    if (n <= sizeof(out)) {{");
        let _ = writeln!(c_src, "        memcpy(&out, src, n);");
        let _ = writeln!(c_src, "    }}");
        let _ = writeln!(c_src, "    return out;");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
    }

    for en in &module.enums {
        if !en.is_pub {
            emit_enum_def(en, &mut c_src);
        }
    }

    let mut emitted_extern = false;
    for ex in &module.externs {
        emit_extern_proto(ex, &mod_ctx.structs, &mut c_src);
        emitted_extern = true;
    }
    if module
        .functions
        .iter()
        .any(|f| f.body_callees.iter().any(|c| c == "ct_eq"))
    {
        let _ = writeln!(
            c_src,
            "extern uint8_t srx_sn_ct_eq(uint64_t a, uint64_t b);"
        );
        emitted_extern = true;
    }
    if emitted_extern {
        let _ = writeln!(c_src);
    }

    let mut emitted_fwd = false;
    for f in &module.functions {
        if !f.is_pub {
            let _ = write!(c_src, "static ");
            emit_fn_proto(f, &mod_ctx.structs, &mut c_src);
            let _ = writeln!(c_src, ";");
            emitted_fwd = true;
        }
    }
    if emitted_fwd {
        let _ = writeln!(c_src);
    }

    let mut fn_spans: Vec<(&FnIr, String, u32, u32)> = Vec::with_capacity(module.functions.len());
    for f in &module.functions {
        let c_start_line = u32::try_from(c_src.lines().count())
            .unwrap_or(0)
            .saturating_add(1);
        emit_fn_impl(f, &mod_ctx, &mut c_src);
        let c_end_line = u32::try_from(c_src.lines().count()).unwrap_or(c_start_line);
        fn_spans.push((f, format!("sn_{}", f.name), c_start_line, c_end_line));
    }

    let mut map = String::new();
    let _ = writeln!(map, "schema_version: 1");
    let _ = writeln!(map, "file: \"{}\"", module.module_path);
    let _ = writeln!(map, "source_hash: \"{}\"", module.source_hash);
    let _ = writeln!(map, "entries:");
    for (f, c_symbol, c_start_line, c_end_line) in fn_spans {
        let _ = writeln!(map, "  - fn_path: \"{}\"", f.name);
        let _ = writeln!(map, "    c_symbol: \"{c_symbol}\"");
        let _ = writeln!(map, "    line: {}", f.span.line);
        let _ = writeln!(map, "    col: {}", f.span.col);
        let _ = writeln!(map, "    c_start_line: {c_start_line}");
        let _ = writeln!(map, "    c_end_line: {c_end_line}");
        let _ = writeln!(map, "    body_hash: \"{}\"", f.body_hash);
        let _ = writeln!(map, "    frame_bytes: {}", f.frame_layout.frame_bytes);
    }

    Ok(C11Artifacts {
        c_source: c_src,
        header_source: header,
        source_map_yaml: map,
    })
}

fn sanitize_upper(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn c_type_name(ty: &IrTy, structs: &BTreeMap<&str, &StructIr>) -> String {
    match ty {
        IrTy::Named(n) if structs.contains_key(n.as_str()) => format!("srx_{n}_t"),
        other => other.c_name().to_owned(),
    }
}

fn is_scalar_ty(ty: &IrTy, structs: &BTreeMap<&str, &StructIr>) -> bool {
    match ty {
        IrTy::Unit | IrTy::Str | IrTy::Bytes => false,
        IrTy::Named(n) => !structs.contains_key(n.as_str()),
        IrTy::Bool
        | IrTy::U8
        | IrTy::U16
        | IrTy::U32
        | IrTy::U64
        | IrTy::I8
        | IrTy::I16
        | IrTy::I32
        | IrTy::I64
        | IrTy::F32
        | IrTy::F64
        | IrTy::SecretHandle => true,
    }
}

fn is_signed_int_ty(ty: &IrTy) -> bool {
    matches!(ty, IrTy::I8 | IrTy::I16 | IrTy::I32 | IrTy::I64)
}

fn is_int_ty(ty: &IrTy) -> bool {
    matches!(
        ty,
        IrTy::U8 | IrTy::U16 | IrTy::U32 | IrTy::U64 | IrTy::I8 | IrTy::I16 | IrTy::I32 | IrTy::I64
    )
}

fn is_float_ty(ty: &IrTy) -> bool {
    matches!(ty, IrTy::F32 | IrTy::F64)
}

fn unify_expr_tys(a: IrTy, b: IrTy) -> IrTy {
    if matches!(a, IrTy::Unit) {
        return b;
    }
    if matches!(b, IrTy::Unit) {
        return a;
    }
    if matches!(a, IrTy::F64) || matches!(b, IrTy::F64) {
        return IrTy::F64;
    }
    if matches!(a, IrTy::F32) || matches!(b, IrTy::F32) {
        return IrTy::F32;
    }
    if (is_signed_int_ty(&a) || is_signed_int_ty(&b)) && is_int_ty(&a) && is_int_ty(&b) {
        return IrTy::I64;
    }
    a
}

fn zero_init_expr(ty: &IrTy, structs: &BTreeMap<&str, &StructIr>) -> String {
    match ty {
        IrTy::F32 => "0.0f".to_owned(),
        IrTy::F64 => "0.0".to_owned(),
        IrTy::Str | IrTy::Bytes => "{0}".to_owned(),
        IrTy::Named(n) if structs.contains_key(n.as_str()) => "{0}".to_owned(),
        _ => "0u".to_owned(),
    }
}

fn coerce_value(expr: &str, from: &IrTy, to: &IrTy, structs: &BTreeMap<&str, &StructIr>) -> String {
    if from == to || matches!(to, IrTy::Unit) {
        return expr.to_owned();
    }
    if is_scalar_ty(from, structs) && is_scalar_ty(to, structs) {
        if matches!(to, IrTy::Bool) {
            return format!("(uint8_t)(({expr}) != 0 ? 1u : 0u)");
        }
        let cty = c_type_name(to, structs);
        if is_signed_int_ty(to) && !is_signed_int_ty(from) && !is_float_ty(from) {
            return format!("({cty})sn_u64_to_i64((uint64_t)({expr}))");
        }
        return format!("({cty})({expr})");
    }
    expr.to_owned()
}

fn emit_enum_def(en: &EnumIr, out: &mut String) {
    let prefix = sanitize_upper(&en.name);
    let _ = writeln!(out, "enum srx_{} {{", en.name);
    if en.variants.is_empty() {
        let _ = writeln!(out, "    SRX_{prefix}_NONE = 0u");
    } else {
        for (i, v) in en.variants.iter().enumerate() {
            let v_up = sanitize_upper(v);
            let comma = if i + 1 < en.variants.len() { "," } else { "" };
            let _ = writeln!(out, "    SRX_{prefix}_{v_up} = {i}u{comma}");
        }
    }
    let _ = writeln!(out, "}};");
    let _ = writeln!(out);
}

fn emit_struct_header(s: &StructIr, emitted_structs: &BTreeMap<&str, &StructIr>, out: &mut String) {
    let _ = writeln!(out, "typedef struct srx_{} {{", s.name);
    for field in &s.fields {
        let _ = writeln!(
            out,
            "    {} {};",
            c_type_name(&field.ty, emitted_structs),
            field.name
        );
    }
    if s.fields.is_empty() {
        let _ = writeln!(out, "    uint8_t sn_pad;");
    }
    let _ = writeln!(out, "}} srx_{}_t;", s.name);
    let _ = writeln!(
        out,
        "_Static_assert(sizeof(srx_{}_t) == {}u, \"srx_{}_t size\");",
        s.name, s.size, s.name
    );
    for field in &s.fields {
        let _ = writeln!(
            out,
            "_Static_assert(offsetof(srx_{}_t, {}) == {}u, \"srx_{}_t.{}\");",
            s.name, field.name, field.offset, s.name, field.name
        );
    }
    let _ = writeln!(out);
}

fn emit_extern_proto(ex: &ExternIr, structs: &BTreeMap<&str, &StructIr>, out: &mut String) {
    let ret = c_type_name(&ex.ret_ty, structs);
    let _ = write!(out, "extern {ret} {}(", ex.name);
    if ex.params.is_empty() {
        let _ = write!(out, "void");
    } else {
        for (i, (name, ty)) in ex.params.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{} sn_v_{name}", c_type_name(ty, structs));
        }
    }
    let _ = writeln!(out, ");");
}

fn emit_fn_proto(f: &FnIr, structs: &BTreeMap<&str, &StructIr>, out: &mut String) {
    let ret = c_type_name(&f.ret_ty, structs);
    let _ = write!(out, "{ret} sn_{}(", f.name);
    if f.params.is_empty() {
        let _ = write!(out, "void");
    } else {
        for (i, (name, ty, _)) in f.params.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{} sn_v_{name}", c_type_name(ty, structs));
        }
    }
    let _ = write!(out, ")");
}

fn emit_fn_impl(f: &FnIr, mod_ctx: &ModuleCtx<'_>, out: &mut String) {
    if f.has_yield {
        let _ = writeln!(out, "typedef struct Frame_{} {{", f.name);
        let _ = writeln!(out, "    uint32_t state;");
        let _ = writeln!(out, "    uint32_t live_bytes;");
        if !f.frame_layout.subframe_unions.is_empty() {
            let _ = writeln!(out, "    union {{");
            for (i, (callee, bytes)) in f.frame_layout.subframe_unions.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "        uint8_t sub_{i}_{callee}[{}u];",
                    (*bytes).max(1)
                );
            }
            let _ = writeln!(out, "    }} subframes;");
        }
        let _ = writeln!(out, "}} Frame_{}_t;", f.name);
        let _ = writeln!(out);
    }

    if !f.is_pub {
        let _ = write!(out, "static ");
    }
    emit_fn_proto(f, &mod_ctx.structs, out);
    let _ = writeln!(out, " {{");

    let mut ctx = FnLowerCtx {
        mod_ctx,
        out: String::new(),
        scopes: vec![BTreeMap::new()],
        next_tmp: 0,
        next_local: 0,
        loop_depth: 0,
        loop_saw_break: false,
        const_depth: 0,
        ret_ty: f.ret_ty.clone(),
    };

    ctx.writeln(1, "(void)sn_trap;");
    ctx.writeln(1, "(void)sn_wrap_add_u64;");
    ctx.writeln(1, "(void)sn_wrap_sub_u64;");
    ctx.writeln(1, "(void)sn_wrap_mul_u64;");
    ctx.writeln(1, "(void)sn_div_u64;");
    ctx.writeln(1, "(void)sn_rem_u64;");
    ctx.writeln(1, "(void)sn_u64_to_i64;");
    ctx.writeln(1, "(void)sn_div_i64;");
    ctx.writeln(1, "(void)sn_rem_i64;");
    ctx.writeln(1, "(void)sn_shl_u64;");
    ctx.writeln(1, "(void)sn_shr_u64;");
    ctx.writeln(1, "(void)sn_pun_u64;");

    for (name, ty, _) in &f.params {
        if !matches!(ty, IrTy::Unit) {
            let cname = format!("sn_v_{name}");
            ctx.writeln(1, &format!("(void){cname};"));
            if let Some(scope) = ctx.scopes.last_mut() {
                scope.insert(name.clone(), (cname, ty.clone()));
            }
        }
    }

    if f.has_yield {
        ctx.writeln(1, &format!("Frame_{}_t sn_frame = {{0}};", f.name));
        ctx.writeln(1, "switch (sn_frame.state) {");
        ctx.writeln(1, "case 0u: sn_frame.state = 1u; break;");
        ctx.writeln(1, "default: break;");
        ctx.writeln(1, "}");
    }

    let ends_with_return = matches!(f.body.last(), Some(Stmt::Return { .. }));
    let tail = ctx.lower_block_value(&f.body, 1, !matches!(f.ret_ty, IrTy::Unit));
    if !ends_with_return {
        match (&f.ret_ty, tail) {
            (IrTy::Unit, _) => {}
            (_, Some((val_expr, val_ty))) => {
                ctx.emit_return_coerced(&val_expr, &val_ty, 1);
            }
            (ret_ty, None) => {
                let cty = c_type_name(ret_ty, &mod_ctx.structs);
                let z = zero_init_expr(ret_ty, &mod_ctx.structs);
                let tmp = ctx.fresh_tmp();
                ctx.writeln(1, &format!("{cty} {tmp} = {z};"));
                ctx.writeln(1, &format!("return {tmp};"));
            }
        }
    }

    out.push_str(&ctx.out);
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

impl<'a, 'b> FnLowerCtx<'a, 'b> {
    fn fresh_tmp(&mut self) -> String {
        let id = self.next_tmp;
        self.next_tmp = self.next_tmp.wrapping_add(1);
        format!("sn_t{id}")
    }

    fn fresh_local(&mut self, name: &str) -> String {
        let id = self.next_local;
        self.next_local = self.next_local.wrapping_add(1);
        format!("sn_v_{name}_{id}")
    }

    fn writeln(&mut self, indent: usize, line: &str) {
        for _ in 0..indent {
            self.out.push_str("    ");
        }
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn lookup_var(&self, name: &str) -> Option<(String, IrTy)> {
        for scope in self.scopes.iter().rev() {
            if let Some(entry) = scope.get(name) {
                return Some(entry.clone());
            }
        }
        None
    }

    fn infer_expr_ty(&self, expr: &Expr) -> IrTy {
        match expr {
            Expr::Int(_, _) => IrTy::U64,
            Expr::Bool(_, _) => IrTy::Bool,
            Expr::Str(_, _) => IrTy::Str,
            Expr::Ident(name, _) => {
                if let Some((_, ty)) = self.lookup_var(name) {
                    ty
                } else if let Some(c) = self.mod_ctx.consts.get(name.as_str()) {
                    c.ty.clone()
                } else {
                    IrTy::U64
                }
            }
            Expr::Call { callee, .. } => {
                if callee == "ct_eq" {
                    IrTy::Bool
                } else if let Some(ex) = self.mod_ctx.externs.get(callee.as_str()) {
                    ex.ret_ty.clone()
                } else if let Some(f) = self.mod_ctx.functions.get(callee.as_str()) {
                    f.ret_ty.clone()
                } else {
                    IrTy::U64
                }
            }
            Expr::StructLit { name, .. } => IrTy::Named(name.clone()),
            Expr::Field { target, name, .. } => {
                let tgt_ty = self.infer_expr_ty(target);
                self.resolve_field_ty(&tgt_ty, name)
            }
            Expr::Bin { op, lhs, rhs, .. } => match op {
                BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Le
                | BinOp::Gt
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or => IrTy::Bool,
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    let lt = self.infer_expr_ty(lhs);
                    let rt = self.infer_expr_ty(rhs);
                    unify_expr_tys(lt, rt)
                }
                BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                    let lt = self.infer_expr_ty(lhs);
                    if matches!(lt, IrTy::Unit) {
                        self.infer_expr_ty(rhs)
                    } else {
                        lt
                    }
                }
            },
            Expr::Unary { op, expr, .. } => match op {
                UnOp::Not => IrTy::Bool,
                UnOp::Neg => {
                    let inner = self.infer_expr_ty(expr);
                    if is_float_ty(&inner) {
                        inner
                    } else {
                        IrTy::I64
                    }
                }
                UnOp::BitNot => self.infer_expr_ty(expr),
            },
            Expr::If {
                then_body,
                else_body,
                ..
            } => {
                if else_body.is_empty() {
                    IrTy::Unit
                } else {
                    let tt = self.infer_block_ty(then_body);
                    let et = self.infer_block_ty(else_body);
                    unify_expr_tys(tt, et)
                }
            }
            Expr::Match { arms, .. } => {
                let mut acc = IrTy::Unit;
                for (_, e) in arms {
                    let t = self.infer_expr_ty(e);
                    acc = unify_expr_tys(acc, t);
                }
                acc
            }
            Expr::Loop { .. } => IrTy::Unit,
            Expr::MethodCall { .. } | Expr::Index { .. } | Expr::Try(_, _) => IrTy::U64,
        }
    }

    fn emit_return_coerced(&mut self, val_expr: &str, val_ty: &IrTy, indent: usize) {
        let ret_ty = self.ret_ty.clone();
        if is_scalar_ty(&ret_ty, &self.mod_ctx.structs)
            && is_scalar_ty(val_ty, &self.mod_ctx.structs)
        {
            let coerced = coerce_value(val_expr, val_ty, &ret_ty, &self.mod_ctx.structs);
            self.writeln(indent, &format!("return {coerced};"));
        } else if c_type_name(&ret_ty, &self.mod_ctx.structs)
            == c_type_name(val_ty, &self.mod_ctx.structs)
        {
            self.writeln(indent, &format!("return {val_expr};"));
        } else {
            let cty = c_type_name(&ret_ty, &self.mod_ctx.structs);
            let z = zero_init_expr(&ret_ty, &self.mod_ctx.structs);
            let tmp = self.fresh_tmp();
            self.writeln(indent, &format!("{cty} {tmp} = {z};"));
            self.writeln(indent, &format!("return {tmp};"));
        }
    }

    fn infer_block_ty(&self, stmts: &[Stmt]) -> IrTy {
        match stmts.last() {
            Some(Stmt::Expr(e)) => self.infer_expr_ty(e),
            _ => IrTy::Unit,
        }
    }

    fn resolve_field_ty(&self, tgt_ty: &IrTy, field_name: &str) -> IrTy {
        match tgt_ty {
            IrTy::Named(sn) => {
                if let Some(s) = self.mod_ctx.structs.get(sn.as_str())
                    && let Some(f) = s.fields.iter().find(|f| f.name == field_name)
                {
                    return f.ty.clone();
                }
                IrTy::U64
            }
            IrTy::Str | IrTy::Bytes if field_name == "len" => IrTy::U32,
            _ => IrTy::U64,
        }
    }

    fn lower_block_value(
        &mut self,
        stmts: &[Stmt],
        indent: usize,
        need_value: bool,
    ) -> Option<(String, IrTy)> {
        if stmts.is_empty() {
            return None;
        }
        let last_idx = stmts.len() - 1;
        for (i, st) in stmts.iter().enumerate() {
            let is_tail = i == last_idx;
            match st {
                Stmt::Let {
                    name, ty, value, ..
                } => {
                    let (val_expr, val_ty) = self.lower_expr(value, indent);
                    let binding_ty = ty
                        .as_ref()
                        .map(IrTy::from_surface)
                        .unwrap_or(val_ty.clone());
                    let cname = self.fresh_local(name);
                    if !matches!(binding_ty, IrTy::Unit) {
                        let cty = c_type_name(&binding_ty, &self.mod_ctx.structs);
                        if is_scalar_ty(&binding_ty, &self.mod_ctx.structs)
                            && is_scalar_ty(&val_ty, &self.mod_ctx.structs)
                        {
                            let coerced = coerce_value(
                                &val_expr,
                                &val_ty,
                                &binding_ty,
                                &self.mod_ctx.structs,
                            );
                            self.writeln(indent, &format!("{cty} {cname} = {coerced};"));
                        } else if cty == c_type_name(&val_ty, &self.mod_ctx.structs) {
                            self.writeln(indent, &format!("{cty} {cname} = {val_expr};"));
                        } else {
                            let z = zero_init_expr(&binding_ty, &self.mod_ctx.structs);
                            self.writeln(indent, &format!("{cty} {cname} = {z};"));
                        }
                        self.writeln(indent, &format!("(void){cname};"));
                    }
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), (cname, binding_ty));
                    }
                }
                Stmt::Assign {
                    name,
                    fields,
                    op,
                    value,
                    ..
                } => {
                    let (val_expr, val_ty) = self.lower_expr(value, indent);
                    if let Some((base_name, base_ty)) = self.lookup_var(name) {
                        let mut lhs_expr = base_name;
                        let mut target_ty = base_ty;
                        for field in fields {
                            lhs_expr.push('.');
                            lhs_expr.push_str(field);
                            target_ty = self.resolve_field_ty(&target_ty, field);
                        }
                        if !matches!(target_ty, IrTy::Unit) {
                            match op.to_bin_op() {
                                None => {
                                    if is_scalar_ty(&target_ty, &self.mod_ctx.structs)
                                        && is_scalar_ty(&val_ty, &self.mod_ctx.structs)
                                    {
                                        let coerced = coerce_value(
                                            &val_expr,
                                            &val_ty,
                                            &target_ty,
                                            &self.mod_ctx.structs,
                                        );
                                        self.writeln(indent, &format!("{lhs_expr} = {coerced};"));
                                    } else if c_type_name(&target_ty, &self.mod_ctx.structs)
                                        == c_type_name(&val_ty, &self.mod_ctx.structs)
                                    {
                                        self.writeln(indent, &format!("{lhs_expr} = {val_expr};"));
                                    }
                                }
                                Some(bin_op) => {
                                    let (res_expr, res_ty) = match bin_op {
                                        BinOp::Add
                                        | BinOp::Sub
                                        | BinOp::Mul
                                        | BinOp::Div
                                        | BinOp::Rem => {
                                            if !matches!(bin_op, BinOp::Rem)
                                                && (is_float_ty(&target_ty) || is_float_ty(&val_ty))
                                            {
                                                let out_ty = if matches!(target_ty, IrTy::F64)
                                                    || matches!(val_ty, IrTy::F64)
                                                {
                                                    IrTy::F64
                                                } else {
                                                    IrTy::F32
                                                };
                                                let cty = out_ty.c_name();
                                                let sym = bin_op.as_str();
                                                let tmp = self.fresh_tmp();
                                                self.writeln(
                                                    indent,
                                                    &format!(
                                                        "{cty} {tmp} = ({cty})(({cty})({lhs_expr}) {sym} ({cty})({val_expr}));"
                                                    ),
                                                );
                                                (tmp, out_ty)
                                            } else if is_signed_int_ty(&target_ty)
                                                || is_signed_int_ty(&val_ty)
                                            {
                                                let tmp = self.fresh_tmp();
                                                let expr_c = match bin_op {
                                                    BinOp::Div => format!(
                                                        "sn_div_i64((int64_t)({lhs_expr}), (int64_t)({val_expr}))"
                                                    ),
                                                    BinOp::Rem => format!(
                                                        "sn_rem_i64((int64_t)({lhs_expr}), (int64_t)({val_expr}))"
                                                    ),
                                                    _ => {
                                                        let helper = match bin_op {
                                                            BinOp::Add => "sn_wrap_add_u64",
                                                            BinOp::Sub => "sn_wrap_sub_u64",
                                                            BinOp::Mul => "sn_wrap_mul_u64",
                                                            _ => "sn_wrap_add_u64",
                                                        };
                                                        format!(
                                                            "sn_u64_to_i64({helper}((uint64_t)(int64_t)({lhs_expr}), (uint64_t)(int64_t)({val_expr})))"
                                                        )
                                                    }
                                                };
                                                self.writeln(
                                                    indent,
                                                    &format!("int64_t {tmp} = {expr_c};"),
                                                );
                                                (tmp, IrTy::I64)
                                            } else {
                                                let helper = match bin_op {
                                                    BinOp::Add => "sn_wrap_add_u64",
                                                    BinOp::Sub => "sn_wrap_sub_u64",
                                                    BinOp::Mul => "sn_wrap_mul_u64",
                                                    BinOp::Div => "sn_div_u64",
                                                    BinOp::Rem => "sn_rem_u64",
                                                    _ => "sn_wrap_add_u64",
                                                };
                                                let tmp = self.fresh_tmp();
                                                self.writeln(
                                                    indent,
                                                    &format!(
                                                        "uint64_t {tmp} = {helper}((uint64_t)({lhs_expr}), (uint64_t)({val_expr}));"
                                                    ),
                                                );
                                                (tmp, IrTy::U64)
                                            }
                                        }
                                        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                                            let sym = bin_op.as_str();
                                            let tmp = self.fresh_tmp();
                                            self.writeln(
                                                indent,
                                                &format!(
                                                    "uint64_t {tmp} = (uint64_t)((uint64_t)({lhs_expr}) {sym} (uint64_t)({val_expr}));"
                                                ),
                                            );
                                            (tmp, IrTy::U64)
                                        }
                                        BinOp::Shl | BinOp::Shr => {
                                            let helper = if matches!(bin_op, BinOp::Shl) {
                                                "sn_shl_u64"
                                            } else {
                                                "sn_shr_u64"
                                            };
                                            let tmp = self.fresh_tmp();
                                            self.writeln(
                                                indent,
                                                &format!(
                                                    "uint64_t {tmp} = {helper}((uint64_t)({lhs_expr}), (uint64_t)({val_expr}));"
                                                ),
                                            );
                                            (tmp, IrTy::U64)
                                        }
                                        _ => (val_expr, val_ty),
                                    };
                                    if is_scalar_ty(&target_ty, &self.mod_ctx.structs) {
                                        let coerced = coerce_value(
                                            &res_expr,
                                            &res_ty,
                                            &target_ty,
                                            &self.mod_ctx.structs,
                                        );
                                        self.writeln(indent, &format!("{lhs_expr} = {coerced};"));
                                    }
                                }
                            }
                        }
                    }
                }
                Stmt::While { cond, body, .. } => {
                    self.writeln(indent, "for (;;) {");
                    self.scopes.push(BTreeMap::new());
                    self.loop_depth += 1;
                    let (cval, _) = self.lower_expr(cond, indent + 1);
                    self.writeln(
                        indent + 1,
                        &format!("if ((uint64_t)({cval}) == 0u) {{ break; }}"),
                    );
                    let _ = self.lower_block_value(body, indent + 1, false);
                    self.loop_depth -= 1;
                    self.scopes.pop();
                    self.writeln(indent, "}");
                }
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    let (start_expr, start_ty) = self.lower_expr(start, indent);
                    let (end_expr, end_ty) = self.lower_expr(end, indent);
                    let is_signed = is_signed_int_ty(&start_ty) || is_signed_int_ty(&end_ty);
                    let loop_ty = if is_signed { IrTy::I64 } else { IrTy::U64 };
                    let start_c =
                        coerce_value(&start_expr, &start_ty, &loop_ty, &self.mod_ctx.structs);
                    let end_c = coerce_value(&end_expr, &end_ty, &loop_ty, &self.mod_ctx.structs);
                    let end_tmp = self.fresh_tmp();
                    let idx_var = self.fresh_local(var);
                    self.writeln(indent, "{");
                    if is_signed {
                        self.writeln(indent + 1, &format!("int64_t {end_tmp} = {end_c};"));
                        self.writeln(
                            indent + 1,
                            &format!(
                                "for (int64_t {idx_var} = {start_c}; {idx_var} < {end_tmp}; {idx_var} = sn_u64_to_i64(sn_wrap_add_u64((uint64_t){idx_var}, 1ull))) {{"
                            ),
                        );
                    } else {
                        self.writeln(indent + 1, &format!("uint64_t {end_tmp} = {end_c};"));
                        self.writeln(
                            indent + 1,
                            &format!(
                                "for (uint64_t {idx_var} = {start_c}; {idx_var} < {end_tmp}; {idx_var} += 1ull) {{"
                            ),
                        );
                    }
                    self.writeln(indent + 2, &format!("(void){idx_var};"));
                    let mut loop_scope = BTreeMap::new();
                    loop_scope.insert(var.clone(), (idx_var, loop_ty));
                    self.scopes.push(loop_scope);
                    self.loop_depth += 1;
                    let _ = self.lower_block_value(body, indent + 2, false);
                    self.loop_depth -= 1;
                    self.scopes.pop();
                    self.writeln(indent + 1, "}");
                    self.writeln(indent, "}");
                }
                Stmt::Return { value, .. } => {
                    if matches!(self.ret_ty, IrTy::Unit) {
                        if let Some(e) = value {
                            let _ = self.lower_expr(e, indent);
                        }
                        self.writeln(indent, "return;");
                    } else if let Some(e) = value {
                        let (val_expr, val_ty) = self.lower_expr(e, indent);
                        self.emit_return_coerced(&val_expr, &val_ty, indent);
                    } else {
                        let ret_ty = self.ret_ty.clone();
                        let cty = c_type_name(&ret_ty, &self.mod_ctx.structs);
                        let z = zero_init_expr(&ret_ty, &self.mod_ctx.structs);
                        let tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                        self.writeln(indent, &format!("return {tmp};"));
                    }
                }
                Stmt::Expr(e) => {
                    let (val_expr, val_ty) = self.lower_expr(e, indent);
                    if is_tail && need_value && !matches!(val_ty, IrTy::Unit) {
                        return Some((val_expr, val_ty));
                    }
                }
            }
        }
        None
    }

    fn lower_expr(&mut self, expr: &Expr, indent: usize) -> (String, IrTy) {
        match expr {
            Expr::Int(n, _) => {
                if *n >= 0 {
                    (format!("(uint64_t){n}ull"), IrTy::U64)
                } else {
                    let mag = n.unsigned_abs();
                    (format!("(uint64_t)(0ull - {mag}ull)"), IrTy::U64)
                }
            }
            Expr::Bool(b, _) => (if *b { "1u" } else { "0u" }.to_owned(), IrTy::Bool),
            Expr::Str(s, _) => (
                format!("(srx_slice_t){{0u, 0u, {}u, 0u}}", s.len()),
                IrTy::Str,
            ),
            Expr::Ident(name, _) => {
                if name == "break" && self.loop_depth > 0 {
                    self.loop_saw_break = true;
                    self.writeln(indent, "break;");
                    return ("0u".to_owned(), IrTy::Unit);
                }
                if name == "continue" && self.loop_depth > 0 {
                    self.writeln(indent, "continue;");
                    return ("0u".to_owned(), IrTy::Unit);
                }
                if let Some(found) = self.lookup_var(name) {
                    return found;
                }
                if self.const_depth < 8
                    && let Some(c) = self.mod_ctx.consts.get(name.as_str())
                {
                    let c_val = c.value.clone();
                    let c_ty = c.ty.clone();
                    self.const_depth += 1;
                    let (ev, ety) = self.lower_expr(&c_val, indent);
                    self.const_depth -= 1;
                    let coerced = coerce_value(&ev, &ety, &c_ty, &self.mod_ctx.structs);
                    return (coerced, c_ty);
                }
                if let Some(tag) = self.mod_ctx.variant_tags.get(name.as_str()) {
                    return (format!("(uint64_t){tag}ull"), IrTy::U64);
                }
                ("0u".to_owned(), IrTy::U64)
            }
            Expr::Bin { op, lhs, rhs, .. } => match op {
                BinOp::And => {
                    let res = self.fresh_tmp();
                    self.writeln(indent, &format!("uint8_t {res} = 0u;"));
                    let (lval, _) = self.lower_expr(lhs, indent);
                    self.writeln(indent, &format!("if ((uint64_t)({lval}) != 0u) {{"));
                    let (rval, _) = self.lower_expr(rhs, indent + 1);
                    self.writeln(
                        indent + 1,
                        &format!("{res} = (uint8_t)((uint64_t)({rval}) != 0u ? 1u : 0u);"),
                    );
                    self.writeln(indent, "} else {");
                    self.writeln(indent + 1, &format!("{res} = 0u;"));
                    self.writeln(indent, "}");
                    (res, IrTy::Bool)
                }
                BinOp::Or => {
                    let res = self.fresh_tmp();
                    self.writeln(indent, &format!("uint8_t {res} = 0u;"));
                    let (lval, _) = self.lower_expr(lhs, indent);
                    self.writeln(indent, &format!("if ((uint64_t)({lval}) != 0u) {{"));
                    self.writeln(indent + 1, &format!("{res} = 1u;"));
                    self.writeln(indent, "} else {");
                    let (rval, _) = self.lower_expr(rhs, indent + 1);
                    self.writeln(
                        indent + 1,
                        &format!("{res} = (uint8_t)((uint64_t)({rval}) != 0u ? 1u : 0u);"),
                    );
                    self.writeln(indent, "}");
                    (res, IrTy::Bool)
                }
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    let (lval, lty) = self.lower_expr(lhs, indent);
                    let (rval, rty) = self.lower_expr(rhs, indent);
                    if !matches!(op, BinOp::Rem) && (is_float_ty(&lty) || is_float_ty(&rty)) {
                        let out_ty = if matches!(lty, IrTy::F64) || matches!(rty, IrTy::F64) {
                            IrTy::F64
                        } else {
                            IrTy::F32
                        };
                        let cty = out_ty.c_name();
                        let sym = op.as_str();
                        let tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!(
                                "{cty} {tmp} = ({cty})(({cty})({lval}) {sym} ({cty})({rval}));"
                            ),
                        );
                        (tmp, out_ty)
                    } else if is_signed_int_ty(&lty) || is_signed_int_ty(&rty) {
                        let tmp = self.fresh_tmp();
                        let expr_c = match op {
                            BinOp::Div => {
                                format!("sn_div_i64((int64_t)({lval}), (int64_t)({rval}))")
                            }
                            BinOp::Rem => {
                                format!("sn_rem_i64((int64_t)({lval}), (int64_t)({rval}))")
                            }
                            _ => {
                                let helper = match op {
                                    BinOp::Add => "sn_wrap_add_u64",
                                    BinOp::Sub => "sn_wrap_sub_u64",
                                    BinOp::Mul => "sn_wrap_mul_u64",
                                    _ => "sn_wrap_add_u64",
                                };
                                format!(
                                    "sn_u64_to_i64({helper}((uint64_t)(int64_t)({lval}), (uint64_t)(int64_t)({rval})))"
                                )
                            }
                        };
                        self.writeln(indent, &format!("int64_t {tmp} = {expr_c};"));
                        (tmp, IrTy::I64)
                    } else {
                        let helper = match op {
                            BinOp::Add => "sn_wrap_add_u64",
                            BinOp::Sub => "sn_wrap_sub_u64",
                            BinOp::Mul => "sn_wrap_mul_u64",
                            BinOp::Div => "sn_div_u64",
                            BinOp::Rem => "sn_rem_u64",
                            _ => "sn_wrap_add_u64",
                        };
                        let tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!(
                                "uint64_t {tmp} = {helper}((uint64_t)({lval}), (uint64_t)({rval}));"
                            ),
                        );
                        (tmp, IrTy::U64)
                    }
                }
                BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                    let (lval, _) = self.lower_expr(lhs, indent);
                    let (rval, _) = self.lower_expr(rhs, indent);
                    let sym = op.as_str();
                    let tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!(
                            "uint64_t {tmp} = (uint64_t)((uint64_t)({lval}) {sym} (uint64_t)({rval}));"
                        ),
                    );
                    (tmp, IrTy::U64)
                }
                BinOp::Shl | BinOp::Shr => {
                    let (lval, _) = self.lower_expr(lhs, indent);
                    let (rval, _) = self.lower_expr(rhs, indent);
                    let helper = if matches!(op, BinOp::Shl) {
                        "sn_shl_u64"
                    } else {
                        "sn_shr_u64"
                    };
                    let tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!(
                            "uint64_t {tmp} = {helper}((uint64_t)({lval}), (uint64_t)({rval}));"
                        ),
                    );
                    (tmp, IrTy::U64)
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    let (lval, lty) = self.lower_expr(lhs, indent);
                    let (rval, rty) = self.lower_expr(rhs, indent);
                    let sym = op.as_str();
                    let cmp = if is_float_ty(&lty) || is_float_ty(&rty) {
                        format!("((double)({lval}) {sym} (double)({rval}))")
                    } else if is_signed_int_ty(&lty) || is_signed_int_ty(&rty) {
                        format!("((int64_t)({lval}) {sym} (int64_t)({rval}))")
                    } else {
                        format!("((uint64_t)({lval}) {sym} (uint64_t)({rval}))")
                    };
                    let tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!("uint8_t {tmp} = (uint8_t)({cmp} ? 1u : 0u);"),
                    );
                    (tmp, IrTy::Bool)
                }
            },
            Expr::Call { callee, args, .. } => {
                if callee == "ct_eq" && args.len() == 2 {
                    let (a0, _) = self.lower_expr(&args[0], indent);
                    let (a1, _) = self.lower_expr(&args[1], indent);
                    let tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!(
                            "uint8_t {tmp} = srx_sn_ct_eq((uint64_t)({a0}), (uint64_t)({a1}));"
                        ),
                    );
                    return (tmp, IrTy::Bool);
                }

                let (c_callee, param_tys, ret_ty) =
                    if let Some(ex) = self.mod_ctx.externs.get(callee.as_str()) {
                        (
                            ex.name.clone(),
                            ex.params.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>(),
                            ex.ret_ty.clone(),
                        )
                    } else if let Some(f) = self.mod_ctx.functions.get(callee.as_str()) {
                        (
                            format!("sn_{}", f.name),
                            f.params
                                .iter()
                                .map(|(_, t, _)| t.clone())
                                .collect::<Vec<_>>(),
                            f.ret_ty.clone(),
                        )
                    } else {
                        for a in args {
                            let _ = self.lower_expr(a, indent);
                        }
                        return ("0u".to_owned(), IrTy::U64);
                    };

                let mut lowered_args = Vec::with_capacity(args.len());
                for (i, a) in args.iter().enumerate() {
                    let (aval, aty) = self.lower_expr(a, indent);
                    if let Some(pty) = param_tys.get(i) {
                        lowered_args.push(coerce_value(&aval, &aty, pty, &self.mod_ctx.structs));
                    } else {
                        lowered_args.push(aval);
                    }
                }
                let call_expr = format!("{c_callee}({})", lowered_args.join(", "));
                if matches!(ret_ty, IrTy::Unit) {
                    self.writeln(indent, &format!("{call_expr};"));
                    ("0u".to_owned(), IrTy::Unit)
                } else {
                    let cty = c_type_name(&ret_ty, &self.mod_ctx.structs);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {call_expr};"));
                    (tmp, ret_ty)
                }
            }
            Expr::StructLit { name, fields, .. } => {
                if let Some(s) = self.mod_ctx.structs.get(name.as_str()) {
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("srx_{name}_t {tmp} = {{0}};"));
                    for (fname, fval) in fields {
                        let (vexpr, vty) = self.lower_expr(fval, indent);
                        if let Some(fdesc) = s.fields.iter().find(|f| f.name == *fname) {
                            let coerced =
                                coerce_value(&vexpr, &vty, &fdesc.ty, &self.mod_ctx.structs);
                            self.writeln(indent, &format!("{tmp}.{fname} = {coerced};"));
                        }
                    }
                    (tmp, IrTy::Named(name.clone()))
                } else {
                    for (_, fval) in fields {
                        let _ = self.lower_expr(fval, indent);
                    }
                    ("0u".to_owned(), IrTy::U64)
                }
            }
            Expr::Field { target, name, .. } => {
                let (tval, tty) = self.lower_expr(target, indent);
                let fty = self.resolve_field_ty(&tty, name);
                let is_struct = matches!(&tty, IrTy::Named(sn) if self.mod_ctx.structs.contains_key(sn.as_str()));
                let is_slice = matches!(&tty, IrTy::Str | IrTy::Bytes) && name == "len";
                if is_struct || is_slice {
                    let cty = c_type_name(&fty, &self.mod_ctx.structs);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = ({tval}).{name};"));
                    (tmp, fty)
                } else {
                    ("0u".to_owned(), IrTy::U64)
                }
            }
            Expr::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                let (cval, _) = self.lower_expr(cond, indent);
                let res_ty = self.infer_expr_ty(expr);
                let has_value = !else_body.is_empty() && !matches!(res_ty, IrTy::Unit);
                let res_tmp = if has_value {
                    let tmp = self.fresh_tmp();
                    let cty = c_type_name(&res_ty, &self.mod_ctx.structs);
                    let z = zero_init_expr(&res_ty, &self.mod_ctx.structs);
                    self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                    Some(tmp)
                } else {
                    None
                };

                self.writeln(indent, &format!("if ((uint64_t)({cval}) != 0u) {{"));
                self.scopes.push(BTreeMap::new());
                let then_val = self.lower_block_value(then_body, indent + 1, has_value);
                self.scopes.pop();
                if let (Some(tmp), Some((tv, tty))) = (&res_tmp, then_val) {
                    let coerced = coerce_value(&tv, &tty, &res_ty, &self.mod_ctx.structs);
                    self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                }
                if !else_body.is_empty() {
                    self.writeln(indent, "} else {");
                    self.scopes.push(BTreeMap::new());
                    let else_val = self.lower_block_value(else_body, indent + 1, has_value);
                    self.scopes.pop();
                    if let (Some(tmp), Some((ev, ety))) = (&res_tmp, else_val) {
                        let coerced = coerce_value(&ev, &ety, &res_ty, &self.mod_ctx.structs);
                        self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                    }
                }
                self.writeln(indent, "}");

                if let Some(tmp) = res_tmp {
                    (tmp, res_ty)
                } else {
                    ("0u".to_owned(), IrTy::Unit)
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                let (sval, _) = self.lower_expr(scrutinee, indent);
                let s_tmp = self.fresh_tmp();
                self.writeln(indent, &format!("uint64_t {s_tmp} = (uint64_t)({sval});"));
                let res_ty = self.infer_expr_ty(expr);
                let has_value = !matches!(res_ty, IrTy::Unit);
                let res_tmp = if has_value {
                    let tmp = self.fresh_tmp();
                    let cty = c_type_name(&res_ty, &self.mod_ctx.structs);
                    let z = zero_init_expr(&res_ty, &self.mod_ctx.structs);
                    self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                    Some(tmp)
                } else {
                    None
                };

                self.writeln(indent, &format!("switch ({s_tmp}) {{"));
                let mut seen_cases = BTreeSet::new();
                let mut has_default = false;
                for (pat, arm_expr) in arms {
                    let label = if pat == "_" {
                        if has_default {
                            continue;
                        }
                        has_default = true;
                        "default:".to_owned()
                    } else if let Some(val) = self.resolve_pattern_u64(pat) {
                        if !seen_cases.insert(val) {
                            continue;
                        }
                        format!("case {val}ull:")
                    } else {
                        continue;
                    };
                    self.writeln(indent, &format!("{label} {{"));
                    let (aval, aty) = self.lower_expr(arm_expr, indent + 1);
                    if let Some(tmp) = &res_tmp
                        && !matches!(aty, IrTy::Unit)
                    {
                        let coerced = coerce_value(&aval, &aty, &res_ty, &self.mod_ctx.structs);
                        self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                    }
                    self.writeln(indent + 1, "break;");
                    self.writeln(indent, "}");
                }
                if !has_default {
                    self.writeln(indent, "default: break;");
                }
                self.writeln(indent, "}");

                if let Some(tmp) = res_tmp {
                    (tmp, res_ty)
                } else {
                    ("0u".to_owned(), IrTy::Unit)
                }
            }
            Expr::Loop { body, .. } => {
                let prev_saw = self.loop_saw_break;
                self.loop_depth += 1;
                self.loop_saw_break = false;
                self.writeln(indent, "for (;;) {");
                self.scopes.push(BTreeMap::new());
                let _ = self.lower_block_value(body, indent + 1, false);
                self.scopes.pop();
                if !self.loop_saw_break {
                    self.writeln(indent + 1, "break;");
                }
                self.writeln(indent, "}");
                self.loop_depth -= 1;
                self.loop_saw_break = prev_saw;
                ("0u".to_owned(), IrTy::Unit)
            }
            Expr::Unary { op, expr, .. } => {
                let (val, ty) = self.lower_expr(expr, indent);
                match op {
                    UnOp::Not => {
                        let tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!(
                                "uint8_t {tmp} = (uint8_t)((uint64_t)({val}) == 0u ? 1u : 0u);"
                            ),
                        );
                        (tmp, IrTy::Bool)
                    }
                    UnOp::Neg => {
                        if is_float_ty(&ty) {
                            let cty = ty.c_name();
                            let tmp = self.fresh_tmp();
                            self.writeln(indent, &format!("{cty} {tmp} = ({cty})(-({val}));"));
                            (tmp, ty)
                        } else {
                            let tmp = self.fresh_tmp();
                            let uval = if is_signed_int_ty(&ty) {
                                format!("(uint64_t)(int64_t)({val})")
                            } else {
                                format!("(uint64_t)({val})")
                            };
                            self.writeln(
                                indent,
                                &format!(
                                    "int64_t {tmp} = sn_u64_to_i64(sn_wrap_sub_u64(0u, {uval}));"
                                ),
                            );
                            (tmp, IrTy::I64)
                        }
                    }
                    UnOp::BitNot => {
                        let tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!("uint64_t {tmp} = (uint64_t)(~((uint64_t)({val})));"),
                        );
                        (tmp, IrTy::U64)
                    }
                }
            }
            Expr::Try(inner, _) => self.lower_expr(inner, indent),
            Expr::MethodCall { receiver, args, .. } => {
                let _ = self.lower_expr(receiver, indent);
                for a in args {
                    let _ = self.lower_expr(a, indent);
                }
                ("0u".to_owned(), IrTy::U64)
            }
            Expr::Index { target, index, .. } => {
                let _ = self.lower_expr(target, indent);
                let _ = self.lower_expr(index, indent);
                ("0u".to_owned(), IrTy::U64)
            }
        }
    }

    fn resolve_pattern_u64(&self, pat: &str) -> Option<u64> {
        if pat == "true" {
            return Some(1);
        }
        if pat == "false" {
            return Some(0);
        }
        if let Ok(n) = pat.parse::<u64>() {
            return Some(n);
        }
        self.mod_ctx.variant_tags.get(pat).copied()
    }
}

/// Rejects diagnostic payloads containing any `K-INV-12` secret prefix (`G7`).
pub fn scrub_source_map_for_diagnostics(text: &str) -> Result<(), String> {
    for prefix in SECRET_DIAGNOSTIC_PREFIXES {
        if text.contains(prefix) {
            return Err(format!(
                "K-INV-12 scrub rejected diagnostic containing secret prefix '{prefix}'."
            ));
        }
    }
    Ok(())
}

fn unquote_yaml_val(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        inner.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Parses an emitted `.map.yaml` source map into structured entries (`G7`).
pub fn parse_source_map_yaml(yaml: &str) -> Result<Vec<SourceMapEntry>, String> {
    let mut file = String::new();
    let mut entries = Vec::new();
    let mut current: Option<SourceMapEntry> = None;

    for raw_line in yaml.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("file:")
            && current.is_none()
        {
            file = unquote_yaml_val(rest);
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- fn_path:") {
            if let Some(prev) = current.take() {
                entries.push(prev);
            }
            current = Some(SourceMapEntry {
                file: file.clone(),
                line: 0,
                col: 0,
                fn_path: unquote_yaml_val(rest),
                c_symbol: String::new(),
                c_start_line: 0,
                c_end_line: 0,
                body_hash: String::new(),
                frame_bytes: 0,
            });
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        if let Some(rest) = trimmed.strip_prefix("c_symbol:") {
            entry.c_symbol = unquote_yaml_val(rest);
        } else if let Some(rest) = trimmed.strip_prefix("line:") {
            entry.line = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Invalid source map line '{rest}': {e}"))?;
        } else if let Some(rest) = trimmed.strip_prefix("col:") {
            entry.col = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Invalid source map col '{rest}': {e}"))?;
        } else if let Some(rest) = trimmed.strip_prefix("c_start_line:") {
            entry.c_start_line = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Invalid source map c_start_line '{rest}': {e}"))?;
        } else if let Some(rest) = trimmed.strip_prefix("c_end_line:") {
            entry.c_end_line = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Invalid source map c_end_line '{rest}': {e}"))?;
        } else if let Some(rest) = trimmed.strip_prefix("body_hash:") {
            entry.body_hash = unquote_yaml_val(rest);
        } else if let Some(rest) = trimmed.strip_prefix("frame_bytes:") {
            entry.frame_bytes = rest
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("Invalid source map frame_bytes '{rest}': {e}"))?;
        }
    }
    if let Some(last) = current.take() {
        entries.push(last);
    }
    Ok(entries)
}

/// Resolves a C symbol (`sn_<name>`, `_sn_<name>`, or `<name>`) back to its `.sn` source entry.
pub fn lookup_trap_by_c_symbol(yaml: &str, c_symbol: &str) -> Result<SourceMapEntry, String> {
    let entries = parse_source_map_yaml(yaml)?;
    let normalized = c_symbol.strip_prefix('_').unwrap_or(c_symbol);
    entries
        .into_iter()
        .find(|entry| entry.c_symbol == normalized || entry.fn_path == normalized)
        .ok_or_else(|| format!("Source map has no entry for symbol '{c_symbol}'."))
}

/// Resolves a 1-based line inside emitted `<crate>.c` back to its `.sn` source entry.
pub fn lookup_trap_by_c_line(yaml: &str, c_line: u32) -> Result<SourceMapEntry, String> {
    let entries = parse_source_map_yaml(yaml)?;
    entries
        .into_iter()
        .find(|entry| entry.c_start_line <= c_line && c_line <= entry.c_end_line)
        .ok_or_else(|| format!("Source map has no entry covering C line {c_line}."))
}

/// Formats a `K-INV-12`-checked trap report for `.srxcap` and `srx doctor` (`G7`).
pub fn format_trap_report(entry: &SourceMapEntry) -> Result<String, String> {
    let report = format!(
        "file={} line={} col={} fn_path={} body_hash={}",
        entry.file, entry.line, entry.col, entry.fn_path, entry.body_hash
    );
    scrub_source_map_for_diagnostics(&report)?;
    Ok(report)
}

/// Writes ephemeral `.c`/`.map.yaml` to `out_dir` and tracked `<crate>.h` to `abi_dir`.
pub fn write_artifacts(
    artifacts: &C11Artifacts,
    out_dir: &Path,
    abi_dir: &Path,
    crate_name: &str,
) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("Failed creating out_dir '{}': {e}", out_dir.display()))?;
    fs::create_dir_all(abi_dir)
        .map_err(|e| format!("Failed creating abi_dir '{}': {e}", abi_dir.display()))?;
    let c_path = out_dir.join(format!("{crate_name}.c"));
    let map_path = out_dir.join(format!("{crate_name}.map.yaml"));
    let h_path = abi_dir.join(format!("{crate_name}.h"));
    fs::write(&c_path, &artifacts.c_source)
        .map_err(|e| format!("Failed writing '{}': {e}", c_path.display()))?;
    fs::write(&map_path, &artifacts.source_map_yaml)
        .map_err(|e| format!("Failed writing '{}': {e}", map_path.display()))?;
    fs::write(&h_path, &artifacts.header_source)
        .map_err(|e| format!("Failed writing '{}': {e}", h_path.display()))?;
    Ok(())
}
