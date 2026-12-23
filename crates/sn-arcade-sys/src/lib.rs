//! Minimal `cdylib` C-ABI leaf exporting the 6 `sn-arcade` WASM functions.

use sn_arcade::ArcadeEngine;
use sn_arcade::protocol::{RC_OK, RC_UNINIT};
use std::ptr;
use std::sync::Mutex;

static ENGINE: Mutex<Option<ArcadeEngine>> = Mutex::new(None);

/// Initialize the singleton arcade engine for `game_id`.
// SAFETY: Exports a flat scalar-only C ABI symbol with zero pointer arguments.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_init(
    game_id: u32,
    utc_day: u32,
    width: u32,
    height: u32,
    flags: u32,
) -> u32 {
    let engine = match ArcadeEngine::new(game_id, utc_day, width, height, flags) {
        Ok(e) => e,
        Err(rc) => return rc,
    };
    let mut guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(engine);
    RC_OK
}

/// Resize the active viewport.
// SAFETY: Exports a flat scalar-only C ABI symbol with zero pointer arguments.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_resize(width: u32, height: u32) -> u32 {
    let mut guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => engine.resize(width, height),
        None => RC_UNINIT,
    }
}

/// Advance simulation by `dt_us` microseconds.
// SAFETY: Exports a flat scalar-only C ABI symbol with zero pointer arguments.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_tick(dt_us: u32) -> u32 {
    let mut guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => engine.tick(dt_us),
        None => RC_UNINIT,
    }
}

/// Encode the current frame command buffer and return its byte length or error code.
// SAFETY: Exports a flat scalar-only C ABI symbol returning a status/length value.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_render() -> u32 {
    let mut guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => match engine.render() {
            Ok(len) => len,
            Err(rc) => rc,
        },
        None => RC_UNINIT,
    }
}

/// Return a const pointer to the command buffer in WASM linear memory.
// SAFETY: Pointer stays valid until the next `arcade_render` call in single-threaded WASM.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_cmd_ptr() -> *const u8 {
    let guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.cmd_ptr(),
        None => ptr::null(),
    }
}

/// Return a mutable pointer to the fixed 64-byte input buffer in WASM linear memory.
// SAFETY: Pointer targets the fixed-size input array owned by the initialized engine.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn arcade_input_ptr() -> *mut u8 {
    let mut guard = match ENGINE.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => engine.input_ptr(),
        None => ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sn_arcade::protocol::{
        GAME_ID_ARENA, GAME_ID_CAS, GAME_ID_EFFECTS, GAME_ID_FFI, GAME_ID_PQC, GAME_ID_SECRETS,
        RC_INVALID_GAME,
    };

    #[test]
    fn abi_rejects_invalid_game_and_initializes_all_six_games() {
        assert_eq!(arcade_init(0, 20_000, 640, 480, 0), RC_INVALID_GAME);
        assert_eq!(arcade_init(7, 20_000, 640, 480, 0), RC_INVALID_GAME);
        assert_eq!(arcade_init(99, 20_000, 640, 480, 0), RC_INVALID_GAME);
        for game_id in [
            GAME_ID_EFFECTS,
            GAME_ID_ARENA,
            GAME_ID_SECRETS,
            GAME_ID_CAS,
            GAME_ID_FFI,
            GAME_ID_PQC,
        ] {
            assert_eq!(arcade_init(game_id, 20_000, 640, 480, 0), RC_OK);
            assert_eq!(arcade_resize(960, 540), RC_OK);
            assert_eq!(arcade_tick(16_667), RC_OK);
            assert!(arcade_render() >= 32);
            assert!(!arcade_cmd_ptr().is_null());
            assert!(!arcade_input_ptr().is_null());
        }
    }
}
