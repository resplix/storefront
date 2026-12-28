//! Node.js native bindings for Storefront.
//!
//! Exposes both:
//! - Core path helpers (generate, parse, validate) — same as the WASM package
//! - Provider-backed `StorefrontClient` — full S3/R2/GCS/Local operations
//!
//! Async Rust methods automatically become JS Promises via napi-rs.

use chrono::{DateTime, Utc};
use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::collections::HashMap;
use storefront_core::{
    generate_path, generate_path_with, normalize_category_name, parse_path, validate_user_id,
    Category,
};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Core path helpers (stateless, no provider needed)
// ---------------------------------------------------------------------------

/// Validate a user ID against the Storefront spec.
///
/// Throws if the user ID is empty, too long, or contains invalid characters.
#[napi]
pub fn validate_user_id_js(user_id: String) -> Result<()> {
    validate_user_id(&user_id).map_err(|e| Error::from_reason(e.to_string()))
}

/// Normalize a category name to lowercase.
///
/// Throws if the category is empty, too long, or contains invalid characters.
#[napi]
pub fn normalize_category_js(category: String) -> Result<String> {
    normalize_category_name(&category).map_err(|e| Error::from_reason(e.to_string()))
}

/// Generate a canonical storage path.
///
/// @param userId - Tenant/user identifier
/// @param category - Category string (e.g. "uploads", "avatars")
/// @param filename - Optional original filename (extension is extracted)
/// @returns The canonical storage path
#[napi]
pub fn generate_path_js(
    user_id: String,
    category: String,
    filename: Option<String>,
) -> Result<String> {
    let cat = Category::parse(&category).map_err(|e| Error::from_reason(e.to_string()))?;
    generate_path(&user_id, cat, filename.as_deref())
        .map_err(|e| Error::from_reason(e.to_string()))
}

/// Generate a canonical storage path with explicit timestamp and object ID.
///
/// Useful for deterministic path generation in tests or replays.
#[napi]
pub fn generate_path_with_parts_js(
    user_id: String,
    category: String,
    iso_timestamp: String,
    object_id: String,
    filename: Option<String>,
) -> Result<String> {
    let cat = Category::parse(&category).map_err(|e| Error::from_reason(e.to_string()))?;
    let timestamp = iso_timestamp
        .parse::<DateTime<Utc>>()
        .map_err(|e| Error::from_reason(format!("invalid timestamp: {}", e)))?;
    let oid = Uuid::parse_str(&object_id)
        .map_err(|e| Error::from_reason(format!("invalid uuid: {}", e)))?;

    generate_path_with(&user_id, cat, filename.as_deref(), timestamp, oid)
        .map_err(|e| Error::from_reason(e.to_string()))
}

/// Parsed path components.
#[napi(object)]
pub struct PathParts {
    pub user_id: String,
    pub category: String,
    pub month: String,
    pub object_id: String,
    pub extension: Option<String>,
}

/// Parse a storage path back into its components.
#[napi]
pub fn parse_path_js(path: String) -> Result<PathParts> {
    let parts = parse_path(&path).map_err(|e| Error::from_reason(e.to_string()))?;
    Ok(PathParts {
        user_id: parts.user_id,
        category: parts.category,
        month: parts.month,
        object_id: parts.object_id,
        extension: parts.extension,
    })
}

// ---------------------------------------------------------------------------
// Provider-backed client
// ---------------------------------------------------------------------------

/// Configuration options for creating a StorefrontClient.
#[napi(object)]
pub struct ClientOptions {
    /// Provider: "s3", "r2", "gcs", or "local"
    pub provider: String,
    /// Bucket name
    pub bucket: String,
    /// Provider-specific credentials
    pub credentials: Option<HashMap<String, String>>,
    /// Region (optional)
    pub region: Option<String>,
    /// Endpoint URL (optional, for custom S3-compatible services)
    pub endpoint: Option<String>,
    /// GCS backend: "s3" or "google_native" (optional, GCS provider only)
    pub gcs_backend: Option<String>,
}

/// Presigned URL result.
#[napi(object)]
pub struct PresignedUrlResult {
    pub url: String,
    pub expires_at: String,
}

/// Storefront storage client with full provider support.
///
/// Wraps the native Rust client. All I/O methods are async and return Promises.
///
/// ```js
/// const client = await StorefrontClient.create({
///   provider: 's3',
///   bucket: 'my-bucket',
///   credentials: { accessKey: '...', secretKey: '...' },
/// });
///
/// const path = client.generatePath('user-123', 'uploads', 'report.pdf');
/// await client.upload(path, Buffer.from('hello'));
/// const data = await client.download(path);
/// ```
#[napi]
pub struct StorefrontClient {
    inner: storefront_rs::Client,
}

#[napi]
impl StorefrontClient {
    /// Create a new StorefrontClient.
    ///
    /// This is async because provider initialization may need network calls
    /// (e.g. loading AWS credentials).
    #[napi(factory)]
    pub async fn create(options: ClientOptions) -> Result<Self> {
        let provider = match options.provider.to_ascii_lowercase().as_str() {
            "s3" => storefront_rs::config::Provider::S3,
            "r2" => storefront_rs::config::Provider::R2,
            "gcs" => storefront_rs::config::Provider::GCS,
            // "google_native" | "googlenative" | "native" => storefront_rs::config::Provider::GcsNative,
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
                return Err(Error::from_reason(format!(
                    "unknown provider '{}': expected s3, r2, gcs, google_native, minio, wasabi, b2, digitalocean, azure, local, google_drive, dropbox, or onedrive",
                    other
                )));
            }
        };

        let mut config = storefront_rs::Config::new(provider, &options.bucket);

        // Map JS credentials object → serde_json::Value
        //if credentails are in the config? we initailize a hashmap
        if let Some(creds) = options.credentials {
            //initialize hashmap with serde_json::Map
            let mut snake_map = serde_json::Map::new();
            for (key, value) in creds {
                // for each key value pair convert the key to snake case
                let snake_key = camel_to_snake(&key);
                // insert the key value pair into the hashmap
                snake_map.insert(snake_key, serde_json::Value::String(value));
            }
            // set the credentials in the config
            config = config.with_credentials(serde_json::Value::Object(snake_map));
        }

        if let Some(region) = options.region {
            config = config.with_region(region);
        }

        if let Some(endpoint) = options.endpoint {
            config = config.with_endpoint(endpoint);
        }

        if let Some(gcs_backend) = options.gcs_backend {
            let backend = match gcs_backend.to_ascii_lowercase().as_str() {
                "s3" => storefront_rs::config::GcsBackend::S3,
                "google_native" | "googlenative" | "native" => {
                    storefront_rs::config::GcsBackend::GoogleNative
                }
                other => {
                    return Err(Error::from_reason(format!(
                        "unknown gcs_backend '{}': expected s3 or google_native",
                        other
                    )));
                }
            };
            config = config.with_gcs_backend(backend);
        }

        let inner = storefront_rs::Client::new(config)
            .await
            .map_err(|e| Error::from_reason(format!("failed to create client: {}", e)))?;

        Ok(StorefrontClient { inner })
    }

    /// Generate a storage path using the client's path resolver.
    #[napi]
    pub fn generate_path(
        &self,
        user_id: String,
        category: String,
        filename: Option<String>,
    ) -> Result<String> {
        let cat = Category::parse(&category).map_err(|e| Error::from_reason(e.to_string()))?;
        self.inner
            .path_for(&user_id, cat, filename.as_deref())
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Upload data to storage.
    ///
    /// @param path - The storage path
    /// @param data - Buffer of bytes to upload
    /// @returns The storage path the data was written to
    #[napi]
    pub async fn upload(&self, path: String, data: Buffer) -> Result<String> {
        let bytes: Vec<u8> = data.into();
        self.inner
            .upload_bytes(&path, bytes)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Upload data through the provider's native multipart API.
    #[napi]
    pub async fn upload_multipart(&self, path: String, data: Buffer, part_size_mb: Option<u32>) -> Result<String> {
        let bytes: Vec<u8> = data.into();
        self.inner.upload_multi_part(&path, std::io::Cursor::new(bytes), part_size_mb.unwrap_or(8) as u64)
            .await.map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Download data from storage.
    ///
    /// @param path - The storage path
    /// @returns Buffer containing the file contents
    #[napi]
    pub async fn download(&self, path: String) -> Result<Buffer> {
        let data = self
            .inner
            .download_bytes(&path)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))?;
        Ok(data.into())
    }

    /// Delete an object from storage.
    #[napi]
    pub async fn delete(&self, path: String) -> Result<()> {
        self.inner
            .delete(&path)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Check if an object exists in storage.
    #[napi]
    pub async fn exists(&self, path: String) -> Result<bool> {
        self.inner
            .exists(&path)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Generate a presigned URL for temporary access.
    ///
    /// @param path - The storage path
    /// @param method - HTTP method ("GET" or "PUT")
    /// @param expiresIn - Seconds until the URL expires
    #[napi]
    pub async fn presign_url(
        &self,
        path: String,
        method: String,
        expires_in: u32,
    ) -> Result<PresignedUrlResult> {
        let presigned = self
            .inner
            .presign_url(&path, &method, expires_in as u64)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))?;

        Ok(PresignedUrlResult {
            url: presigned.url,
            expires_at: presigned.expires_at.to_rfc3339(),
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Convert a camelCase string to snake_case.
/// e.g. "accessKey" → "access_key", "accountId" → "account_id"
fn camel_to_snake(s: &str) -> String {
    let mut result = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                result.push('_');
            }
            result.push(ch.to_ascii_lowercase());
        } else {
            result.push(ch);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camel_to_snake() {
        assert_eq!(camel_to_snake("accessKey"), "access_key");
        assert_eq!(camel_to_snake("accountId"), "account_id");
        assert_eq!(camel_to_snake("secretKey"), "secret_key");
        assert_eq!(camel_to_snake("credentialsFile"), "credentials_file");
        assert_eq!(camel_to_snake("projectId"), "project_id");
        assert_eq!(camel_to_snake("bucket"), "bucket");
    }
}
