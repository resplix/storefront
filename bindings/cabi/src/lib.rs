use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use storefront_core::{Category, validate_user_id, normalize_category_name};
use storefront_rs::config::{Config, Provider, GcsBackend};
use storefront_rs::Client;
use tokio::runtime::Runtime;
use serde_json::json;

// ---------------------------------------------------------------------------
// Opaque Types
// ---------------------------------------------------------------------------

/// Bitmask for Storefront capabilities (Providers enabled in this build).
pub const SF_CAP_S3: u64 = 1 << 0;
pub const SF_CAP_GCS: u64 = 1 << 1;
pub const SF_CAP_AZURE: u64 = 1 << 2;
pub const SF_CAP_LOCAL: u64 = 1 << 3;

#[cfg(feature = "drive")]
pub const SF_CAP_DRIVE: u64 = 1 << 4;

#[cfg(feature = "dropbox")]
pub const SF_CAP_DROPBOX: u64 = 1 << 5;

#[cfg(feature = "onedrive")]
pub const SF_CAP_ONEDRIVE: u64 = 1 << 6;

/// Opaque handle to a Storefront client.
pub struct SfClient {
    inner: Client,
    runtime: Runtime,
}

/// Opaque handle to a Storefront error.
pub struct SfError {
    message: String,
}

// ---------------------------------------------------------------------------
// Error Handling
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_error_message(err: *const SfError) -> *const c_char {
    if err.is_null() {
        return ptr::null();
    }
    let err = &*err;
    // Note: This returns a pointer to internal string memory.
    // The caller must not free it and it remains valid until sf_error_free is called.
    err.message.as_ptr() as *const c_char
}

/// Returns a bitmask of capabilities/providers enabled in this binary.
#[no_mangle]
pub extern "C" fn sf_capabilities() -> u64 {
    #[allow(unused_mut)]
    let mut caps = SF_CAP_S3 | SF_CAP_GCS | SF_CAP_AZURE | SF_CAP_LOCAL;

    #[cfg(feature = "drive")]
    {
        caps |= SF_CAP_DRIVE;
    }

    #[cfg(feature = "dropbox")]
    {
        caps |= SF_CAP_DROPBOX;
    }

    #[cfg(feature = "onedrive")]
    {
        caps |= SF_CAP_ONEDRIVE;
    }

    caps
}

#[no_mangle]
pub unsafe extern "C" fn sf_error_free(err: *mut SfError) {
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
    err_out: *mut *mut SfError,
) -> *mut SfClient {
    if config_json.is_null() {
        return ptr::null_mut();
    }

    let c_str = CStr::from_ptr(config_json);
    let json_str = match c_str.to_str() {
        Ok(s) => s,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let config: Config = match serde_json::from_str(json_str) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let client = match runtime.block_on(Client::new(config)) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    Box::into_raw(Box::new(SfClient { inner: client, runtime }))
}

/// Create a new Storefront client with explicit parameters.
/// This matches the logic used in high-level bindings (Python/Node).
#[no_mangle]
pub unsafe extern "C" fn sf_client_new_with_params(
    provider: *const c_char,
    bucket: *const c_char,
    credentials_json: *const c_char,
    region: *const c_char,
    endpoint: *const c_char,
    gcs_backend: *const c_char,
    err_out: *mut *mut SfError,
) -> *mut SfClient {
    let provider_str = if provider.is_null() { "" } else { CStr::from_ptr(provider).to_str().unwrap_or("") };
    let bucket_str = if bucket.is_null() { "" } else { CStr::from_ptr(bucket).to_str().unwrap_or("") };
    
    let provider_enum = match parse_provider(provider_str) {
        Ok(p) => p,
        Err(m) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: m }));
            }
            return ptr::null_mut();
        }
    };

    let mut config = Config::new(provider_enum, bucket_str);

    if !credentials_json.is_null() {
        let creds_str = CStr::from_ptr(credentials_json).to_str().unwrap_or("{}");
        if let Ok(creds) = serde_json::from_str(creds_str) {
            config = config.with_credentials(creds);
        }
    }

    if !region.is_null() {
        if let Ok(r) = CStr::from_ptr(region).to_str() {
            config = config.with_region(r);
        }
    }

    if !endpoint.is_null() {
        if let Ok(ep) = CStr::from_ptr(endpoint).to_str() {
            config = config.with_endpoint(ep);
        }
    }

    if !gcs_backend.is_null() {
        let gb_str = CStr::from_ptr(gcs_backend).to_str().unwrap_or("");
        if let Ok(gb) = parse_gcs_backend(gb_str) {
            config = config.with_gcs_backend(gb);
        }
    }

    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    let client = match runtime.block_on(Client::new(config)) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            return ptr::null_mut();
        }
    };

    Box::into_raw(Box::new(SfClient { inner: client, runtime }))
}

fn parse_provider(s: &str) -> Result<Provider, String> {
    match s.to_ascii_lowercase().as_str() {
        "s3" => Ok(Provider::S3),
        "r2" => Ok(Provider::R2),
        "gcs" => Ok(Provider::GCS),
        "azure" => Ok(Provider::Azure),
        "digitalocean" | "digitalocean_spaces" | "do" | "spaces" => Ok(Provider::DigitalOceanSpaces),
        "wasabi" => Ok(Provider::Wasabi),
        "minio" => Ok(Provider::Minio),
        "b2" | "backblaze_b2" => Ok(Provider::BackblazeB2),
        "local" => Ok(Provider::Local),
        "google_drive" | "gdrive" | "drive" => Ok(Provider::GoogleDrive),
        "dropbox" => Ok(Provider::Dropbox),
        "onedrive" | "one_drive" => Ok(Provider::OneDrive),
        other => Err(format!("unknown provider '{}'", other)),
    }
}

fn parse_gcs_backend(s: &str) -> Result<GcsBackend, String> {
    match s.to_ascii_lowercase().as_str() {
        "s3" => Ok(GcsBackend::S3),
        "google_native" | "native" => Ok(GcsBackend::GoogleNative),
        other => Err(format!("unknown gcs_backend '{}'", other)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_free(client: *mut SfClient) {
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
    err_out: *mut *mut SfError,
) -> *mut c_char {
    let user_id = if user_id.is_null() { "" } else { CStr::from_ptr(user_id).to_str().unwrap_or("") };
    let category_str = if category.is_null() { "" } else { CStr::from_ptr(category).to_str().unwrap_or("") };
    let filename = if filename.is_null() { None } else { Some(CStr::from_ptr(filename).to_str().unwrap_or("")) };

    let cat = match Category::parse(category_str) {
        Ok(c) => c,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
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
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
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
    client: *mut SfClient,
    path: *const c_char,
    data: *const u8,
    len: usize,
    err_out: *mut *mut SfError,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");
    let data = std::slice::from_raw_parts(data, len).to_vec();

    match client.runtime.block_on(client.inner.upload_bytes(path, data)) {
        Ok(_) => 0,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            -1
        }
    }
}

/// Upload a complete buffer using the provider's native multipart implementation.
#[no_mangle]
pub unsafe extern "C" fn sf_client_upload_multipart(
    client: *mut SfClient,
    path: *const c_char,
    data: *const u8,
    len: usize,
    part_size_mb: u64,
    err_out: *mut *mut SfError,
) -> i32 {
    if client.is_null() || path.is_null() || (data.is_null() && len != 0) { return -1; }
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");
    let bytes = if len == 0 { Vec::new() } else { std::slice::from_raw_parts(data, len).to_vec() };
    match client.runtime.block_on(client.inner.upload_multi_part(path, std::io::Cursor::new(bytes), part_size_mb)) {
        Ok(_) => 0,
        Err(e) => {
            if !err_out.is_null() { *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() })); }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_download(
    client: *mut SfClient,
    path: *const c_char,
    len_out: *mut usize,
    err_out: *mut *mut SfError,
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
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_delete(
    client: *mut SfClient,
    path: *const c_char,
    err_out: *mut *mut SfError,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");

    match client.runtime.block_on(client.inner.delete(path)) {
        Ok(_) => 0,
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_exists(
    client: *mut SfClient,
    path: *const c_char,
    err_out: *mut *mut SfError,
) -> i32 {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");

    match client.runtime.block_on(client.inner.exists(path)) {
        Ok(exists) => if exists { 1 } else { 0 },
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sf_client_presign_url(
    client: *mut SfClient,
    path: *const c_char,
    method: *const c_char,
    expires_in_secs: u64,
    err_out: *mut *mut SfError,
) -> *mut c_char {
    let client = &mut *client;
    let path = CStr::from_ptr(path).to_str().unwrap_or("");
    let method = CStr::from_ptr(method).to_str().unwrap_or("GET");

    match client.runtime.block_on(client.inner.presign_url(path, method, expires_in_secs)) {
        Ok(presigned) => {
            let c_url = CString::new(presigned.url).unwrap_or_default();
            c_url.into_raw()
        }
        Err(e) => {
            if !err_out.is_null() {
                *err_out = Box::into_raw(Box::new(SfError { message: e.to_string() }));
            }
            ptr::null_mut()
        }
    }
}

// ---------------------------------------------------------------------------
// Core Helpers
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn sf_validate_user_id(user_id: *const c_char) -> i32 {
    let user_id = if user_id.is_null() { "" } else { CStr::from_ptr(user_id).to_str().unwrap_or("") };
    if validate_user_id(user_id).is_ok() { 1 } else { 0 }
}

#[no_mangle]
pub extern "C" fn sf_normalize_category(category: *const c_char) -> *mut c_char {
    if category.is_null() {
        return ptr::null_mut();
    }
    let c_str = unsafe { CStr::from_ptr(category) };
    let category_str = match c_str.to_str() {
        Ok(s) => s,
        Err(_) => return ptr::null_mut(),
    };

    let normalized = match normalize_category_name(category_str) {
        Ok(s) => s,
        Err(_) => return ptr::null_mut(),
    };

    match CString::new(normalized) {
        Ok(c_string) => c_string.into_raw(),
        Err(_) => ptr::null_mut(),
    }
}
