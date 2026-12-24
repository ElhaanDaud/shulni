//! `sn-lsp` — zero-dependency pure-Rust Language Server Protocol (`LSP 3.17`) server
//! for Shulni (`.sn`) backed directly by `srx-sn`.

pub mod analysis;
pub mod json;
pub mod server;
pub mod text_pos;
pub mod transport;
pub mod workspace;

pub use server::LspServer;
