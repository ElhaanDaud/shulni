//! Deterministic checked and wrapping 64-bit arithmetic matching `srx-sn` trap semantics.

use core::fmt;

/// Normative `ModuleSeam` ABI version matching `SRX_ABI_VERSION` in emitted C11 headers.
pub const SRX_ABI_VERSION: u32 = 1;

/// Deterministic arithmetic and safety trap class (`specs/wasm.md` §3).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrapKind {
    AddOverflow,
    SubUnderflow,
    MulOverflow,
    DivByZero,
    DivOverflow,
    ShiftRange,
    Bounds,
}

impl fmt::Display for TrapKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AddOverflow => f.write_str("addition overflow"),
            Self::SubUnderflow => f.write_str("subtraction underflow"),
            Self::MulOverflow => f.write_str("multiplication overflow"),
            Self::DivByZero => f.write_str("division by zero"),
            Self::DivOverflow => f.write_str("signed division overflow"),
            Self::ShiftRange => f.write_str("shift width out of range"),
            Self::Bounds => f.write_str("index out of bounds"),
        }
    }
}

impl core::error::Error for TrapKind {}

/// Checked `u64` addition returning [`TrapKind::AddOverflow`] on overflow.
pub const fn trap_add_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    match a.checked_add(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::AddOverflow),
    }
}

/// Checked `u64` subtraction returning [`TrapKind::SubUnderflow`] on underflow.
pub const fn trap_sub_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    match a.checked_sub(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::SubUnderflow),
    }
}

/// Checked `u64` multiplication returning [`TrapKind::MulOverflow`] on overflow.
pub const fn trap_mul_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    match a.checked_mul(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::MulOverflow),
    }
}

/// Checked `u64` division returning [`TrapKind::DivByZero`] when `b == 0`.
pub const fn trap_div_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    if b == 0 {
        return Err(TrapKind::DivByZero);
    }
    Ok(a / b)
}

/// Checked `u64` remainder returning [`TrapKind::DivByZero`] when `b == 0`.
pub const fn trap_rem_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    if b == 0 {
        return Err(TrapKind::DivByZero);
    }
    Ok(a % b)
}

/// Checked `i64` addition returning [`TrapKind::AddOverflow`] on overflow.
pub const fn trap_add_i64(a: i64, b: i64) -> Result<i64, TrapKind> {
    match a.checked_add(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::AddOverflow),
    }
}

/// Checked `i64` subtraction returning [`TrapKind::SubUnderflow`] on overflow/underflow.
pub const fn trap_sub_i64(a: i64, b: i64) -> Result<i64, TrapKind> {
    match a.checked_sub(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::SubUnderflow),
    }
}

/// Checked `i64` multiplication returning [`TrapKind::MulOverflow`] on overflow.
pub const fn trap_mul_i64(a: i64, b: i64) -> Result<i64, TrapKind> {
    match a.checked_mul(b) {
        Some(v) => Ok(v),
        None => Err(TrapKind::MulOverflow),
    }
}

/// Checked `i64` division returning `DivByZero` or `DivOverflow` (`i64::MIN / -1`).
pub const fn trap_div_i64(a: i64, b: i64) -> Result<i64, TrapKind> {
    if b == 0 {
        return Err(TrapKind::DivByZero);
    }
    if a == i64::MIN && b == -1 {
        return Err(TrapKind::DivOverflow);
    }
    Ok(a / b)
}

/// Checked `i64` remainder returning `DivByZero` or `DivOverflow` (`i64::MIN % -1`).
pub const fn trap_rem_i64(a: i64, b: i64) -> Result<i64, TrapKind> {
    if b == 0 {
        return Err(TrapKind::DivByZero);
    }
    if a == i64::MIN && b == -1 {
        return Err(TrapKind::DivOverflow);
    }
    Ok(a % b)
}

/// Modular wrapping `u64` addition.
#[must_use]
pub const fn wrap_add_u64(a: u64, b: u64) -> u64 {
    a.wrapping_add(b)
}

/// Modular wrapping `u64` subtraction.
#[must_use]
pub const fn wrap_sub_u64(a: u64, b: u64) -> u64 {
    a.wrapping_sub(b)
}

/// Modular wrapping `u64` multiplication.
#[must_use]
pub const fn wrap_mul_u64(a: u64, b: u64) -> u64 {
    a.wrapping_mul(b)
}

/// Checked `u64` left shift returning [`TrapKind::ShiftRange`] when `b >= 64`.
pub const fn trap_shl_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    if b >= 64 {
        return Err(TrapKind::ShiftRange);
    }
    Ok(a << b)
}

/// Checked `u64` logical right shift returning [`TrapKind::ShiftRange`] when `b >= 64`.
pub const fn trap_shr_u64(a: u64, b: u64) -> Result<u64, TrapKind> {
    if b >= 64 {
        return Err(TrapKind::ShiftRange);
    }
    Ok(a >> b)
}
