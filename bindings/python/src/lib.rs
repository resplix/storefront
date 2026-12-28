use chrono::{DateTime, Utc};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use storefront_core::{
    generate_path, generate_path_with, normalize_category_name, parse_path, validate_user_id,
    Category,
};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn to_py_value_error(message: impl Into<String>) -> PyErr {
    PyValueError::new_err(message.into())
}

fn to_py_runtime_error(message: impl Into<String>) -> PyErr {
    PyRuntimeError::new_err(message.into())
}

// ---------------------------------------------------------------------------
// Core path helpers (unchanged from scaffold)
// ---------------------------------------------------------------------------

#[pyfunction]
fn validate_user_id_py(user_id: &str) -> PyResult<()> {
    validate_user_id(user_id).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn normalize_category_py(category: &str) -> PyResult<String> {
    normalize_category_name(category).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn generate_path_py(user_id: &str, category: &str, filename: Option<&str>) -> PyResult<String> {
    let category = Category::parse(category).map_err(|err| to_py_value_error(err.to_string()))?;
    generate_path(user_id, category, filename).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
#[pyo3(signature = (user_id, category, iso_timestamp, object_id, filename=None))]
fn generate_path_with_parts_py(
    user_id: &str,
    category: &str,
    iso_timestamp: &str,
    object_id: &str,
    filename: Option<&str>,
) -> PyResult<String> {
    let category = Category::parse(category).map_err(|err| to_py_value_error(err.to_string()))?;
    let timestamp = iso_timestamp
        .parse::<DateTime<Utc>>()
        .map_err(|err| to_py_value_error(format!("invalid timestamp: {}", err)))?;
    let object_id = Uuid::parse_str(object_id)
        .map_err(|err| to_py_value_error(format!("invalid uuid: {}", err)))?;

    generate_path_with(user_id, category, filename, timestamp, object_id)
        .map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn parse_path_py(py: Python<'_>, path: &str) -> PyResult<PyObject> {
    let parts = parse_path(path).map_err(|err| to_py_value_error(err.to_string()))?;
    let dict = PyDict::new_bound(py);
    dict.set_item("user_id", parts.user_id)?;
    dict.set_item("category", parts.category)?;
    dict.set_item("month", parts.month)?;
    dict.set_item("object_id", parts.object_id)?;
    dict.set_item("extension", parts.extension)?;
    Ok(dict.into())
}

// ---------------------------------------------------------------------------
// Provider-backed client
// ---------------------------------------------------------------------------

/// Python wrapper around the Rust Storefront client.
///
/// Holds a Tokio runtime internally so that async provider methods
/// (upload, download, delete, etc.) can be called synchronously from Python.
#[pyclass(name = "StorefrontClient")]
struct PyClient {
    inner: storefront_rs::Client,
    runtime: tokio::runtime::Runtime,
}

#[pymethods]
impl PyClient {
    /// Create a new StorefrontClient.
    ///
    /// Args:
    ///     provider: One of "s3", "r2", "gcs", "local".
    ///     bucket: The bucket name.
    ///     credentials: Dict with provider-specific keys (access_key, secret_key, etc.).
    ///     region: Optional region string.
    ///     endpoint: Optional endpoint URL (for custom S3-compatible services).
    ///     gcs_backend: Optional, "s3" or "google_native" (GCS provider only).
    #[new]
    #[pyo3(signature = (provider, bucket, credentials=None, region=None, endpoint=None, gcs_backend=None))]
    fn new(
        provider: &str,
        bucket: &str,
        credentials: Option<&Bound<'_, PyDict>>,
        region: Option<&str>,
        endpoint: Option<&str>,
        gcs_backend: Option<&str>,
    ) -> PyResult<Self> {
        // Build Config
        let provider_enum = match provider.to_ascii_lowercase().as_str() {
            "s3" => storefront_rs::config::Provider::S3,
            "r2" => storefront_rs::config::Provider::R2,
            "gcs" => storefront_rs::config::Provider::GCS,
            // "google_native" | "native" => storefront_rs::config::Provider::GcsNativeProvider,
            "minio" => storefront_rs::config::Provider::Minio,
            "wasabi" => storefront_rs::config::Provider::Wasabi,
            "b2" => storefront_rs::config::Provider::BackblazeB2,
            "digitalocean" | "digitalocean_spaces" | "do" => storefront_rs::config::Provider::DigitalOceanSpaces,
            "azure" => storefront_rs::config::Provider::Azure,
            "local" => storefront_rs::config::Provider::Local,
            "google_drive" | "gdrive" | "drive" => storefront_rs::config::Provider::GoogleDrive,
            "dropbox" => storefront_rs::config::Provider::Dropbox,
            "onedrive" | "one_drive" => storefront_rs::config::Provider::OneDrive,
            other => {
                return Err(to_py_value_error(format!(
                    "unknown provider '{}': expected s3, r2, gcs, google_native, minio, wasabi, b2, digitalocean, azure, local, google_drive, dropbox, or onedrive",
                    other
                )));
            }
        };

        let mut config = storefront_rs::Config::new(provider_enum, bucket);

        // Credentials → serde_json::Value
        if let Some(creds) = credentials {
            let mut map = serde_json::Map::new();
            for (key, value) in creds.iter() {
                let k: String = key.extract()?;
                let v: String = value.extract()?;
                map.insert(k, serde_json::Value::String(v));
            }
            config = config.with_credentials(serde_json::Value::Object(map));
        }

        if let Some(r) = region {
            config = config.with_region(r);
        }

        if let Some(ep) = endpoint {
            config = config.with_endpoint(ep);
        }

        if let Some(gb) = gcs_backend {
            let backend = match gb.to_ascii_lowercase().as_str() {
                "s3" => storefront_rs::config::GcsBackend::S3,
                "google_native" | "native" => storefront_rs::config::GcsBackend::GoogleNative,
                other => {
                    return Err(to_py_value_error(format!(
                        "unknown gcs_backend '{}': expected s3 or google_native",
                        other
                    )));
                }
            };
            config = config.with_gcs_backend(backend);
        }

        // Build the Tokio runtime
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| to_py_runtime_error(format!("failed to create tokio runtime: {}", e)))?;

        // Create the Rust client
        let inner = runtime
            .block_on(storefront_rs::Client::new(config))
            .map_err(|e| to_py_runtime_error(format!("failed to create client: {}", e)))?;

        Ok(PyClient { inner, runtime })
    }

    /// Generate a storage path.
    ///
    /// Args:
    ///     user_id: Tenant / user identifier.
    ///     category: Category string (e.g. "uploads", "avatars").
    ///     filename: Optional original filename (extension is extracted).
    ///
    /// Returns:
    ///     The canonical storage path string.
    #[pyo3(signature = (user_id, category, filename=None))]
    fn generate_path(
        &self,
        user_id: &str,
        category: &str,
        filename: Option<&str>,
    ) -> PyResult<String> {
        let cat =
            Category::parse(category).map_err(|err| to_py_value_error(err.to_string()))?;
        self.inner
            .path_for(user_id, cat, filename)
            .map_err(|e| to_py_value_error(e.to_string()))
    }

    /// Upload bytes to storage.
    ///
    /// Args:
    ///     path: The storage path to upload to.
    ///     data: Bytes to upload.
    ///
    /// Returns:
    ///     The storage path the data was written to.
    fn upload(&self, path: &str, data: Vec<u8>) -> PyResult<String> {
        self.runtime
            .block_on(self.inner.upload_bytes(path, data))
            .map_err(|e| to_py_runtime_error(e.to_string()))
    }

    /// Upload bytes through the provider's native multipart API.
    #[pyo3(signature = (path, data, part_size_mb=8))]
    fn upload_multipart(&self, path: &str, data: Vec<u8>, part_size_mb: u64) -> PyResult<String> {
        self.runtime.block_on(self.inner.upload_multi_part(path, std::io::Cursor::new(data), part_size_mb))
            .map_err(|e| to_py_runtime_error(e.to_string()))
    }

    /// Download data from storage.
    ///
    /// Args:
    ///     path: The storage path to download from.
    ///
    /// Returns:
    ///     The file contents as bytes.
    fn download(&self, path: &str) -> PyResult<Vec<u8>> {
        self.runtime
            .block_on(self.inner.download_bytes(path))
            .map_err(|e| to_py_runtime_error(e.to_string()))
    }

    /// Delete an object from storage.
    ///
    /// Args:
    ///     path: The storage path to delete.
    fn delete(&self, path: &str) -> PyResult<()> {
        self.runtime
            .block_on(self.inner.delete(path))
            .map_err(|e| to_py_runtime_error(e.to_string()))
    }

    /// Check if an object exists in storage.
    ///
    /// Args:
    ///     path: The storage path to check.
    ///
    /// Returns:
    ///     True if the object exists, False otherwise.
    fn exists(&self, path: &str) -> PyResult<bool> {
        self.runtime
            .block_on(self.inner.exists(path))
            .map_err(|e| to_py_runtime_error(e.to_string()))
    }

    /// Generate a presigned URL for temporary access.
    ///
    /// Args:
    ///     path: The storage path.
    ///     method: HTTP method ("GET" or "PUT").
    ///     expires_in: Seconds until the URL expires.
    ///
    /// Returns:
    ///     A dict with "url" and "expires_at" keys.
    fn presign_url<'py>(
        &self,
        py: Python<'py>,
        path: &str,
        method: &str,
        expires_in: u64,
    ) -> PyResult<PyObject> {
        let presigned = self
            .runtime
            .block_on(self.inner.presign_url(path, method, expires_in))
            .map_err(|e| to_py_runtime_error(e.to_string()))?;

        let dict = PyDict::new_bound(py);
        dict.set_item("url", presigned.url)?;
        dict.set_item("expires_at", presigned.expires_at.to_rfc3339())?;
        Ok(dict.into())
    }

    fn __repr__(&self) -> String {
        format!(
            "StorefrontClient(bucket='{}')",
            self.inner.config().bucket
        )
    }
}

// ---------------------------------------------------------------------------
// Module
// ---------------------------------------------------------------------------

#[pymodule]
fn _storefront_py(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    // Core helpers
    module.add_function(wrap_pyfunction!(validate_user_id_py, module)?)?;
    module.add_function(wrap_pyfunction!(normalize_category_py, module)?)?;
    module.add_function(wrap_pyfunction!(generate_path_py, module)?)?;
    module.add_function(wrap_pyfunction!(generate_path_with_parts_py, module)?)?;
    module.add_function(wrap_pyfunction!(parse_path_py, module)?)?;

    // Provider client
    module.add_class::<PyClient>()?;

    Ok(())
}
