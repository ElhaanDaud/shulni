//! Typed SSA IR, static invariant checks (`SN-IR-01`..`SN-IR-05`), and Tarjan SCC memoization.

use crate::frontend::{BinOp, Diagnostic, Effect, Expr, FixKind, Module, Span, Stmt, Ty, UnOp};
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

/// Hardware memory profile (`specs/memory.md`, `features/memory.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TargetProfile {
    #[default]
    HostOsSlab,
    McuStaticVault,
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
    Handle(Box<IrTy>),
    Ref { is_mut: bool, inner: Box<IrTy> },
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
            Ty::Generic(n, args) if n == "Handle" && args.len() == 1 => {
                Self::Handle(Box::new(Self::from_surface(&args[0])))
            }
            Ty::Ref { is_mut, inner } => Self::Ref {
                is_mut: *is_mut,
                inner: Box::new(Self::from_surface(inner)),
            },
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
            Self::U64 | Self::SecretHandle | Self::Handle(_) => "uint64_t",
            Self::Ref { .. } => "void *",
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
            Self::Handle(inner) => format!("handle_{}", inner.mangle()),
            Self::Ref { is_mut, inner } => format!(
                "{}_{}",
                if *is_mut { "ref_mut" } else { "ref" },
                inner.mangle()
            ),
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
            Self::U64
            | Self::I64
            | Self::F64
            | Self::SecretHandle
            | Self::Handle(_)
            | Self::Ref { .. }
            | Self::Named(_) => 8,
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

    /// Returns `true` when this type stores no raw pointers across yield points.
    /// `Str` and `Bytes` lower to offset-only 16-byte `srx_slice_t` handles.
    pub fn is_pointer_free(&self) -> bool {
        match self {
            Self::Option(inner) => inner.is_pointer_free(),
            Self::Result(ok, err) => ok.is_pointer_free() && err.is_pointer_free(),
            Self::Array(inner, _) => inner.is_pointer_free(),
            Self::Ref { .. } => false,
            Self::Unit
            | Self::Bool
            | Self::U8
            | Self::U16
            | Self::U32
            | Self::U64
            | Self::I8
            | Self::I16
            | Self::I32
            | Self::I64
            | Self::F32
            | Self::F64
            | Self::Str
            | Self::Bytes
            | Self::SecretHandle
            | Self::Handle(_)
            | Self::Named(_) => true,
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

/// One hoisted parameter or local stored in a yielding function's `Frame_<fn>_t`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameSlotIr {
    pub field_name: String,
    pub source_name: String,
    pub let_span: Option<Span>,
    pub ty: IrTy,
    pub offset: usize,
    pub size: usize,
    pub align: usize,
}

/// One static yielding call suspension point inside a yielding function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YieldPointIr {
    pub state_id: u32,
    pub resume_state: u32,
    pub callee: String,
    pub subframe_bytes: usize,
}

/// Lowered function frame layout (supports disjoint sibling sub-frame union overlapping).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameLayout {
    pub frame_bytes: usize,
    pub align: usize,
    pub subframe_unions: Vec<(String, usize)>,
    pub live_offsets: Vec<(String, usize)>,
    pub live_slots: Vec<FrameSlotIr>,
    pub yield_points: Vec<YieldPointIr>,
    pub state_count: u32,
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

fn ty_has_secret_container(ty: &Ty) -> Option<&'static str> {
    match ty {
        Ty::Generic(name, args) => {
            if matches!(name.as_str(), "Handle" | "SlabPool" | "FrameArena")
                && args.iter().any(Ty::contains_secret)
            {
                return Some(match name.as_str() {
                    "Handle" => "Handle",
                    "SlabPool" => "SlabPool",
                    _ => "FrameArena",
                });
            }
            for a in args {
                if let Some(hit) = ty_has_secret_container(a) {
                    return Some(hit);
                }
            }
            None
        }
        Ty::Array(inner, _) | Ty::Ref { inner, .. } => ty_has_secret_container(inner),
        Ty::Named(_) => None,
    }
}

fn check_mem04_stmts(stmts: &[Stmt], file: &str, fn_name: &str, errs: &mut Vec<Diagnostic>) {
    for st in stmts {
        match st {
            Stmt::Let { ty, span, .. } => {
                if let Some(t) = ty
                    && let Some(container) = ty_has_secret_container(t)
                {
                    errs.push(make_diag(
                        "SN_MEM_04",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Storing Secret<T> inside {container}<T> is forbidden (SN-MEM-04)."
                        ),
                        FixKind::PqcUnsafe,
                    ));
                }
            }
            Stmt::While { body, .. } | Stmt::ForRange { body, .. } => {
                check_mem04_stmts(body, file, fn_name, errs);
            }
            Stmt::Expr(Expr::If {
                then_body,
                else_body,
                ..
            }) => {
                check_mem04_stmts(then_body, file, fn_name, errs);
                check_mem04_stmts(else_body, file, fn_name, errs);
            }
            Stmt::Expr(Expr::Loop { body, .. }) => check_mem04_stmts(body, file, fn_name, errs),
            _ => {}
        }
    }
}

fn check_mem04_module(module: &Module, errs: &mut Vec<Diagnostic>) {
    for s in &module.structs {
        for f in &s.fields {
            if let Some(c) = ty_has_secret_container(&f.ty) {
                errs.push(make_diag(
                    "SN_MEM_04",
                    &module.file,
                    s.span,
                    &s.name,
                    format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                    FixKind::PqcUnsafe,
                ));
            }
        }
    }
    for en in &module.enums {
        for v in &en.variants {
            if let Some(pty) = &v.payload
                && let Some(c) = ty_has_secret_container(pty)
            {
                errs.push(make_diag(
                    "SN_MEM_04",
                    &module.file,
                    en.span,
                    &en.name,
                    format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                    FixKind::PqcUnsafe,
                ));
            }
        }
    }
    for cst in &module.consts {
        if let Some(c) = ty_has_secret_container(&cst.ty) {
            errs.push(make_diag(
                "SN_MEM_04",
                &module.file,
                cst.span,
                &cst.name,
                format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                FixKind::PqcUnsafe,
            ));
        }
    }
    for ex in &module.externs {
        for p in &ex.params {
            if let Some(c) = ty_has_secret_container(&p.ty) {
                errs.push(make_diag(
                    "SN_MEM_04",
                    &module.file,
                    ex.span,
                    &ex.name,
                    format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                    FixKind::PqcUnsafe,
                ));
            }
        }
        if let Some(c) = ty_has_secret_container(&ex.ret_ty) {
            errs.push(make_diag(
                "SN_MEM_04",
                &module.file,
                ex.span,
                &ex.name,
                format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                FixKind::PqcUnsafe,
            ));
        }
    }
    for f in &module.functions {
        for p in &f.params {
            if let Some(c) = ty_has_secret_container(&p.ty) {
                errs.push(make_diag(
                    "SN_MEM_04",
                    &module.file,
                    f.span,
                    &f.name,
                    format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                    FixKind::PqcUnsafe,
                ));
            }
        }
        if let Some(c) = ty_has_secret_container(&f.ret_ty) {
            errs.push(make_diag(
                "SN_MEM_04",
                &module.file,
                f.span,
                &f.name,
                format!("Storing Secret<T> inside {c}<T> is forbidden (SN-MEM-04)."),
                FixKind::PqcUnsafe,
            ));
        }
        check_mem04_stmts(&f.body, &module.file, &f.name, errs);
    }
}

fn borrow_root_ident(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Ident(n, _) => Some(n.as_str()),
        Expr::Field { target, .. } | Expr::Index { target, .. } => borrow_root_ident(target),
        _ => None,
    }
}

/// Lowers AST to typed SSA IR and checks `SN-IR-01`..`SN-IR-05` and `SN-MEM-01`..`SN-MEM-04`.
pub fn lower_and_check(module: &Module, raw_source: &str) -> Result<ModuleIr, Vec<Diagnostic>> {
    lower_and_check_with_profile(module, raw_source, TargetProfile::HostOsSlab)
}

/// Lowers AST to typed SSA IR under an explicit [`TargetProfile`].
pub fn lower_and_check_with_profile(
    module: &Module,
    raw_source: &str,
    profile: TargetProfile,
) -> Result<ModuleIr, Vec<Diagnostic>> {
    let mut pre_errs = Vec::new();
    check_mem04_module(module, &mut pre_errs);
    if !pre_errs.is_empty() {
        return Err(pre_errs);
    }
    let mono_module = crate::mono::monomorphize_module(module)?;
    let module = &mono_module;
    let mut errs = Vec::new();
    let mut extern_effects = BTreeMap::new();
    let mut externs = Vec::new();
    for ex in &module.externs {
        let eff = EffectSet::from_slice(&ex.effects);
        if profile == TargetProfile::McuStaticVault && eff.contains(Effect::Alloc) {
            errs.push(make_diag(
                "SN_MEM_03",
                &module.file,
                ex.span,
                &ex.name,
                format!(
                    "RP2350 McuStaticVault profile forbids Alloc effect on extern fn '{}' (SN-MEM-03, G5).",
                    ex.name
                ),
                FixKind::CapabilityChange,
            ));
        }
        if ex.ret_ty.contains_ref() {
            errs.push(make_diag(
                "SN_MEM_01",
                &module.file,
                ex.span,
                &ex.name,
                format!(
                    "Extern function '{}' cannot return second-class borrow (SN-MEM-01).",
                    ex.name
                ),
                FixKind::Mechanical,
            ));
        }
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
        .map(|c| {
            if c.ty.contains_ref() {
                errs.push(make_diag(
                    "SN_MEM_01",
                    &module.file,
                    c.span,
                    &c.name,
                    format!(
                        "Const '{}' cannot store second-class borrow (SN-MEM-01).",
                        c.name
                    ),
                    FixKind::Mechanical,
                ));
            }
            ConstIr {
                is_pub: c.is_pub,
                name: c.name.clone(),
                ty: IrTy::from_surface(&c.ty),
                value: c.value.clone(),
            }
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
            if f.ty.contains_ref() {
                errs.push(make_diag(
                    "SN_MEM_01",
                    &module.file,
                    s.span,
                    &s.name,
                    format!(
                        "Struct '{}' field '{}' cannot store second-class borrow (SN-MEM-01).",
                        s.name, f.name
                    ),
                    FixKind::Mechanical,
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
                if pty.contains_ref() {
                    errs.push(make_diag(
                        "SN_MEM_01",
                        &module.file,
                        en.span,
                        &en.name,
                        format!(
                            "Enum '{}' variant '{}' cannot store second-class borrow (SN-MEM-01).",
                            en.name, v.name
                        ),
                        FixKind::Mechanical,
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
    let mut fn_rets = BTreeMap::new();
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
        fn_rets.insert(f.name.clone(), IrTy::from_surface(&f.ret_ty));
    }

    let mut consts_ty = BTreeMap::new();
    for c in &consts {
        consts_ty.insert(c.name.clone(), c.ty.clone());
    }
    let mut struct_fields: BTreeMap<String, BTreeMap<String, IrTy>> = BTreeMap::new();
    for s in &structs {
        let mut fmap = BTreeMap::new();
        for f in &s.fields {
            fmap.insert(f.name.clone(), f.ty.clone());
        }
        struct_fields.insert(s.name.clone(), fmap);
    }
    let mut tagged_variants: BTreeMap<String, String> = BTreeMap::new();
    let mut tagged_variant_payloads: BTreeMap<String, IrTy> = BTreeMap::new();
    for en in &enums {
        if en.has_payloads {
            for v in &en.variants {
                tagged_variants
                    .entry(v.name.clone())
                    .or_insert_with(|| en.name.clone());
                if let Some(pty) = &v.payload {
                    tagged_variant_payloads
                        .entry(v.name.clone())
                        .or_insert_with(|| pty.clone());
                }
            }
        }
    }
    let mut extern_rets = BTreeMap::new();
    let mut extern_by_name: BTreeMap<String, &ExternIr> = BTreeMap::new();
    for ex in &externs {
        extern_rets.insert(ex.name.clone(), ex.ret_ty.clone());
        extern_by_name.insert(ex.name.clone(), ex);
    }
    let ty_ctx = IrTypeCtx {
        consts_ty,
        struct_fields,
        tagged_variants,
        tagged_variant_payloads,
        extern_rets,
        fn_rets,
    };

    let mut functions = Vec::new();
    let mut fn_let_candidates: BTreeMap<String, Vec<(String, Span, IrTy)>> = BTreeMap::new();
    let mut dep_edges = Vec::new();
    for (idx, f) in module.functions.iter().enumerate() {
        let mut secrets = BTreeSet::new();
        let mut ref_params: BTreeMap<String, bool> = BTreeMap::new();
        let mut params = Vec::new();
        let mut locals_scope: Vec<BTreeMap<String, IrTy>> = vec![BTreeMap::new()];
        if f.ret_ty.contains_ref() {
            errs.push(make_diag(
                "SN_MEM_01",
                &module.file,
                f.span,
                &f.name,
                format!(
                    "Function '{}' cannot return second-class borrow (SN-MEM-01).",
                    f.name
                ),
                FixKind::Mechanical,
            ));
        }
        for p in &f.params {
            let is_sec = p.ty.contains_secret();
            let ir_ty = IrTy::from_surface(&p.ty);
            if let Ty::Ref { is_mut, .. } = p.ty {
                ref_params.insert(p.name.clone(), is_mut);
            } else if p.ty.contains_ref() {
                errs.push(make_diag(
                    "SN_MEM_01",
                    &module.file,
                    f.span,
                    &f.name,
                    format!(
                        "Parameter '{}' cannot wrap second-class borrow inside a container (SN-MEM-01).",
                        p.name
                    ),
                    FixKind::Mechanical,
                ));
            }
            if is_sec {
                secrets.insert(p.name.clone());
            } else if let Some(scope) = locals_scope.last_mut() {
                scope.insert(p.name.clone(), ir_ty.clone());
            }
            params.push((p.name.clone(), ir_ty, is_sec));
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
        let mut let_candidates: Vec<(String, Span, IrTy)> = Vec::new();

        for st in &f.body {
            match st {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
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
                    if ty.as_ref().is_some_and(Ty::contains_ref)
                        || matches!(value, Expr::Borrow { .. })
                        || matches!(value, Expr::Ident(id, _) if ref_params.contains_key(id))
                    {
                        errs.push(make_diag(
                            "SN_MEM_01",
                            &module.file,
                            *span,
                            &f.name,
                            format!(
                                "Second-class borrow cannot be stored in local '{name}' (SN-MEM-01)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    let binding_ty = ty
                        .as_ref()
                        .map(IrTy::from_surface)
                        .unwrap_or_else(|| infer_ir_expr_ty(value, &locals_scope, &ty_ctx));
                    let (slot_sz, _) = binding_ty.layout_of(&type_layouts);
                    if val_is_secret {
                        secrets.insert(name.clone());
                    } else if !matches!(binding_ty, IrTy::Unit) {
                        let_candidates.push((name.clone(), *span, binding_ty.clone()));
                        if let Some(scope) = locals_scope.last_mut() {
                            scope.insert(name.clone(), binding_ty);
                        }
                    }
                    instrs.push(Instr::AllocArena {
                        dst: ValueId(next_val),
                        region: RegionId::FrameArena,
                        bytes: slot_sz,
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
                    if ref_params.get(name) == Some(&false) {
                        errs.push(make_diag(
                            "SN_MEM_01",
                            &module.file,
                            *span,
                            &f.name,
                            format!(
                                "Cannot mutate through immutable borrow '&T' parameter '{name}' (SN-MEM-01)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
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
                    if ref_params.get(name) == Some(&false) {
                        errs.push(make_diag(
                            "SN_MEM_01",
                            &module.file,
                            *span,
                            &f.name,
                            format!(
                                "Cannot mutate through immutable borrow '&T' parameter '{name}' (SN-MEM-01)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                    check_expr(
                        index,
                        &module.file,
                        &f.name,
                        &secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    check_expr(
                        value,
                        &module.file,
                        &f.name,
                        &secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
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
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    let mut nested_secrets = secrets.clone();
                    locals_scope.push(BTreeMap::new());
                    check_nested_stmts(
                        body,
                        &module.file,
                        &f.name,
                        &mut nested_secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    locals_scope.pop();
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
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    check_expr(
                        end,
                        &module.file,
                        &f.name,
                        &secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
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
                    let start_ty = infer_ir_expr_ty(start, &locals_scope, &ty_ctx);
                    let end_ty = infer_ir_expr_ty(end, &locals_scope, &ty_ctx);
                    let loop_ty = if is_signed_ir_int(&start_ty) || is_signed_ir_int(&end_ty) {
                        IrTy::I64
                    } else {
                        IrTy::U64
                    };
                    let mut loop_secrets = secrets.clone();
                    loop_secrets.remove(var);
                    let mut loop_scope = BTreeMap::new();
                    loop_scope.insert(var.clone(), loop_ty);
                    locals_scope.push(loop_scope);
                    check_nested_stmts(
                        body,
                        &module.file,
                        &f.name,
                        &mut loop_secrets,
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    locals_scope.pop();
                }
                Stmt::Return { value, .. } => {
                    if let Some(e) = value {
                        check_expr(
                            e,
                            &module.file,
                            &f.name,
                            &secrets,
                            &ref_params,
                            active_locks,
                            &extern_effects,
                            &declared_map,
                            &ty_ctx,
                            &mut locals_scope,
                            &mut let_candidates,
                            &mut inferred,
                            &mut callees,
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
                        &ref_params,
                        active_locks,
                        &extern_effects,
                        &declared_map,
                        &ty_ctx,
                        &mut locals_scope,
                        &mut let_candidates,
                        &mut inferred,
                        &mut callees,
                        &mut errs,
                    );
                    let _ = span_of_expr(e);
                }
            }
        }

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
        if profile == TargetProfile::McuStaticVault && inferred.contains(Effect::Alloc) {
            errs.push(make_diag(
                "SN_MEM_03",
                &module.file,
                f.span,
                &f.name,
                format!(
                    "RP2350 McuStaticVault profile forbids Alloc effect on fn '{}' (SN-MEM-03, G5).",
                    f.name
                ),
                FixKind::CapabilityChange,
            ));
        }
        if has_yield && !ref_params.is_empty() {
            errs.push(make_diag(
                "SN_MEM_02",
                &module.file,
                f.span,
                &f.name,
                format!(
                    "Yielding function '{}' cannot accept borrow parameters '&T'/'&mut T' across Yield (SN-MEM-02, G12).",
                    f.name
                ),
                FixKind::Mechanical,
            ));
        }
        let terminator = if has_yield {
            Terminator::Yield { resume: BlockId(1) }
        } else {
            Terminator::Return(if next_val > 0 {
                Some(ValueId(next_val - 1))
            } else {
                None
            })
        };

        fn_let_candidates.insert(f.name.clone(), let_candidates);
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
            frame_layout: FrameLayout::default(),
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
    let mut fn_idx_map: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, f) in functions.iter().enumerate() {
        fn_idx_map.insert(f.name.clone(), idx);
    }

    // Pass 2: resolve exact FrameLayout sizes in reverse topological SCC order (callees before callers).
    // Valid because SN-IR-02 guarantees effectful/yielding call graphs are acyclic DAGs.
    let mut resolved_yield_frames: BTreeMap<String, usize> = BTreeMap::new();
    for scc in &sccs {
        for name in scc {
            let Some(&idx) = fn_idx_map.get(name) else {
                continue;
            };
            let candidates = fn_let_candidates.remove(name).unwrap_or_default();
            let f = &functions[idx];
            let layout = if !f.has_yield {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                let mut live_offsets = Vec::new();
                for (cname, _, cty) in &candidates {
                    let (sz, al) = cty.layout_of(&type_layouts);
                    offset = align_up(offset, al);
                    live_offsets.push((cname.clone(), offset));
                    offset = offset.saturating_add(sz);
                    max_align = max_align.max(al);
                }
                let frame_bytes = if live_offsets.is_empty() {
                    0
                } else {
                    align_up(offset, max_align)
                };
                FrameLayout {
                    frame_bytes,
                    align: max_align,
                    subframe_unions: Vec::new(),
                    live_offsets,
                    live_slots: Vec::new(),
                    yield_points: Vec::new(),
                    state_count: 0,
                }
            } else {
                // Header: uint32_t state (0..4) + uint32_t live_bytes (4..8).
                let mut offset = 8usize;
                let mut max_align = 4usize;
                let mut live_slots = Vec::new();
                let mut live_offsets = Vec::new();

                for (pname, pty, is_sec) in &f.params {
                    if *is_sec || matches!(pty, IrTy::Unit) || matches!(pty, IrTy::Ref { .. }) {
                        continue;
                    }
                    if !pty.is_pointer_free() {
                        errs.push(make_diag(
                            "SN_IR_03",
                            &module.file,
                            f.span,
                            &f.name,
                            format!(
                                "Parameter '{pname}' contains a raw pointer and cannot cross a yield boundary (G12)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                    let (sz, al) = pty.layout_of(&type_layouts);
                    offset = align_up(offset, al);
                    let field_name = format!("p_{pname}");
                    live_offsets.push((field_name.clone(), offset));
                    live_slots.push(FrameSlotIr {
                        field_name,
                        source_name: pname.clone(),
                        let_span: None,
                        ty: pty.clone(),
                        offset,
                        size: sz,
                        align: al,
                    });
                    offset = offset.saturating_add(sz);
                    max_align = max_align.max(al);
                }

                for (slot_idx, (lname, lspan, lty)) in candidates.into_iter().enumerate() {
                    if matches!(lty, IrTy::Unit) {
                        continue;
                    }
                    if !lty.is_pointer_free() {
                        errs.push(make_diag(
                            "SN_IR_03",
                            &module.file,
                            lspan,
                            &f.name,
                            format!(
                                "Local '{lname}' contains a raw pointer and cannot cross a yield boundary (G12)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                    let (sz, al) = lty.layout_of(&type_layouts);
                    offset = align_up(offset, al);
                    let field_name = format!("l_{slot_idx}_{lname}");
                    live_offsets.push((field_name.clone(), offset));
                    live_slots.push(FrameSlotIr {
                        field_name,
                        source_name: lname,
                        let_span: Some(lspan),
                        ty: lty,
                        offset,
                        size: sz,
                        align: al,
                    });
                    offset = offset.saturating_add(sz);
                    max_align = max_align.max(al);
                }

                let mut subframe_unions = Vec::new();
                let mut yield_points = Vec::new();
                for callee in &f.body_callees {
                    let sub_bytes = if let Some(&callee_bytes) = resolved_yield_frames.get(callee) {
                        callee_bytes
                    } else if let Some(&ex) = extern_by_name.get(callee.as_str())
                        && ex.effects.has_yielding()
                    {
                        extern_subframe_size(ex, &type_layouts)
                    } else {
                        0
                    };
                    if sub_bytes > 0 {
                        let state_id = u32::try_from(yield_points.len()).unwrap_or(0);
                        yield_points.push(YieldPointIr {
                            state_id,
                            resume_state: state_id.saturating_add(1),
                            callee: callee.clone(),
                            subframe_bytes: sub_bytes,
                        });
                        subframe_unions.push((callee.clone(), sub_bytes));
                    }
                }

                // In ISO C11, union { uint8_t sub_i[N]; ... } has alignof == 1, so it sits at `offset` directly.
                let union_max = subframe_unions.iter().map(|(_, s)| *s).max().unwrap_or(0);
                let frame_bytes = align_up(offset.saturating_add(union_max), max_align);
                let state_count = u32::try_from(yield_points.len())
                    .unwrap_or(0)
                    .saturating_add(1);
                resolved_yield_frames.insert(f.name.clone(), frame_bytes);
                FrameLayout {
                    frame_bytes,
                    align: max_align,
                    subframe_unions,
                    live_offsets,
                    live_slots,
                    yield_points,
                    state_count,
                }
            };
            functions[idx].frame_layout = layout;
        }
    }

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

struct IrTypeCtx {
    consts_ty: BTreeMap<String, IrTy>,
    struct_fields: BTreeMap<String, BTreeMap<String, IrTy>>,
    tagged_variants: BTreeMap<String, String>,
    tagged_variant_payloads: BTreeMap<String, IrTy>,
    extern_rets: BTreeMap<String, IrTy>,
    fn_rets: BTreeMap<String, IrTy>,
}

fn is_signed_ir_int(ty: &IrTy) -> bool {
    matches!(ty, IrTy::I8 | IrTy::I16 | IrTy::I32 | IrTy::I64)
}

fn is_ir_int(ty: &IrTy) -> bool {
    matches!(
        ty,
        IrTy::U8 | IrTy::U16 | IrTy::U32 | IrTy::U64 | IrTy::I8 | IrTy::I16 | IrTy::I32 | IrTy::I64
    )
}

fn is_ir_float(ty: &IrTy) -> bool {
    matches!(ty, IrTy::F32 | IrTy::F64)
}

fn unify_ir_tys(a: IrTy, b: IrTy) -> IrTy {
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
    if (is_signed_ir_int(&a) || is_signed_ir_int(&b)) && is_ir_int(&a) && is_ir_int(&b) {
        return IrTy::I64;
    }
    a
}

fn lookup_local_ty(locals_scope: &[BTreeMap<String, IrTy>], name: &str) -> Option<IrTy> {
    for scope in locals_scope.iter().rev() {
        if let Some(ty) = scope.get(name) {
            return Some(ty.clone());
        }
    }
    None
}

fn infer_ir_expr_ty(
    expr: &Expr,
    locals_scope: &[BTreeMap<String, IrTy>],
    ty_ctx: &IrTypeCtx,
) -> IrTy {
    match expr {
        Expr::Int(_, _) => IrTy::U64,
        Expr::Bool(_, _) => IrTy::Bool,
        Expr::Str(_, _) => IrTy::Str,
        Expr::Ident(name, _) => {
            if let Some(ty) = lookup_local_ty(locals_scope, name) {
                ty
            } else if let Some(ty) = ty_ctx.consts_ty.get(name) {
                ty.clone()
            } else if let Some(en_name) = ty_ctx.tagged_variants.get(name) {
                IrTy::Named(en_name.clone())
            } else {
                IrTy::U64
            }
        }
        Expr::Call { callee, args, .. } => {
            if callee == "ct_eq" {
                IrTy::Bool
            } else if callee == "handle_new" || callee == "Handle::new" {
                IrTy::Handle(Box::new(IrTy::U64))
            } else if callee == "Some" && args.len() == 1 {
                IrTy::Option(Box::new(infer_ir_expr_ty(&args[0], locals_scope, ty_ctx)))
            } else if callee == "Ok" && args.len() == 1 {
                IrTy::Result(
                    Box::new(infer_ir_expr_ty(&args[0], locals_scope, ty_ctx)),
                    Box::new(IrTy::U32),
                )
            } else if callee == "Err" && args.len() == 1 {
                IrTy::Result(
                    Box::new(IrTy::U64),
                    Box::new(infer_ir_expr_ty(&args[0], locals_scope, ty_ctx)),
                )
            } else if let Some(ret) = ty_ctx.extern_rets.get(callee) {
                ret.clone()
            } else if let Some(ret) = ty_ctx.fn_rets.get(callee) {
                ret.clone()
            } else if let Some(en_name) = ty_ctx.tagged_variants.get(callee) {
                IrTy::Named(en_name.clone())
            } else {
                IrTy::U64
            }
        }
        Expr::StructLit { name, .. } => IrTy::Named(name.clone()),
        Expr::Field { target, name, .. } => {
            let mut tgt_ty = infer_ir_expr_ty(target, locals_scope, ty_ctx);
            while let IrTy::Ref { inner, .. } = tgt_ty {
                tgt_ty = *inner;
            }
            match tgt_ty {
                IrTy::Named(sn) => ty_ctx
                    .struct_fields
                    .get(&sn)
                    .and_then(|fmap| fmap.get(name))
                    .cloned()
                    .unwrap_or(IrTy::U64),
                IrTy::Str | IrTy::Bytes if name == "len" => IrTy::U32,
                _ => IrTy::U64,
            }
        }
        Expr::Index { target, .. } => {
            let mut tgt_ty = infer_ir_expr_ty(target, locals_scope, ty_ctx);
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
                .map(|e| infer_ir_expr_ty(e, locals_scope, ty_ctx))
                .unwrap_or(IrTy::U64);
            IrTy::Array(Box::new(elem_ty), elems.len())
        }
        Expr::ArrayRepeat { value, len, .. } => IrTy::Array(
            Box::new(infer_ir_expr_ty(value, locals_scope, ty_ctx)),
            *len,
        ),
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
                let lt = infer_ir_expr_ty(lhs, locals_scope, ty_ctx);
                let rt = infer_ir_expr_ty(rhs, locals_scope, ty_ctx);
                unify_ir_tys(lt, rt)
            }
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                let lt = infer_ir_expr_ty(lhs, locals_scope, ty_ctx);
                if matches!(lt, IrTy::Unit) {
                    infer_ir_expr_ty(rhs, locals_scope, ty_ctx)
                } else {
                    lt
                }
            }
        },
        Expr::Unary { op, expr, .. } => match op {
            UnOp::Not => IrTy::Bool,
            UnOp::Neg => {
                let inner = infer_ir_expr_ty(expr, locals_scope, ty_ctx);
                if is_ir_float(&inner) {
                    inner
                } else {
                    IrTy::I64
                }
            }
            UnOp::BitNot => infer_ir_expr_ty(expr, locals_scope, ty_ctx),
        },
        Expr::Borrow { is_mut, target, .. } => IrTy::Ref {
            is_mut: *is_mut,
            inner: Box::new(infer_ir_expr_ty(target, locals_scope, ty_ctx)),
        },
        Expr::If {
            then_body,
            else_body,
            ..
        } => {
            if else_body.is_empty() {
                IrTy::Unit
            } else {
                let tt = match then_body.last() {
                    Some(Stmt::Expr(e)) => infer_ir_expr_ty(e, locals_scope, ty_ctx),
                    _ => IrTy::Unit,
                };
                let et = match else_body.last() {
                    Some(Stmt::Expr(e)) => infer_ir_expr_ty(e, locals_scope, ty_ctx),
                    _ => IrTy::Unit,
                };
                unify_ir_tys(tt, et)
            }
        }
        Expr::Match { arms, .. } => {
            let mut acc = IrTy::Unit;
            for arm in arms {
                let t = infer_ir_expr_ty(&arm.expr, locals_scope, ty_ctx);
                acc = unify_ir_tys(acc, t);
            }
            acc
        }
        Expr::Loop { .. } => IrTy::Unit,
        Expr::Try(inner, _) => match infer_ir_expr_ty(inner, locals_scope, ty_ctx) {
            IrTy::Option(t) => (*t).clone(),
            IrTy::Result(ok, _) => (*ok).clone(),
            _ => IrTy::U64,
        },
        Expr::MethodCall {
            receiver, method, ..
        } => {
            if matches!(
                infer_ir_expr_ty(receiver, locals_scope, ty_ctx),
                IrTy::Handle(_)
            ) {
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

/// Computes the exact suspension subframe byte size for a yielding `extern fn` callee.
fn extern_subframe_size(ex: &ExternIr, type_layouts: &BTreeMap<String, (usize, usize)>) -> usize {
    let mut sz = 8usize;
    let mut al = 8usize;
    for (_, pty) in &ex.params {
        if !matches!(pty, IrTy::Unit) {
            let (psz, pal) = pty.layout_of(type_layouts);
            sz = align_up(sz, pal).saturating_add(psz);
            al = al.max(pal);
        }
    }
    if !matches!(ex.ret_ty, IrTy::Unit) {
        let (rsz, ral) = ex.ret_ty.layout_of(type_layouts);
        sz = align_up(sz, ral).saturating_add(rsz);
        al = al.max(ral);
    }
    align_up(sz, al)
}

#[allow(clippy::too_many_arguments)]
fn check_nested_stmts(
    stmts: &[Stmt],
    file: &str,
    fn_name: &str,
    secrets: &mut BTreeSet<String>,
    ref_params: &BTreeMap<String, bool>,
    active_locks: usize,
    extern_effects: &BTreeMap<String, EffectSet>,
    declared_map: &BTreeMap<String, EffectSet>,
    ty_ctx: &IrTypeCtx,
    locals_scope: &mut Vec<BTreeMap<String, IrTy>>,
    let_candidates: &mut Vec<(String, Span, IrTy)>,
    inferred: &mut EffectSet,
    callees: &mut Vec<String>,
    errs: &mut Vec<Diagnostic>,
) {
    for st in stmts {
        match st {
            Stmt::Let {
                name,
                ty,
                value,
                span,
            } => {
                let mut val_is_secret = ty.as_ref().is_some_and(Ty::contains_secret);
                if expr_is_secret(value, secrets) {
                    val_is_secret = true;
                }
                if ty.as_ref().is_some_and(Ty::contains_ref)
                    || matches!(value, Expr::Borrow { .. })
                    || matches!(value, Expr::Ident(id, _) if ref_params.contains_key(id))
                {
                    errs.push(make_diag(
                        "SN_MEM_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Second-class borrow cannot be stored in local '{name}' (SN-MEM-01)."
                        ),
                        FixKind::Mechanical,
                    ));
                }
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                let binding_ty = ty
                    .as_ref()
                    .map(IrTy::from_surface)
                    .unwrap_or_else(|| infer_ir_expr_ty(value, locals_scope, ty_ctx));
                if val_is_secret {
                    secrets.insert(name.clone());
                } else if !matches!(binding_ty, IrTy::Unit) {
                    let_candidates.push((name.clone(), *span, binding_ty.clone()));
                    if let Some(scope) = locals_scope.last_mut() {
                        scope.insert(name.clone(), binding_ty);
                    }
                }
            }
            Stmt::Assign {
                name,
                fields: _,
                op: _,
                value,
                span,
            } => {
                if ref_params.get(name) == Some(&false) {
                    errs.push(make_diag(
                        "SN_MEM_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Cannot mutate through immutable borrow '&T' parameter '{name}' (SN-MEM-01)."
                        ),
                        FixKind::Mechanical,
                    ));
                }
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                if ref_params.get(name) == Some(&false) {
                    errs.push(make_diag(
                        "SN_MEM_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Cannot mutate through immutable borrow '&T' parameter '{name}' (SN-MEM-01)."
                        ),
                        FixKind::Mechanical,
                    ));
                }
                check_expr(
                    index,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                check_expr(
                    value,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                let mut loop_secrets = secrets.clone();
                locals_scope.push(BTreeMap::new());
                check_nested_stmts(
                    body,
                    file,
                    fn_name,
                    &mut loop_secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                locals_scope.pop();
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
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                check_expr(
                    end,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                let start_ty = infer_ir_expr_ty(start, locals_scope, ty_ctx);
                let end_ty = infer_ir_expr_ty(end, locals_scope, ty_ctx);
                let loop_ty = if is_signed_ir_int(&start_ty) || is_signed_ir_int(&end_ty) {
                    IrTy::I64
                } else {
                    IrTy::U64
                };
                let mut loop_secrets = secrets.clone();
                loop_secrets.remove(var);
                let mut loop_scope = BTreeMap::new();
                loop_scope.insert(var.clone(), loop_ty);
                locals_scope.push(loop_scope);
                check_nested_stmts(
                    body,
                    file,
                    fn_name,
                    &mut loop_secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                locals_scope.pop();
            }
            Stmt::Return { value, .. } => {
                if let Some(e) = value {
                    check_expr(
                        e,
                        file,
                        fn_name,
                        secrets,
                        ref_params,
                        active_locks,
                        extern_effects,
                        declared_map,
                        ty_ctx,
                        locals_scope,
                        let_candidates,
                        inferred,
                        callees,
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
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
    ref_params: &BTreeMap<String, bool>,
    active_locks: usize,
    extern_effects: &BTreeMap<String, EffectSet>,
    declared_map: &BTreeMap<String, EffectSet>,
    ty_ctx: &IrTypeCtx,
    locals_scope: &mut Vec<BTreeMap<String, IrTy>>,
    let_candidates: &mut Vec<(String, Span, IrTy)>,
    inferred: &mut EffectSet,
    callees: &mut Vec<String>,
    errs: &mut Vec<Diagnostic>,
) {
    match expr {
        Expr::Int(_, _) | Expr::Bool(_, _) | Expr::Str(_, _) | Expr::Ident(_, _) => {}
        Expr::Call {
            callee, args, span, ..
        } => {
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
            // SN-MEM-01: forbid mutable aliasing across arguments of a single call.
            let mut borrow_counts: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
            for a in args {
                let binfo = match a {
                    Expr::Borrow { is_mut, target, .. } => {
                        borrow_root_ident(target).map(|root| (root, *is_mut))
                    }
                    Expr::Ident(id, _) => ref_params.get(id).map(|&is_mut| (id.as_str(), is_mut)),
                    _ => None,
                };
                if let Some((root, is_mut)) = binfo {
                    let entry = borrow_counts.entry(root).or_insert((0, false));
                    entry.0 += 1;
                    entry.1 |= is_mut;
                    if call_eff.has_yielding() {
                        errs.push(make_diag(
                            "SN_MEM_02",
                            file,
                            *span,
                            fn_name,
                            format!(
                                "Cannot pass borrow of '{root}' across yielding call '{callee}' (SN-MEM-02, G12)."
                            ),
                            FixKind::Mechanical,
                        ));
                    }
                }
            }
            for (root, (count, any_mut)) in borrow_counts {
                if count >= 2 && any_mut {
                    errs.push(make_diag(
                        "SN_MEM_01",
                        file,
                        *span,
                        fn_name,
                        format!(
                            "Mutable borrow aliases another borrow of '{root}' in the same call (SN-MEM-01)."
                        ),
                        FixKind::Mechanical,
                    ));
                }
            }
            inferred.union_with(call_eff);
            for a in args {
                check_expr(
                    a,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            for a in args {
                check_expr(
                    a,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            check_expr(
                index,
                file,
                fn_name,
                secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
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
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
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
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            check_expr(
                rhs,
                file,
                fn_name,
                secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
        }
        Expr::Borrow {
            is_mut,
            target,
            span,
        } => {
            if expr_is_secret(target, secrets) {
                errs.push(make_diag(
                    "SN_INV_01",
                    file,
                    *span,
                    fn_name,
                    "Borrowing Secret<T> directly is forbidden (SN-INV-01).".to_owned(),
                    FixKind::PqcUnsafe,
                ));
            }
            if *is_mut
                && let Some(root) = borrow_root_ident(target)
                && ref_params.get(root) == Some(&false)
            {
                errs.push(make_diag(
                    "SN_MEM_01",
                    file,
                    *span,
                    fn_name,
                    format!(
                        "Cannot take mutable borrow of immutable '&T' parameter '{root}' (SN-MEM-01)."
                    ),
                    FixKind::Mechanical,
                ));
            }
            check_expr(
                target,
                file,
                fn_name,
                secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
        }
        Expr::Try(inner, _) => {
            check_expr(
                inner,
                file,
                fn_name,
                secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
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
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            let mut then_secrets = secrets.clone();
            locals_scope.push(BTreeMap::new());
            check_nested_stmts(
                then_body,
                file,
                fn_name,
                &mut then_secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            locals_scope.pop();
            let mut else_secrets = secrets.clone();
            locals_scope.push(BTreeMap::new());
            check_nested_stmts(
                else_body,
                file,
                fn_name,
                &mut else_secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            locals_scope.pop();
        }
        Expr::Loop { body, .. } => {
            let mut loop_secrets = secrets.clone();
            locals_scope.push(BTreeMap::new());
            check_nested_stmts(
                body,
                file,
                fn_name,
                &mut loop_secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            locals_scope.pop();
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            let scr_ty = infer_ir_expr_ty(scrutinee, locals_scope, ty_ctx);
            check_expr(
                scrutinee,
                file,
                fn_name,
                secrets,
                ref_params,
                active_locks,
                extern_effects,
                declared_map,
                ty_ctx,
                locals_scope,
                let_candidates,
                inferred,
                callees,
                errs,
            );
            for arm in arms {
                let mut arm_scope = BTreeMap::new();
                if let Some(binding) = &arm.binding {
                    let b_ty = match (&scr_ty, arm.pat.as_str()) {
                        (IrTy::Option(inner), "Some") => inner.as_ref().clone(),
                        (IrTy::Result(ok, _), "Ok") => ok.as_ref().clone(),
                        (IrTy::Result(_, err), "Err") => err.as_ref().clone(),
                        _ => ty_ctx
                            .tagged_variant_payloads
                            .get(&arm.pat)
                            .cloned()
                            .unwrap_or(IrTy::U64),
                    };
                    arm_scope.insert(binding.clone(), b_ty);
                }
                locals_scope.push(arm_scope);
                check_expr(
                    &arm.expr,
                    file,
                    fn_name,
                    secrets,
                    ref_params,
                    active_locks,
                    extern_effects,
                    declared_map,
                    ty_ctx,
                    locals_scope,
                    let_candidates,
                    inferred,
                    callees,
                    errs,
                );
                locals_scope.pop();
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
