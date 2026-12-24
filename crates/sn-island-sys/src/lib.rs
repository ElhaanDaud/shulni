//! Minimal `cdylib` C-ABI leaf exporting the `sn-island` WASM compiler studio functions.

use sn_island::CompilerStudio;
use std::ptr;
use std::sync::Mutex;

static STUDIO: Mutex<Option<CompilerStudio>> = Mutex::new(None);

/// Initialize the singleton compiler studio engine.
// SAFETY: Exports a flat scalar-only C ABI symbol with zero pointer arguments.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_init() -> u32 {
    let mut guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(CompilerStudio::new());
    1
}

/// Return a mutable pointer to the fixed UTF-8 input scratch buffer.
// SAFETY: Pointer stays valid for `studio_in_cap()` bytes until the next `studio_init` call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_in_ptr() -> *mut u8 {
    let mut guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => engine.input_mut_ptr(),
        None => ptr::null_mut(),
    }
}

/// Return the capacity of the fixed input scratch buffer in bytes.
// SAFETY: Exports a flat scalar-only C ABI symbol returning a byte length.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_in_cap() -> u32 {
    let guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.input_cap() as u32,
        None => 0,
    }
}

/// Compile `in_len` bytes from the input buffer into `out_mode`.
// SAFETY: Exports a flat scalar-only C ABI symbol with zero pointer arguments.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_compile(in_len: u32, out_mode: u32) -> u32 {
    let mut guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_mut() {
        Some(engine) => engine.compile(in_len as usize, out_mode),
        None => 0,
    }
}

/// Return a const pointer to the compiled output buffer in WASM linear memory.
// SAFETY: Pointer stays valid until the next `studio_compile` call in single-threaded WASM.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_out_ptr() -> *const u8 {
    let guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.output_ptr(),
        None => ptr::null(),
    }
}

/// Return the byte length of the compiled output buffer.
// SAFETY: Exports a flat scalar-only C ABI symbol returning a byte length.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_out_len() -> u32 {
    let guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.output_len() as u32,
        None => 0,
    }
}

/// Return a const pointer to the UTF-8 status line in WASM linear memory.
// SAFETY: Pointer stays valid until the next `studio_compile` call in single-threaded WASM.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_status_ptr() -> *const u8 {
    let guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.status_ptr(),
        None => ptr::null(),
    }
}

/// Return the byte length of the UTF-8 status line.
// SAFETY: Exports a flat scalar-only C ABI symbol returning a byte length.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn studio_status_len() -> u32 {
    let guard = match STUDIO.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.as_ref() {
        Some(engine) => engine.status_len() as u32,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_init_write_compile_and_accessors() {
        assert_eq!(studio_init(), 1);
        let src = b"pub fn id(x: I64) -> I64 ! {} { x }\n";
        let ptr = studio_in_ptr();
        assert!(!ptr.is_null());
        assert!(studio_in_cap() as usize >= src.len());
        // SAFETY: `ptr` points to `studio_in_cap()` valid writable bytes after `studio_init()`.
        #[allow(unsafe_code)]
        unsafe {
            ptr::copy_nonoverlapping(src.as_ptr(), ptr, src.len());
        }
        assert_eq!(studio_compile(src.len() as u32, 0), 1);
        assert!(!studio_out_ptr().is_null());
        assert!(studio_out_len() > 0);
        assert!(!studio_status_ptr().is_null());
        assert!(studio_status_len() > 0);
    }
}
