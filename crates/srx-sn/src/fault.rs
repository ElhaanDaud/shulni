//! Canonical `u8` fault discriminants shared by `Backend Tier 1` (ISO C11) and `Backend Tier 2` (`WASI 0.3`).
//!
//! Discriminants `1..=7` map 1-for-1 to `sn-base::math::TrapKind` (`0..=6`, untouched);
//! `8..=11` cover contract guards, yielding state-machine dispatch, and `?` unwrap traps.

/// Canonical runtime fault kind packed into the low byte of `fault_kind_word`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SnFaultKind {
    AddOverflow = 1,
    SubUnderflow = 2,
    MulOverflow = 3,
    DivByZero = 4,
    DivOverflow = 5,
    ShiftRange = 6,
    Bounds = 7,
    RequiresFailed = 8,
    EnsuresFailed = 9,
    InvalidState = 10,
    TryUnwrap = 11,
}

impl SnFaultKind {
    /// Returns the wire/telemetry `u8` discriminant (`1..=11`).
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Decodes a `u8` discriminant into a [`SnFaultKind`], returning `None` outside `1..=11`.
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::AddOverflow),
            2 => Some(Self::SubUnderflow),
            3 => Some(Self::MulOverflow),
            4 => Some(Self::DivByZero),
            5 => Some(Self::DivOverflow),
            6 => Some(Self::ShiftRange),
            7 => Some(Self::Bounds),
            8 => Some(Self::RequiresFailed),
            9 => Some(Self::EnsuresFailed),
            10 => Some(Self::InvalidState),
            11 => Some(Self::TryUnwrap),
            _ => None,
        }
    }

    /// Returns the canonical variant name string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AddOverflow => "AddOverflow",
            Self::SubUnderflow => "SubUnderflow",
            Self::MulOverflow => "MulOverflow",
            Self::DivByZero => "DivByZero",
            Self::DivOverflow => "DivOverflow",
            Self::ShiftRange => "ShiftRange",
            Self::Bounds => "Bounds",
            Self::RequiresFailed => "RequiresFailed",
            Self::EnsuresFailed => "EnsuresFailed",
            Self::InvalidState => "InvalidState",
            Self::TryUnwrap => "TryUnwrap",
        }
    }
}
