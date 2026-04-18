use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::ptr;
use std::sync::Arc;
use storefront_core::{Category, CategoryParseError};
use storefront_rs::config::Config;
use storefront_rs::Client;
use tokio::runtime::Runtime;

// ---------------------------------------------------------------------------
// Opaque Types
// ---------------------------------------------------------------------------

/// Opaque handle to a Storefront client.
pub struct sf_client {
    inner: Client,
    runtime: Runtime,
}

/// Opaque handle to a Storefront error.
pub struct sf_error {
    message: String,
}

// ---------------------------------------------------------------------------
// Error Handling
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_error_message(err: *const sf_error) -> *const c_char {
    if err.is_null() {
        return ptr::null();
    }
    let err = &*err;
    // Note: This returns a pointer to internal string memory.
    // The caller must not free it and it remains valid until sf_error_free is called.
    err.message.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn sf_error_free(err: *mut sf_error) {
    if !err.is_null() {
        drop(Box::from_raw(err));
    }
}

// ---------------------------------------------------------------------------
// Memory Management
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_bytes_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let _ = Vec::from_raw_parts(ptr, len, len);
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = CString::from_raw(ptr);
    }
}

// ---------------------------------------------------------------------------
// Client Lifecycle
// ---------------------------------------------------------------------------

/// Create a new Storefront client from a JSON configuration string.
#[no_mangle]
pub unsafe extern "C" fn sf_client_new(
    config_json: *const c_char,
    err_out: *mut *mut sf_error,
) -> *mut sf_client {
    if config_json.is_null() {
        return ptr::null_mut();
    }

    let c_str = CStr::from_ptr(config_json);
    let json_str = match c_str.to_str() {
        Ok(s) => s,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let config: Config = match serde_json::from_str(json_str) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let client = match runtime.block_on(Client::new(config)) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    Box::into_raw(Box::new(sf_client { inner: client, runtime }))
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_free(client: *mut sf_client) {
    if !client.is_null() {
        drop(Box::from_raw(client));
    }
}

// ---------------------------------------------------------------------------
// Path Logic
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_generate_path(
    user_id: *const c_char,
    category: *const c_char,
    filename: *const c_char,
    err_out: *mut *mut sf_error,
) -> *mut c_char {
    let user_id = if user_id.is_null() { "" } else { CStr::from_ptr(user_id).to_str().unwrap_or("") };
    let category_str = if category.is_null() { "" } else { CStr::from_ptr(category).to_str().unwrap_or("") };
    let filename = if filename.is_null() { None } else { Some(CStr::from_ptr(filename).to_str().unwrap_or("")) };

    let cat = match Category::parse(category_str) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    match storefront_core::generate_path(user_id, cat, filename) {
        Ok(path) => {
            let c_path = CString::new(path).unwrap_or_default();
            c_path.into_raw()
        }
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            ptr::null_mut()
        }
    }
}

// ---------------------------------------------------------------------------
// Storage Operations
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_client_upload(
    client: *mut sf_client,
    path: *const c_char,
    data: *const u8,
    len: usize,
    err_out: *mut *mut sf_error,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");
    let data = std::slice::from_raw_parts(data, len).to_vec();

    match client.runtime.block_on(client.inner.upload_bytes(path, data)) {
        Ok(_) => 0,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_download(
    client: *mut sf_client,
    path: *const c_char,
    len_out: *mut usize,
    err_out: *mut *mut sf_error,
) -> *mut u8 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");

    match client.runtime.block_on(client.inner.download_bytes(path)) {
        Ok(data) => {
            if !len_out.is_null() {
                *len_out = data.len();
            }
            let mut data = data.into_boxed_slice();
            let ptr = data.as_mut_ptr();
            std::mem::forget(data);
            ptr
        }
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_delete(
    client: *mut sf_client,
    path: *const c_char,
    err_out: *mut *mut sf_error,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");

    match client.runtime.block_on(client.inner.delete(path)) {
        Ok(_) => 0,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_exists(
    client: *mut sf_client,
    path: *const c_char,
    err_out: *mut *mut sf_error,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");

    match client.runtime.block_on(client.inner.exists(path)) {
        Ok(exists) => if exists { 1 } else { 0 },
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(sf_error { message: e.to_string() }));
            }
            -1
        }
    }
}
