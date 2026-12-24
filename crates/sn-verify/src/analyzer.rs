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
    Unavailable,
}

impl VerifyVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proved => "proved",
            Self::Refuted => "refuted",
            Self::Unknown => "unknown",
            Self::Unsupported => "unsupported",
            Self::Unavailable => "unavailable",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultPredKind {
    IsErr,
    IsOk,
}

#[derive(Clone, Debug, Default)]
struct FnSummary {
    direct_ret: Option<Interval>,
    ok_ret: Option<Interval>,
    direct_handle_idx: Option<Interval>,
    ok_handle_idx: Option<Interval>,
    /// Parameter index -> `Handle::index()` interval proved at every `Ok(...)` return.
    ok_param_handle_idx: BTreeMap<usize, Interval>,
    /// `(param_idx, optional_field_suffix, c)` meaning `ok_val - param(.field) <= c` at every `Ok(...)` return.
    ok_ret_param_diffs: Vec<(usize, Option<String>, i128)>,
    result_pred: Option<ResultPredKind>,
    proved_ensures: Vec<Expr>,
    plain_requires: Vec<Expr>,
    param_names: Vec<String>,
}

struct Analyzer<'a> {
    module: &'a ModuleIr,
    func: &'a FnIr,
    consts: BTreeMap<String, i128>,
    var_tys: BTreeMap<String, IrTy>,
    mutated_params: BTreeSet<String>,
    obligations: Vec<ObligationReport>,
    summaries: &'a BTreeMap<String, FnSummary>,
    direct_ret: Option<Interval>,
    ok_ret: Option<Interval>,
    direct_ret_seen: bool,
    ok_ret_seen: bool,
    direct_handle_idx: Option<Interval>,
    ok_handle_idx: Option<Interval>,
    direct_handle_idx_seen: bool,
    ok_handle_idx_seen: bool,
    ok_param_handle_idx: Option<BTreeMap<usize, Interval>>,
    ok_ret_param_diffs: Option<BTreeMap<(usize, Option<String>), i128>>,
}

impl<'a> Analyzer<'a> {
    fn new(
        module: &'a ModuleIr,
        func: &'a FnIr,
        summaries: &'a BTreeMap<String, FnSummary>,
    ) -> Self {
        let mut consts = BTreeMap::new();
        for c in &module.consts {
            if let Some(v) = eval_const_i128(&c.value, &consts) {
                consts.insert(c.name.clone(), v);
            }
        }
        let mut mutated_params = BTreeSet::new();
        collect_mutated(&func.body, &mut mutated_params);
        Self {
            module,
            func,
            consts,
            var_tys: BTreeMap::new(),
            mutated_params,
            obligations: Vec::new(),
            summaries,
            direct_ret: None,
            ok_ret: None,
            direct_ret_seen: false,
            ok_ret_seen: false,
            direct_handle_idx: None,
            ok_handle_idx: None,
            direct_handle_idx_seen: false,
            ok_handle_idx_seen: false,
            ok_param_handle_idx: None,
            ok_ret_param_diffs: None,
        }
    }

    fn is_param_mutated(&self, pname: &str) -> bool {
        let prefix = format!("{pname}.");
        self.mutated_params
            .iter()
            .any(|m| m == pname || m.starts_with(&prefix))
    }

    fn init_env(&mut self) -> RelEnv {
        let mut env = RelEnv::default();
        for (pname, pty, _) in &self.func.params {
            self.bind_ty_in_env(&mut env, pname, pty);
        }
        for ct in &self.func.contracts {
            // Only plain `requires` (without `else <err>`) are assumed entry preconditions.
            if ct.kind == ContractKind::Requires && ct.fallback.is_none() {
                env.refine_cond(&ct.expr, true, &self.consts);
            }
        }
        env
    }

    fn eval_requires_else_guards(&mut self, mut env: RelEnv) -> RelEnv {
        for ct in &self.func.contracts {
            if ct.kind != ContractKind::Requires {
                continue;
            }
            let Some(fb) = &ct.fallback else {
                continue;
            };
            if env.unreachable {
                break;
            }
            let _ = self.eval_expr(&env, &ct.expr);
            let mut fail_env = env.clone();
            fail_env.refine_cond(&ct.expr, false, &self.consts);
            if !fail_env.unreachable {
                let _ = self.eval_expr(&fail_env, fb);
                // Per rfc-seam-contracts.md: `ensures` skips on guard failure.
                self.record_return_val(&fail_env, fb);
            }
            env.refine_cond(&ct.expr, true, &self.consts);
        }
        env
    }

    fn lookup_summary(&self, callee: &str) -> Option<&'a FnSummary> {
        if let Some(s) = self.summaries.get(callee) {
            return Some(s);
        }
        let mut matched: Option<&'a FnSummary> = None;
        for (name, s) in self.summaries {
            if name.ends_with(&format!("_{callee}")) || name.ends_with(&format!("::{callee}")) {
                if matched.is_some() {
                    return None;
                }
                matched = Some(s);
            }
        }
        matched
    }

    fn lookup_fn_ir(&self, callee: &str) -> Option<&'a FnIr> {
        if let Some(f) = self.module.functions.iter().find(|f| f.name == callee) {
            return Some(f);
        }
        let mut matched: Option<&'a FnIr> = None;
        for f in &self.module.functions {
            if f.name.ends_with(&format!("_{callee}")) || f.name.ends_with(&format!("::{callee}")) {
                if matched.is_some() {
                    return None;
                }
                matched = Some(f);
            }
        }
        matched
    }

    fn refine_result_pred(&self, env: &mut RelEnv, cond: &Expr, mut truth: bool) {
        let mut cur = cond;
        while let Expr::Unary {
            op: srx_sn::frontend::UnOp::Not,
            expr: inner,
            ..
        } = cur
        {
            truth = !truth;
            cur = inner.as_ref();
        }
        if let Expr::Call { callee, args, .. } = cur
            && args.len() == 1
            && let Some(summary) = self.lookup_summary(callee)
            && let Some(pred_kind) = summary.result_pred
        {
            let is_ok_branch = matches!(
                (pred_kind, truth),
                (ResultPredKind::IsErr, false) | (ResultPredKind::IsOk, true)
            );
            if is_ok_branch
                && let Some(res_name) = arg_to_path(&args[0])
                && let Some(facts) = env.result_ok_facts.get(&res_name).cloned()
            {
                for (target, iv) in facts {
                    env.tighten(&target, iv);
                }
            }
        }
    }

    fn callee_requires_proved(
        &self,
        env: &RelEnv,
        summary: &FnSummary,
        args: &[Expr],
    ) -> Option<BTreeMap<String, Expr>> {
        if summary.param_names.len() != args.len() {
            return None;
        }
        let mut pmap = BTreeMap::new();
        for (pname, arg) in summary.param_names.iter().zip(args.iter()) {
            pmap.insert(pname.clone(), arg.clone());
        }
        for req in &summary.plain_requires {
            let sub = subst_expr(req, &pmap, None)?;
            if !env.proves_cond(&sub, &self.consts) {
                return None;
            }
        }
        Some(pmap)
    }

    fn apply_callee_ensures(&self, env: &mut RelEnv, bound_name: &str, value: &Expr) {
        let call = match value {
            Expr::Try(inner, _) => inner.as_ref(),
            other => other,
        };
        let Expr::Call {
            callee, args, span, ..
        } = call
        else {
            return;
        };
        let Some(summary) = self.lookup_summary(callee) else {
            return;
        };
        if summary.proved_ensures.is_empty() {
            return;
        }
        let Some(pmap) = self.callee_requires_proved(env, summary, args) else {
            return;
        };
        let res_ident = Expr::Ident(bound_name.to_owned(), *span);
        for ens in &summary.proved_ensures {
            if let Some(sub) = subst_expr(ens, &pmap, Some(&res_ident)) {
                env.refine_cond(&sub, true, &self.consts);
            }
        }
    }

    fn record_ok_param_facts(&mut self, env: &RelEnv, ret_arg: Option<&Expr>) {
        let mut cur_handles = BTreeMap::new();
        for (pidx, (pname, pty, _)) in self.func.params.iter().enumerate() {
            if !matches!(unwrap_ref_ty(pty), IrTy::Handle(_)) || self.is_param_mutated(pname) {
                continue;
            }
            let hk = handle_idx_key(pname);
            if let Some(&iv) = env.vars.get(&hk) {
                cur_handles.insert(pidx, iv);
            }
        }
        self.ok_param_handle_idx = Some(match self.ok_param_handle_idx.take() {
            None => cur_handles,
            Some(prev) => {
                let mut joined = BTreeMap::new();
                for (k, v1) in prev {
                    if let Some(v2) = cur_handles.get(&k) {
                        joined.insert(k, v1.join(*v2));
                    }
                }
                joined
            }
        });

        let mut cur_diffs: BTreeMap<(usize, Option<String>), i128> = BTreeMap::new();
        if let Some(ra) = ret_arg
            && let Some(ret_path) = expr_to_path(ra)
        {
            for ((a, b), &c) in &env.diffs {
                if a != &ret_path {
                    continue;
                }
                for (pidx, (pname, _, _)) in self.func.params.iter().enumerate() {
                    if self.is_param_mutated(pname) {
                        continue;
                    }
                    let suffix = if b == pname {
                        Some(None)
                    } else {
                        b.strip_prefix(&format!("{pname}."))
                            .map(|s| Some(s.to_owned()))
                    };
                    if let Some(suf) = suffix {
                        let key = (pidx, suf);
                        let entry = cur_diffs.entry(key).or_insert(c);
                        if c < *entry {
                            *entry = c;
                        }
                    }
                }
            }
        }
        self.ok_ret_param_diffs = Some(match self.ok_ret_param_diffs.take() {
            None => cur_diffs,
            Some(prev) => {
                let mut joined = BTreeMap::new();
                for (k, c1) in prev {
                    if let Some(c2) = cur_diffs.get(&k) {
                        joined.insert(k, c1.max(*c2));
                    }
                }
                joined
            }
        });
    }

    fn record_return_val(&mut self, env: &RelEnv, ret_expr: &Expr) {
        if env.unreachable {
            return;
        }
        match &self.func.ret_ty {
            IrTy::Result(ok_ty, _) => {
                if let Expr::Call { callee, args, .. } = ret_expr
                    && (callee == "Ok" || callee.ends_with("::Ok"))
                    && args.len() == 1
                {
                    self.record_ok_param_facts(env, Some(&args[0]));
                    if matches!(ok_ty.as_ref(), IrTy::Handle(_)) {
                        let hiv = self
                            .eval_handle_idx_interval(env, &args[0])
                            .unwrap_or_else(|| Interval::new(0, i128::from(u32::MAX)));
                        self.ok_handle_idx = Some(match self.ok_handle_idx {
                            None => hiv,
                            Some(prev) => prev.join(hiv),
                        });
                        self.ok_handle_idx_seen = true;
                    }
                    if Interval::from_ir_ty(ok_ty).is_some() {
                        let (iv, _) = env.eval_interval(&args[0], &self.consts);
                        let widened = widen_if_wraps(iv, ok_ty);
                        self.ok_ret = Some(match (self.ok_ret, widened) {
                            (None, w) => return self.set_ok_ret(w),
                            (Some(prev), Some(w)) => prev.join(w),
                            (Some(prev), None) => prev,
                        });
                        self.ok_ret_seen = true;
                    }
                }
            }
            IrTy::Handle(_) => {
                let hiv = self
                    .eval_handle_idx_interval(env, ret_expr)
                    .unwrap_or_else(|| Interval::new(0, i128::from(u32::MAX)));
                self.direct_handle_idx = Some(match self.direct_handle_idx {
                    None => hiv,
                    Some(prev) => prev.join(hiv),
                });
                self.direct_handle_idx_seen = true;
            }
            scalar_ty if Interval::from_ir_ty(scalar_ty).is_some() => {
                let (iv, _) = env.eval_interval(ret_expr, &self.consts);
                if let Some(w) = widen_if_wraps(iv, scalar_ty) {
                    self.direct_ret = Some(match self.direct_ret {
                        None => w,
                        Some(prev) => prev.join(w),
                    });
                } else {
                    self.direct_ret = Some(Interval::top());
                }
                self.direct_ret_seen = true;
            }
            _ => {}
        }
    }

    fn set_ok_ret(&mut self, widened: Option<Interval>) {
        self.ok_ret = widened;
        self.ok_ret_seen = true;
    }

    fn bind_ty_in_env(&mut self, env: &mut RelEnv, path: &str, ty: &IrTy) {
        self.var_tys.insert(path.to_owned(), ty.clone());
        if let Some(iv) = Interval::from_ir_ty(ty) {
            env.set_ty_bound(path, iv);
            env.set_var(path, iv, None);
            return;
        }
        match ty {
            IrTy::Handle(_) => {
                let hk = handle_idx_key(path);
                let hiv = Interval::new(0, i128::from(u32::MAX));
                env.set_ty_bound(&hk, hiv);
                env.set_var(&hk, hiv, None);
            }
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

    fn eval_handle_idx_interval(&self, env: &RelEnv, expr: &Expr) -> Option<Interval> {
        let u32_iv = Interval::new(0, i128::from(u32::MAX));
        match expr {
            Expr::Call { callee, args, .. }
                if (callee == "Handle::new" || callee.ends_with("::Handle::new"))
                    && args.len() == 2 =>
            {
                let (iv, _) = env.eval_interval(&args[0], &self.consts);
                Some(widen_if_wraps(iv, &IrTy::U32).unwrap_or(u32_iv))
            }
            Expr::Call { callee, args, .. } => {
                let summary = self.lookup_summary(callee)?;
                self.callee_requires_proved(env, summary, args)?;
                summary.direct_handle_idx
            }
            Expr::Try(inner, _) => {
                let Expr::Call { callee, args, .. } = inner.as_ref() else {
                    return None;
                };
                let summary = self.lookup_summary(callee)?;
                self.callee_requires_proved(env, summary, args)?;
                summary.ok_handle_idx
            }
            Expr::Ident(_, _) | Expr::Field { .. } => {
                let path = expr_to_path(expr)?;
                let hk = handle_idx_key(&path);
                env.vars.get(&hk).copied()
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                if arms.is_empty() {
                    return None;
                }
                let ok_iv = expr_to_path(scrutinee)
                    .and_then(|sp| env.vars.get(&ok_handle_idx_key(&sp)).copied());
                let mut joined: Option<Interval> = None;
                for arm in arms {
                    let is_ok = arm.pat == "Ok" || arm.pat.ends_with("::Ok");
                    let arm_iv = if is_ok
                        && let Some(b) = &arm.binding
                        && let Some(hiv) = ok_iv
                    {
                        let mut arm_env = env.clone();
                        let hk = handle_idx_key(b);
                        arm_env.set_ty_bound(&hk, u32_iv);
                        arm_env.set_var(&hk, hiv, None);
                        self.eval_handle_idx_interval(&arm_env, &arm.expr)
                    } else {
                        self.eval_handle_idx_interval(env, &arm.expr)
                    }?;
                    joined = Some(match joined {
                        None => arm_iv,
                        Some(prev) => prev.join(arm_iv),
                    });
                }
                joined
            }
            _ => None,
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
            match convert_to_ty(iv, &self.func.ret_ty) {
                Some((conv_iv, true)) => r_env.set_var("result", conv_iv, form),
                Some((conv_iv, false)) => r_env.set_var("result", conv_iv, None),
                None => r_env.set_var("result", iv, form),
            }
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
                    let (mut iv, mut form) = self.eval_expr(&env, value);
                    let resolved_ty = if let Some(st) = ty {
                        Some(IrTy::from_surface(st))
                    } else {
                        self.infer_expr_ty(value)
                    };
                    if let Some(ir_ty) = resolved_ty {
                        self.var_tys.insert(name.clone(), ir_ty.clone());
                        if let Some(t_iv) = Interval::from_ir_ty(&ir_ty) {
                            env.set_ty_bound(name, t_iv);
                        }
                        if let Some((conv_iv, kept)) = convert_to_ty(iv, &ir_ty) {
                            iv = conv_iv;
                            if !kept {
                                form = None;
                            }
                        }
                    }
                    env.set_var(name, iv, form);
                    if let Some(h_iv) = self.eval_handle_idx_interval(&env, value) {
                        let hk = handle_idx_key(name);
                        env.set_ty_bound(&hk, Interval::new(0, i128::from(u32::MAX)));
                        env.set_var(&hk, h_iv, None);
                    }
                    if let Expr::Call { callee, args, .. } = value
                        && let Some(summary) = self.lookup_summary(callee)
                        && self.callee_requires_proved(&env, summary, args).is_some()
                    {
                        if let Some(ok_h_iv) = summary.ok_handle_idx {
                            let ok_hk = ok_handle_idx_key(name);
                            env.set_ty_bound(&ok_hk, Interval::new(0, i128::from(u32::MAX)));
                            env.set_var(&ok_hk, ok_h_iv, None);
                        }
                        let mut facts = Vec::new();
                        for (&pidx, &piv) in &summary.ok_param_handle_idx {
                            if let Some(arg) = args.get(pidx)
                                && let Some(ap) = arg_to_path(arg)
                            {
                                facts.push((handle_idx_key(&ap), piv));
                            }
                        }
                        if !facts.is_empty() {
                            env.result_ok_facts.insert(name.clone(), facts);
                        }
                    }
                    if let Expr::Try(inner, _) = value
                        && let Expr::Call { callee, args, .. } = inner.as_ref()
                        && let Some(summary) = self.lookup_summary(callee)
                        && self.callee_requires_proved(&env, summary, args).is_some()
                    {
                        for (&pidx, &piv) in &summary.ok_param_handle_idx {
                            if let Some(arg) = args.get(pidx)
                                && let Some(ap) = arg_to_path(arg)
                            {
                                env.tighten(&handle_idx_key(&ap), piv);
                            }
                        }
                        for (pidx, field_opt, c) in &summary.ok_ret_param_diffs {
                            if let Some(arg) = args.get(*pidx)
                                && let Some(ap) = arg_to_path(arg)
                            {
                                let target_path = match field_opt {
                                    Some(f) => format!("{ap}.{f}"),
                                    None => ap,
                                };
                                env.add_diff(name, &target_path, *c);
                            }
                        }
                    }
                    self.apply_callee_ensures(&mut env, name, value);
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
                        if let Some((conv_iv, _)) =
                            self.var_tys.get(&path).and_then(|t| convert_to_ty(next, t))
                        {
                            next = conv_iv;
                        }
                        env.set_var(&path, next, None);
                    } else {
                        match self
                            .var_tys
                            .get(&path)
                            .and_then(|t| convert_to_ty(rhs_iv, t))
                        {
                            Some((conv_iv, true)) => env.set_var(&path, conv_iv, rhs_form),
                            Some((conv_iv, false)) => env.set_var(&path, conv_iv, None),
                            None => env.set_var(&path, rhs_iv, rhs_form),
                        }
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
                        self.record_return_val(&env, rv);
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
                    let mut pre_ivs = BTreeMap::new();
                    for m in &mutated {
                        pre_ivs.insert(m.clone(), env.interval_of(m));
                    }
                    for m in &mutated {
                        env.invalidate_var(m);
                        if let Some(ty) = self.var_tys.get(m).cloned()
                            && let Some(t_iv) = Interval::from_ir_ty(&ty)
                        {
                            env.set_ty_bound(m, t_iv);
                            env.set_var(m, t_iv, None);
                        }
                    }
                    // Sound monotone induction: preserve lower bound for wrap-free incrementing
                    // counters and upper bound for wrap-free decrementing counters.
                    let mut probe_env = env.clone();
                    probe_env.refine_cond(cond, true, &self.consts);
                    for m in &mutated {
                        if let Some(ty_iv) = self.var_tys.get(m).and_then(Interval::from_ir_ty)
                            && let Some(pre) = pre_ivs.get(m).copied()
                            && !pre.is_empty()
                            && let Some(dir) = check_monotone_var_updates(body, m)
                        {
                            let cond_iv = probe_env.interval_of(m);
                            match dir {
                                MonoDir::Inc(max_step) => {
                                    if !cond_iv.is_empty()
                                        && cond_iv
                                            .hi
                                            .checked_add(max_step)
                                            .is_some_and(|hi| hi <= ty_iv.hi)
                                    {
                                        env.tighten(m, Interval::new(pre.lo, ty_iv.hi));
                                    }
                                }
                                MonoDir::Dec(max_step) => {
                                    if !cond_iv.is_empty()
                                        && cond_iv
                                            .lo
                                            .checked_sub(max_step)
                                            .is_some_and(|lo| lo >= ty_iv.lo)
                                    {
                                        env.tighten(m, Interval::new(ty_iv.lo, pre.hi));
                                    }
                                }
                            }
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
                        self.refine_result_pred(&mut then_env, cond, true);
                        let mut else_env = env.clone();
                        else_env.refine_cond(cond, false, &self.consts);
                        self.refine_result_pred(&mut else_env, cond, false);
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
                            self.record_return_val(&env, expr);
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
            Expr::Call { callee, args, .. } => {
                for a in args {
                    let _ = self.eval_expr(env, a);
                }
                if let Some(summary) = self.lookup_summary(callee)
                    && self.callee_requires_proved(env, summary, args).is_some()
                    && let Some(ret_iv) = summary.direct_ret
                {
                    return (ret_iv, None);
                }
                (Interval::top(), None)
            }
            Expr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                let _ = self.eval_expr(env, receiver);
                for a in args {
                    let _ = self.eval_expr(env, a);
                }
                if self
                    .resolve_ty(receiver)
                    .is_some_and(|t| matches!(unwrap_ref_ty(&t), IrTy::Handle(_)))
                {
                    if method == "index"
                        && let Some(p) = expr_to_path(receiver)
                    {
                        let hk = handle_idx_key(&p);
                        let iv = env
                            .interval_of(&hk)
                            .intersect(Interval::new(0, i128::from(u32::MAX)));
                        return (iv, Some(LinearForm::Alias(hk)));
                    }
                    if matches!(method.as_str(), "index" | "generation") {
                        return (Interval::new(0, i128::from(u32::MAX)), None);
                    }
                }
                (Interval::top(), None)
            }
            Expr::Try(inner, _) => {
                if let Expr::Call { callee, args, .. } = inner.as_ref() {
                    for a in args {
                        let _ = self.eval_expr(env, a);
                    }
                    if let Some(summary) = self.lookup_summary(callee)
                        && self.callee_requires_proved(env, summary, args).is_some()
                        && let Some(ok_iv) = summary.ok_ret
                    {
                        return (ok_iv, None);
                    }
                    return (Interval::top(), None);
                }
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
            Expr::Call { callee, .. } => {
                if callee == "Handle::new" || callee.ends_with("::Handle::new") {
                    return Some(IrTy::Handle(Box::new(IrTy::U64)));
                }
                if let Some(f) = self.lookup_fn_ir(callee) {
                    return Some(f.ret_ty.clone());
                }
                self.module
                    .externs
                    .iter()
                    .find(|ex| ex.name == *callee)
                    .map(|ex| ex.ret_ty.clone())
            }
            Expr::Try(inner, _) => match self.infer_expr_ty(inner)? {
                IrTy::Result(ok, _) => Some(*ok),
                _ => None,
            },
            Expr::MethodCall {
                receiver, method, ..
            } => {
                if matches!(method.as_str(), "index" | "generation")
                    && self
                        .resolve_ty(receiver)
                        .is_some_and(|t| matches!(unwrap_ref_ty(&t), IrTy::Handle(_)))
                {
                    Some(IrTy::U32)
                } else if method == "is_valid" {
                    Some(IrTy::Bool)
                } else {
                    None
                }
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                if let Some(IrTy::Result(ok, _)) = self.resolve_ty(scrutinee)
                    && arms.iter().any(|a| {
                        (a.pat == "Ok" || a.pat.ends_with("::Ok"))
                            && a.binding.is_some()
                            && matches!(&a.expr, Expr::Ident(n, _) if Some(n) == a.binding.as_ref())
                    })
                {
                    return Some(*ok);
                }
                arms.iter().find_map(|a| self.infer_expr_ty(&a.expr))
            }
            Expr::If {
                then_body,
                else_body,
                ..
            } => {
                let tail_then = then_body.last().and_then(|s| match s {
                    Stmt::Expr(e) => self.infer_expr_ty(e),
                    _ => None,
                });
                tail_then.or_else(|| {
                    else_body.last().and_then(|s| match s {
                        Stmt::Expr(e) => self.infer_expr_ty(e),
                        _ => None,
                    })
                })
            }
            _ => None,
        }
    }
}

fn handle_idx_key(path: &str) -> String {
    format!("{path}.__handle_idx")
}

fn ok_handle_idx_key(path: &str) -> String {
    format!("{path}.__ok_handle_idx")
}

fn arg_to_path(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Borrow { target, .. } => arg_to_path(target),
        other => expr_to_path(other),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MonoDir {
    Inc(i128),
    Dec(i128),
}

fn merge_mono_dir(cur: &mut Option<MonoDir>, next: MonoDir) -> bool {
    match (*cur, next) {
        (None, n) => {
            *cur = Some(n);
            true
        }
        (Some(MonoDir::Inc(a)), MonoDir::Inc(b)) => {
            *cur = Some(MonoDir::Inc(a.max(b)));
            true
        }
        (Some(MonoDir::Dec(a)), MonoDir::Dec(b)) => {
            *cur = Some(MonoDir::Dec(a.max(b)));
            true
        }
        _ => false,
    }
}

fn scan_monotone_updates(stmts: &[Stmt], var: &str, out: &mut Option<MonoDir>) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Assign {
                name,
                fields,
                op,
                value,
                ..
            } => {
                let path = if fields.is_empty() {
                    name.clone()
                } else {
                    format!("{name}.{}", fields.join("."))
                };
                if path != var {
                    continue;
                }
                let step = match op.to_bin_op() {
                    Some(BinOp::Add) => match value {
                        Expr::Int(k, _) if (1..=64).contains(k) => {
                            Some(MonoDir::Inc(i128::from(*k)))
                        }
                        _ => None,
                    },
                    Some(BinOp::Sub) => match value {
                        Expr::Int(k, _) if (1..=64).contains(k) => {
                            Some(MonoDir::Dec(i128::from(*k)))
                        }
                        _ => None,
                    },
                    None => match value {
                        Expr::Bin {
                            op: BinOp::Add,
                            lhs,
                            rhs,
                            ..
                        } => {
                            if expr_to_path(lhs).as_deref() == Some(var)
                                && let Expr::Int(k, _) = rhs.as_ref()
                                && (1..=64).contains(k)
                            {
                                Some(MonoDir::Inc(i128::from(*k)))
                            } else if expr_to_path(rhs).as_deref() == Some(var)
                                && let Expr::Int(k, _) = lhs.as_ref()
                                && (1..=64).contains(k)
                            {
                                Some(MonoDir::Inc(i128::from(*k)))
                            } else {
                                None
                            }
                        }
                        Expr::Bin {
                            op: BinOp::Sub,
                            lhs,
                            rhs,
                            ..
                        } if expr_to_path(lhs).as_deref() == Some(var)
                            && let Expr::Int(k, _) = rhs.as_ref()
                            && (1..=64).contains(k) =>
                        {
                            Some(MonoDir::Dec(i128::from(*k)))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some(dir) = step else {
                    return false;
                };
                if !merge_mono_dir(out, dir) {
                    return false;
                }
            }
            Stmt::ForRange { body, .. } | Stmt::While { body, .. } => {
                if !scan_monotone_updates(body, var, out) {
                    return false;
                }
            }
            Stmt::Expr(Expr::If {
                then_body,
                else_body,
                ..
            }) => {
                if !scan_monotone_updates(then_body, var, out)
                    || !scan_monotone_updates(else_body, var, out)
                {
                    return false;
                }
            }
            Stmt::Expr(Expr::Loop { body, .. }) if !scan_monotone_updates(body, var, out) => {
                return false;
            }
            _ => {}
        }
    }
    true
}

fn check_monotone_var_updates(stmts: &[Stmt], var: &str) -> Option<MonoDir> {
    let mut out = None;
    if scan_monotone_updates(stmts, var, &mut out) {
        out
    } else {
        None
    }
}

fn detect_result_pred(func: &FnIr) -> Option<ResultPredKind> {
    if func.params.len() != 1 || func.ret_ty != IrTy::Bool {
        return None;
    }
    if !matches!(func.params[0].1, IrTy::Result(_, _)) {
        return None;
    }
    let pname = &func.params[0].0;
    let [
        Stmt::Expr(Expr::Match {
            scrutinee, arms, ..
        }),
    ] = func.body.as_slice()
    else {
        return None;
    };
    if expr_to_path(scrutinee).as_deref() != Some(pname.as_str()) {
        return None;
    }
    let mut ok_bool: Option<bool> = None;
    let mut err_bool: Option<bool> = None;
    for arm in arms {
        let Expr::Bool(val, _) = arm.expr else {
            return None;
        };
        if arm.pat == "Ok" || arm.pat.ends_with("::Ok") {
            ok_bool = Some(val);
        } else if arm.pat == "Err" || arm.pat.ends_with("::Err") {
            err_bool = Some(val);
        } else {
            return None;
        }
    }
    match (ok_bool, err_bool) {
        (Some(false), Some(true)) => Some(ResultPredKind::IsErr),
        (Some(true), Some(false)) => Some(ResultPredKind::IsOk),
        _ => None,
    }
}

pub(crate) fn unwrap_ref_ty(ty: &IrTy) -> &IrTy {
    match ty {
        IrTy::Ref { inner, .. } => inner.as_ref(),
        other => other,
    }
}

pub(crate) fn eval_const_i128(expr: &Expr, known: &BTreeMap<String, i128>) -> Option<i128> {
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

pub(crate) fn collect_mutated(stmts: &[Stmt], out: &mut BTreeSet<String>) {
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

/// Models the implicit conversion of a value in `iv` to the scalar type `ty`.
///
/// Backend Tier 1 lowers integer arithmetic with 64-bit wraparound and lowers a
/// narrowing or sign change as a truncating cast. Both reduce the value modulo
/// `2^N` of the destination type. Returns the converted interval and `true` when
/// every value in `iv` already fits `ty`, so the value (and its linear form) is
/// unchanged. Returns `None` when `ty` is not an interval-tracked scalar type.
fn convert_to_ty(iv: Interval, ty: &IrTy) -> Option<(Interval, bool)> {
    let ty_iv = Interval::from_ir_ty(ty)?;
    if !iv.is_empty() && iv.lo >= ty_iv.lo && iv.hi <= ty_iv.hi {
        return Some((iv, true));
    }
    if iv.is_empty() || matches!(ty, IrTy::Bool) {
        return Some((ty_iv, false));
    }
    Some((wrap_into(iv, ty_iv).unwrap_or(ty_iv), false))
}

fn wrap_into(iv: Interval, ty_iv: Interval) -> Option<Interval> {
    let modulus = ty_iv.hi.checked_sub(ty_iv.lo)?.checked_add(1)?;
    if iv.hi.checked_sub(iv.lo)? >= modulus {
        return None;
    }
    let wrap = |v: i128| -> Option<i128> {
        ty_iv
            .lo
            .checked_add(v.checked_sub(ty_iv.lo)?.rem_euclid(modulus))
    };
    let (lo, hi) = (wrap(iv.lo)?, wrap(iv.hi)?);
    (lo <= hi).then_some(Interval::new(lo, hi))
}

fn widen_if_wraps(iv: Interval, scalar_ty: &IrTy) -> Option<Interval> {
    let ty_iv = Interval::from_ir_ty(scalar_ty)?;
    if iv.is_empty() || iv.lo < ty_iv.lo || iv.hi > ty_iv.hi {
        Some(ty_iv)
    } else {
        Some(iv)
    }
}

fn subst_expr(
    expr: &Expr,
    pmap: &BTreeMap<String, Expr>,
    result_expr: Option<&Expr>,
) -> Option<Expr> {
    match expr {
        Expr::Int(_, _) | Expr::Bool(_, _) | Expr::Str(_, _) => Some(expr.clone()),
        Expr::Ident(name, _) => {
            if name == "result" {
                return result_expr.cloned();
            }
            if let Some(rep) = pmap.get(name) {
                Some(rep.clone())
            } else {
                Some(expr.clone())
            }
        }
        Expr::Field { target, name, span } => Some(Expr::Field {
            target: Box::new(subst_expr(target, pmap, result_expr)?),
            name: name.clone(),
            span: *span,
        }),
        Expr::Index {
            target,
            index,
            span,
        } => Some(Expr::Index {
            target: Box::new(subst_expr(target, pmap, result_expr)?),
            index: Box::new(subst_expr(index, pmap, result_expr)?),
            span: *span,
        }),
        Expr::Bin { op, lhs, rhs, span } => Some(Expr::Bin {
            op: *op,
            lhs: Box::new(subst_expr(lhs, pmap, result_expr)?),
            rhs: Box::new(subst_expr(rhs, pmap, result_expr)?),
            span: *span,
        }),
        Expr::Unary {
            op,
            expr: inner,
            span,
        } => Some(Expr::Unary {
            op: *op,
            expr: Box::new(subst_expr(inner, pmap, result_expr)?),
            span: *span,
        }),
        _ => None,
    }
}

pub(crate) fn is_opaque_secret_fn(func: &FnIr) -> bool {
    func.attrs.is_crypto_leaf
        || func.ret_is_secret
        || matches!(func.ret_ty, IrTy::SecretHandle)
        || func
            .params
            .iter()
            .any(|(_, ty, is_sec)| *is_sec || matches!(ty, IrTy::SecretHandle))
}

fn build_summaries_pass(
    module: &ModuleIr,
    prev: &BTreeMap<String, FnSummary>,
) -> BTreeMap<String, FnSummary> {
    let mut out = BTreeMap::new();
    for func in &module.functions {
        if is_opaque_secret_fn(func)
            || !func.declared_effects.is_empty()
            || !func.inferred_effects.is_empty()
        {
            continue;
        }
        let mut analyzer = Analyzer::new(module, func, prev);
        let init_env = analyzer.init_env();
        let body_env = analyzer.eval_requires_else_guards(init_env);
        let _ = analyzer.eval_stmts(&func.body, body_env, true);

        let all_ensures_proved = analyzer
            .obligations
            .iter()
            .filter(|o| o.kind == ObligationKind::Ensures)
            .all(|o| o.status == ObligationStatus::Proved);
        let proved_ensures = if all_ensures_proved {
            func.contracts
                .iter()
                .filter(|c| c.kind == ContractKind::Ensures)
                .map(|c| c.expr.clone())
                .collect()
        } else {
            Vec::new()
        };
        let plain_requires = func
            .contracts
            .iter()
            .filter(|c| c.kind == ContractKind::Requires && c.fallback.is_none())
            .map(|c| c.expr.clone())
            .collect();
        let param_names = func.params.iter().map(|(n, _, _)| n.clone()).collect();
        let ok_ret_param_diffs = analyzer
            .ok_ret_param_diffs
            .map(|m| {
                m.into_iter()
                    .map(|((pidx, suf), c)| (pidx, suf, c))
                    .collect()
            })
            .unwrap_or_default();
        out.insert(
            func.name.clone(),
            FnSummary {
                direct_ret: if analyzer.direct_ret_seen {
                    analyzer.direct_ret
                } else {
                    None
                },
                ok_ret: if analyzer.ok_ret_seen {
                    analyzer.ok_ret
                } else {
                    None
                },
                direct_handle_idx: if analyzer.direct_handle_idx_seen {
                    analyzer.direct_handle_idx
                } else {
                    None
                },
                ok_handle_idx: if analyzer.ok_handle_idx_seen {
                    analyzer.ok_handle_idx
                } else {
                    None
                },
                ok_param_handle_idx: analyzer.ok_param_handle_idx.unwrap_or_default(),
                ok_ret_param_diffs,
                result_pred: detect_result_pred(func),
                proved_ensures,
                plain_requires,
                param_names,
            },
        );
    }
    out
}

fn build_summaries(module: &ModuleIr) -> BTreeMap<String, FnSummary> {
    let pass1 = build_summaries_pass(module, &BTreeMap::new());
    build_summaries_pass(module, &pass1)
}

/// Analyzes one lowered function under `Verify Lane V1`.
pub fn analyze_function(module: &ModuleIr, func: &FnIr) -> FnAnalysis {
    if is_opaque_secret_fn(func) {
        return FnAnalysis {
            verdict: VerifyVerdict::Unsupported,
            proved: 0,
            refuted: 0,
            unknown: 0,
            cex: String::new(),
            obligations: Vec::new(),
        };
    }

    let summaries = build_summaries(module);
    let mut analyzer = Analyzer::new(module, func, &summaries);
    let init_env = analyzer.init_env();
    let body_env = analyzer.eval_requires_else_guards(init_env);
    let _ = analyzer.eval_stmts(&func.body, body_env, true);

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
