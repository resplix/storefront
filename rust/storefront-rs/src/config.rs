//! Configuration for Storefront clients.

use serde::{Deserialize, Serialize};

/// Provider type.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    R2,
    GCS,
    Azure,
    S3,
    #[serde(rename = "digitalocean_spaces", alias = "digital_ocean_spaces", alias = "digitalocean-spaces", alias = "spaces")]
    DigitalOceanSpaces,
    Wasabi,
    Minio,
    #[serde(rename = "backblaze_b2", alias = "backblaze-b2", alias = "b2")]
    BackblazeB2,
    Local,
    #[serde(rename = "google_drive", alias = "google-drive", alias = "gdrive", alias = "drive")]
    GoogleDrive,
    #[serde(rename = "dropbox")]
    Dropbox,
    #[serde(rename = "onedrive", alias = "one_drive", alias = "one-drive")]
    OneDrive,
}

impl AsRef<str> for Provider {
    fn as_ref(&self) -> &'static str {
        match self {
            //match string and object in the enum
            Provider::R2 => "r2",
            Provider::GCS => "gcs",
            Provider::Azure => "azure",
            Provider::S3 => "s3",
            Provider::DigitalOceanSpaces => "digitalocean_spaces",
            Provider::Wasabi => "wasabi",
            Provider::Minio => "minio",
            Provider::BackblazeB2 => "backblaze_b2",
            Provider::Local => "local",
            Provider::GoogleDrive => "google_drive",
            Provider::Dropbox => "dropbox",
            Provider::OneDrive => "onedrive",
        }
    }
}

/// GCS backend selection for GCS provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GcsBackend {
    S3,
    GoogleNative,
}

/// Client configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Provider type
    pub provider: Provider,//enum with variants across S3-compatible, GCS, and local backends

    /// Bucket name
    pub bucket: String,

    /// Credentials (provider-specific)
    // it is a json object with provider-specific fields
    // for R2: { "account_id": "...", "access_key": "...", "secret_key": "..." }
    // for GCS: { "access_key": "...", "secret_key": "..." } or { "credentials_file": "...", "project_id": "..." }
    // for Azure: { "account_name": "..." } with DefaultAzureCredential / managed identity auth
    // for S3/Spaces/Wasabi/MinIO/B2: { "access_key": "...", "secret_key": "..." }
    // for Local: { "access_key": "...", "secret_key": "..." }
    #[serde(default)]
    pub credentials: serde_json::Value,

    /// Optional region
    #[serde(default)]
    pub region: Option<String>,

    /// Optional endpoint URL (for custom S3-compatible services)
    #[serde(default)]
    pub endpoint: Option<String>,

    /// GCS backend selection (GCS provider only)
    #[serde(default)]
    pub gcs_backend: Option<GcsBackend>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            provider: Provider::Local,
            bucket: "default".to_string(),
            credentials: serde_json::json!({}),
            region: None,
            endpoint: None,
            gcs_backend: None,
        }
    }
}

impl Config {
    /// Create a new configuration.
    pub fn new(provider: Provider, bucket: impl Into<String>) -> Self {
        Config {
            provider,
            bucket: bucket.into(),
            credentials: serde_json::json!({}),
            region: None,
            endpoint: None,
            gcs_backend: None,
        }
    }
   //mut self allows use to override the default values, or even on the fly...ie set a value and correct it later
   //this is a common pattern in rust for builder pattern
   //ownership gets lost and replace with new value
    /// Set credentials from JSON value.
    pub fn with_credentials(mut self, credentials: serde_json::Value) -> Self {
        self.credentials = credentials;
        self
    }

    /// Set region.
    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    /// Set endpoint.
    /// This can help especially when using R2 that has .eu.r2.cloudflarestorage.com endpoint, .r2.cloudflarestorage.com endpoint and .fedramp.r2.cloudflarestorage.com endpoint
    /// This way the user is not forced to use the default endpoint.
    /// or when using S3-compatible services that have custom endpoints.
    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    /// Set GCS backend.
    pub fn with_gcs_backend(mut self, backend: GcsBackend) -> Self {
        self.gcs_backend = Some(backend);
        self
    }

    /// Validate the configuration based on provider requirements.
    pub fn validate(&self) -> Result<(), crate::error::Error> {
        if self.bucket.is_empty() {
            return Err(crate::error::Error::Config("bucket name is required".to_string()));
        }

        let require_keys = |keys: &[&str]| -> Result<(), crate::error::Error> {
            for key in keys {
                if self.credentials.get(*key).and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    return Err(crate::error::Error::Config(format!(
                        "{} provider requires '{}' in credentials",
                        self.provider.as_ref(),
                        key
                    )));
                }
            }
            Ok(())
        };

        match self.provider {
            Provider::R2 => require_keys(&["account_id", "access_key", "secret_key"])?,
            Provider::S3 | Provider::DigitalOceanSpaces | Provider::Wasabi | Provider::Minio | Provider::BackblazeB2 => {
                require_keys(&["access_key", "secret_key"])?;
            }
            Provider::Azure => require_keys(&["account_name"])?,
            Provider::GCS => {
                if let Some(GcsBackend::GoogleNative) = self.gcs_backend {
                    require_keys(&["credentials_file"])?;
                } else {
                    require_keys(&["access_key", "secret_key"])?;
                }
            }
            Provider::GoogleDrive => require_keys(&["oauth_access_token"])?,
            Provider::Dropbox => require_keys(&["token"])?,
            Provider::OneDrive => require_keys(&["access_token"])?,
            _ => {} // Local requires nothing by default
        }

        // Additional constraints
        match self.provider {
            Provider::Minio if self.endpoint.is_none() => {
                return Err(crate::error::Error::Config("minio provider requires an endpoint".to_string()));
            }
            Provider::BackblazeB2 => {
                if self.endpoint.is_none() && self.credentials.get("s3_endpoint").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    return Err(crate::error::Error::Config("backblaze_b2 provider requires an endpoint or 's3_endpoint' in credentials".to_string()));
                }
            }
            _ => {}
        }

        Ok(())
    }
}
