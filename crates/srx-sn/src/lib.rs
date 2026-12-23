//! `srx-sn` — excluded Track B Wave 0 bootstrap compiler for `Shulini` (`.sn`).
//!
//! Zero external crates, `#![forbid(unsafe_code)]`, strict ISO C11 backend (`sn-emit-core`),
//! and harness-side `edit-CAS` protocol per `specs/sn.md` and `adr/0009-shulini.md`.

pub mod c11;
pub mod cas;
pub mod frontend;
pub mod guide;
pub mod inspect;
pub mod ir;
pub mod mono;
pub mod pkg;
pub mod sha256;

/// Compiles one `.sn` source buffer through `frontend` and `ir` validation.
pub fn check_source(file: &str, src: &str) -> Result<ir::ModuleIr, Vec<frontend::Diagnostic>> {
    check_source_with_profile(file, src, ir::TargetProfile::HostOsSlab)
}

/// Compiles one `.sn` source buffer under an explicit [`ir::TargetProfile`].
pub fn check_source_with_profile(
    file: &str,
    src: &str,
    profile: ir::TargetProfile,
) -> Result<ir::ModuleIr, Vec<frontend::Diagnostic>> {
    let ast = frontend::parse_module(file, src)?;
    ir::lower_and_check_with_profile(&ast, src, profile)
}
