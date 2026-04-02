//! Path resolution and generation for Storefront.

pub mod resolver;

pub use resolver::{Category, DefaultResolver, PathResolver};

use uuid::Uuid;
use chrono::Utc;
use crate::error::{Error, Result};

/// Default path generator matching the canonical Storefront schema.
/// Format: {user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
pub fn generate_path(
    user_id: &str,
    category: &Category,
    filename: Option<&str>,
) -> Result<String> {
    validate_user_id(user_id)?;

    let uuid = Uuid::new_v4();
    let now = Utc::now();
    let date_prefix = now.format("%Y-%m").to_string();
    let category_str = category.as_str();

    let filename_part = if let Some(fname) = filename {
        let ext = std::path::Path::new(fname)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        format!("{}.{}", uuid, ext)
    } else {
        uuid.to_string()
    };

    Ok(format!(
        "{}/{}/{}/{}",
        user_id, category_str, date_prefix, filename_part
    ))
}

/// Validate user ID format.
fn validate_user_id(user_id: &str) -> Result<()> {
    if user_id.is_empty() {
        return Err(Error::InvalidInput("user_id cannot be empty".to_string()));
    }
    if user_id.len() > 255 {
        return Err(Error::InvalidInput("user_id too long (max 255 chars)".to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_path() {
        let path = generate_path("user-123", &Category::Avatars, Some("avatar.jpg")).unwrap();
        assert!(path.starts_with("user-123/avatars/"));
        assert!(path.ends_with(".jpg"));
    }

    #[test]
    fn test_invalid_user_id() {
        let result = generate_path("", &Category::Avatars, Some("file.jpg"));
        assert!(result.is_err());
    }
}
