//! Typed SSA IR, static invariant checks (`SN-IR-01`..`SN-IR-05`), and Tarjan SCC memoization.

use crate::frontend::{BinOp, Diagnostic, Effect, Expr, FixKind, Module, Span, Stmt, Ty};
use crate::sha256::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};

/// Typed basic-block index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u32);

/// Typed SSA value index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ValueId(pub u32);

/// Lexical arena region identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionId {
    FrameArena,
    CallerArena,
    HeapPool,
}

/// Sorted effect bitset matching the 8 Wave 0 effects (`specs/sn.md` §3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectSet(pub u16);

impl EffectSet {
    pub fn from_slice(effects: &[Effect]) -> Self {
        let mut bits = 0u16;
        for e in effects {
            bits |= Self::bit(*e);
        }
        Self(bits)
    }

    pub fn insert(&mut self, effect: Effect) {
        self.0 |= Self::bit(effect);
    }

    pub fn union_with(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn contains(self, effect: Effect) -> bool {
        (self.0 & Self::bit(effect)) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn has_yielding(self) -> bool {
        self.contains(Effect::Io)
            || self.contains(Effect::Timer)
            || self.contains(Effect::Task)
            || self.contains(Effect::BlockFfi)
    }

    pub fn to_vec(self) -> Vec<Effect> {
        let all = [
            Effect::Alloc,
            Effect::BlockFfi,
            Effect::Entropy,
            Effect::Io,
            Effect::PqcKem,
            Effect::PqcSign,
            Effect::Task,
            Effect::Timer,
        ];
        let mut out = Vec::new();
        for e in all {
            if self.contains(e) {
                out.push(e);
            }
        }
        out
    }

    fn bit(e: Effect) -> u16 {
        match e {
            Effect::Alloc => 1 << 0,
            Effect::BlockFfi => 1 << 1,
            Effect::Entropy => 1 << 2,
            Effect::Io => 1 << 3,
            Effect::PqcKem => 1 << 4,
            Effect::PqcSign => 1 << 5,
            Effect::Task => 1 << 6,
            Effect::Timer => 1 << 7,
        }
    }
}

/// Resolved IR type with static byte size and alignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrTy {
    Unit,
    Bool,
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
    Str,
    Bytes,
    SecretHandle,
    Option(Box<IrTy>),
    Result(Box<IrTy>, Box<IrTy>),
    Array(Box<IrTy>, usize),
    Named(String),
}

impl IrTy {
    pub fn from_surface(ty: &Ty) -> Self {
        match ty {
            Ty::Named(n) => match n.as_str() {
                "Unit" => Self::Unit,
                "Bool" => Self::Bool,
                "U8" => Self::U8,
                "U16" => Self::U16,
                "U32" => Self::U32,
                "U64" => Self::U64,
                "I8" => Self::I8,
                "I16" => Self::I16,
                "I32" => Self::I32,
                "I64" => Self::I64,
                "F32" => Self::F32,
                "F64" => Self::F64,
                "Str" => Self::Str,
                "Bytes" => Self::Bytes,
                "Secret" => Self::SecretHandle,
                other => Self::Named(other.to_owned()),
            },
            Ty::Generic(n, _) if n == "Secret" => Self::SecretHandle,
            Ty::Generic(n, args) if n == "Option" && args.len() == 1 => {
                Self::Option(Box::new(Self::from_surface(&args[0])))
            }
            Ty::Generic(n, args) if n == "Result" && args.len() == 2 => Self::Result(
                Box::new(Self::from_surface(&args[0])),
                Box::new(Self::from_surface(&args[1])),
            ),
            Ty::Generic(n, _) => Self::Named(n.clone()),
            Ty::Array(inner, len) => Self::Array(Box::new(Self::from_surface(inner)), *len),
        }
    }

    pub fn c_name(&self) -> &'static str {
        match self {
            Self::Unit => "void",
            Self::Bool => "uint8_t",
            Self::U8 => "uint8_t",
            Self::I8 => "int8_t",
            Self::U16 => "uint16_t",
            Self::I16 => "int16_t",
            Self::U32 => "uint32_t",
            Self::I32 => "int32_t",
            Self::U64 | Self::SecretHandle => "uint64_t",
            Self::I64 => "int64_t",
            Self::F32 => "float",
            Self::F64 => "double",
            Self::Str | Self::Bytes => "srx_slice_t",
            Self::Option(_) | Self::Result(_, _) | Self::Array(_, _) | Self::Named(_) => "uint64_t",
        }
    }

    /// Deterministic identifier-safe type mangling used for C typedefs and signature hashes.
    pub fn mangle(&self) -> String {
        match self {
            Self::Unit => "unit".to_owned(),
            Self::Bool => "bool".to_owned(),
            Self::U8 => "u8".to_owned(),
            Self::I8 => "i8".to_owned(),
            Self::U16 => "u16".to_owned(),
            Self::I16 => "i16".to_owned(),
            Self::U32 => "u32".to_owned(),
            Self::I32 => "i32".to_owned(),
            Self::U64 => "u64".to_owned(),
            Self::I64 => "i64".to_owned(),
            Self::F32 => "f32".to_owned(),
            Self::F64 => "f64".to_owned(),
            Self::Str => "str".to_owned(),
            Self::Bytes => "bytes".to_owned(),
            Self::SecretHandle => "secret".to_owned(),
            Self::Option(inner) => format!("opt_{}", inner.mangle()),
            Self::Result(ok, err) => format!("res_{}_{}", ok.mangle(), err.mangle()),
            Self::Array(inner, len) => format!("arr_{}_{len}", inner.mangle()),
            Self::Named(n) => n.clone(),
        }
    }

    pub fn byte_size(&self) -> usize {
        match self {
            Self::Unit => 0,
            Self::Bool | Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 | Self::SecretHandle | Self::Named(_) => 8,
            Self::Str | Self::Bytes => 16,
            Self::Option(_) | Self::Result(_, _) | Self::Array(_, _) => 8,
        }
    }

    pub fn align(&self) -> usize {
        match self {
            Self::Str | Self::Bytes => 4,
            _ => self.byte_size().clamp(1, 8),
        }
    }

    /// Computes exact ISO C11 `(size, align)` matching `c11.rs` typedef layouts.
    pub fn layout_of(&self, type_layouts: &BTreeMap<String, (usize, usize)>) -> (usize, usize) {
        match self {
            Self::Named(n) => type_layouts
                .get(n)
                .copied()
                .unwrap_or((self.byte_size(), self.align())),
            Self::Array(inner, len) => {
                if *len == 0 || matches!(inner.as_ref(), Self::Unit) {
                    (1, 1)
                } else {
                    let (isz, ial) = inner.layout_of(type_layouts);
                    let size = isz.saturating_mul(*len).max(1);
                    (align_up(size, ial), ial)
                }
            }
            Self::Option(inner) => {
                if matches!(inner.as_ref(), Self::Unit) {
                    (1, 1)
                } else {
                    let (isz, ial) = inner.layout_of(type_layouts);
                    let off = align_up(1, ial);
                    (align_up(off.saturating_add(isz), ial), ial)
                }
            }
            Self::Result(ok, err) => {
                let mut u_size = 0usize;
                let mut u_align = 1usize;
                if !matches!(ok.as_ref(), Self::Unit) {
                    let (sz, al) = ok.layout_of(type_layouts);
                    u_size = u_size.max(sz);
                    u_align = u_align.max(al);
                }
                if !matches!(err.as_ref(), Self::Unit) {
                    let (sz, al) = err.layout_of(type_layouts);
                    u_size = u_size.max(sz);
                    u_align = u_align.max(al);
                }
                if u_size == 0 {
                    (1, 1)
                } else {
                    let off = align_up(1, u_align);
                    (align_up(off.saturating_add(u_size), u_align), u_align)
                }
            }
            other => (other.byte_size(), other.align()),
        }
    }
}

fn align_up(val: usize, align: usize) -> usize {
    let a = align.max(1);
    let rem = val % a;
    if rem == 0 { val } else { val + (a - rem) }
}

/// SSA instruction (Wave 0 subset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Instr {
    ConstInt {
        dst: ValueId,
        val: i64,
    },
    ConstBool {
        dst: ValueId,
        val: bool,
    },
    BinWrap {
        dst: ValueId,
        op: BinOp,
        lhs: ValueId,
        rhs: ValueId,
    },
    Call {
        dst: ValueId,
        callee: String,
        args: Vec<ValueId>,
    },
    CallEffect {
        dst: ValueId,
        callee: String,
        effect: EffectSet,
    },
    AllocArena {
        dst: ValueId,
        region: RegionId,
        bytes: usize,
    },
    CtEq {
        dst: ValueId,
        lhs: ValueId,
        rhs: ValueId,
    },
}

/// Block terminator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Terminator {
    Jump(BlockId),
    Yield { resume: BlockId },
    Trap(&'static str),
    Return(Option<ValueId>),
}

/// Lowered struct field descriptor for `ModuleSeam` header emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructFieldIr {
    pub name: String,
    pub ty: IrTy,
    pub offset: usize,
}

/// Lowered struct descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructIr {
    pub is_pub: bool,
    pub name: String,
    pub fields: Vec<StructFieldIr>,
    pub size: usize,
    pub align: usize,
}

/// Lowered function frame layout (supports disjoint sibling sub-frame union overlapping).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameLayout {
    pub frame_bytes: usize,
    pub align: usize,
    pub subframe_unions: Vec<(String, usize)>,
    pub live_offsets: Vec<(String, usize)>,
}

/// Lowered `extern fn` descriptor for C11 prototype emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternIr {
    pub name: String,
    pub params: Vec<(String, IrTy)>,
    pub ret_ty: IrTy,
    pub effects: EffectSet,
}

/// Lowered enum variant descriptor (supports unit and payload variants).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumVariantIr {
    pub name: String,
    pub payload: Option<IrTy>,
}

/// Lowered enum descriptor for C11 tag enum or tagged-union struct emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumIr {
    pub is_pub: bool,
    pub name: String,
    pub variants: Vec<EnumVariantIr>,
    pub has_payloads: bool,
    pub size: usize,
    pub align: usize,
    pub data_offset: usize,
}

/// Lowered module constant descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstIr {
    pub is_pub: bool,
    pub name: String,
    pub ty: IrTy,
    pub value: Expr,
}

/// Lowered function IR with deterministic hashes and memoized SCC summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnIr {
    pub id: u32,
    pub is_pub: bool,
    pub is_crypto_leaf: bool,
    pub name: String,
    pub params: Vec<(String, IrTy, bool)>,
    pub ret_ty: IrTy,
    pub ret_is_secret: bool,
    pub declared_effects: EffectSet,
    pub inferred_effects: EffectSet,
    pub instrs: Vec<Instr>,
    pub terminator: Terminator,
    pub body: Vec<Stmt>,
    pub frame_layout: FrameLayout,
    pub span: Span,
    pub body_hash: String,
    pub sig_hash: String,
    pub dep_env_hash: String,
    pub has_yield: bool,
    pub body_callees: Vec<String>,
}

/// Lowered module IR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleIr {
    pub module_path: String,
    pub source_hash: String,
    pub structs: Vec<StructIr>,
    pub enums: Vec<EnumIr>,
    pub consts: Vec<ConstIr>,
    pub externs: Vec<ExternIr>,
    pub functions: Vec<FnIr>,
    pub extern_effects: BTreeMap<String, EffectSet>,
    pub dep_edges: Vec<(String, String)>,
    pub scc_summaries: Vec<SccSummary>,
}

/// Tarjan SCC memoization summary (`SN-IR-05`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SccSummary {
    pub members: Vec<String>,
    pub sig_hash: String,
    pub inferred_effect_hash: String,
    pub inferred_frame_bytes: usize,
}

fn make_diag(
    code: &str,
    file: &str,
    span: Span,
    fn_name: &str,
    msg: String,
    fix_kind: FixKind,
) -> Diagnostic {
    Diagnostic {
        code: code.to_owned(),
        file: file.to_owned(),
        span,
        fn_name: fn_name.to_owned(),
        message: msg,
        fix_kind,
        delta: String::new(),
    }
}

/// Lowers AST to typed SSA IR and checks `SN-IR-01`..`SN-IR-05`.
pub fn lower_and_check(module: &Module, raw_source: &str) -> Result<ModuleIr, Vec<Diagnostic>> {
    let mut errs = Vec::new();
    let mut extern_effects = BTreeMap::new();
    let mut externs = Vec::new();
    for ex in &module.externs {
        let eff = EffectSet::from_slice(&ex.effects);
        extern_effects.insert(ex.name.clone(), eff);
        externs.push(ExternIr {
            name: ex.name.clone(),
            params: ex
                .params
                .iter()
                .map(|p| (p.name.clone(), IrTy::from_surface(&p.ty)))
                .collect(),
            ret_ty: IrTy::from_surface(&ex.ret_ty),
            effects: eff,
        });
    }

    let mut type_layouts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut enums = Vec::new();
    // Payload-free enums keep 8-byte scalar layout for ABI backward compatibility.
    for en in &module.enums {
        if en.variants.iter().all(|v| v.payload.is_none()) {
            type_layouts.insert(en.name.clone(), (8, 8));
            enums.push(EnumIr {
                is_pub: en.is_pub,
                name: en.name.clone(),
                variants: en
                    .variants
                    .iter()
                    .map(|v| EnumVariantIr {
                        name: v.name.clone(),
                        payload: None,
                    })
                    .collect(),
                has_payloads: false,
                size: 8,
                align: 8,
                data_offset: 0,
            });
        }
    }

    let consts: Vec<ConstIr> = module
        .consts
        .iter()
        .map(|c| ConstIr {
            is_pub: c.is_pub,
            name: c.name.clone(),
            ty: IrTy::from_surface(&c.ty),
            value: c.value.clone(),
        })
        .collect();

    let mut structs = Vec::new();
    for s in &module.structs {
        let mut offset = 0usize;
        let mut max_align = 1usize;
        let mut fields = Vec::new();
        for f in &s.fields {
            if f.ty.contains_secret() {
                errs.push(make_diag(
                    "SN_INV_01",
                    &module.file,
                    s.span,
                    &s.name,
                    format!(
                        "Struct '{}' field '{}' stores Secret<T> plaintext directly.",
                        s.name, f.name
                    ),
                    FixKind::PqcUnsafe,
                ));
            }
            let ir_ty = IrTy::from_surface(&f.ty);
            let (size, align) = ir_ty.layout_of(&type_layouts);
            max_align = max_align.max(align);
            offset = align_up(offset, align);
            fields.push(StructFieldIr {
                name: f.name.clone(),
                ty: ir_ty,
                offset,
            });
            offset += size;
        }
        offset = align_up(offset, max_align);
        let final_size = offset.max(1);
        type_layouts.insert(s.name.clone(), (final_size, max_align));
        structs.push(StructIr {
            is_pub: s.is_pub,
            name: s.name.clone(),
            fields,
            size: final_size,
            align: max_align,
        });
    }

    // Lower tagged enums (enums carrying at least one payload variant) after structs so struct payloads resolve cleanly.
    for en in &module.enums {
        if en.variants.iter().all(|v| v.payload.is_none()) {
            continue;
        }
        let mut variants = Vec::new();
        let mut u_size = 0usize;
        let mut u_align = 1usize;
        for v in &en.variants {
            let payload_ir = v.payload.as_ref().map(|pty| {
                if pty.contains_secret() {
                    errs.push(make_diag(
                        "SN_INV_01",
                        &module.file,
                        en.span,
                        &en.name,
                        format!(
                            "Enum '{}' variant '{}' stores Secret<T> plaintext directly.",
                            en.name, v.name
                        ),
                        FixKind::PqcUnsafe,
                    ));
                }
                let ir_ty = IrTy::from_surface(pty);
                if !matches!(ir_ty, IrTy::Unit) {
                    let (sz, al) = ir_ty.layout_of(&type_layouts);
                    u_size = u_size.max(sz);
                    u_align = u_align.max(al);
                }
                ir_ty
            });
            variants.push(EnumVariantIr {
                name: v.name.clone(),
                payload: payload_ir,
            });
        }
        let struct_align = u_align.max(4);
        let data_offset = align_up(4, u_align);
        let size = if u_size == 0 {
            4
        } else {
            align_up(data_offset.saturating_add(u_size), struct_align)
        };
        type_layouts.insert(en.name.clone(), (size, struct_align));
        enums.push(EnumIr {
            is_pub: en.is_pub,
            name: en.name.clone(),
            variants,
            has_payloads: true,
            size,
            align: struct_align,
            data_offset,
        });
    }

    let mut declared_map = BTreeMap::new();
    for f in &module.functions {
        if f.is_pub && f.effects.is_none() {
            errs.push(make_diag(
                "SN_IR_01",
                &module.file,
                f.span,
                &f.name,
                format!(
                    "Public function '{}' must declare an explicit effect row '! {{...}}'.",
                    f.name
                ),
                FixKind::SignatureWidening,
            ));
        }
        let eff = f
            .effects
            .as_deref()
            .map(EffectSet::from_slice)
            .unwrap_or_default();
        declared_map.insert(f.name.clone(), eff);
    }

    let mut functions = Vec::new();
    let mut dep_edges = Vec::new();
    for (idx, f) in module.functions.iter().enumerate() {
        let mut secrets = BTreeSet::new();
        let mut params = Vec::new();
        for p in &f.params {
            let is_sec = p.ty.contains_secret();
            if is_sec {
                secrets.insert(p.name.clone());
            }
            params.push((p.name.clone(), IrTy::from_surface(&p.ty), is_sec));
        }
        let mut callees = Vec::new();
        let mut inferred = f
            .effects
            .as_deref()
            .map(EffectSet::from_slice)
            .unwrap_or_default();
        let mut active_locks = 0usize;
        let mut instrs = Vec::new();
        let mut next_val = 0u32;
        let mut frame_bytes = 0usize;
        let mut subframe_unions = Vec::new();
        let mut live_offsets = Vec::new();

        for st in &f.body {
            match st {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span: _,
                } => {
                    let mut val_is_secret = ty.as_ref().is_some_and(Ty::contains_secret);
                    if let Expr::Ident(id, _) = value
                        && secrets.contains(id)
                    {
                        val_is_secret = true;
                    }
                    if name.contains("lock") || name.contains("guard") {
                        active_locks += 1;
                    }
                    if val_is_secret {
                        secrets.insert(name.clone());
                    } else {
                        let off = frame_bytes;
                        live_offsets.push((name.clone(), off));
                        frame_bytes += 8;
                    }
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    instrs.push(Instr::AllocArena {
                        dst: ValueId(next_val),
                        region: RegionId::FrameArena,
                        bytes: 8,
                    });
                    next_val += 1;
                }
                Stmt::Assign {
                    name,
                    fields: _,
                    op: _,
                    value,
                    span,
                } => {
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    if secrets.contains(name) || expr_is_secret(value, &secrets) {
                        errs.push(make_diag(
                            "SN_INV_01",
                            &module.file,
                            *span,
                            &f.name,
                            format!(
                                "Reassigning or aliasing Secret<T> variable '{name}' is forbidden (SN-INV-01)."
                            ),
                            FixKind::PqcUnsafe,
                        ));
                    }
                }
                Stmt::IndexAssign {
                    name,
                    index,
                    op: _,
                    value,
                    span,
                } => {
                    check_expr(
                        index,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    if secrets.contains(name) || expr_is_secret(value, &secrets) {
                        errs.push(make_diag(
                            "SN_INV_01",
                            &module.file,
                            *span,
                            &f.name,
                            format!(
                                "Indexing or assigning Secret<T> variable '{name}' is forbidden (SN-INV-01)."
                            ),
                            FixKind::PqcUnsafe,
                        ));
                    }
                }
                Stmt::While { cond, body, .. } => {
                    check_expr(
                        cond,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    let mut nested_secrets = secrets.clone();
                    check_nested_stmts(
                        body,
                        &module.file,
                        &f.name,
                        &mut nested_secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                }
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                    span,
                } => {
                    check_expr(
                        start,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    check_expr(
                        end,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    if expr_is_secret(start, &secrets) || expr_is_secret(end, &secrets) {
                        errs.push(make_diag(
                            "SN_INV_01",
                            &module.file,
                            *span,
                            &f.name,
                            "For-range bounds cannot use Secret<T> (SN-INV-01).".to_owned(),
                            FixKind::PqcUnsafe,
                        ));
                    }
                    let mut loop_secrets = secrets.clone();
                    loop_secrets.remove(var);
                    check_nested_stmts(
                        body,
                        &module.file,
                        &f.name,
                        &mut loop_secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                }
                Stmt::Return { value, .. } => {
                    if let Some(e) = value {
                        check_expr(
                            e,
                            &module.file,
                            &f.name,
                            &secrets,
                            active_locks,
                            &extern_effects,
                            &declared_map,
                            &mut inferred,
                            &mut callees,
                            &mut subframe_unions,
                            &mut errs,
                        );
                    }
                }
                Stmt::Expr(e) => {
                    if let Expr::Call { callee, .. } = e
                        && (callee == "unlock" || callee == "drop_guard")
                    {
                        active_locks = active_locks.saturating_sub(1);
                    }
                    check_expr(
                        e,
                        &module.file,
                        &f.name,
                        &secrets,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &mut inferred,
                        &mut callees,
                        &mut subframe_unions,
                        &mut errs,
                    );
                    let _ = span_of_expr(e);
                }
            }
        }

        // Overlap disjoint sibling call sub-frames using max union size.
        let union_max = subframe_unions.iter().map(|(_, s)| *s).max().unwrap_or(0);
        frame_bytes += union_max;

        let declared = declared_map.get(&f.name).copied().unwrap_or_default();
        if f.is_pub && (inferred.0 & !declared.0) != 0 {
            let missing: Vec<&'static str> = EffectSet(inferred.0 & !declared.0)
                .to_vec()
                .into_iter()
                .map(Effect::as_str)
                .collect();
            errs.push(make_diag(
                "EFF_LEAK",
                &module.file,
                f.span,
                &f.name,
                format!(
                    "Function '{}' uses undeclared effects: {}.",
                    f.name,
                    missing.join(", ")
                ),
                FixKind::SignatureWidening,
            ));
        }

        for c in &callees {
            dep_edges.push((f.name.clone(), c.clone()));
        }

        let sig_text = format!(
            "{}:{:?}->{}:{}",
            f.name,
            params
                .iter()
                .map(|(_, t, _)| t.mangle())
                .collect::<Vec<_>>(),
            IrTy::from_surface(&f.ret_ty).mangle(),
            declared.0
        );
        let body_text = format!("{:?}", f.body);
        let dep_text = callees.join(",");
        let has_yield = inferred.has_yielding();
        let terminator = if has_yield {
            Terminator::Yield { resume: BlockId(1) }
        } else {
            Terminator::Return(if next_val > 0 {
                Some(ValueId(next_val - 1))
            } else {
                None
            })
        };

        let _ = idx;
        functions.push(FnIr {
            id: u32::try_from(idx).unwrap_or(0),
            is_pub: f.is_pub,
            is_crypto_leaf: f.is_crypto_leaf,
            name: f.name.clone(),
            params,
            ret_ty: IrTy::from_surface(&f.ret_ty),
            ret_is_secret: f.ret_ty.contains_secret(),
            declared_effects: declared,
            inferred_effects: inferred,
            instrs,
            terminator,
            body: f.body.clone(),
            frame_layout: FrameLayout {
                frame_bytes,
                align: 8,
                subframe_unions,
                live_offsets,
            },
            span: f.span,
            body_hash: sha256_hex(body_text.as_bytes()),
            sig_hash: sha256_hex(sig_text.as_bytes()),
            dep_env_hash: sha256_hex(dep_text.as_bytes()),
            has_yield,
            body_callees: callees,
        });
    }

    // SN-IR-02: Tarjan SCC check rejecting recursion across effectful functions (G11).
    let sccs = tarjan_sccs(&functions);
    let fn_map: BTreeMap<String, &FnIr> = functions.iter().map(|f| (f.name.clone(), f)).collect();
    let mut scc_summaries = Vec::new();
    for scc in sccs {
        let is_recursive = scc.len() > 1
            || scc.first().is_some_and(|name| {
                fn_map
                    .get(name)
                    .is_some_and(|f| f.body_callees.iter().any(|c| c == name))
            });
        let any_effectful = scc
            .iter()
            .filter_map(|n| fn_map.get(n))
            .any(|f| !f.inferred_effects.is_empty());
        if is_recursive && any_effectful {
            let lead = scc.first().cloned().unwrap_or_default();
            let span = fn_map
                .get(&lead)
                .map(|f| f.span)
                .unwrap_or_else(|| Span::single(1, 1));
            errs.push(make_diag(
                "SN_IR_02",
                &module.file,
                span,
                &lead,
                format!(
                    "Effectful recursion is forbidden in SCC: {}.",
                    scc.join(", ")
                ),
                FixKind::SplitRequired,
            ));
        }
        let mut combined_eff = EffectSet::default();
        let mut max_frame = 0usize;
        let mut sig_concat = String::new();
        for name in &scc {
            if let Some(f) = fn_map.get(name) {
                combined_eff.union_with(f.inferred_effects);
                max_frame = max_frame.max(f.frame_layout.frame_bytes);
                sig_concat.push_str(&f.sig_hash);
            }
        }
        scc_summaries.push(SccSummary {
            members: scc,
            sig_hash: sha256_hex(sig_concat.as_bytes()),
            inferred_effect_hash: sha256_hex(&combined_eff.0.to_le_bytes()),
            inferred_frame_bytes: max_frame,
        });
    }

    if !errs.is_empty() {
        return Err(errs);
    }

    Ok(ModuleIr {
        module_path: module.file.clone(),
        source_hash: sha256_hex(raw_source.as_bytes()),
        structs,
        enums,
        consts,
        externs,
        functions,
        extern_effects,
        dep_edges,
        scc_summaries,
    })
}

fn span_of_expr(e: &Expr) -> Span {
    e.span()
}

#[allow(clippy::too_many_arguments)]
fn check_nested_stmts(
    stmts: &[Stmt],
    file: &str,
    fn_name: &str,
    secrets: &mut BTreeSet<String>,
    active_locks: usize,
    extern_effects: &BTreeMap<String, EffectSet>,
    declared_map: &BTreeMap<String, EffectSet>,
    inferred: &mut EffectSet,
    callees: &mut Vec<String>,
    subframe_unions: &mut Vec<(String, usize)>,
    errs: &mut Vec<Diagnostic>,
) {
    for st in stmts {
        match st {
            Stmt::Let {
                name, ty, value, ..
            } => {
                let mut val_is_secret = ty.as_ref().is_some_and(Ty::contains_secret);
                if expr_is_secret(value, secrets) {
                    val_is_secret = true;
                }
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                if val_is_secret {
                    secrets.insert(name.clone());
                }
            }
            Stmt::Assign {
                name,
                fields: _,
                op: _,
                value,
                span,
            } => {
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                if secrets.contains(name) || expr_is_secret(value, secrets) {
                    errs.push(make_diag(
                        "SN_INV_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Reassigning or aliasing Secret<T> variable '{name}' is forbidden (SN-INV-01)."
                        ),
                        FixKind::PqcUnsafe,
                    ));
                }
            }
            Stmt::IndexAssign {
                name,
                index,
                op: _,
                value,
                span,
            } => {
                check_expr(
                    index,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                if secrets.contains(name) || expr_is_secret(value, secrets) {
                    errs.push(make_diag(
                        "SN_INV_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Indexing or assigning Secret<T> variable '{name}' is forbidden (SN-INV-01)."
                        ),
                        FixKind::PqcUnsafe,
                    ));
                }
            }
            Stmt::While { cond, body, .. } => {
                check_expr(
                    cond,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                let mut loop_secrets = secrets.clone();
                check_nested_stmts(
                    body,
                    file,
                    fn_name,
                    &mut loop_secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
            Stmt::ForRange {
                var,
                start,
                end,
                body,
                span,
            } => {
                check_expr(
                    start,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                check_expr(
                    end,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
                if expr_is_secret(start, secrets) || expr_is_secret(end, secrets) {
                    errs.push(make_diag(
                        "SN_INV_01",
                        file,
                        *span,
                        fn_name,
                        "For-range bounds cannot use Secret<T> (SN-INV-01).".to_owned(),
                        FixKind::PqcUnsafe,
                    ));
                }
                let mut loop_secrets = secrets.clone();
                loop_secrets.remove(var);
                check_nested_stmts(
                    body,
                    file,
                    fn_name,
                    &mut loop_secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
            Stmt::Return { value, .. } => {
                if let Some(e) = value {
                    check_expr(
                        e,
                        file,
                        fn_name,
                        secrets,
                        active_locks,
                        extern_effects,
                        declared_map,
                        inferred,
                        callees,
                        subframe_unions,
                        errs,
                    );
                }
            }
            Stmt::Expr(e) => {
                check_expr(
                    e,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_expr(
    expr: &Expr,
    file: &str,
    fn_name: &str,
    secrets: &BTreeSet<String>,
    active_locks: usize,
    extern_effects: &BTreeMap<String, EffectSet>,
    declared_map: &BTreeMap<String, EffectSet>,
    inferred: &mut EffectSet,
    callees: &mut Vec<String>,
    subframe_unions: &mut Vec<(String, usize)>,
    errs: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Int(_, _) | Expr::Bool(_, _) | Expr::Str(_, _) | Expr::Ident(_, _) => {}
        Expr::Call { callee, args, span } => {
            if callee == "call_indirect" {
                errs.push(make_diag(
                    "SN_IR_02",
                    file,
                    *span,
                    fn_name,
                    "Unannotated indirect call is forbidden (G11).".to_owned(),
                    FixKind::Mechanical,
                ));
            }
            callees.push(callee.clone());
            subframe_unions.push((callee.clone(), 32));
            let call_eff = extern_effects
                .get(callee)
                .copied()
                .or_else(|| declared_map.get(callee).copied())
                .unwrap_or_default();
            if call_eff.has_yielding() && active_locks > 0 {
                errs.push(make_diag(
                    "SN_IR_03",
                    file,
                    *span,
                    fn_name,
                    format!(
                        "Cannot call yielding function '{callee}' while holding a lock or mutable guard (G12)."
                    ),
                    FixKind::Mechanical,
                ));
            }
            inferred.union_with(call_eff);
            for a in args {
                check_expr(
                    a,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
        Expr::MethodCall {
            receiver,
            method,
            args,
            span,
        } => {
            if expr_is_secret(receiver, secrets)
                && matches!(
                    method.as_str(),
                    "clone" | "fmt" | "debug" | "display" | "serialize" | "to_string" | "as_bytes"
                )
            {
                errs.push(make_diag(
                    "SN_INV_01",
                    file,
                    *span,
                    fn_name,
                    format!("Method '{method}' is forbidden on Secret<T> (SN-INV-01)."),
                    FixKind::PqcUnsafe,
                ));
            }
            check_expr(
                receiver,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            for a in args {
                check_expr(
                    a,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
        Expr::Field { target, .. } => {
            check_expr(
                target,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::Index {
            target,
            index,
            span,
        } => {
            if expr_is_secret(target, secrets) {
                errs.push(make_diag(
                    "SN_INV_01",
                    file,
                    *span,
                    fn_name,
                    "Indexing or slicing Secret<T> is forbidden (SN-INV-01).".to_owned(),
                    FixKind::PqcUnsafe,
                ));
            }
            check_expr(
                target,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            check_expr(
                index,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::ArrayLit(elems, _) => {
            for e in elems {
                check_expr(
                    e,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
        Expr::ArrayRepeat { value, .. } => {
            check_expr(
                value,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::StructLit { fields, .. } => {
            for (_, v) in fields {
                check_expr(
                    v,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
        Expr::Bin { op, lhs, rhs, span } => {
            if expr_is_secret(lhs, secrets) || expr_is_secret(rhs, secrets) {
                let msg = if matches!(op, BinOp::Eq | BinOp::Ne) {
                    "Equality operator on Secret<T> is forbidden; use ct_eq() instead (SN-INV-01)."
                        .to_owned()
                } else {
                    format!(
                        "Binary operator '{}' on Secret<T> is forbidden (SN-INV-01).",
                        op.as_str()
                    )
                };
                errs.push(make_diag(
                    "SN_INV_01",
                    file,
                    *span,
                    fn_name,
                    msg,
                    FixKind::PqcUnsafe,
                ));
            }
            check_expr(
                lhs,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            check_expr(
                rhs,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::Unary { expr, span, .. } => {
            if expr_is_secret(expr, secrets) {
                errs.push(make_diag(
                    "SN_INV_01",
                    file,
                    *span,
                    fn_name,
                    "Unary operator on Secret<T> is forbidden (SN-INV-01).".to_owned(),
                    FixKind::PqcUnsafe,
                ));
            }
            check_expr(
                expr,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::Try(inner, _) => {
            check_expr(
                inner,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            check_expr(
                cond,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            let mut then_secrets = secrets.clone();
            check_nested_stmts(
                then_body,
                file,
                fn_name,
                &mut then_secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            let mut else_secrets = secrets.clone();
            check_nested_stmts(
                else_body,
                file,
                fn_name,
                &mut else_secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::Loop { body, .. } => {
            let mut loop_secrets = secrets.clone();
            check_nested_stmts(
                body,
                file,
                fn_name,
                &mut loop_secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            check_expr(
                scrutinee,
                file,
                fn_name,
                secrets,
                active_locks,
                extern_effects,
                declared_map,
                inferred,
                callees,
                subframe_unions,
                errs,
            );
            for arm in arms {
                check_expr(
                    &arm.expr,
                    file,
                    fn_name,
                    secrets,
                    active_locks,
                    extern_effects,
                    declared_map,
                    inferred,
                    callees,
                    subframe_unions,
                    errs,
                );
            }
        }
    }
}

fn expr_is_secret(expr: &Expr, secrets: &BTreeSet<String>) -> bool {
    match expr {
        Expr::Ident(n, _) => secrets.contains(n),
        _ => false,
    }
}

fn tarjan_sccs(functions: &[FnIr]) -> Vec<Vec<String>> {
    struct State<'a> {
        adj: BTreeMap<&'a str, Vec<&'a str>>,
        index: usize,
        indices: BTreeMap<&'a str, usize>,
        lowlink: BTreeMap<&'a str, usize>,
        stack: Vec<&'a str>,
        on_stack: BTreeSet<&'a str>,
        sccs: Vec<Vec<String>>,
    }

    impl<'a> State<'a> {
        fn strongconnect(&mut self, v: &'a str) {
            self.indices.insert(v, self.index);
            self.lowlink.insert(v, self.index);
            self.index += 1;
            self.stack.push(v);
            self.on_stack.insert(v);

            let neighbors = self.adj.get(v).cloned().unwrap_or_default();
            for w in neighbors {
                if !self.indices.contains_key(w) {
                    self.strongconnect(w);
                    let lw = self.lowlink.get(w).copied().unwrap_or(0);
                    let lv = self.lowlink.get(v).copied().unwrap_or(0);
                    self.lowlink.insert(v, lv.min(lw));
                } else if self.on_stack.contains(w) {
                    let iw = self.indices.get(w).copied().unwrap_or(0);
                    let lv = self.lowlink.get(v).copied().unwrap_or(0);
                    self.lowlink.insert(v, lv.min(iw));
                }
            }

            if self.lowlink.get(v) == self.indices.get(v) {
                let mut comp = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on_stack.remove(w);
                    comp.push(w.to_owned());
                    if w == v {
                        break;
                    }
                }
                comp.sort();
                self.sccs.push(comp);
            }
        }
    }

    let names: BTreeSet<&str> = functions.iter().map(|f| f.name.as_str()).collect();
    let mut adj = BTreeMap::new();
    for f in functions {
        let edges: Vec<&str> = f
            .body_callees
            .iter()
            .map(String::as_str)
            .filter(|c| names.contains(c))
            .collect();
        adj.insert(f.name.as_str(), edges);
    }

    let mut st = State {
        adj,
        index: 0,
        indices: BTreeMap::new(),
        lowlink: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        sccs: Vec::new(),
    };
    for name in &names {
        if !st.indices.contains_key(name) {
            st.strongconnect(name);
        }
    }
    st.sccs
}
