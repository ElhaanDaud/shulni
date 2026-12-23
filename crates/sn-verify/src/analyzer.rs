//! Path-sensitive abstract interpreter and obligation checker for `Verify Lane V1`.

use crate::domain::{Interval, LinearForm, RelEnv, expr_to_path};
use crate::falsify;
use srx_sn::frontend::{BinOp, Expr, Stmt};
use srx_sn::ir::{ContractKind, FnIr, IrTy, ModuleIr};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationKind {
    Bounds,
    DivZero,
    DivOverflow,
    ShiftRange,
    Ensures,
}

impl ObligationKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bounds => "OBL_BOUNDS",
            Self::DivZero | Self::DivOverflow => "OBL_DIV",
            Self::ShiftRange => "OBL_SHIFT",
            Self::Ensures => "OBL_ENSURES",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationStatus {
    Proved,
    Refuted,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObligationReport {
    pub kind: ObligationKind,
    pub line: usize,
    pub col: usize,
    pub status: ObligationStatus,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyVerdict {
    Proved,
    Refuted,
    Unknown,
    Unsupported,
}

impl VerifyVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proved => "proved",
            Self::Refuted => "refuted",
            Self::Unknown => "unknown",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnAnalysis {
    pub verdict: VerifyVerdict,
    pub proved: usize,
    pub refuted: usize,
    pub unknown: usize,
    pub cex: String,
    pub obligations: Vec<ObligationReport>,
}

struct Analyzer<'a> {
    module: &'a ModuleIr,
    func: &'a FnIr,
    consts: BTreeMap<String, i128>,
    var_tys: BTreeMap<String, IrTy>,
    obligations: Vec<ObligationReport>,
}

impl<'a> Analyzer<'a> {
    fn new(module: &'a ModuleIr, func: &'a FnIr) -> Self {
        let mut consts = BTreeMap::new();
        for c in &module.consts {
            if let Some(v) = eval_const_i128(&c.value, &consts) {
                consts.insert(c.name.clone(), v);
            }
        }
        Self {
            module,
            func,
            consts,
            var_tys: BTreeMap::new(),
            obligations: Vec::new(),
        }
    }

    fn init_env(&mut self) -> RelEnv {
        let mut env = RelEnv::default();
        for (pname, pty, _) in &self.func.params {
            self.bind_ty_in_env(&mut env, pname, pty);
        }
        for ct in &self.func.contracts {
            if ct.kind == ContractKind::Requires {
                env.refine_cond(&ct.expr, true, &self.consts);
            }
        }
        env
    }

    fn bind_ty_in_env(&mut self, env: &mut RelEnv, path: &str, ty: &IrTy) {
        self.var_tys.insert(path.to_owned(), ty.clone());
        if let Some(iv) = Interval::from_ir_ty(ty) {
            env.set_var(path, iv, None);
            return;
        }
        match ty {
            IrTy::Ref { inner, .. } => self.bind_ty_in_env(env, path, inner),
            IrTy::Named(sname) => {
                if let Some(st) = self.module.structs.iter().find(|s| &s.name == sname) {
                    for f in &st.fields {
                        let fpath = format!("{path}.{}", f.name);
                        self.bind_ty_in_env(env, &fpath, &f.ty);
                    }
                }
            }
            _ => {}
        }
    }

    fn resolve_ty(&self, expr: &Expr) -> Option<IrTy> {
        let path = expr_to_path(expr)?;
        if let Some(ty) = self.var_tys.get(&path) {
            return Some(ty.clone());
        }
        // Fallback: resolve dotted field chains through struct definitions.
        let mut parts = path.split('.');
        let root = parts.next()?;
        let mut cur = self.var_tys.get(root)?.clone();
        for field in parts {
            cur = unwrap_ref_ty(&cur).clone();
            let IrTy::Named(sname) = cur else {
                return None;
            };
            let st = self.module.structs.iter().find(|s| s.name == sname)?;
            let sf = st.fields.iter().find(|f| f.name == field)?;
            cur = sf.ty.clone();
        }
        Some(cur)
    }

    fn resolve_path_array_len(&self, root: &str, fields: &[String]) -> Option<usize> {
        let mut cur = self.var_tys.get(root)?.clone();
        for field in fields {
            cur = unwrap_ref_ty(&cur).clone();
            let IrTy::Named(sname) = cur else {
                return None;
            };
            let st = self.module.structs.iter().find(|s| s.name == sname)?;
            let sf = st.fields.iter().find(|f| f.name == *field)?;
            cur = sf.ty.clone();
        }
        match unwrap_ref_ty(&cur) {
            IrTy::Array(_, len) => Some(*len),
            _ => None,
        }
    }

    fn record_bounds(
        &mut self,
        env: &RelEnv,
        len: Option<usize>,
        idx_expr: &Expr,
        line: usize,
        col: usize,
    ) {
        let (iv, _) = env.eval_interval(idx_expr, &self.consts);
        let Some(n) = len else {
            self.obligations.push(ObligationReport {
                kind: ObligationKind::Bounds,
                line,
                col,
                status: ObligationStatus::Unknown,
                detail: "array length unknown".to_owned(),
            });
            return;
        };
        let n_i = i128::try_from(n).unwrap_or(i128::MAX / 4);
        let ok = !iv.is_empty() && iv.lo >= 0 && iv.hi < n_i;
        self.obligations.push(ObligationReport {
            kind: ObligationKind::Bounds,
            line,
            col,
            status: if ok {
                ObligationStatus::Proved
            } else {
                ObligationStatus::Unknown
            },
            detail: format!("idx in [{}, {}], len={n}", iv.lo, iv.hi),
        });
    }

    fn record_div(&mut self, env: &RelEnv, lhs: &Expr, rhs: &Expr, line: usize, col: usize) {
        let rhs_path = expr_to_path(rhs);
        let (ri, _) = env.eval_interval(rhs, &self.consts);
        let nz = match rhs_path {
            Some(p) if !self.consts.contains_key(&p) => env.is_non_zero(&p),
            _ => !ri.contains(0),
        };
        let status = if nz {
            // Also check signed MIN / -1 overflow when operand could be signed.
            let (li, _) = env.eval_interval(lhs, &self.consts);
            let signed_min_risk = (li.contains(i128::from(i64::MIN)) && ri.contains(-1))
                || (li.contains(i128::from(i32::MIN)) && ri.contains(-1));
            if signed_min_risk && self.is_signed_expr(lhs) {
                ObligationStatus::Unknown
            } else {
                ObligationStatus::Proved
            }
        } else {
            ObligationStatus::Unknown
        };
        self.obligations.push(ObligationReport {
            kind: ObligationKind::DivZero,
            line,
            col,
            status,
            detail: format!("divisor in [{}, {}]", ri.lo, ri.hi),
        });
    }

    fn is_signed_expr(&self, expr: &Expr) -> bool {
        self.resolve_ty(expr).is_some_and(|t| {
            matches!(
                unwrap_ref_ty(&t),
                IrTy::I8 | IrTy::I16 | IrTy::I32 | IrTy::I64
            )
        })
    }

    fn record_shift(&mut self, env: &RelEnv, rhs: &Expr, line: usize, col: usize) {
        let (ri, _) = env.eval_interval(rhs, &self.consts);
        let ok = !ri.is_empty() && ri.lo >= 0 && ri.hi < 64;
        self.obligations.push(ObligationReport {
            kind: ObligationKind::ShiftRange,
            line,
            col,
            status: if ok {
                ObligationStatus::Proved
            } else {
                ObligationStatus::Unknown
            },
            detail: format!("shift in [{}, {}]", ri.lo, ri.hi),
        });
    }

    fn check_ensures_at_return(&mut self, env: &RelEnv, ret_expr: Option<&Expr>) {
        if !self
            .func
            .contracts
            .iter()
            .any(|c| c.kind == ContractKind::Ensures)
        {
            return;
        }
        let mut r_env = env.clone();
        if let Some(re) = ret_expr {
            let (iv, form) = r_env.eval_interval(re, &self.consts);
            r_env.set_var("result", iv, form);
        }
        for ct in &self.func.contracts {
            if ct.kind == ContractKind::Ensures {
                let proved = r_env.proves_cond(&ct.expr, &self.consts);
                self.obligations.push(ObligationReport {
                    kind: ObligationKind::Ensures,
                    line: ct.span.line,
                    col: ct.span.col,
                    status: if proved {
                        ObligationStatus::Proved
                    } else {
                        ObligationStatus::Unknown
                    },
                    detail: "postcondition check".to_owned(),
                });
            }
        }
    }

    fn eval_stmts(
        &mut self,
        stmts: &[Stmt],
        mut env: RelEnv,
        check_tail_return: bool,
    ) -> (RelEnv, bool) {
        let mut always_exits = false;
        for (idx, stmt) in stmts.iter().enumerate() {
            if env.unreachable {
                always_exits = true;
                break;
            }
            let is_last = idx + 1 == stmts.len();
            match stmt {
                Stmt::Let {
                    name, ty, value, ..
                } => {
                    let (mut iv, form) = self.eval_expr(&env, value);
                    if let Some(st) = ty {
                        let ir_ty = IrTy::from_surface(st);
                        self.var_tys.insert(name.clone(), ir_ty.clone());
                        if let Some(t_iv) = Interval::from_ir_ty(&ir_ty) {
                            iv = iv.intersect(t_iv);
                        }
                    } else if let Some(inferred) = self.infer_expr_ty(value) {
                        self.var_tys.insert(name.clone(), inferred);
                    }
                    env.set_var(name, iv, form);
                }
                Stmt::Assign {
                    name,
                    fields,
                    op,
                    value,
                    span,
                } => {
                    let (rhs_iv, rhs_form) = self.eval_expr(&env, value);
                    let path = if fields.is_empty() {
                        name.clone()
                    } else {
                        format!("{name}.{}", fields.join("."))
                    };
                    if let Some(bop) = op.to_bin_op() {
                        match bop {
                            BinOp::Div | BinOp::Rem => {
                                let lhs_fake = Expr::Ident(path.clone(), *span);
                                self.record_div(&env, &lhs_fake, value, span.line, span.col);
                            }
                            BinOp::Shl | BinOp::Shr => {
                                self.record_shift(&env, value, span.line, span.col);
                            }
                            _ => {}
                        }
                        let cur = env.interval_of(&path);
                        let mut next = match bop {
                            BinOp::Add => cur.iv_add(rhs_iv),
                            BinOp::Sub => cur.iv_sub(rhs_iv),
                            BinOp::Mul => cur.iv_mul(rhs_iv),
                            BinOp::Div => cur.iv_div(rhs_iv),
                            BinOp::Rem => cur.iv_rem(rhs_iv),
                            BinOp::BitAnd => cur.iv_bitand(rhs_iv),
                            BinOp::Shl => cur.iv_shl(rhs_iv),
                            BinOp::Shr => cur.iv_shr(rhs_iv),
                            _ => Interval::top(),
                        };
                        if let Some(ty_iv) = self.var_tys.get(&path).and_then(Interval::from_ir_ty)
                        {
                            next = next.intersect(ty_iv);
                        }
                        env.set_var(&path, next, None);
                    } else {
                        let next = match self.var_tys.get(&path).and_then(Interval::from_ir_ty) {
                            Some(t_iv) => rhs_iv.intersect(t_iv),
                            None => rhs_iv,
                        };
                        env.set_var(&path, next, rhs_form);
                    }
                }
                Stmt::IndexAssign {
                    name,
                    fields,
                    index,
                    value,
                    span,
                    ..
                } => {
                    let _ = self.eval_expr(&env, index);
                    let _ = self.eval_expr(&env, value);
                    let len = self.resolve_path_array_len(name, fields);
                    self.record_bounds(&env, len, index, span.line, span.col);
                }
                Stmt::Return { value, .. } => {
                    if let Some(rv) = value {
                        let _ = self.eval_expr(&env, rv);
                    }
                    self.check_ensures_at_return(&env, value.as_ref());
                    always_exits = true;
                    break;
                }
                Stmt::Break(_) | Stmt::Continue(_) => {
                    always_exits = true;
                    break;
                }
                Stmt::ForRange {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    let (lo_iv, lo_form) = self.eval_expr(&env, start);
                    let (hi_iv, hi_form) = self.eval_expr(&env, end);
                    let mut mutated = BTreeSet::new();
                    collect_mutated(body, &mut mutated);
                    for m in &mutated {
                        env.invalidate_var(m);
                        if let Some(ty) = self.var_tys.get(m).cloned()
                            && let Some(t_iv) = Interval::from_ir_ty(&ty)
                        {
                            env.set_var(m, t_iv, None);
                        }
                    }
                    let mut body_env = env.clone();
                    let iter_lo = lo_iv.lo;
                    let iter_hi = hi_iv.hi.saturating_sub(1);
                    if iter_lo > iter_hi {
                        body_env.unreachable = true;
                    } else {
                        self.var_tys.insert(var.clone(), IrTy::U64);
                        body_env.set_var(var, Interval::new(iter_lo, iter_hi), None);
                        if let Some(LinearForm::Alias(ls)) = lo_form {
                            body_env.add_diff(&ls, var, 0);
                        }
                        if let Some(LinearForm::Alias(hs)) = hi_form {
                            body_env.add_diff(var, &hs, -1);
                        }
                        let _ = self.eval_stmts(body, body_env, false);
                    }
                }
                Stmt::While { cond, body, .. } => {
                    let mut mutated = BTreeSet::new();
                    collect_mutated(body, &mut mutated);
                    for m in &mutated {
                        env.invalidate_var(m);
                        if let Some(ty) = self.var_tys.get(m).cloned()
                            && let Some(t_iv) = Interval::from_ir_ty(&ty)
                        {
                            env.set_var(m, t_iv, None);
                        }
                    }
                    let _ = self.eval_expr(&env, cond);
                    let mut body_env = env.clone();
                    body_env.refine_cond(cond, true, &self.consts);
                    let _ = self.eval_stmts(body, body_env, false);
                    env.refine_cond(cond, false, &self.consts);
                }
                Stmt::Expr(expr) => {
                    if let Expr::If {
                        cond,
                        then_body,
                        else_body,
                        ..
                    } = expr
                    {
                        let _ = self.eval_expr(&env, cond);
                        let mut then_env = env.clone();
                        then_env.refine_cond(cond, true, &self.consts);
                        let mut else_env = env.clone();
                        else_env.refine_cond(cond, false, &self.consts);
                        let (t_out, t_exit) =
                            self.eval_stmts(then_body, then_env, check_tail_return && is_last);
                        let (e_out, e_exit) =
                            self.eval_stmts(else_body, else_env, check_tail_return && is_last);
                        match (t_exit, e_exit) {
                            (true, true) => {
                                always_exits = true;
                                env = RelEnv::unreachable();
                            }
                            (true, false) => env = e_out,
                            (false, true) => env = t_out,
                            (false, false) => env = t_out.join(&e_out),
                        }
                    } else {
                        let _ = self.eval_expr(&env, expr);
                        if check_tail_return && is_last && self.func.ret_ty != IrTy::Unit {
                            self.check_ensures_at_return(&env, Some(expr));
                            always_exits = true;
                        }
                    }
                }
            }
        }
        (env, always_exits)
    }

    fn eval_expr(&mut self, env: &RelEnv, expr: &Expr) -> (Interval, Option<LinearForm>) {
        match expr {
            Expr::Index {
                target,
                index,
                span,
            } => {
                let _ = self.eval_expr(env, target);
                let _ = self.eval_expr(env, index);
                let len = self
                    .resolve_ty(target)
                    .and_then(|t| match unwrap_ref_ty(&t) {
                        IrTy::Array(_, n) => Some(*n),
                        _ => None,
                    });
                self.record_bounds(env, len, index, span.line, span.col);
                (Interval::top(), None)
            }
            Expr::Bin { op, lhs, rhs, span } => {
                let _ = self.eval_expr(env, lhs);
                match op {
                    BinOp::And => {
                        let mut refined = env.clone();
                        refined.refine_cond(lhs, true, &self.consts);
                        let _ = self.eval_expr(&refined, rhs);
                    }
                    BinOp::Or => {
                        let mut refined = env.clone();
                        refined.refine_cond(lhs, false, &self.consts);
                        let _ = self.eval_expr(&refined, rhs);
                    }
                    BinOp::Div | BinOp::Rem => {
                        let _ = self.eval_expr(env, rhs);
                        self.record_div(env, lhs, rhs, span.line, span.col);
                    }
                    BinOp::Shl | BinOp::Shr => {
                        let _ = self.eval_expr(env, rhs);
                        self.record_shift(env, rhs, span.line, span.col);
                    }
                    _ => {
                        let _ = self.eval_expr(env, rhs);
                    }
                }
                env.eval_interval(expr, &self.consts)
            }
            Expr::Unary { expr: inner, .. } => {
                let _ = self.eval_expr(env, inner);
                env.eval_interval(expr, &self.consts)
            }
            Expr::Call { args, .. } => {
                for a in args {
                    let _ = self.eval_expr(env, a);
                }
                (Interval::top(), None)
            }
            Expr::MethodCall { receiver, args, .. } => {
                let _ = self.eval_expr(env, receiver);
                for a in args {
                    let _ = self.eval_expr(env, a);
                }
                (Interval::top(), None)
            }
            Expr::Try(inner, _) => {
                let _ = self.eval_expr(env, inner);
                (Interval::top(), None)
            }
            Expr::ArrayLit(items, _) => {
                for it in items {
                    let _ = self.eval_expr(env, it);
                }
                (Interval::top(), None)
            }
            Expr::ArrayRepeat { value, .. } => {
                let _ = self.eval_expr(env, value);
                (Interval::top(), None)
            }
            Expr::StructLit { fields, .. } => {
                for (_, fe) in fields {
                    let _ = self.eval_expr(env, fe);
                }
                (Interval::top(), None)
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                let _ = self.eval_expr(env, scrutinee);
                for arm in arms {
                    let _ = self.eval_expr(env, &arm.expr);
                }
                (Interval::top(), None)
            }
            Expr::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                let _ = self.eval_expr(env, cond);
                let mut t_env = env.clone();
                t_env.refine_cond(cond, true, &self.consts);
                let mut e_env = env.clone();
                e_env.refine_cond(cond, false, &self.consts);
                let _ = self.eval_stmts(then_body, t_env, false);
                let _ = self.eval_stmts(else_body, e_env, false);
                (Interval::top(), None)
            }
            Expr::Loop { body, .. } => {
                let _ = self.eval_stmts(body, env.clone(), false);
                (Interval::top(), None)
            }
            Expr::Borrow { target, .. } | Expr::Field { target, .. } => {
                let _ = self.eval_expr(env, target);
                env.eval_interval(expr, &self.consts)
            }
            _ => env.eval_interval(expr, &self.consts),
        }
    }

    fn infer_expr_ty(&self, expr: &Expr) -> Option<IrTy> {
        match expr {
            Expr::Int(_, _) => Some(IrTy::U64),
            Expr::Bool(_, _) => Some(IrTy::Bool),
            Expr::Ident(_, _) | Expr::Field { .. } => self.resolve_ty(expr),
            Expr::StructLit { name, .. } => Some(IrTy::Named(name.clone())),
            _ => None,
        }
    }
}

fn unwrap_ref_ty(ty: &IrTy) -> &IrTy {
    match ty {
        IrTy::Ref { inner, .. } => inner.as_ref(),
        other => other,
    }
}

fn eval_const_i128(expr: &Expr, known: &BTreeMap<String, i128>) -> Option<i128> {
    match expr {
        Expr::Int(v, _) => Some(i128::from(*v)),
        Expr::Bool(b, _) => Some(i128::from(*b)),
        Expr::Ident(n, _) => known.get(n).copied(),
        Expr::Unary {
            op, expr: inner, ..
        } => {
            let v = eval_const_i128(inner, known)?;
            match op {
                srx_sn::frontend::UnOp::Neg => Some(v.wrapping_neg()),
                srx_sn::frontend::UnOp::Not => Some(i128::from(v == 0)),
                srx_sn::frontend::UnOp::BitNot => Some(!v),
            }
        }
        _ => None,
    }
}

fn collect_mutated(stmts: &[Stmt], out: &mut BTreeSet<String>) {
    for stmt in stmts {
        match stmt {
            Stmt::Assign { name, fields, .. } | Stmt::IndexAssign { name, fields, .. } => {
                if fields.is_empty() {
                    out.insert(name.clone());
                } else {
                    out.insert(format!("{name}.{}", fields.join(".")));
                }
            }
            Stmt::ForRange { body, .. } | Stmt::While { body, .. } => collect_mutated(body, out),
            Stmt::Expr(Expr::If {
                then_body,
                else_body,
                ..
            }) => {
                collect_mutated(then_body, out);
                collect_mutated(else_body, out);
            }
            Stmt::Expr(Expr::Loop { body, .. }) => collect_mutated(body, out),
            _ => {}
        }
    }
}

/// Analyzes one lowered function under `Verify Lane V1`.
pub fn analyze_function(module: &ModuleIr, func: &FnIr) -> FnAnalysis {
    if func.attrs.is_crypto_leaf
        || func.ret_is_secret
        || matches!(func.ret_ty, IrTy::SecretHandle)
        || func
            .params
            .iter()
            .any(|(_, ty, is_sec)| *is_sec || matches!(ty, IrTy::SecretHandle))
    {
        return FnAnalysis {
            verdict: VerifyVerdict::Unsupported,
            proved: 0,
            refuted: 0,
            unknown: 0,
            cex: String::new(),
            obligations: Vec::new(),
        };
    }

    let mut analyzer = Analyzer::new(module, func);
    let init_env = analyzer.init_env();
    let _ = analyzer.eval_stmts(&func.body, init_env, true);

    let mut cex = String::new();
    let has_unknown = analyzer
        .obligations
        .iter()
        .any(|o| o.status == ObligationStatus::Unknown);
    if has_unknown && let Some(hit) = falsify::try_falsify(module, func, &analyzer.consts) {
        let mut upgraded = false;
        for obl in &mut analyzer.obligations {
            if obl.status == ObligationStatus::Unknown
                && (obl.line == hit.line || obl.kind.as_str() == hit.kind)
            {
                obl.status = ObligationStatus::Refuted;
                obl.detail = hit.cex.clone();
                upgraded = true;
                break;
            }
        }
        if !upgraded {
            analyzer.obligations.push(ObligationReport {
                kind: match hit.kind {
                    "OBL_BOUNDS" => ObligationKind::Bounds,
                    "OBL_DIV" => ObligationKind::DivZero,
                    "OBL_SHIFT" => ObligationKind::ShiftRange,
                    _ => ObligationKind::Ensures,
                },
                line: hit.line,
                col: hit.col,
                status: ObligationStatus::Refuted,
                detail: hit.cex.clone(),
            });
        }
        cex = hit.cex;
    }

    let proved = analyzer
        .obligations
        .iter()
        .filter(|o| o.status == ObligationStatus::Proved)
        .count();
    let refuted = analyzer
        .obligations
        .iter()
        .filter(|o| o.status == ObligationStatus::Refuted)
        .count();
    let unknown = analyzer
        .obligations
        .iter()
        .filter(|o| o.status == ObligationStatus::Unknown)
        .count();
    let verdict = if refuted > 0 {
        VerifyVerdict::Refuted
    } else if unknown > 0 {
        VerifyVerdict::Unknown
    } else {
        VerifyVerdict::Proved
    };

    FnAnalysis {
        verdict,
        proved,
        refuted,
        unknown,
        cex,
        obligations: analyzer.obligations,
    }
}
