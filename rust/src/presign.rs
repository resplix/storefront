//! Presigned URL handling.

use serde::{Deserialize, Serialize};

/// Presigned URL with expiration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresignedUrl {
    /// The presigned URL
    pub url: String,
    /// When the URL expires
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

impl PresignedUrl {
    /// Create a new presigned URL.
    pub fn new(url: impl Into<String>, expires_at: chrono::DateTime<chrono::Utc>) -> Self {
        PresignedUrl {
            url: url.into(),
            expires_at,
        }
    }

    /// Check if the URL has expired.
    pub fn is_expired(&self) -> bool {
        chrono::Utc::now() > self.expires_at
    }

    /// Get time remaining until expiration in seconds.
    pub fn ttl_seconds(&self) -> i64 {
        (self.expires_at - chrono::Utc::now())
            .num_seconds()
            .max(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presigned_url_creation() {
        let expires = chrono::Utc::now() + chrono::Duration::hours(1);
        let url = PresignedUrl::new("https://example.com/file", expires);
        assert!(!url.is_expired());
        assert!(url.ttl_seconds() > 0);
    }
}
