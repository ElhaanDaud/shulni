//! `sn-bridge` — coarse-grained `FoundationBridge` codegen, `ModuleSeam` ABI verification,
//! and handle-batched host dispatch seams (`specs/abi.md`, `features/interop.md`).

pub mod codegen;
pub mod runtime;
pub mod schema;

pub use runtime::{BackendRoute, BridgeStatus, FoundationHost, dispatch_checked};
pub use schema::{BridgeCrate, BridgeSeamSpec, SRX_ABI_VERSION, canonical_seams};
