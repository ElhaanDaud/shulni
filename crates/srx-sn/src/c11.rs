//! Strict ISO C11 backend (`sn-emit-core`) and `ModuleSeam` header emitter (`specs/sn.md` §4).

use crate::frontend::{BinOp, Diagnostic, Expr, FixKind, Span, Stmt, UnOp};
use crate::ir::{
    ConstIr, ContractIr, ContractKind, EnumIr, ExternIr, FnIr, IrTy, ModuleIr, StructIr,
};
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
    pub dwarf_sections: Option<crate::dwarf::DwarfSections>,
}

/// Module-level lookup tables shared during C11 emission.
struct ModuleCtx<'a> {
    structs: BTreeMap<&'a str, &'a StructIr>,
    tagged_enums: BTreeMap<&'a str, &'a EnumIr>,
    type_layouts: BTreeMap<String, (usize, usize)>,
    externs: BTreeMap<&'a str, &'a ExternIr>,
    functions: BTreeMap<&'a str, &'a FnIr>,
    consts: BTreeMap<&'a str, &'a ConstIr>,
    variant_tags: BTreeMap<&'a str, u64>,
    tagged_variants: BTreeMap<&'a str, (&'a EnumIr, usize)>,
}

type ContractCSpan = (usize, usize, u32, u32);

struct FnSpan<'a> {
    func: &'a FnIr,
    c_symbol: String,
    c_start_line: u32,
    c_end_line: u32,
    contract_c_spans: Vec<ContractCSpan>,
}

/// Per-function C11 lowering state.
struct FnLowerCtx<'a, 'b> {
    mod_ctx: &'a ModuleCtx<'b>,
    out: String,
    body_typedefs: &'a mut String,
    emitted_types: &'a mut BTreeSet<String>,
    scopes: Vec<BTreeMap<String, (String, IrTy)>>,
    yield_slots: BTreeMap<(usize, usize, String), (String, IrTy)>,
    next_tmp: u32,
    next_local: u32,
    loop_depth: u32,
    loop_saw_break: bool,
    const_depth: u32,
    ret_ty: IrTy,
    file_path: &'b str,
    fn_name: &'b str,
    contract_mode: ContractMode,
    ensures: Vec<&'b ContractIr>,
    contract_c_spans: Vec<ContractCSpan>,
    errors: Vec<Diagnostic>,
}

/// Controls whether `requires`/`ensures` predicates emit runtime traps in C11.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContractMode {
    #[default]
    Erase,
    Trap,
}

/// Options for [`emit_c11_with_options`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct C11Options {
    pub contract_mode: ContractMode,
    pub target_profile: crate::ir::TargetProfile,
    pub emit_line_directives: bool,
    pub emit_dwarf: bool,
}

fn shift_bit_width(ty: &IrTy) -> u64 {
    match ty {
        IrTy::U8 | IrTy::I8 => 8,
        IrTy::U16 | IrTy::I16 => 16,
        IrTy::U32 | IrTy::I32 => 32,
        _ => 64,
    }
}

/// ISO C11 §5.2.4.1 minimum translation limit for `switch` cases per statement.
const C11_MAX_SWITCH_CASES: usize = 1023;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum YieldFinish {
    ReturnTail,
    Jump(usize),
}

/// Secondary `G17.3` crypto-exclusion token scan (`subtle`, `zeroize`, `HostOsSlab`, `McuStaticVault`).
const FORBIDDEN_C11_CRYPTO_TOKENS: &[&str] = &["subtle", "zeroize", "HostOsSlab", "McuStaticVault"];

fn scan_name_for_crypto_token(name: &str) -> Option<&'static str> {
    FORBIDDEN_C11_CRYPTO_TOKENS
        .iter()
        .copied()
        .find(|tok| name.contains(tok))
}

fn scan_expr_for_crypto_token(expr: &Expr) -> Option<&'static str> {
    match expr {
        Expr::Int(_, _) | Expr::Bool(_, _) | Expr::Str(_, _) => None,
        Expr::Ident(n, _) => scan_name_for_crypto_token(n),
        Expr::Call { callee, args, .. } => scan_name_for_crypto_token(callee)
            .or_else(|| args.iter().find_map(scan_expr_for_crypto_token)),
        Expr::MethodCall {
            receiver,
            method,
            args,
            ..
        } => scan_expr_for_crypto_token(receiver)
            .or_else(|| scan_name_for_crypto_token(method))
            .or_else(|| args.iter().find_map(scan_expr_for_crypto_token)),
        Expr::Field { target, name, .. } => {
            scan_expr_for_crypto_token(target).or_else(|| scan_name_for_crypto_token(name))
        }
        Expr::Index { target, index, .. } => {
            scan_expr_for_crypto_token(target).or_else(|| scan_expr_for_crypto_token(index))
        }
        Expr::ArrayLit(elems, _) => elems.iter().find_map(scan_expr_for_crypto_token),
        Expr::ArrayRepeat { value, .. } => scan_expr_for_crypto_token(value),
        Expr::StructLit { name, fields, .. } => scan_name_for_crypto_token(name).or_else(|| {
            fields
                .iter()
                .find_map(|(_, v)| scan_expr_for_crypto_token(v))
        }),
        Expr::Bin { lhs, rhs, .. } => {
            scan_expr_for_crypto_token(lhs).or_else(|| scan_expr_for_crypto_token(rhs))
        }
        Expr::Unary { expr, .. } | Expr::Borrow { target: expr, .. } | Expr::Try(expr, _) => {
            scan_expr_for_crypto_token(expr)
        }
        Expr::If {
            cond,
            then_body,
            else_body,
            ..
        } => scan_expr_for_crypto_token(cond)
            .or_else(|| scan_stmts_for_crypto_token(then_body))
            .or_else(|| scan_stmts_for_crypto_token(else_body)),
        Expr::Loop { body, .. } => scan_stmts_for_crypto_token(body),
        Expr::Match {
            scrutinee, arms, ..
        } => scan_expr_for_crypto_token(scrutinee).or_else(|| {
            arms.iter().find_map(|a| {
                scan_name_for_crypto_token(&a.pat).or_else(|| scan_expr_for_crypto_token(&a.expr))
            })
        }),
    }
}

fn scan_stmts_for_crypto_token(stmts: &[Stmt]) -> Option<&'static str> {
    for st in stmts {
        let hit = match st {
            Stmt::Let { name, value, .. } => {
                scan_name_for_crypto_token(name).or_else(|| scan_expr_for_crypto_token(value))
            }
            Stmt::Assign { name, value, .. } => {
                scan_name_for_crypto_token(name).or_else(|| scan_expr_for_crypto_token(value))
            }
            Stmt::IndexAssign {
                name, index, value, ..
            } => scan_name_for_crypto_token(name)
                .or_else(|| scan_expr_for_crypto_token(index))
                .or_else(|| scan_expr_for_crypto_token(value)),
            Stmt::While { cond, body, .. } => {
                scan_expr_for_crypto_token(cond).or_else(|| scan_stmts_for_crypto_token(body))
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                ..
            } => scan_name_for_crypto_token(var)
                .or_else(|| scan_expr_for_crypto_token(start))
                .or_else(|| scan_expr_for_crypto_token(end))
                .or_else(|| scan_stmts_for_crypto_token(body)),
            Stmt::Return { value, .. } => value.as_ref().and_then(scan_expr_for_crypto_token),
            Stmt::Break(_) | Stmt::Continue(_) => None,
            Stmt::Expr(e) => scan_expr_for_crypto_token(e),
        };
        if hit.is_some() {
            return hit;
        }
    }
    None
}

/// Emits strict ISO C11 source, tracked `<crate>.h` header, and YAML source map.
pub fn emit_c11(module: &ModuleIr, crate_name: &str) -> Result<C11Artifacts, Vec<Diagnostic>> {
    emit_c11_with_options(module, crate_name, C11Options::default())
}

/// Emits strict ISO C11 artifacts with explicit contract and target profile options.
pub fn emit_c11_with_options(
    module: &ModuleIr,
    crate_name: &str,
    options: C11Options,
) -> Result<C11Artifacts, Vec<Diagnostic>> {
    let mut errs = Vec::new();
    if options.contract_mode == ContractMode::Trap && options.target_profile.is_mcu() {
        errs.push(Diagnostic {
            code: "C11_CONTRACT_TRAP_MCU".to_owned(),
            file: module.module_path.clone(),
            span: Span::single(1, 1),
            fn_name: String::new(),
            message:
                "Host-only --contracts=trap is forbidden on RP2350 McuStaticVault profile (G5)."
                    .to_owned(),
            fix_kind: FixKind::CapabilityChange,
            delta: String::new(),
        });
        return Err(errs);
    }
    for ex in &module.externs {
        if let Some(tok) = scan_name_for_crypto_token(&ex.name) {
            errs.push(Diagnostic {
                code: "C11_NO_CRYPTO".to_owned(),
                file: module.module_path.clone(),
                span: Span::single(1, 1),
                fn_name: ex.name.clone(),
                message: format!(
                    "Extern symbol '{}' matches forbidden Backend Tier 1 crypto token '{tok}' (G9, G17.3).",
                    ex.name
                ),
                fix_kind: FixKind::PqcUnsafe,
                delta: String::new(),
            });
        }
    }
    for f in &module.functions {
        if f.attrs.is_crypto_leaf {
            errs.push(Diagnostic {
                code: "C11_NO_CRYPTO".to_owned(),
                file: module.module_path.clone(),
                span: f.span,
                fn_name: f.name.clone(),
                message: format!(
                    "Function '{}' is marked @crypto_leaf and cannot be compiled by Backend Tier 1 ISO C11 (G9, G17.3).",
                    f.name
                ),
                fix_kind: FixKind::PqcUnsafe,
                delta: String::new(),
            });
        }
        let body_tok = scan_name_for_crypto_token(&f.name)
            .or_else(|| {
                f.params
                    .iter()
                    .find_map(|(n, _, _)| scan_name_for_crypto_token(n))
            })
            .or_else(|| scan_stmts_for_crypto_token(&f.body))
            .or_else(|| {
                f.contracts
                    .iter()
                    .find_map(|c| scan_expr_for_crypto_token(&c.expr))
            });
        if let Some(tok) = body_tok {
            errs.push(Diagnostic {
                code: "C11_NO_CRYPTO".to_owned(),
                file: module.module_path.clone(),
                span: f.span,
                fn_name: f.name.clone(),
                message: format!(
                    "Function '{}' references forbidden Backend Tier 1 crypto token '{tok}' (G9, G17.3).",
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

    let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut structs = BTreeMap::new();
    for s in &module.structs {
        structs.insert(s.name.as_str(), s);
        type_layouts.insert(s.name.clone(), (s.size, s.align));
    }
    let mut tagged_enums = BTreeMap::new();
    let mut variant_tags = BTreeMap::new();
    let mut tagged_variants = BTreeMap::new();
    for en in &module.enums {
        type_layouts.insert(en.name.clone(), (en.size, en.align));
        if en.has_payloads {
            tagged_enums.insert(en.name.as_str(), en);
        }
        for (i, v) in en.variants.iter().enumerate() {
            variant_tags
                .entry(v.name.as_str())
                .or_insert_with(|| u64::try_from(i).unwrap_or(0));
            if en.has_payloads {
                tagged_variants.entry(v.name.as_str()).or_insert((en, i));
            }
        }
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
    let mod_ctx = ModuleCtx {
        structs,
        tagged_enums,
        type_layouts,
        externs,
        functions,
        consts,
        variant_tags,
        tagged_variants,
    };

    let guard = format!("SRX_ABI_{}_H", sanitize_upper(crate_name));
    let mut emitted_types = BTreeSet::new();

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
        if en.is_pub && !en.has_payloads {
            emit_enum_def(en, &mut header);
            emitted_types.insert(format!("srx_{}", en.name));
        }
    }
    for s in &module.structs {
        for field in &s.fields {
            ensure_composite_typedef(&field.ty, &mod_ctx, &mut emitted_types, &mut header);
        }
        emit_struct_header(s, &mod_ctx, &mut header);
        emitted_types.insert(format!("srx_{}_t", s.name));
    }
    for en in &module.enums {
        if en.is_pub && en.has_payloads {
            for v in &en.variants {
                if let Some(pty) = &v.payload {
                    ensure_composite_typedef(pty, &mod_ctx, &mut emitted_types, &mut header);
                }
            }
            emit_tagged_enum_def(en, &mod_ctx, &mut header);
            emitted_types.insert(format!("srx_{}_t", en.name));
        }
    }
    for f in &module.functions {
        if f.is_pub {
            for (_, ty, _) in &f.params {
                ensure_composite_typedef(ty, &mod_ctx, &mut emitted_types, &mut header);
            }
            ensure_composite_typedef(&f.ret_ty, &mod_ctx, &mut emitted_types, &mut header);
            emit_fn_proto(f, &mod_ctx, &mut header);
            let _ = writeln!(header, ";");
        }
    }
    let _ = writeln!(header);
    let _ = writeln!(header, "#endif /* {guard} */");

    let mut c_src = String::new();
    let _ = writeln!(
        c_src,
        "/* Generated by srx-sn Backend Tier 1 (strict ISO C11). Do not edit. */"
    );
    let _ = writeln!(c_src, "#include \"{crate_name}.h\"");
    let _ = writeln!(c_src);

    if !module.functions.is_empty() {
        let _ = writeln!(
            c_src,
            "#if defined(__STDC_HOSTED__) && (__STDC_HOSTED__ == 1)"
        );
        let _ = writeln!(c_src, "#include <stdlib.h>");
        let _ = writeln!(c_src, "#include <string.h>");
        let _ = writeln!(c_src, "static void sn_trap(void) {{ abort(); }}");
        let _ = writeln!(
            c_src,
            "static void sn_memcpy(void *dst, const void *src, size_t n) {{ (void)memcpy(dst, src, n); }}"
        );
        let _ = writeln!(c_src, "#else");
        let _ = writeln!(c_src, "static void sn_trap(void) {{");
        let _ = writeln!(c_src, "    volatile uint8_t sn_spin = 1u;");
        let _ = writeln!(c_src, "    while (sn_spin != 0u) {{}}");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(
            c_src,
            "static void sn_memcpy(void *dst, const void *src, size_t n) {{"
        );
        let _ = writeln!(c_src, "    uint8_t *d = (uint8_t *)dst;");
        let _ = writeln!(c_src, "    const uint8_t *s = (const uint8_t *)src;");
        let _ = writeln!(c_src, "    size_t i = 0u;");
        let _ = writeln!(c_src, "    while (i < n) {{ d[i] = s[i]; i += 1u; }}");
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
        let _ = writeln!(c_src, "    sn_memcpy(&s, &u, sizeof(s));");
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
            "static uint64_t sn_shl_u64(uint64_t a, uint64_t b, uint32_t width) {{"
        );
        let _ = writeln!(
            c_src,
            "    if (b >= (uint64_t)width) {{ sn_trap(); return 0u; }}"
        );
        let _ = writeln!(c_src, "    return (uint64_t)(a << (unsigned)b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_shr_u64(uint64_t a, uint64_t b, uint32_t width) {{"
        );
        let _ = writeln!(
            c_src,
            "    if (b >= (uint64_t)width) {{ sn_trap(); return 0u; }}"
        );
        let _ = writeln!(c_src, "    return (uint64_t)(a >> (unsigned)b);");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
        let _ = writeln!(
            c_src,
            "static uint64_t sn_pun_u64(const void *src, size_t n) {{"
        );
        let _ = writeln!(c_src, "    uint64_t out = 0u;");
        let _ = writeln!(c_src, "    if (n <= sizeof(out)) {{");
        let _ = writeln!(c_src, "        sn_memcpy(&out, src, n);");
        let _ = writeln!(c_src, "    }}");
        let _ = writeln!(c_src, "    return out;");
        let _ = writeln!(c_src, "}}");
        let _ = writeln!(c_src);
    }

    for en in &module.enums {
        if !en.is_pub && !en.has_payloads {
            emit_enum_def(en, &mut c_src);
            emitted_types.insert(format!("srx_{}", en.name));
        }
    }

    let mut c_typedefs = String::new();
    for en in &module.enums {
        if !en.is_pub && en.has_payloads {
            for v in &en.variants {
                if let Some(pty) = &v.payload {
                    ensure_composite_typedef(pty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
                }
            }
            emit_tagged_enum_def(en, &mod_ctx, &mut c_typedefs);
            emitted_types.insert(format!("srx_{}_t", en.name));
        }
    }
    for ex in &module.externs {
        for (_, ty) in &ex.params {
            ensure_composite_typedef(ty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
        }
        ensure_composite_typedef(&ex.ret_ty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
    }
    for c in &module.consts {
        ensure_composite_typedef(&c.ty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
    }
    for f in &module.functions {
        if !f.is_pub {
            for (_, ty, _) in &f.params {
                ensure_composite_typedef(ty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
            }
            ensure_composite_typedef(&f.ret_ty, &mod_ctx, &mut emitted_types, &mut c_typedefs);
        }
    }

    let mut proto_and_impls = String::new();
    let mut emitted_extern = false;
    for ex in &module.externs {
        emit_extern_proto(ex, &mod_ctx, &mut proto_and_impls);
        emitted_extern = true;
    }
    if module
        .functions
        .iter()
        .any(|f| f.body_callees.iter().any(|c| c == "ct_eq"))
    {
        let _ = writeln!(
            proto_and_impls,
            "extern uint8_t srx_sn_ct_eq(uint64_t a, uint64_t b);"
        );
        emitted_extern = true;
    }
    if emitted_extern {
        let _ = writeln!(proto_and_impls);
    }

    let mut emitted_fwd = false;
    for f in &module.functions {
        if !f.is_pub {
            let _ = write!(proto_and_impls, "static ");
            emit_fn_proto(f, &mod_ctx, &mut proto_and_impls);
            let _ = writeln!(proto_and_impls, ";");
            emitted_fwd = true;
        }
    }
    if emitted_fwd {
        let _ = writeln!(proto_and_impls);
    }

    let mut fn_spans: Vec<FnSpan<'_>> = Vec::with_capacity(module.functions.len());
    for f in &module.functions {
        let c_start_line = u32::try_from(proto_and_impls.lines().count())
            .unwrap_or(0)
            .saturating_add(1);
        if options.emit_line_directives {
            let escaped_path = module
                .module_path
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            let _ = writeln!(
                proto_and_impls,
                "#line {} \"{escaped_path}\"",
                f.span.line.max(1)
            );
        }
        let contract_c_spans = emit_fn_impl(
            f,
            &mod_ctx,
            &module.module_path,
            options.contract_mode,
            &mut c_typedefs,
            &mut emitted_types,
            &mut proto_and_impls,
            &mut errs,
        );
        let c_end_line = u32::try_from(proto_and_impls.lines().count()).unwrap_or(c_start_line);
        fn_spans.push(FnSpan {
            func: f,
            c_symbol: format!("sn_{}", f.name),
            c_start_line,
            c_end_line,
            contract_c_spans,
        });
    }

    if !errs.is_empty() {
        return Err(errs);
    }

    let prefix_lines =
        u32::try_from(c_src.lines().count() + c_typedefs.lines().count()).unwrap_or(0);
    c_src.push_str(&c_typedefs);
    c_src.push_str(&proto_and_impls);

    let mut map = String::new();
    let _ = writeln!(map, "schema_version: 1");
    let _ = writeln!(map, "target: \"c11\"");
    let _ = writeln!(map, "file: \"{}\"", module.module_path);
    let _ = writeln!(map, "source_hash: \"{}\"", module.source_hash);
    let _ = writeln!(map, "entries:");
    let mut dwarf_fns = Vec::new();
    for span in fn_spans {
        let f = span.func;
        let c_symbol = span.c_symbol;
        let c_start_line = prefix_lines.saturating_add(span.c_start_line);
        let c_end_line = prefix_lines.saturating_add(span.c_end_line);
        if options.emit_dwarf {
            dwarf_fns.push(crate::dwarf::DwarfFnEntry {
                name: c_symbol.clone(),
                line: u32::try_from(f.span.line).unwrap_or(1),
                col: u32::try_from(f.span.col).unwrap_or(1),
                code_offset: c_start_line,
                code_len: c_end_line.saturating_sub(c_start_line).max(1),
                frame_bytes: u32::try_from(f.frame_layout.frame_bytes).unwrap_or(0),
                body_hash: f.body_hash.clone(),
            });
        }
        let _ = writeln!(map, "  - fn_path: \"{}\"", f.name);
        let _ = writeln!(map, "    c_symbol: \"{c_symbol}\"");
        let _ = writeln!(map, "    line: {}", f.span.line);
        let _ = writeln!(map, "    col: {}", f.span.col);
        let _ = writeln!(map, "    c_start_line: {c_start_line}");
        let _ = writeln!(map, "    c_end_line: {c_end_line}");
        let _ = writeln!(map, "    body_hash: \"{}\"", f.body_hash);
        let _ = writeln!(map, "    frame_bytes: {}", f.frame_layout.frame_bytes);
        for (sn_line, sn_col, c_rel_start, c_rel_end) in span.contract_c_spans {
            let cs = prefix_lines.saturating_add(c_rel_start);
            let ce = prefix_lines.saturating_add(c_rel_end);
            let _ = writeln!(map, "  - fn_path: \"{}\"", f.name);
            let _ = writeln!(map, "    c_symbol: \"{c_symbol}\"");
            let _ = writeln!(map, "    line: {sn_line}");
            let _ = writeln!(map, "    col: {sn_col}");
            let _ = writeln!(map, "    c_start_line: {cs}");
            let _ = writeln!(map, "    c_end_line: {ce}");
            let _ = writeln!(map, "    body_hash: \"{}\"", f.body_hash);
            let _ = writeln!(map, "    frame_bytes: {}", f.frame_layout.frame_bytes);
        }
    }

    let dwarf_sections = if options.emit_dwarf {
        Some(crate::dwarf::emit_dwarf_v5(&crate::dwarf::DwarfUnit {
            producer: format!("srx-sn {}", env!("CARGO_PKG_VERSION")),
            file_path: module.module_path.clone(),
            comp_dir: ".".to_owned(),
            address_size: 4,
            functions: dwarf_fns,
        }))
    } else {
        None
    };

    Ok(C11Artifacts {
        c_source: c_src,
        header_source: header,
        source_map_yaml: map,
        dwarf_sections,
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

fn c_type_name(ty: &IrTy, mod_ctx: &ModuleCtx<'_>) -> String {
    match ty {
        IrTy::Named(n)
            if mod_ctx.structs.contains_key(n.as_str())
                || mod_ctx.tagged_enums.contains_key(n.as_str()) =>
        {
            format!("srx_{n}_t")
        }
        IrTy::Handle(_) => "uint64_t".to_owned(),
        IrTy::Ref {
            is_mut: true,
            inner,
        } => format!("{} *", c_type_name(inner, mod_ctx)),
        IrTy::Ref {
            is_mut: false,
            inner,
        } => format!("const {} *", c_type_name(inner, mod_ctx)),
        IrTy::Option(inner) => format!("srx_opt_{}_t", inner.mangle()),
        IrTy::Result(ok, err) => format!("srx_res_{}_{}_t", ok.mangle(), err.mangle()),
        IrTy::Array(inner, len) => format!("srx_arr_{}_{len}_t", inner.mangle()),
        other => other.c_name().to_owned(),
    }
}

fn is_scalar_ty(ty: &IrTy, mod_ctx: &ModuleCtx<'_>) -> bool {
    match ty {
        IrTy::Unit
        | IrTy::Str
        | IrTy::Bytes
        | IrTy::Ref { .. }
        | IrTy::Option(_)
        | IrTy::Result(_, _)
        | IrTy::Array(_, _) => false,
        IrTy::Named(n) => {
            !mod_ctx.structs.contains_key(n.as_str())
                && !mod_ctx.tagged_enums.contains_key(n.as_str())
        }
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
        | IrTy::SecretHandle
        | IrTy::LockGuard
        | IrTy::Handle(_) => true,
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

fn zero_init_expr(ty: &IrTy, mod_ctx: &ModuleCtx<'_>) -> String {
    match ty {
        IrTy::F32 => "0.0f".to_owned(),
        IrTy::F64 => "0.0".to_owned(),
        IrTy::Str | IrTy::Bytes | IrTy::Option(_) | IrTy::Result(_, _) | IrTy::Array(_, _) => {
            "{0}".to_owned()
        }
        IrTy::Named(n)
            if mod_ctx.structs.contains_key(n.as_str())
                || mod_ctx.tagged_enums.contains_key(n.as_str()) =>
        {
            "{0}".to_owned()
        }
        _ => "0u".to_owned(),
    }
}

fn coerce_value(expr: &str, from: &IrTy, to: &IrTy, mod_ctx: &ModuleCtx<'_>) -> String {
    if from == to || matches!(to, IrTy::Unit) {
        return expr.to_owned();
    }
    if is_scalar_ty(from, mod_ctx) && is_scalar_ty(to, mod_ctx) {
        if matches!(to, IrTy::Bool) {
            return format!("(uint8_t)(({expr}) != 0 ? 1u : 0u)");
        }
        let cty = c_type_name(to, mod_ctx);
        if is_signed_int_ty(to) && !is_signed_int_ty(from) && !is_float_ty(from) {
            return format!("({cty})sn_u64_to_i64((uint64_t)({expr}))");
        }
        return format!("({cty})({expr})");
    }
    expr.to_owned()
}

fn ensure_composite_typedef(
    ty: &IrTy,
    mod_ctx: &ModuleCtx<'_>,
    emitted: &mut BTreeSet<String>,
    out: &mut String,
) {
    match ty {
        IrTy::Ref { inner, .. } | IrTy::Handle(inner) => {
            ensure_composite_typedef(inner, mod_ctx, emitted, out);
        }
        IrTy::Array(inner, len) => {
            ensure_composite_typedef(inner, mod_ctx, emitted, out);
            let cname = c_type_name(ty, mod_ctx);
            if !emitted.insert(cname.clone()) {
                return;
            }
            let stem = cname.trim_end_matches("_t");
            let (size, _) = ty.layout_of(&mod_ctx.type_layouts);
            let _ = writeln!(out, "typedef struct {stem} {{");
            if *len == 0 || matches!(inner.as_ref(), IrTy::Unit) {
                let _ = writeln!(out, "    uint8_t sn_pad;");
            } else {
                let inner_c = c_type_name(inner, mod_ctx);
                let _ = writeln!(out, "    {inner_c} data[{len}u];");
            }
            let _ = writeln!(out, "}} {cname};");
            let _ = writeln!(
                out,
                "_Static_assert(sizeof({cname}) == {size}u, \"{cname} size\");"
            );
            let _ = writeln!(out);
        }
        IrTy::Option(inner) => {
            ensure_composite_typedef(inner, mod_ctx, emitted, out);
            let cname = c_type_name(ty, mod_ctx);
            if !emitted.insert(cname.clone()) {
                return;
            }
            let stem = cname.trim_end_matches("_t");
            let (size, _) = ty.layout_of(&mod_ctx.type_layouts);
            let _ = writeln!(out, "typedef struct {stem} {{");
            let _ = writeln!(out, "    uint8_t is_some;");
            if !matches!(inner.as_ref(), IrTy::Unit) {
                let inner_c = c_type_name(inner, mod_ctx);
                let _ = writeln!(out, "    {inner_c} value;");
            }
            let _ = writeln!(out, "}} {cname};");
            let _ = writeln!(
                out,
                "_Static_assert(sizeof({cname}) == {size}u, \"{cname} size\");"
            );
            let _ = writeln!(out);
        }
        IrTy::Result(ok, err) => {
            ensure_composite_typedef(ok, mod_ctx, emitted, out);
            ensure_composite_typedef(err, mod_ctx, emitted, out);
            let cname = c_type_name(ty, mod_ctx);
            if !emitted.insert(cname.clone()) {
                return;
            }
            let stem = cname.trim_end_matches("_t");
            let (size, _) = ty.layout_of(&mod_ctx.type_layouts);
            let has_ok = !matches!(ok.as_ref(), IrTy::Unit);
            let has_err = !matches!(err.as_ref(), IrTy::Unit);
            let _ = writeln!(out, "typedef struct {stem} {{");
            let _ = writeln!(out, "    uint8_t is_ok;");
            if has_ok || has_err {
                let _ = writeln!(out, "    union {{");
                if has_ok {
                    let ok_c = c_type_name(ok, mod_ctx);
                    let _ = writeln!(out, "        {ok_c} ok;");
                }
                if has_err {
                    let err_c = c_type_name(err, mod_ctx);
                    let _ = writeln!(out, "        {err_c} err;");
                }
                let _ = writeln!(out, "    }} data;");
            }
            let _ = writeln!(out, "}} {cname};");
            let _ = writeln!(
                out,
                "_Static_assert(sizeof({cname}) == {size}u, \"{cname} size\");"
            );
            let _ = writeln!(out);
        }
        _ => {}
    }
}

fn emit_enum_def(en: &EnumIr, out: &mut String) {
    let prefix = sanitize_upper(&en.name);
    let _ = writeln!(out, "enum srx_{} {{", en.name);
    if en.variants.is_empty() {
        let _ = writeln!(out, "    SRX_{prefix}_NONE = 0u");
    } else {
        for (i, v) in en.variants.iter().enumerate() {
            let v_up = sanitize_upper(&v.name);
            let comma = if i + 1 < en.variants.len() { "," } else { "" };
            let _ = writeln!(out, "    SRX_{prefix}_{v_up} = {i}u{comma}");
        }
    }
    let _ = writeln!(out, "}};");
    let _ = writeln!(out);
}

fn emit_tagged_enum_def(en: &EnumIr, mod_ctx: &ModuleCtx<'_>, out: &mut String) {
    let prefix = sanitize_upper(&en.name);
    let _ = writeln!(out, "enum srx_{}_tag {{", en.name);
    for (i, v) in en.variants.iter().enumerate() {
        let v_up = sanitize_upper(&v.name);
        let comma = if i + 1 < en.variants.len() { "," } else { "" };
        let _ = writeln!(out, "    SRX_{prefix}_{v_up} = {i}u{comma}");
    }
    let _ = writeln!(out, "}};");
    let _ = writeln!(out, "typedef struct srx_{} {{", en.name);
    let _ = writeln!(out, "    uint32_t tag;");
    let payload_variants: Vec<_> = en
        .variants
        .iter()
        .filter_map(|v| {
            v.payload
                .as_ref()
                .filter(|p| !matches!(p, IrTy::Unit))
                .map(|p| (&v.name, p))
        })
        .collect();
    if !payload_variants.is_empty() {
        let _ = writeln!(out, "    union {{");
        for (vname, pty) in payload_variants {
            let _ = writeln!(out, "        {} {vname};", c_type_name(pty, mod_ctx));
        }
        let _ = writeln!(out, "    }} data;");
    }
    let _ = writeln!(out, "}} srx_{}_t;", en.name);
    let _ = writeln!(
        out,
        "_Static_assert(sizeof(srx_{}_t) == {}u, \"srx_{}_t size\");",
        en.name, en.size, en.name
    );
    if en
        .variants
        .iter()
        .any(|v| v.payload.as_ref().is_some_and(|p| !matches!(p, IrTy::Unit)))
    {
        let _ = writeln!(
            out,
            "_Static_assert(offsetof(srx_{}_t, data) == {}u, \"srx_{}_t.data\");",
            en.name, en.data_offset, en.name
        );
    }
    let _ = writeln!(out);
}

fn emit_struct_header(s: &StructIr, mod_ctx: &ModuleCtx<'_>, out: &mut String) {
    let _ = writeln!(out, "typedef struct srx_{} {{", s.name);
    for field in &s.fields {
        let _ = writeln!(
            out,
            "    {} {};",
            c_type_name(&field.ty, mod_ctx),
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

fn emit_extern_proto(ex: &ExternIr, mod_ctx: &ModuleCtx<'_>, out: &mut String) {
    let ret = c_type_name(&ex.ret_ty, mod_ctx);
    let _ = write!(out, "extern {ret} {}(", ex.name);
    if ex.params.is_empty() {
        let _ = write!(out, "void");
    } else {
        for (i, (name, ty)) in ex.params.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{} sn_v_{name}", c_type_name(ty, mod_ctx));
        }
    }
    let _ = writeln!(out, ");");
}

fn emit_fn_proto(f: &FnIr, mod_ctx: &ModuleCtx<'_>, out: &mut String) {
    let ret = c_type_name(&f.ret_ty, mod_ctx);
    let _ = write!(out, "{ret} sn_{}(", f.name);
    if f.params.is_empty() {
        let _ = write!(out, "void");
    } else {
        for (i, (name, ty, _)) in f.params.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{} sn_v_{name}", c_type_name(ty, mod_ctx));
        }
    }
    let _ = write!(out, ")");
}

#[allow(clippy::too_many_arguments)]
fn emit_fn_impl(
    f: &FnIr,
    mod_ctx: &ModuleCtx<'_>,
    file_path: &str,
    contract_mode: ContractMode,
    body_typedefs: &mut String,
    emitted_types: &mut BTreeSet<String>,
    out: &mut String,
    errs: &mut Vec<Diagnostic>,
) -> Vec<(usize, usize, u32, u32)> {
    let mut yield_slots: BTreeMap<(usize, usize, String), (String, IrTy)> = BTreeMap::new();
    let mut param_slots: BTreeMap<String, (String, IrTy)> = BTreeMap::new();
    if f.has_yield {
        for slot in &f.frame_layout.live_slots {
            ensure_composite_typedef(&slot.ty, mod_ctx, emitted_types, body_typedefs);
            let field_expr = format!("sn_frame.{}", slot.field_name);
            if let Some(span) = slot.let_span {
                yield_slots.insert(
                    (span.line, span.col, slot.source_name.clone()),
                    (field_expr, slot.ty.clone()),
                );
            } else {
                param_slots.insert(slot.source_name.clone(), (field_expr, slot.ty.clone()));
            }
        }
        let _ = writeln!(out, "typedef struct Frame_{} {{", f.name);
        let _ = writeln!(out, "    uint32_t state;");
        let _ = writeln!(out, "    uint32_t live_bytes;");
        for slot in &f.frame_layout.live_slots {
            let _ = writeln!(
                out,
                "    {} {};",
                c_type_name(&slot.ty, mod_ctx),
                slot.field_name
            );
        }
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
        let _ = writeln!(
            out,
            "_Static_assert(sizeof(Frame_{}_t) == {}u, \"Frame_{}_t size\");",
            f.name, f.frame_layout.frame_bytes, f.name
        );
        let _ = writeln!(out);
    }

    if !f.is_pub {
        let _ = write!(out, "static ");
    }
    emit_fn_proto(f, mod_ctx, out);
    let _ = writeln!(out, " {{");

    let ensures: Vec<&ContractIr> = if contract_mode == ContractMode::Trap {
        f.contracts
            .iter()
            .filter(|c| matches!(c.kind, ContractKind::Ensures))
            .collect()
    } else {
        Vec::new()
    };
    let mut ctx = FnLowerCtx {
        mod_ctx,
        out: String::new(),
        body_typedefs,
        emitted_types,
        scopes: vec![BTreeMap::new()],
        yield_slots,
        next_tmp: 0,
        next_local: 0,
        loop_depth: 0,
        loop_saw_break: false,
        const_depth: 0,
        ret_ty: f.ret_ty.clone(),
        file_path,
        fn_name: &f.name,
        contract_mode,
        ensures,
        contract_c_spans: Vec::new(),
        errors: Vec::new(),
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
                if let Some((frame_field, slot_ty)) = param_slots.get(name) {
                    scope.insert(name.clone(), (frame_field.clone(), slot_ty.clone()));
                } else {
                    scope.insert(name.clone(), (cname, ty.clone()));
                }
            }
        }
    }

    if f.has_yield {
        let live_bytes = f
            .frame_layout
            .live_slots
            .iter()
            .map(|s| s.offset.saturating_add(s.size))
            .max()
            .unwrap_or(8)
            .saturating_sub(8);
        ctx.writeln(1, &format!("Frame_{}_t sn_frame = {{0}};", f.name));
        ctx.writeln(1, &format!("sn_frame.live_bytes = {live_bytes}u;"));
        for (name, ty, _) in &f.params {
            if !matches!(ty, IrTy::Unit)
                && let Some((frame_field, _)) = param_slots.get(name)
            {
                ctx.writeln(1, &format!("{frame_field} = sn_v_{name};"));
            }
        }
        ctx.emit_requires_checks(&f.contracts, 1);
        if !matches!(f.ret_ty, IrTy::Unit) {
            ctx.ensure_body_ty(&f.ret_ty);
            let ret_cty = c_type_name(&f.ret_ty, mod_ctx);
            let z = zero_init_expr(&f.ret_ty, mod_ctx);
            ctx.writeln(1, &format!("{ret_cty} sn_ret = {z};"));
        }
        ctx.writeln(1, "uint8_t sn_done = 0u;");
        let preamble = std::mem::take(&mut ctx.out);
        let mut blocks = vec![String::new()];
        lower_yield_stmts(&f.body, 0, &mut blocks, &mut ctx, YieldFinish::ReturnTail);
        ctx.out = preamble;
        ctx.writeln(1, "while (sn_done == 0u) {");
        emit_state_dispatch(&blocks, &mut ctx.out);
        ctx.writeln(1, "}");
        if !matches!(f.ret_ty, IrTy::Unit) {
            ctx.emit_ensures_checks(Some("sn_ret"), 1);
            ctx.writeln(1, "return sn_ret;");
        } else {
            ctx.emit_ensures_checks(None, 1);
        }
    } else {
        ctx.emit_requires_checks(&f.contracts, 1);
        let ends_with_return = matches!(f.body.last(), Some(Stmt::Return { .. }));
        let expected_ret = if matches!(f.ret_ty, IrTy::Unit) {
            None
        } else {
            Some(f.ret_ty.clone())
        };
        let tail = ctx.lower_block_value(
            &f.body,
            1,
            !matches!(f.ret_ty, IrTy::Unit),
            expected_ret.as_ref(),
        );
        if !ends_with_return {
            match (&f.ret_ty, tail) {
                (IrTy::Unit, _) => {
                    ctx.emit_ensures_checks(None, 1);
                }
                (_, Some((val_expr, val_ty))) => {
                    ctx.emit_return_coerced(&val_expr, &val_ty, 1);
                }
                (ret_ty, None) => {
                    ctx.ensure_body_ty(ret_ty);
                    let cty = c_type_name(ret_ty, mod_ctx);
                    let z = zero_init_expr(ret_ty, mod_ctx);
                    let tmp = ctx.fresh_tmp();
                    ctx.writeln(1, &format!("{cty} {tmp} = {z};"));
                    ctx.emit_ensures_checks(Some(&tmp), 1);
                    ctx.writeln(1, &format!("return {tmp};"));
                }
            }
        }
    }
    errs.extend(ctx.errors);

    let ctx_base_line = u32::try_from(out.lines().count()).unwrap_or(0);
    let contract_c_spans: Vec<(usize, usize, u32, u32)> = ctx
        .contract_c_spans
        .into_iter()
        .map(|(sl, sc, cs, ce)| {
            (
                sl,
                sc,
                ctx_base_line.saturating_add(cs),
                ctx_base_line.saturating_add(ce),
            )
        })
        .collect();
    out.push_str(&ctx.out);
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    contract_c_spans
}

fn callee_is_yielding(callee: &str, mod_ctx: &ModuleCtx<'_>) -> bool {
    if let Some(ex) = mod_ctx.externs.get(callee) {
        return ex.effects.has_yielding();
    }
    mod_ctx.functions.get(callee).is_some_and(|f| f.has_yield)
}

fn expr_has_yielding_call(expr: &Expr, mod_ctx: &ModuleCtx<'_>) -> bool {
    match expr {
        Expr::Int(_, _) | Expr::Bool(_, _) | Expr::Str(_, _) | Expr::Ident(_, _) => false,
        Expr::Call { callee, args, .. } => {
            callee_is_yielding(callee, mod_ctx)
                || args.iter().any(|a| expr_has_yielding_call(a, mod_ctx))
        }
        Expr::MethodCall { receiver, args, .. } => {
            expr_has_yielding_call(receiver, mod_ctx)
                || args.iter().any(|a| expr_has_yielding_call(a, mod_ctx))
        }
        Expr::Field { target, .. } => expr_has_yielding_call(target, mod_ctx),
        Expr::Index { target, index, .. } => {
            expr_has_yielding_call(target, mod_ctx) || expr_has_yielding_call(index, mod_ctx)
        }
        Expr::ArrayLit(elems, _) => elems.iter().any(|e| expr_has_yielding_call(e, mod_ctx)),
        Expr::ArrayRepeat { value, .. } => expr_has_yielding_call(value, mod_ctx),
        Expr::StructLit { fields, .. } => fields
            .iter()
            .any(|(_, v)| expr_has_yielding_call(v, mod_ctx)),
        Expr::Bin { lhs, rhs, .. } => {
            expr_has_yielding_call(lhs, mod_ctx) || expr_has_yielding_call(rhs, mod_ctx)
        }
        Expr::Unary { expr, .. } | Expr::Borrow { target: expr, .. } | Expr::Try(expr, _) => {
            expr_has_yielding_call(expr, mod_ctx)
        }
        Expr::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            expr_has_yielding_call(cond, mod_ctx)
                || then_body.iter().any(|s| stmt_has_yielding_call(s, mod_ctx))
                || else_body.iter().any(|s| stmt_has_yielding_call(s, mod_ctx))
        }
        Expr::Loop { body, .. } => body.iter().any(|s| stmt_has_yielding_call(s, mod_ctx)),
        Expr::Match {
            scrutinee, arms, ..
        } => {
            expr_has_yielding_call(scrutinee, mod_ctx)
                || arms
                    .iter()
                    .any(|a| expr_has_yielding_call(&a.expr, mod_ctx))
        }
    }
}

fn stmt_has_yielding_call(stmt: &Stmt, mod_ctx: &ModuleCtx<'_>) -> bool {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Assign { value, .. } => {
            expr_has_yielding_call(value, mod_ctx)
        }
        Stmt::IndexAssign { index, value, .. } => {
            expr_has_yielding_call(index, mod_ctx) || expr_has_yielding_call(value, mod_ctx)
        }
        Stmt::While { cond, body, .. } => {
            expr_has_yielding_call(cond, mod_ctx)
                || body.iter().any(|s| stmt_has_yielding_call(s, mod_ctx))
        }
        Stmt::ForRange {
            start, end, body, ..
        } => {
            expr_has_yielding_call(start, mod_ctx)
                || expr_has_yielding_call(end, mod_ctx)
                || body.iter().any(|s| stmt_has_yielding_call(s, mod_ctx))
        }
        Stmt::Return { value, .. } => value
            .as_ref()
            .is_some_and(|e| expr_has_yielding_call(e, mod_ctx)),
        Stmt::Break(_) | Stmt::Continue(_) => false,
        Stmt::Expr(e) => expr_has_yielding_call(e, mod_ctx),
    }
}

fn expr_has_loop_ctrl(expr: &Expr) -> bool {
    match expr {
        Expr::Ident(n, _) => n == "break" || n == "continue",
        Expr::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            expr_has_loop_ctrl(cond)
                || stmts_have_loop_ctrl(then_body)
                || stmts_have_loop_ctrl(else_body)
        }
        Expr::Match {
            scrutinee, arms, ..
        } => expr_has_loop_ctrl(scrutinee) || arms.iter().any(|a| expr_has_loop_ctrl(&a.expr)),
        Expr::Call { args, .. } => args.iter().any(expr_has_loop_ctrl),
        Expr::Bin { lhs, rhs, .. } => expr_has_loop_ctrl(lhs) || expr_has_loop_ctrl(rhs),
        Expr::Unary { expr, .. } | Expr::Borrow { target: expr, .. } | Expr::Try(expr, _) => {
            expr_has_loop_ctrl(expr)
        }
        _ => false,
    }
}

fn stmts_have_loop_ctrl(stmts: &[Stmt]) -> bool {
    for st in stmts {
        match st {
            Stmt::Expr(e) => {
                if expr_has_loop_ctrl(e) {
                    return true;
                }
            }
            Stmt::Let { value, .. } | Stmt::Assign { value, .. } => {
                if expr_has_loop_ctrl(value) {
                    return true;
                }
            }
            Stmt::IndexAssign { index, value, .. } => {
                if expr_has_loop_ctrl(index) || expr_has_loop_ctrl(value) {
                    return true;
                }
            }
            Stmt::Return { value, .. } => {
                if value.as_ref().is_some_and(expr_has_loop_ctrl) {
                    return true;
                }
            }
            Stmt::Break(_) | Stmt::Continue(_) => return true,
            // Nested loops capture their own break/continue.
            Stmt::While { .. } | Stmt::ForRange { .. } => {}
        }
    }
    false
}

fn emit_block_finish(
    blocks: &mut [String],
    state: usize,
    ctx: &mut FnLowerCtx<'_, '_>,
    tail: Option<(String, IrTy)>,
    finish: YieldFinish,
) {
    ctx.out = std::mem::take(&mut blocks[state]);
    match finish {
        YieldFinish::ReturnTail => {
            if let Some((val_expr, val_ty)) = tail {
                ctx.emit_store_ret_coerced(&val_expr, &val_ty, 3);
            }
            ctx.writeln(3, "sn_done = 1u;");
            ctx.writeln(3, "break;");
        }
        YieldFinish::Jump(target) => {
            ctx.writeln(3, &format!("sn_frame.state = {target}u;"));
            ctx.writeln(3, "break;");
        }
    }
    blocks[state] = std::mem::take(&mut ctx.out);
}

fn lower_yield_stmts(
    stmts: &[Stmt],
    mut cur_state: usize,
    blocks: &mut Vec<String>,
    ctx: &mut FnLowerCtx<'_, '_>,
    finish: YieldFinish,
) {
    if stmts.is_empty() {
        emit_block_finish(blocks, cur_state, ctx, None, finish);
        return;
    }

    let last_idx = stmts.len() - 1;
    let ret_ty = ctx.ret_ty.clone();
    let expected_ret = if matches!(ret_ty, IrTy::Unit) {
        None
    } else {
        Some(ret_ty.clone())
    };

    for (i, st) in stmts.iter().enumerate() {
        let is_tail = i == last_idx;
        let is_yielding = stmt_has_yielding_call(st, ctx.mod_ctx);

        if is_yielding
            && let Stmt::Expr(Expr::If {
                cond,
                then_body,
                else_body,
                ..
            }) = st
        {
            let then_state = blocks.len();
            blocks.push(String::new());
            let else_state = blocks.len();
            blocks.push(String::new());
            let branch_finish = if is_tail {
                finish
            } else {
                let join_state = blocks.len();
                blocks.push(String::new());
                YieldFinish::Jump(join_state)
            };

            ctx.out = std::mem::take(&mut blocks[cur_state]);
            let (cval, _) = ctx.lower_expr(cond, 3);
            ctx.writeln(3, &format!("if ((uint64_t)({cval}) != 0u) {{"));
            ctx.writeln(4, &format!("sn_frame.state = {then_state}u;"));
            ctx.writeln(3, "} else {");
            ctx.writeln(4, &format!("sn_frame.state = {else_state}u;"));
            ctx.writeln(3, "}");
            ctx.writeln(3, "break;");
            blocks[cur_state] = std::mem::take(&mut ctx.out);

            let saved_scopes = ctx.scopes.clone();
            ctx.scopes.push(BTreeMap::new());
            lower_yield_stmts(then_body, then_state, blocks, ctx, branch_finish);
            ctx.scopes = saved_scopes.clone();
            ctx.scopes.push(BTreeMap::new());
            lower_yield_stmts(else_body, else_state, blocks, ctx, branch_finish);
            ctx.scopes = saved_scopes;

            if let YieldFinish::Jump(join_state) = branch_finish
                && !is_tail
            {
                cur_state = join_state;
                continue;
            }
            return;
        }

        if is_yielding
            && let Stmt::Expr(Expr::Match {
                scrutinee, arms, ..
            }) = st
        {
            let scr_ty = ctx.infer_expr_ty(scrutinee);
            let is_composite_scr = matches!(scr_ty, IrTy::Option(_) | IrTy::Result(_, _))
                || matches!(&scr_ty, IrTy::Named(n) if ctx.mod_ctx.tagged_enums.contains_key(n.as_str()));
            let simple_match = !is_composite_scr
                && arms.iter().all(|a| {
                    a.binding.is_none()
                        && (a.pat == "_" || ctx.resolve_pattern_u64(&a.pat).is_some())
                });
            if simple_match {
                let mut arm_states = Vec::with_capacity(arms.len());
                for _ in arms {
                    arm_states.push(blocks.len());
                    blocks.push(String::new());
                }
                let branch_finish = if is_tail {
                    finish
                } else {
                    let join_state = blocks.len();
                    blocks.push(String::new());
                    YieldFinish::Jump(join_state)
                };
                let has_default = arms.iter().any(|a| a.pat == "_");
                let fallthrough_state = if has_default {
                    None
                } else {
                    let f_state = blocks.len();
                    blocks.push(String::new());
                    Some(f_state)
                };

                ctx.out = std::mem::take(&mut blocks[cur_state]);
                let (sval, _) = ctx.lower_expr(scrutinee, 3);
                let s_tmp = ctx.fresh_tmp();
                ctx.writeln(3, &format!("uint64_t {s_tmp} = (uint64_t)({sval});"));
                let mut non_default_emitted = 0usize;
                for (arm, &arm_state) in arms.iter().zip(arm_states.iter()) {
                    if arm.pat == "_" {
                        continue;
                    }
                    if let Some(val) = ctx.resolve_pattern_u64(&arm.pat) {
                        let kw = if non_default_emitted == 0 {
                            "if"
                        } else {
                            "else if"
                        };
                        ctx.writeln(3, &format!("{kw} ({s_tmp} == {val}ull) {{"));
                        ctx.writeln(4, &format!("sn_frame.state = {arm_state}u;"));
                        ctx.writeln(3, "}");
                        non_default_emitted += 1;
                    }
                }
                let default_target = arms
                    .iter()
                    .zip(arm_states.iter())
                    .find(|(a, _)| a.pat == "_")
                    .map(|(_, &st_id)| st_id)
                    .or(fallthrough_state);
                if let Some(def_state) = default_target {
                    if non_default_emitted == 0 {
                        ctx.writeln(3, &format!("sn_frame.state = {def_state}u;"));
                    } else {
                        ctx.writeln(3, "else {");
                        ctx.writeln(4, &format!("sn_frame.state = {def_state}u;"));
                        ctx.writeln(3, "}");
                    }
                }
                ctx.writeln(3, "break;");
                blocks[cur_state] = std::mem::take(&mut ctx.out);

                let arm_need_val = is_tail
                    && matches!(branch_finish, YieldFinish::ReturnTail)
                    && !matches!(ret_ty, IrTy::Unit);
                let saved_scopes = ctx.scopes.clone();
                for (arm, &arm_state) in arms.iter().zip(arm_states.iter()) {
                    ctx.scopes = saved_scopes.clone();
                    ctx.scopes.push(BTreeMap::new());
                    let arm_stmts = [Stmt::Expr(arm.expr.clone())];
                    ctx.out = std::mem::take(&mut blocks[arm_state]);
                    let arm_tail = ctx.lower_block_value(
                        &arm_stmts,
                        3,
                        arm_need_val,
                        if arm_need_val {
                            expected_ret.as_ref()
                        } else {
                            None
                        },
                    );
                    blocks[arm_state] = std::mem::take(&mut ctx.out);
                    emit_block_finish(blocks, arm_state, ctx, arm_tail, branch_finish);
                }
                ctx.scopes = saved_scopes;

                if let Some(f_state) = fallthrough_state {
                    emit_block_finish(blocks, f_state, ctx, None, branch_finish);
                }

                if let YieldFinish::Jump(join_state) = branch_finish
                    && !is_tail
                {
                    cur_state = join_state;
                    continue;
                }
                return;
            }
        }

        if is_yielding
            && let Stmt::While { cond, body, .. } = st
            && !stmts_have_loop_ctrl(body)
        {
            let hdr_state = blocks.len();
            blocks.push(String::new());
            let body_state = blocks.len();
            blocks.push(String::new());
            let after_state = blocks.len();
            blocks.push(String::new());

            ctx.out = std::mem::take(&mut blocks[cur_state]);
            ctx.writeln(3, &format!("sn_frame.state = {hdr_state}u;"));
            ctx.writeln(3, "break;");
            blocks[cur_state] = std::mem::take(&mut ctx.out);

            ctx.out = std::mem::take(&mut blocks[hdr_state]);
            let (cval, _) = ctx.lower_expr(cond, 3);
            ctx.writeln(3, &format!("if ((uint64_t)({cval}) != 0u) {{"));
            ctx.writeln(4, &format!("sn_frame.state = {body_state}u;"));
            ctx.writeln(3, "} else {");
            ctx.writeln(4, &format!("sn_frame.state = {after_state}u;"));
            ctx.writeln(3, "}");
            ctx.writeln(3, "break;");
            blocks[hdr_state] = std::mem::take(&mut ctx.out);

            let saved_scopes = ctx.scopes.clone();
            ctx.scopes.push(BTreeMap::new());
            lower_yield_stmts(body, body_state, blocks, ctx, YieldFinish::Jump(hdr_state));
            ctx.scopes = saved_scopes;

            if is_tail {
                emit_block_finish(blocks, after_state, ctx, None, finish);
                return;
            }
            cur_state = after_state;
            continue;
        }

        let need_val =
            is_tail && matches!(finish, YieldFinish::ReturnTail) && !matches!(ret_ty, IrTy::Unit);
        let single_slice = std::slice::from_ref(st);
        ctx.out = std::mem::take(&mut blocks[cur_state]);
        let tail = ctx.lower_block_value(
            single_slice,
            3,
            need_val,
            if need_val {
                expected_ret.as_ref()
            } else {
                None
            },
        );
        blocks[cur_state] = std::mem::take(&mut ctx.out);

        if matches!(st, Stmt::Return { .. }) {
            return;
        }

        if is_tail {
            if is_yielding && matches!(finish, YieldFinish::ReturnTail) {
                let done_state = blocks.len();
                blocks.push(String::new());
                ctx.out = std::mem::take(&mut blocks[cur_state]);
                if let Some((val_expr, val_ty)) = tail {
                    ctx.emit_store_ret_coerced(&val_expr, &val_ty, 3);
                }
                ctx.writeln(3, &format!("sn_frame.state = {done_state}u;"));
                ctx.writeln(3, "break;");
                blocks[cur_state] = std::mem::take(&mut ctx.out);
                emit_block_finish(blocks, done_state, ctx, None, YieldFinish::ReturnTail);
            } else {
                emit_block_finish(blocks, cur_state, ctx, tail, finish);
            }
            return;
        }

        if is_yielding {
            let next_state = blocks.len();
            blocks.push(String::new());
            ctx.out = std::mem::take(&mut blocks[cur_state]);
            ctx.writeln(3, &format!("sn_frame.state = {next_state}u;"));
            ctx.writeln(3, "break;");
            blocks[cur_state] = std::mem::take(&mut ctx.out);
            cur_state = next_state;
        }
    }
}

fn emit_state_dispatch(blocks: &[String], out: &mut String) {
    if blocks.len() <= C11_MAX_SWITCH_CASES {
        let _ = writeln!(out, "        switch (sn_frame.state) {{");
        for (state_id, body) in blocks.iter().enumerate() {
            let _ = writeln!(out, "        case {state_id}u: {{");
            out.push_str(body);
            let _ = writeln!(out, "        }}");
        }
        let _ = writeln!(out, "        default: {{");
        let _ = writeln!(out, "            sn_trap();");
        let _ = writeln!(out, "            sn_done = 1u;");
        let _ = writeln!(out, "            break;");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "        }}");
        return;
    }

    for (chunk_idx, chunk) in blocks.chunks(C11_MAX_SWITCH_CASES).enumerate() {
        let start = chunk_idx.saturating_mul(C11_MAX_SWITCH_CASES);
        let end = start.saturating_add(chunk.len());
        let kw = if chunk_idx == 0 { "if" } else { "else if" };
        let _ = writeln!(out, "        {kw} (sn_frame.state < {end}u) {{");
        let _ = writeln!(out, "            switch (sn_frame.state) {{");
        for (offset, body) in chunk.iter().enumerate() {
            let state_id = start.saturating_add(offset);
            let _ = writeln!(out, "            case {state_id}u: {{");
            out.push_str(body);
            let _ = writeln!(out, "            }}");
        }
        let _ = writeln!(out, "            default: {{");
        let _ = writeln!(out, "                sn_trap();");
        let _ = writeln!(out, "                sn_done = 1u;");
        let _ = writeln!(out, "                break;");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "        else {{");
    let _ = writeln!(out, "            sn_trap();");
    let _ = writeln!(out, "            sn_done = 1u;");
    let _ = writeln!(out, "        }}");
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

    fn ensure_body_ty(&mut self, ty: &IrTy) {
        ensure_composite_typedef(ty, self.mod_ctx, self.emitted_types, self.body_typedefs);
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
                } else if let Some((en, _)) = self.mod_ctx.tagged_variants.get(name.as_str()) {
                    IrTy::Named(en.name.clone())
                } else {
                    IrTy::U64
                }
            }
            Expr::Call { callee, .. } => {
                if callee == "ct_eq" {
                    IrTy::Bool
                } else if callee == "handle_new" || callee == "Handle::new" {
                    IrTy::Handle(Box::new(IrTy::U64))
                } else if let Some(ex) = self.mod_ctx.externs.get(callee.as_str()) {
                    ex.ret_ty.clone()
                } else if let Some(f) = self.mod_ctx.functions.get(callee.as_str()) {
                    f.ret_ty.clone()
                } else if let Some((en, _)) = self.mod_ctx.tagged_variants.get(callee.as_str()) {
                    IrTy::Named(en.name.clone())
                } else {
                    IrTy::U64
                }
            }
            Expr::StructLit { name, .. } => IrTy::Named(name.clone()),
            Expr::Field { target, name, .. } => {
                let tgt_ty = self.infer_expr_ty(target);
                self.resolve_field_ty(&tgt_ty, name)
            }
            Expr::Index { target, .. } => {
                let mut tgt_ty = self.infer_expr_ty(target);
                while let IrTy::Ref { inner, .. } = tgt_ty {
                    tgt_ty = *inner;
                }
                match tgt_ty {
                    IrTy::Array(inner, _) => (*inner).clone(),
                    _ => IrTy::U64,
                }
            }
            Expr::ArrayLit(elems, _) => {
                let elem_ty = elems
                    .first()
                    .map(|e| self.infer_expr_ty(e))
                    .unwrap_or(IrTy::U64);
                IrTy::Array(Box::new(elem_ty), elems.len())
            }
            Expr::ArrayRepeat { value, len, .. } => {
                let elem_ty = self.infer_expr_ty(value);
                IrTy::Array(Box::new(elem_ty), *len)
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
            Expr::Borrow { is_mut, target, .. } => IrTy::Ref {
                is_mut: *is_mut,
                inner: Box::new(self.infer_expr_ty(target)),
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
            Expr::Match {
                scrutinee, arms, ..
            } => {
                let s_ty = self.infer_expr_ty(scrutinee);
                let mut acc = IrTy::Unit;
                for arm in arms {
                    let t = if let (Some(bname), Expr::Ident(id, _)) = (&arm.binding, &arm.expr)
                        && id == bname
                        && let Some(bty) = self.match_arm_binding_ty(&s_ty, arm)
                    {
                        bty
                    } else {
                        self.infer_expr_ty(&arm.expr)
                    };
                    acc = unify_expr_tys(acc, t);
                }
                acc
            }
            Expr::Loop { .. } => IrTy::Unit,
            Expr::Try(inner, _) => match self.infer_expr_ty(inner) {
                IrTy::Option(t) => (*t).clone(),
                IrTy::Result(ok, _) => (*ok).clone(),
                _ => IrTy::U64,
            },
            Expr::MethodCall {
                receiver, method, ..
            } => {
                if matches!(self.infer_expr_ty(receiver), IrTy::Handle(_)) {
                    match method.as_str() {
                        "index" | "generation" => IrTy::U32,
                        "is_valid" => IrTy::Bool,
                        _ => IrTy::U64,
                    }
                } else {
                    IrTy::U64
                }
            }
        }
    }

    fn emit_requires_checks(&mut self, contracts: &[ContractIr], indent: usize) {
        if self.contract_mode != ContractMode::Trap {
            return;
        }
        for c in contracts {
            if matches!(c.kind, ContractKind::Requires) {
                let c_start = u32::try_from(self.out.lines().count())
                    .unwrap_or(0)
                    .saturating_add(1);
                let (val_expr, _) = self.lower_expr(&c.expr, indent);
                self.writeln(indent, &format!("if (!({val_expr})) {{ sn_trap(); }}"));
                let c_end = u32::try_from(self.out.lines().count()).unwrap_or(c_start);
                self.contract_c_spans
                    .push((c.span.line, c.span.col, c_start, c_end));
            }
        }
    }

    fn emit_ensures_checks(&mut self, ret_var: Option<&str>, indent: usize) {
        if self.contract_mode != ContractMode::Trap || self.ensures.is_empty() {
            return;
        }
        let ensures_list: Vec<&'b ContractIr> = self.ensures.clone();
        let ret_ty = self.ret_ty.clone();
        let mut scope = BTreeMap::new();
        if let Some(rv) = ret_var
            && !matches!(ret_ty, IrTy::Unit)
        {
            scope.insert("result".to_owned(), (rv.to_owned(), ret_ty));
        }
        self.scopes.push(scope);
        for c in ensures_list {
            let c_start = u32::try_from(self.out.lines().count())
                .unwrap_or(0)
                .saturating_add(1);
            let (val_expr, _) = self.lower_expr(&c.expr, indent);
            self.writeln(indent, &format!("if (!({val_expr})) {{ sn_trap(); }}"));
            let c_end = u32::try_from(self.out.lines().count()).unwrap_or(c_start);
            self.contract_c_spans
                .push((c.span.line, c.span.col, c_start, c_end));
        }
        self.scopes.pop();
    }

    fn emit_return_coerced(&mut self, val_expr: &str, val_ty: &IrTy, indent: usize) {
        let ret_ty = self.ret_ty.clone();
        self.ensure_body_ty(&ret_ty);
        let cty = c_type_name(&ret_ty, self.mod_ctx);
        if is_scalar_ty(&ret_ty, self.mod_ctx) && is_scalar_ty(val_ty, self.mod_ctx) {
            let coerced = coerce_value(val_expr, val_ty, &ret_ty, self.mod_ctx);
            if self.ensures.is_empty() {
                self.writeln(indent, &format!("return {coerced};"));
            } else {
                let tmp = self.fresh_tmp();
                self.writeln(indent, &format!("{cty} {tmp} = {coerced};"));
                self.emit_ensures_checks(Some(&tmp), indent);
                self.writeln(indent, &format!("return {tmp};"));
            }
        } else if cty == c_type_name(val_ty, self.mod_ctx) {
            if self.ensures.is_empty() {
                self.writeln(indent, &format!("return {val_expr};"));
            } else {
                let tmp = self.fresh_tmp();
                self.writeln(indent, &format!("{cty} {tmp} = {val_expr};"));
                self.emit_ensures_checks(Some(&tmp), indent);
                self.writeln(indent, &format!("return {tmp};"));
            }
        } else {
            self.errors.push(Diagnostic {
                code: "C11_TYPE_MISMATCH".to_owned(),
                file: self.file_path.to_owned(),
                span: Span::single(1, 1),
                fn_name: self.fn_name.to_owned(),
                message: format!(
                    "Return type mismatch in '{}': expected {ret_ty:?}, found {val_ty:?}.",
                    self.fn_name
                ),
                fix_kind: FixKind::Mechanical,
                delta: String::new(),
            });
        }
    }

    fn emit_store_ret_coerced(&mut self, val_expr: &str, val_ty: &IrTy, indent: usize) {
        let ret_ty = self.ret_ty.clone();
        if matches!(ret_ty, IrTy::Unit) {
            return;
        }
        self.ensure_body_ty(&ret_ty);
        if is_scalar_ty(&ret_ty, self.mod_ctx) && is_scalar_ty(val_ty, self.mod_ctx) {
            let coerced = coerce_value(val_expr, val_ty, &ret_ty, self.mod_ctx);
            self.writeln(indent, &format!("sn_ret = {coerced};"));
        } else if c_type_name(&ret_ty, self.mod_ctx) == c_type_name(val_ty, self.mod_ctx) {
            self.writeln(indent, &format!("sn_ret = {val_expr};"));
        }
    }

    fn match_arm_binding_ty(&self, s_ty: &IrTy, arm: &crate::frontend::MatchArm) -> Option<IrTy> {
        match s_ty {
            IrTy::Option(inner) if arm.pat == "Some" => Some((**inner).clone()),
            IrTy::Result(ok, _) if arm.pat == "Ok" => Some((**ok).clone()),
            IrTy::Result(_, err) if arm.pat == "Err" => Some((**err).clone()),
            IrTy::Named(en_name) => self
                .mod_ctx
                .tagged_enums
                .get(en_name.as_str())
                .and_then(|en| en.variants.iter().find(|v| v.name == arm.pat))
                .and_then(|v| v.payload.clone()),
            _ => None,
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
            IrTy::Ref { inner, .. } => self.resolve_field_ty(inner, field_name),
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
        expected_tail_ty: Option<&IrTy>,
    ) -> Option<(String, IrTy)> {
        if stmts.is_empty() {
            return None;
        }
        let last_idx = stmts.len() - 1;
        for (i, st) in stmts.iter().enumerate() {
            let is_tail = i == last_idx;
            match st {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    if let Some((frame_field, slot_ty)) = self
                        .yield_slots
                        .get(&(span.line, span.col, name.clone()))
                        .cloned()
                    {
                        self.ensure_body_ty(&slot_ty);
                        let (val_expr, val_ty) =
                            self.lower_expr_expected(value, indent, Some(&slot_ty));
                        let cty = c_type_name(&slot_ty, self.mod_ctx);
                        if is_scalar_ty(&slot_ty, self.mod_ctx)
                            && is_scalar_ty(&val_ty, self.mod_ctx)
                        {
                            let coerced = coerce_value(&val_expr, &val_ty, &slot_ty, self.mod_ctx);
                            self.writeln(indent, &format!("{frame_field} = {coerced};"));
                        } else if cty == c_type_name(&val_ty, self.mod_ctx) {
                            self.writeln(indent, &format!("{frame_field} = {val_expr};"));
                        }
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), (frame_field, slot_ty));
                        }
                    } else {
                        let annot_ir = ty.as_ref().map(IrTy::from_surface);
                        if let Some(ref aty) = annot_ir {
                            self.ensure_body_ty(aty);
                        }
                        let (val_expr, val_ty) =
                            self.lower_expr_expected(value, indent, annot_ir.as_ref());
                        let binding_ty = annot_ir.unwrap_or_else(|| val_ty.clone());
                        self.ensure_body_ty(&binding_ty);
                        let cname = self.fresh_local(name);
                        if !matches!(binding_ty, IrTy::Unit) {
                            let cty = c_type_name(&binding_ty, self.mod_ctx);
                            if is_scalar_ty(&binding_ty, self.mod_ctx)
                                && is_scalar_ty(&val_ty, self.mod_ctx)
                            {
                                let coerced =
                                    coerce_value(&val_expr, &val_ty, &binding_ty, self.mod_ctx);
                                self.writeln(indent, &format!("{cty} {cname} = {coerced};"));
                            } else if cty == c_type_name(&val_ty, self.mod_ctx) {
                                self.writeln(indent, &format!("{cty} {cname} = {val_expr};"));
                            } else {
                                let z = zero_init_expr(&binding_ty, self.mod_ctx);
                                self.writeln(indent, &format!("{cty} {cname} = {z};"));
                            }
                            self.writeln(indent, &format!("(void){cname};"));
                        }
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), (cname, binding_ty));
                        }
                    }
                }
                Stmt::Assign {
                    name,
                    fields,
                    op,
                    value,
                    ..
                } => {
                    let target_info = self.lookup_var(name).map(|(base_name, base_ty)| {
                        let (mut lhs_expr, mut target_ty, via_ptr) = match base_ty {
                            IrTy::Ref {
                                is_mut: true,
                                inner,
                            } => {
                                if fields.is_empty() {
                                    (format!("(*{base_name})"), *inner, false)
                                } else {
                                    (base_name, *inner, true)
                                }
                            }
                            other => (base_name, other, false),
                        };
                        for (idx, field) in fields.iter().enumerate() {
                            if idx == 0 && via_ptr {
                                lhs_expr.push_str("->");
                            } else {
                                lhs_expr.push('.');
                            }
                            lhs_expr.push_str(field);
                            target_ty = self.resolve_field_ty(&target_ty, field);
                        }
                        (lhs_expr, target_ty)
                    });
                    let expected = target_info.as_ref().map(|(_, t)| t);
                    let (val_expr, val_ty) = self.lower_expr_expected(value, indent, expected);
                    if let Some((lhs_expr, target_ty)) = target_info {
                        self.emit_assign_op(&lhs_expr, &target_ty, op, &val_expr, &val_ty, indent);
                    }
                }
                Stmt::IndexAssign {
                    name,
                    fields,
                    index,
                    op,
                    value,
                    ..
                } => {
                    let target_info = self.lookup_var(name).map(|(base_name, base_ty)| {
                        let (mut lhs_expr, mut target_ty, via_ptr) = match base_ty {
                            IrTy::Ref {
                                is_mut: true,
                                inner,
                            } => (base_name, *inner, true),
                            other => (base_name, other, false),
                        };
                        for (idx, field) in fields.iter().enumerate() {
                            if idx == 0 && via_ptr {
                                lhs_expr.push_str("->");
                            } else {
                                lhs_expr.push('.');
                            }
                            lhs_expr.push_str(field);
                            target_ty = self.resolve_field_ty(&target_ty, field);
                        }
                        let deref_data = fields.is_empty() && via_ptr;
                        (lhs_expr, target_ty, deref_data)
                    });
                    let (idx_expr, _) = self.lower_expr(index, indent);
                    let idx_tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!("uint64_t {idx_tmp} = (uint64_t)({idx_expr});"),
                    );
                    if let Some((lhs_expr, IrTy::Array(elem_ty, len), deref_data)) = target_info {
                        self.writeln(
                            indent,
                            &format!("if ({idx_tmp} >= {len}u) {{ sn_trap(); }}"),
                        );
                        let (val_expr, val_ty) =
                            self.lower_expr_expected(value, indent, Some(&elem_ty));
                        if len > 0 && !matches!(elem_ty.as_ref(), IrTy::Unit) {
                            let sep = if deref_data { "->" } else { "." };
                            let lhs = format!("{lhs_expr}{sep}data[(size_t){idx_tmp}]");
                            self.emit_assign_op(&lhs, &elem_ty, op, &val_expr, &val_ty, indent);
                        }
                    } else {
                        let _ = self.lower_expr(value, indent);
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
                    let _ = self.lower_block_value(body, indent + 1, false, None);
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
                    let start_c = coerce_value(&start_expr, &start_ty, &loop_ty, self.mod_ctx);
                    let end_c = coerce_value(&end_expr, &end_ty, &loop_ty, self.mod_ctx);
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
                    let _ = self.lower_block_value(body, indent + 2, false, None);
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
                        self.emit_ensures_checks(None, indent);
                        self.writeln(indent, "return;");
                    } else if let Some(e) = value {
                        let expected = self.ret_ty.clone();
                        let (val_expr, val_ty) =
                            self.lower_expr_expected(e, indent, Some(&expected));
                        self.emit_return_coerced(&val_expr, &val_ty, indent);
                    } else {
                        let ret_ty = self.ret_ty.clone();
                        self.ensure_body_ty(&ret_ty);
                        let cty = c_type_name(&ret_ty, self.mod_ctx);
                        let z = zero_init_expr(&ret_ty, self.mod_ctx);
                        let tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                        self.emit_ensures_checks(Some(&tmp), indent);
                        self.writeln(indent, &format!("return {tmp};"));
                    }
                }
                Stmt::Break(_) => {
                    if self.loop_depth > 0 {
                        self.loop_saw_break = true;
                        self.writeln(indent, "break;");
                    }
                }
                Stmt::Continue(_) => {
                    if self.loop_depth > 0 {
                        self.writeln(indent, "continue;");
                    }
                }
                Stmt::Expr(e) => {
                    let exp = if is_tail && need_value {
                        expected_tail_ty
                    } else {
                        None
                    };
                    let (val_expr, val_ty) = self.lower_expr_expected(e, indent, exp);
                    if is_tail && need_value && !matches!(val_ty, IrTy::Unit) {
                        return Some((val_expr, val_ty));
                    }
                }
            }
        }
        None
    }

    fn emit_assign_op(
        &mut self,
        lhs_expr: &str,
        target_ty: &IrTy,
        op: &crate::frontend::AssignOp,
        val_expr: &str,
        val_ty: &IrTy,
        indent: usize,
    ) {
        if matches!(target_ty, IrTy::Unit) {
            return;
        }
        match op.to_bin_op() {
            None => {
                if is_scalar_ty(target_ty, self.mod_ctx) && is_scalar_ty(val_ty, self.mod_ctx) {
                    let coerced = coerce_value(val_expr, val_ty, target_ty, self.mod_ctx);
                    self.writeln(indent, &format!("{lhs_expr} = {coerced};"));
                } else if c_type_name(target_ty, self.mod_ctx) == c_type_name(val_ty, self.mod_ctx)
                {
                    self.writeln(indent, &format!("{lhs_expr} = {val_expr};"));
                }
            }
            Some(bin_op) => {
                let (res_expr, res_ty) = match bin_op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                        if !matches!(bin_op, BinOp::Rem)
                            && (is_float_ty(target_ty) || is_float_ty(val_ty))
                        {
                            let out_ty =
                                if matches!(target_ty, IrTy::F64) || matches!(val_ty, IrTy::F64) {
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
                        } else if is_signed_int_ty(target_ty) || is_signed_int_ty(val_ty) {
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
                            self.writeln(indent, &format!("int64_t {tmp} = {expr_c};"));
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
                        let width = shift_bit_width(target_ty);
                        let tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!(
                                "uint64_t {tmp} = {helper}((uint64_t)({lhs_expr}), (uint64_t)({val_expr}), {width}u);"
                            ),
                        );
                        (tmp, IrTy::U64)
                    }
                    _ => (val_expr.to_owned(), val_ty.clone()),
                };
                if is_scalar_ty(target_ty, self.mod_ctx) {
                    let coerced = coerce_value(&res_expr, &res_ty, target_ty, self.mod_ctx);
                    self.writeln(indent, &format!("{lhs_expr} = {coerced};"));
                }
            }
        }
    }

    fn lower_expr(&mut self, expr: &Expr, indent: usize) -> (String, IrTy) {
        self.lower_expr_expected(expr, indent, None)
    }

    fn lower_expr_expected(
        &mut self,
        expr: &Expr,
        indent: usize,
        expected_ty: Option<&IrTy>,
    ) -> (String, IrTy) {
        match expr {
            Expr::Int(n, _) => (format!("(uint64_t){n}ull"), IrTy::U64),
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
                if let Some((cname, cty)) = self.lookup_var(name) {
                    if let IrTy::Ref { is_mut, inner } = cty {
                        if matches!(expected_ty, Some(IrTy::Ref { .. })) {
                            return (cname, IrTy::Ref { is_mut, inner });
                        }
                        return (format!("(*{cname})"), *inner);
                    }
                    return (cname, cty);
                }
                if self.const_depth < 8
                    && let Some(c) = self.mod_ctx.consts.get(name.as_str())
                {
                    let c_val = c.value.clone();
                    let c_ty = c.ty.clone();
                    self.const_depth += 1;
                    let (ev, ety) = self.lower_expr_expected(&c_val, indent, Some(&c_ty));
                    self.const_depth -= 1;
                    let coerced = coerce_value(&ev, &ety, &c_ty, self.mod_ctx);
                    return (coerced, c_ty);
                }
                if name == "None"
                    && let Some(IrTy::Option(inner)) = expected_ty
                {
                    let opt_ty = IrTy::Option(inner.clone());
                    self.ensure_body_ty(&opt_ty);
                    let cty = c_type_name(&opt_ty, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    return (tmp, opt_ty);
                }
                if let Some(&(en, idx)) = self.mod_ctx.tagged_variants.get(name.as_str()) {
                    let ety = IrTy::Named(en.name.clone());
                    let cty = c_type_name(&ety, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    self.writeln(indent, &format!("{tmp}.tag = {idx}u;"));
                    return (tmp, ety);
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
                    } else if let (BinOp::Div | BinOp::Rem, Expr::Int(k, _)) = (op, rhs.as_ref())
                        && *k > 0
                    {
                        let sym = op.as_str();
                        let tmp = self.fresh_tmp();
                        if matches!(lty, IrTy::U8 | IrTy::U16 | IrTy::U32)
                            && *k <= u64::from(u32::MAX)
                        {
                            self.writeln(
                                indent,
                                &format!(
                                    "uint64_t {tmp} = (uint64_t)((uint32_t)({lval}) {sym} {k}u);"
                                ),
                            );
                        } else {
                            self.writeln(
                                indent,
                                &format!(
                                    "uint64_t {tmp} = (uint64_t)((uint64_t)({lval}) {sym} {k}ull);"
                                ),
                            );
                        }
                        (tmp, IrTy::U64)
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
                    let (lval, lty) = self.lower_expr(lhs, indent);
                    let (rval, _) = self.lower_expr(rhs, indent);
                    let width = shift_bit_width(&lty);
                    let tmp = self.fresh_tmp();
                    if let Expr::Int(k, _) = rhs.as_ref()
                        && *k < width
                    {
                        let sym = op.as_str();
                        self.writeln(
                            indent,
                            &format!("uint64_t {tmp} = (uint64_t)((uint64_t)({lval}) {sym} {k}u);"),
                        );
                    } else {
                        let helper = if matches!(op, BinOp::Shl) {
                            "sn_shl_u64"
                        } else {
                            "sn_shr_u64"
                        };
                        self.writeln(
                            indent,
                            &format!(
                                "uint64_t {tmp} = {helper}((uint64_t)({lval}), (uint64_t)({rval}), {width}u);"
                            ),
                        );
                    }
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
                if (callee == "handle_new" || callee == "Handle::new") && args.len() == 2 {
                    let (i_val, _) = self.lower_expr(&args[0], indent);
                    let (g_val, _) = self.lower_expr(&args[1], indent);
                    let tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!(
                            "uint64_t {tmp} = (((uint64_t)(uint32_t)({g_val}) << 32u) | (uint64_t)(uint32_t)({i_val}));"
                        ),
                    );
                    let ret_ty = match expected_ty {
                        Some(IrTy::Handle(inner)) => IrTy::Handle(inner.clone()),
                        _ => IrTy::Handle(Box::new(IrTy::U64)),
                    };
                    return (tmp, ret_ty);
                }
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
                if callee == "Some" && args.len() == 1 {
                    let inner_exp = match expected_ty {
                        Some(IrTy::Option(t)) => Some(t.as_ref()),
                        _ => None,
                    };
                    let (v_expr, v_ty) = self.lower_expr_expected(&args[0], indent, inner_exp);
                    let opt_inner = inner_exp.cloned().unwrap_or_else(|| v_ty.clone());
                    let opt_ty = IrTy::Option(Box::new(opt_inner.clone()));
                    self.ensure_body_ty(&opt_ty);
                    let cty = c_type_name(&opt_ty, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    self.writeln(indent, &format!("{tmp}.is_some = 1u;"));
                    if !matches!(opt_inner, IrTy::Unit) {
                        let coerced = coerce_value(&v_expr, &v_ty, &opt_inner, self.mod_ctx);
                        self.writeln(indent, &format!("{tmp}.value = {coerced};"));
                    }
                    return (tmp, opt_ty);
                }
                if callee == "Ok" && args.len() == 1 {
                    let (ok_exp, err_ty) = match expected_ty {
                        Some(IrTy::Result(ok, err)) => (Some(ok.as_ref()), err.as_ref().clone()),
                        _ => (None, IrTy::U32),
                    };
                    let (v_expr, v_ty) = self.lower_expr_expected(&args[0], indent, ok_exp);
                    let ok_ty = ok_exp.cloned().unwrap_or_else(|| v_ty.clone());
                    let res_ty = IrTy::Result(Box::new(ok_ty.clone()), Box::new(err_ty));
                    self.ensure_body_ty(&res_ty);
                    let cty = c_type_name(&res_ty, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    self.writeln(indent, &format!("{tmp}.is_ok = 1u;"));
                    if !matches!(ok_ty, IrTy::Unit) {
                        let coerced = coerce_value(&v_expr, &v_ty, &ok_ty, self.mod_ctx);
                        self.writeln(indent, &format!("{tmp}.data.ok = {coerced};"));
                    }
                    return (tmp, res_ty);
                }
                if callee == "Err" && args.len() == 1 {
                    let (err_exp, ok_ty) = match expected_ty {
                        Some(IrTy::Result(ok, err)) => (Some(err.as_ref()), ok.as_ref().clone()),
                        _ => (None, IrTy::U64),
                    };
                    let (v_expr, v_ty) = self.lower_expr_expected(&args[0], indent, err_exp);
                    let err_ty = err_exp.cloned().unwrap_or_else(|| v_ty.clone());
                    let res_ty = IrTy::Result(Box::new(ok_ty), Box::new(err_ty.clone()));
                    self.ensure_body_ty(&res_ty);
                    let cty = c_type_name(&res_ty, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    self.writeln(indent, &format!("{tmp}.is_ok = 0u;"));
                    if !matches!(err_ty, IrTy::Unit) {
                        let coerced = coerce_value(&v_expr, &v_ty, &err_ty, self.mod_ctx);
                        self.writeln(indent, &format!("{tmp}.data.err = {coerced};"));
                    }
                    return (tmp, res_ty);
                }
                if let Some(&(en, idx)) = self.mod_ctx.tagged_variants.get(callee.as_str()) {
                    let ety = IrTy::Named(en.name.clone());
                    let cty = c_type_name(&ety, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                    self.writeln(indent, &format!("{tmp}.tag = {idx}u;"));
                    if let Some(variant) = en.variants.get(idx)
                        && let Some(pty) = &variant.payload
                        && let Some(arg0) = args.first()
                    {
                        self.ensure_body_ty(pty);
                        let (v_expr, v_ty) = self.lower_expr_expected(arg0, indent, Some(pty));
                        if !matches!(pty, IrTy::Unit) {
                            let coerced = coerce_value(&v_expr, &v_ty, pty, self.mod_ctx);
                            self.writeln(
                                indent,
                                &format!("{tmp}.data.{} = {coerced};", variant.name),
                            );
                        }
                    }
                    return (tmp, ety);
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
                    let pty_opt = param_tys.get(i);
                    let (aval, aty) = self.lower_expr_expected(a, indent, pty_opt);
                    if let Some(pty) = pty_opt {
                        lowered_args.push(coerce_value(&aval, &aty, pty, self.mod_ctx));
                    } else {
                        lowered_args.push(aval);
                    }
                }
                let call_expr = format!("{c_callee}({})", lowered_args.join(", "));
                if matches!(ret_ty, IrTy::Unit) {
                    self.writeln(indent, &format!("{call_expr};"));
                    ("0u".to_owned(), IrTy::Unit)
                } else {
                    self.ensure_body_ty(&ret_ty);
                    let cty = c_type_name(&ret_ty, self.mod_ctx);
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{cty} {tmp} = {call_expr};"));
                    (tmp, ret_ty)
                }
            }
            Expr::ArrayLit(elems, _) => {
                let (elem_ty, arr_len) = match expected_ty {
                    Some(IrTy::Array(t, n)) => (t.as_ref().clone(), (*n).max(elems.len())),
                    _ => {
                        let first_ty = elems
                            .first()
                            .map(|e| self.infer_expr_ty(e))
                            .unwrap_or(IrTy::U64);
                        (first_ty, elems.len())
                    }
                };
                let arr_ty = IrTy::Array(Box::new(elem_ty.clone()), arr_len);
                self.ensure_body_ty(&arr_ty);
                let cty = c_type_name(&arr_ty, self.mod_ctx);
                let tmp = self.fresh_tmp();
                self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                for (i, el) in elems.iter().enumerate() {
                    let (vexpr, vty) = self.lower_expr_expected(el, indent, Some(&elem_ty));
                    if !matches!(elem_ty, IrTy::Unit) && i < arr_len {
                        let coerced = coerce_value(&vexpr, &vty, &elem_ty, self.mod_ctx);
                        self.writeln(indent, &format!("{tmp}.data[{i}u] = {coerced};"));
                    }
                }
                (tmp, arr_ty)
            }
            Expr::ArrayRepeat { value, len, .. } => {
                let elem_ty = match expected_ty {
                    Some(IrTy::Array(t, _)) => t.as_ref().clone(),
                    _ => self.infer_expr_ty(value),
                };
                let arr_ty = IrTy::Array(Box::new(elem_ty.clone()), *len);
                self.ensure_body_ty(&arr_ty);
                let cty = c_type_name(&arr_ty, self.mod_ctx);
                let tmp = self.fresh_tmp();
                self.writeln(indent, &format!("{cty} {tmp} = {{0}};"));
                let (vexpr, vty) = self.lower_expr_expected(value, indent, Some(&elem_ty));
                if *len > 0 && !matches!(elem_ty, IrTy::Unit) {
                    let coerced = coerce_value(&vexpr, &vty, &elem_ty, self.mod_ctx);
                    let e_cty = c_type_name(&elem_ty, self.mod_ctx);
                    let fill_tmp = self.fresh_tmp();
                    let idx_tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("{e_cty} {fill_tmp} = {coerced};"));
                    self.writeln(
                        indent,
                        &format!("for (size_t {idx_tmp} = 0u; {idx_tmp} < {len}u; {idx_tmp} += 1u) {{ {tmp}.data[{idx_tmp}] = {fill_tmp}; }}"),
                    );
                }
                (tmp, arr_ty)
            }
            Expr::StructLit { name, fields, .. } => {
                if let Some(s) = self.mod_ctx.structs.get(name.as_str()) {
                    let tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("srx_{name}_t {tmp} = {{0}};"));
                    for (fname, fval) in fields {
                        let fdesc = s.fields.iter().find(|f| f.name == *fname);
                        let fty_opt = fdesc.map(|f| &f.ty);
                        let (vexpr, vty) = self.lower_expr_expected(fval, indent, fty_opt);
                        if let Some(fd) = fdesc {
                            let coerced = coerce_value(&vexpr, &vty, &fd.ty, self.mod_ctx);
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
                if let Expr::Ident(vname, _) = target.as_ref()
                    && let Some((cname, IrTy::Ref { inner, .. })) = self.lookup_var(vname)
                {
                    let fty = self.resolve_field_ty(&inner, name);
                    let is_struct = matches!(&*inner, IrTy::Named(sn) if self.mod_ctx.structs.contains_key(sn.as_str()));
                    let is_slice = matches!(&*inner, IrTy::Str | IrTy::Bytes) && name == "len";
                    if is_struct || is_slice {
                        self.ensure_body_ty(&fty);
                        let cty = c_type_name(&fty, self.mod_ctx);
                        let tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{cty} {tmp} = ({cname})->{name};"));
                        return (tmp, fty);
                    }
                    return ("0u".to_owned(), IrTy::U64);
                }
                let (tval, tty) = self.lower_expr(target, indent);
                let fty = self.resolve_field_ty(&tty, name);
                let is_struct = matches!(&tty, IrTy::Named(sn) if self.mod_ctx.structs.contains_key(sn.as_str()));
                let is_slice = matches!(&tty, IrTy::Str | IrTy::Bytes) && name == "len";
                if is_struct || is_slice {
                    self.ensure_body_ty(&fty);
                    let cty = c_type_name(&fty, self.mod_ctx);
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
                let inferred_ty = self.infer_expr_ty(expr);
                let res_ty = if !else_body.is_empty() {
                    expected_ty
                        .filter(|e| !matches!(e, IrTy::Unit))
                        .cloned()
                        .unwrap_or(inferred_ty)
                } else {
                    IrTy::Unit
                };
                let has_value = !else_body.is_empty() && !matches!(res_ty, IrTy::Unit);
                let res_tmp = if has_value {
                    self.ensure_body_ty(&res_ty);
                    let tmp = self.fresh_tmp();
                    let cty = c_type_name(&res_ty, self.mod_ctx);
                    let z = zero_init_expr(&res_ty, self.mod_ctx);
                    self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                    Some(tmp)
                } else {
                    None
                };

                let branch_exp = if has_value { Some(&res_ty) } else { None };
                self.writeln(indent, &format!("if ((uint64_t)({cval}) != 0u) {{"));
                self.scopes.push(BTreeMap::new());
                let then_val = self.lower_block_value(then_body, indent + 1, has_value, branch_exp);
                self.scopes.pop();
                if let (Some(tmp), Some((tv, tty))) = (&res_tmp, then_val) {
                    let coerced = coerce_value(&tv, &tty, &res_ty, self.mod_ctx);
                    self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                }
                if !else_body.is_empty() {
                    self.writeln(indent, "} else {");
                    self.scopes.push(BTreeMap::new());
                    let else_val =
                        self.lower_block_value(else_body, indent + 1, has_value, branch_exp);
                    self.scopes.pop();
                    if let (Some(tmp), Some((ev, ety))) = (&res_tmp, else_val) {
                        let coerced = coerce_value(&ev, &ety, &res_ty, self.mod_ctx);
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
                let (sval, s_ty) = self.lower_expr(scrutinee, indent);
                let mut inferred_ty = IrTy::Unit;
                for arm in arms {
                    let b_entry = arm
                        .binding
                        .as_ref()
                        .zip(self.match_arm_binding_ty(&s_ty, arm));
                    if let Some((bname, bty)) = b_entry {
                        let mut sc = BTreeMap::new();
                        sc.insert(bname.clone(), (bname.clone(), bty));
                        self.scopes.push(sc);
                        let t = self.infer_expr_ty(&arm.expr);
                        self.scopes.pop();
                        inferred_ty = unify_expr_tys(inferred_ty, t);
                    } else {
                        let t = self.infer_expr_ty(&arm.expr);
                        inferred_ty = unify_expr_tys(inferred_ty, t);
                    }
                }
                let res_ty = expected_ty
                    .filter(|e| !matches!(e, IrTy::Unit))
                    .cloned()
                    .unwrap_or(inferred_ty);
                let has_value = !matches!(res_ty, IrTy::Unit);
                let res_tmp = if has_value {
                    self.ensure_body_ty(&res_ty);
                    let tmp = self.fresh_tmp();
                    let cty = c_type_name(&res_ty, self.mod_ctx);
                    let z = zero_init_expr(&res_ty, self.mod_ctx);
                    self.writeln(indent, &format!("{cty} {tmp} = {z};"));
                    Some(tmp)
                } else {
                    None
                };

                let arm_exp = if has_value { Some(&res_ty) } else { None };
                match &s_ty {
                    IrTy::Option(inner_ty) => {
                        let s_cty = c_type_name(&s_ty, self.mod_ctx);
                        let s_tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{s_cty} {s_tmp} = {sval};"));
                        self.writeln(indent, &format!("switch ((uint64_t){s_tmp}.is_some) {{"));
                        let mut has_default = false;
                        for arm in arms {
                            let label = match arm.pat.as_str() {
                                "Some" => "case 1ull:",
                                "None" => "case 0ull:",
                                "_" => {
                                    has_default = true;
                                    "default:"
                                }
                                _ => continue,
                            };
                            self.writeln(indent, &format!("{label} {{"));
                            self.scopes.push(BTreeMap::new());
                            if arm.pat == "Some"
                                && let Some(b) = &arm.binding
                                && !matches!(inner_ty.as_ref(), IrTy::Unit)
                            {
                                let b_cty = c_type_name(inner_ty, self.mod_ctx);
                                let b_cname = self.fresh_local(b);
                                self.writeln(
                                    indent + 1,
                                    &format!("{b_cty} {b_cname} = {s_tmp}.value;"),
                                );
                                self.writeln(indent + 1, &format!("(void){b_cname};"));
                                if let Some(sc) = self.scopes.last_mut() {
                                    sc.insert(b.clone(), (b_cname, inner_ty.as_ref().clone()));
                                }
                            }
                            let (aval, aty) =
                                self.lower_expr_expected(&arm.expr, indent + 1, arm_exp);
                            self.scopes.pop();
                            if let Some(tmp) = &res_tmp
                                && !matches!(aty, IrTy::Unit)
                            {
                                let coerced = coerce_value(&aval, &aty, &res_ty, self.mod_ctx);
                                self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                            }
                            self.writeln(indent + 1, "break;");
                            self.writeln(indent, "}");
                        }
                        if !has_default {
                            self.writeln(indent, "default: break;");
                        }
                        self.writeln(indent, "}");
                    }
                    IrTy::Result(ok_ty, err_ty) => {
                        let s_cty = c_type_name(&s_ty, self.mod_ctx);
                        let s_tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{s_cty} {s_tmp} = {sval};"));
                        self.writeln(indent, &format!("switch ((uint64_t){s_tmp}.is_ok) {{"));
                        let mut has_default = false;
                        for arm in arms {
                            let label = match arm.pat.as_str() {
                                "Ok" => "case 1ull:",
                                "Err" => "case 0ull:",
                                "_" => {
                                    has_default = true;
                                    "default:"
                                }
                                _ => continue,
                            };
                            self.writeln(indent, &format!("{label} {{"));
                            self.scopes.push(BTreeMap::new());
                            if let Some(b) = &arm.binding {
                                let (field_name, field_ty) = if arm.pat == "Ok" {
                                    ("ok", ok_ty.as_ref())
                                } else {
                                    ("err", err_ty.as_ref())
                                };
                                if (arm.pat == "Ok" || arm.pat == "Err")
                                    && !matches!(field_ty, IrTy::Unit)
                                {
                                    let b_cty = c_type_name(field_ty, self.mod_ctx);
                                    let b_cname = self.fresh_local(b);
                                    self.writeln(
                                        indent + 1,
                                        &format!("{b_cty} {b_cname} = {s_tmp}.data.{field_name};"),
                                    );
                                    self.writeln(indent + 1, &format!("(void){b_cname};"));
                                    if let Some(sc) = self.scopes.last_mut() {
                                        sc.insert(b.clone(), (b_cname, field_ty.clone()));
                                    }
                                }
                            }
                            let (aval, aty) =
                                self.lower_expr_expected(&arm.expr, indent + 1, arm_exp);
                            self.scopes.pop();
                            if let Some(tmp) = &res_tmp
                                && !matches!(aty, IrTy::Unit)
                            {
                                let coerced = coerce_value(&aval, &aty, &res_ty, self.mod_ctx);
                                self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                            }
                            self.writeln(indent + 1, "break;");
                            self.writeln(indent, "}");
                        }
                        if !has_default {
                            self.writeln(indent, "default: break;");
                        }
                        self.writeln(indent, "}");
                    }
                    IrTy::Named(en_name)
                        if self.mod_ctx.tagged_enums.contains_key(en_name.as_str()) =>
                    {
                        let en = self.mod_ctx.tagged_enums.get(en_name.as_str()).copied();
                        let s_cty = c_type_name(&s_ty, self.mod_ctx);
                        let s_tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{s_cty} {s_tmp} = {sval};"));
                        self.writeln(indent, &format!("switch ((uint64_t){s_tmp}.tag) {{"));
                        let mut has_default = false;
                        for arm in arms {
                            if arm.pat == "_" {
                                if has_default {
                                    continue;
                                }
                                has_default = true;
                                self.writeln(indent, "default: {");
                                self.scopes.push(BTreeMap::new());
                                let (aval, aty) =
                                    self.lower_expr_expected(&arm.expr, indent + 1, arm_exp);
                                self.scopes.pop();
                                if let Some(tmp) = &res_tmp
                                    && !matches!(aty, IrTy::Unit)
                                {
                                    let coerced = coerce_value(&aval, &aty, &res_ty, self.mod_ctx);
                                    self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                                }
                                self.writeln(indent + 1, "break;");
                                self.writeln(indent, "}");
                                continue;
                            }
                            let Some(en_ref) = en else { continue };
                            let Some((idx, var)) = en_ref
                                .variants
                                .iter()
                                .enumerate()
                                .find(|(_, v)| v.name == arm.pat)
                            else {
                                continue;
                            };
                            self.writeln(indent, &format!("case {idx}ull: {{"));
                            self.scopes.push(BTreeMap::new());
                            if let Some(b) = &arm.binding
                                && let Some(pty) = &var.payload
                                && !matches!(pty, IrTy::Unit)
                            {
                                let b_cty = c_type_name(pty, self.mod_ctx);
                                let b_cname = self.fresh_local(b);
                                self.writeln(
                                    indent + 1,
                                    &format!("{b_cty} {b_cname} = {s_tmp}.data.{};", var.name),
                                );
                                self.writeln(indent + 1, &format!("(void){b_cname};"));
                                if let Some(sc) = self.scopes.last_mut() {
                                    sc.insert(b.clone(), (b_cname, pty.clone()));
                                }
                            }
                            let (aval, aty) =
                                self.lower_expr_expected(&arm.expr, indent + 1, arm_exp);
                            self.scopes.pop();
                            if let Some(tmp) = &res_tmp
                                && !matches!(aty, IrTy::Unit)
                            {
                                let coerced = coerce_value(&aval, &aty, &res_ty, self.mod_ctx);
                                self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                            }
                            self.writeln(indent + 1, "break;");
                            self.writeln(indent, "}");
                        }
                        if !has_default {
                            self.writeln(indent, "default: break;");
                        }
                        self.writeln(indent, "}");
                    }
                    _ => {
                        let s_tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("uint64_t {s_tmp} = (uint64_t)({sval});"));
                        self.writeln(indent, &format!("switch ({s_tmp}) {{"));
                        let mut seen_cases = BTreeSet::new();
                        let mut has_default = false;
                        for arm in arms {
                            let label = if arm.pat == "_" {
                                if has_default {
                                    continue;
                                }
                                has_default = true;
                                "default:".to_owned()
                            } else if let Some(val) = self.resolve_pattern_u64(&arm.pat) {
                                if !seen_cases.insert(val) {
                                    continue;
                                }
                                format!("case {val}ull:")
                            } else {
                                continue;
                            };
                            self.writeln(indent, &format!("{label} {{"));
                            let (aval, aty) =
                                self.lower_expr_expected(&arm.expr, indent + 1, arm_exp);
                            if let Some(tmp) = &res_tmp
                                && !matches!(aty, IrTy::Unit)
                            {
                                let coerced = coerce_value(&aval, &aty, &res_ty, self.mod_ctx);
                                self.writeln(indent + 1, &format!("{tmp} = {coerced};"));
                            }
                            self.writeln(indent + 1, "break;");
                            self.writeln(indent, "}");
                        }
                        if !has_default {
                            self.writeln(indent, "default: break;");
                        }
                        self.writeln(indent, "}");
                    }
                }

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
                let _ = self.lower_block_value(body, indent + 1, false, None);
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
            Expr::Try(inner, _) => {
                let (ival, ity) = self.lower_expr(inner, indent);
                let cty = c_type_name(&ity, self.mod_ctx);
                match ity {
                    IrTy::Option(ok_ty) => {
                        let tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{cty} {tmp} = {ival};"));
                        self.writeln(indent, &format!("if ({tmp}.is_some == 0u) {{"));
                        if let IrTy::Option(_) = self.ret_ty {
                            let r_ty = self.ret_ty.clone();
                            self.ensure_body_ty(&r_ty);
                            let r_cty = c_type_name(&r_ty, self.mod_ctx);
                            let e_tmp = self.fresh_tmp();
                            self.writeln(indent + 1, &format!("{r_cty} {e_tmp} = {{0}};"));
                            self.emit_ensures_checks(Some(&e_tmp), indent + 1);
                            self.writeln(indent + 1, &format!("return {e_tmp};"));
                        } else {
                            self.writeln(indent + 1, "sn_trap();");
                        }
                        self.writeln(indent, "}");
                        if matches!(ok_ty.as_ref(), IrTy::Unit) {
                            ("0u".to_owned(), IrTy::Unit)
                        } else {
                            let v_cty = c_type_name(&ok_ty, self.mod_ctx);
                            let v_tmp = self.fresh_tmp();
                            self.writeln(indent, &format!("{v_cty} {v_tmp} = {tmp}.value;"));
                            (v_tmp, (*ok_ty).clone())
                        }
                    }
                    IrTy::Result(ok_ty, err_ty) => {
                        let tmp = self.fresh_tmp();
                        self.writeln(indent, &format!("{cty} {tmp} = {ival};"));
                        self.writeln(indent, &format!("if ({tmp}.is_ok == 0u) {{"));
                        if let IrTy::Result(_, ret_err) = self.ret_ty.clone() {
                            let r_ty = self.ret_ty.clone();
                            self.ensure_body_ty(&r_ty);
                            let r_cty = c_type_name(&r_ty, self.mod_ctx);
                            let e_tmp = self.fresh_tmp();
                            self.writeln(indent + 1, &format!("{r_cty} {e_tmp} = {{0}};"));
                            self.writeln(indent + 1, &format!("{e_tmp}.is_ok = 0u;"));
                            if !matches!(err_ty.as_ref(), IrTy::Unit)
                                && !matches!(ret_err.as_ref(), IrTy::Unit)
                            {
                                let err_expr = format!("{tmp}.data.err");
                                let coerced =
                                    coerce_value(&err_expr, &err_ty, &ret_err, self.mod_ctx);
                                self.writeln(indent + 1, &format!("{e_tmp}.data.err = {coerced};"));
                            }
                            self.emit_ensures_checks(Some(&e_tmp), indent + 1);
                            self.writeln(indent + 1, &format!("return {e_tmp};"));
                        } else {
                            self.writeln(indent + 1, "sn_trap();");
                        }
                        self.writeln(indent, "}");
                        if matches!(ok_ty.as_ref(), IrTy::Unit) {
                            ("0u".to_owned(), IrTy::Unit)
                        } else {
                            let v_cty = c_type_name(&ok_ty, self.mod_ctx);
                            let v_tmp = self.fresh_tmp();
                            self.writeln(indent, &format!("{v_cty} {v_tmp} = {tmp}.data.ok;"));
                            (v_tmp, (*ok_ty).clone())
                        }
                    }
                    other => {
                        self.errors.push(Diagnostic {
                            code: "C11_BAD_TRY".to_owned(),
                            file: self.file_path.to_owned(),
                            span: Span::single(1, 1),
                            fn_name: self.fn_name.to_owned(),
                            message: format!(
                                "Unsupported '?' operand type in C11 emit: {other:?}."
                            ),
                            fix_kind: FixKind::Mechanical,
                            delta: String::new(),
                        });
                        (ival, other)
                    }
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let (rval, rty) = self.lower_expr(receiver, indent);
                if matches!(rty, IrTy::Handle(_)) {
                    match method.as_str() {
                        "index" => {
                            let tmp = self.fresh_tmp();
                            self.writeln(
                                indent,
                                &format!(
                                    "uint32_t {tmp} = (uint32_t)((uint64_t)({rval}) & 0xFFFFFFFFull);"
                                ),
                            );
                            return (tmp, IrTy::U32);
                        }
                        "generation" => {
                            let tmp = self.fresh_tmp();
                            self.writeln(
                                indent,
                                &format!("uint32_t {tmp} = (uint32_t)((uint64_t)({rval}) >> 32u);"),
                            );
                            return (tmp, IrTy::U32);
                        }
                        "is_valid" => {
                            let tmp = self.fresh_tmp();
                            self.writeln(
                                indent,
                                &format!(
                                    "uint8_t {tmp} = (uint8_t)(((uint64_t)({rval}) >> 32u) != 0u ? 1u : 0u);"
                                ),
                            );
                            return (tmp, IrTy::Bool);
                        }
                        _ => {}
                    }
                }
                for a in args {
                    let _ = self.lower_expr(a, indent);
                }
                self.errors.push(Diagnostic {
                    code: "C11_BAD_METHOD".to_owned(),
                    file: self.file_path.to_owned(),
                    span: Span::single(1, 1),
                    fn_name: self.fn_name.to_owned(),
                    message: format!(
                        "Unsupported method call '{method}' on type {rty:?} in C11 emit."
                    ),
                    fix_kind: FixKind::Mechanical,
                    delta: String::new(),
                });
                ("0u".to_owned(), IrTy::U64)
            }
            Expr::Borrow { is_mut, target, .. } => {
                let (ptr_expr, inner_ty) = self.lower_lvalue_ptr(target, indent);
                (
                    ptr_expr,
                    IrTy::Ref {
                        is_mut: *is_mut,
                        inner: Box::new(inner_ty),
                    },
                )
            }
            Expr::Index { target, index, .. } => {
                if let Expr::Ident(vname, _) = target.as_ref()
                    && let Some((cname, IrTy::Ref { inner, .. })) = self.lookup_var(vname)
                    && let IrTy::Array(elem_ty, len) = *inner
                {
                    let (ival, _) = self.lower_expr(index, indent);
                    let idx_tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("uint64_t {idx_tmp} = (uint64_t)({ival});"));
                    self.writeln(
                        indent,
                        &format!("if ({idx_tmp} >= {len}u) {{ sn_trap(); }}"),
                    );
                    if len == 0 || matches!(elem_ty.as_ref(), IrTy::Unit) {
                        return ("0u".to_owned(), IrTy::Unit);
                    }
                    self.ensure_body_ty(&elem_ty);
                    let e_cty = c_type_name(&elem_ty, self.mod_ctx);
                    let out_tmp = self.fresh_tmp();
                    self.writeln(
                        indent,
                        &format!("{e_cty} {out_tmp} = ({cname})->data[(size_t){idx_tmp}];"),
                    );
                    return (out_tmp, (*elem_ty).clone());
                }
                let (tval, tty) = self.lower_expr(target, indent);
                let (ival, _) = self.lower_expr(index, indent);
                if let IrTy::Array(elem_ty, len) = tty {
                    let idx_tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("uint64_t {idx_tmp} = (uint64_t)({ival});"));
                    self.writeln(
                        indent,
                        &format!("if ({idx_tmp} >= {len}u) {{ sn_trap(); }}"),
                    );
                    if len == 0 || matches!(elem_ty.as_ref(), IrTy::Unit) {
                        ("0u".to_owned(), IrTy::Unit)
                    } else {
                        self.ensure_body_ty(&elem_ty);
                        let e_cty = c_type_name(&elem_ty, self.mod_ctx);
                        let out_tmp = self.fresh_tmp();
                        self.writeln(
                            indent,
                            &format!("{e_cty} {out_tmp} = ({tval}).data[(size_t){idx_tmp}];"),
                        );
                        (out_tmp, (*elem_ty).clone())
                    }
                } else {
                    ("0u".to_owned(), IrTy::U64)
                }
            }
        }
    }

    fn lower_lvalue_ptr(&mut self, target: &Expr, indent: usize) -> (String, IrTy) {
        match target {
            Expr::Ident(name, _) => {
                if let Some((cname, cty)) = self.lookup_var(name) {
                    if let IrTy::Ref { inner, .. } = cty {
                        return (cname, *inner);
                    }
                    return (format!("&{cname}"), cty);
                }
                ("NULL".to_owned(), IrTy::U64)
            }
            Expr::Field {
                target: base, name, ..
            } => {
                let (bptr, bty) = self.lower_lvalue_ptr(base, indent);
                let fty = self.resolve_field_ty(&bty, name);
                (format!("(&({bptr})->{name})"), fty)
            }
            Expr::Index {
                target: base,
                index,
                ..
            } => {
                let (bptr, bty) = self.lower_lvalue_ptr(base, indent);
                let (ival, _) = self.lower_expr(index, indent);
                if let IrTy::Array(elem_ty, len) = bty {
                    let idx_tmp = self.fresh_tmp();
                    self.writeln(indent, &format!("uint64_t {idx_tmp} = (uint64_t)({ival});"));
                    self.writeln(
                        indent,
                        &format!("if ({idx_tmp} >= {len}u) {{ sn_trap(); }}"),
                    );
                    (format!("(&({bptr})->data[(size_t){idx_tmp}])"), *elem_ty)
                } else {
                    (bptr, IrTy::U64)
                }
            }
            other => {
                let (val, ty) = self.lower_expr(other, indent);
                self.ensure_body_ty(&ty);
                let cty = c_type_name(&ty, self.mod_ctx);
                let tmp = self.fresh_tmp();
                self.writeln(indent, &format!("{cty} {tmp} = {val};"));
                (format!("&{tmp}"), ty)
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

/// Replaces `K-INV-12` secret spans in `raw` with `"[REDACTED:K-INV-12]"` while keeping context.
pub fn redact_secret_spans(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let rest = &raw[cursor..];
        let mut earliest: Option<(usize, &str)> = None;
        for prefix in SECRET_DIAGNOSTIC_PREFIXES {
            if let Some(pos) = rest.find(prefix) {
                match earliest {
                    None => earliest = Some((pos, prefix)),
                    Some((best, _)) if pos < best => earliest = Some((pos, prefix)),
                    _ => {}
                }
            }
        }
        let Some((rel_start, prefix)) = earliest else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..rel_start]);
        let after_prefix = &rest[rel_start + prefix.len()..];
        let span_end_rel = if prefix == "-----BEGIN " {
            if let Some(end_marker) = after_prefix.find("-----END ") {
                let tail = &after_prefix[end_marker + "-----END ".len()..];
                if let Some(close_dashes) = tail.find("-----") {
                    rel_start
                        + prefix.len()
                        + end_marker
                        + "-----END ".len()
                        + close_dashes
                        + "-----".len()
                } else {
                    rest.len()
                }
            } else {
                rest.len()
            }
        } else {
            let stop = after_prefix
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '\'' | '"' | ',' | ';' | ')' | ']' | '}')
                })
                .unwrap_or(after_prefix.len());
            rel_start + prefix.len() + stop
        };
        out.push_str("[REDACTED:K-INV-12]");
        cursor += span_end_rel;
    }
    out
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

/// Resolves a 1-based line inside emitted `<crate>.c` back to its narrowest `.sn` source entry.
pub fn lookup_trap_by_c_line(yaml: &str, c_line: u32) -> Result<SourceMapEntry, String> {
    let entries = parse_source_map_yaml(yaml)?;
    entries
        .into_iter()
        .filter(|entry| entry.c_start_line <= c_line && c_line <= entry.c_end_line)
        .min_by_key(|entry| entry.c_end_line.saturating_sub(entry.c_start_line))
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
    if let Some(dwarf) = &artifacts.dwarf_sections {
        crate::dwarf::write_dwarf_v5_files(dwarf, out_dir, crate_name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c11_state_dispatch_chunks_over_1023_cases() {
        let blocks: Vec<String> = (0..1025)
            .map(|i| {
                format!(
                    "            sn_frame.state = {}u;\n            break;\n",
                    i + 1
                )
            })
            .collect();
        let mut out = String::new();
        emit_state_dispatch(&blocks, &mut out);
        assert_eq!(out.matches("switch (sn_frame.state)").count(), 2);
        assert!(out.contains("if (sn_frame.state < 1023u)"));
        assert!(out.contains("else if (sn_frame.state < 1025u)"));
        assert!(out.contains("case 1022u:"));
        assert!(out.contains("case 1023u:"));
        assert!(out.contains("case 1024u:"));
    }
}
