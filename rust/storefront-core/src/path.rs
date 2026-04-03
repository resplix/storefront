use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::category::Category;
use crate::error::{Result, StorefrontCoreError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathInput {
    pub user_id: String,
    pub category: Category,
    pub filename: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathParts {
    pub user_id: String,
    pub category: String,
    pub month: String,
    pub object_id: String,
    pub extension: Option<String>,
}

impl PathParts {
    pub fn to_path(&self) -> String {
        match &self.extension {
            Some(extension) => format!(
                "{}/{}/{}/{}.{}",
                self.user_id, self.category, self.month, self.object_id, extension
            ),
            None => format!(
                "{}/{}/{}/{}",
                self.user_id, self.category, self.month, self.object_id
            ),
        }
    }
}

pub fn generate_path(user_id: &str, category: Category, filename: Option<&str>) -> Result<String> {
    let now = Utc::now();
    let object_id = Uuid::new_v4();
    generate_path_with(user_id, category, filename, now, object_id)
}

pub fn generate_path_with(
    user_id: &str,
    category: Category,
    filename: Option<&str>,
    now: DateTime<Utc>,
    object_id: Uuid,
) -> Result<String> {
    let parts = build_path_parts(user_id, category, filename, now, object_id)?;
    Ok(parts.to_path())
}

pub fn build_path_parts(
    user_id: &str,
    category: Category,
    filename: Option<&str>,
    now: DateTime<Utc>,
    object_id: Uuid,
) -> Result<PathParts> {
    validate_user_id(user_id)?;

    let month = format!("{:04}-{:02}", now.year(), now.month());
    let extension = normalize_extension(filename);

    Ok(PathParts {
        user_id: user_id.to_string(),
        category: category.as_str().to_string(),
        month,
        object_id: object_id.to_string(),
        extension,
    })
}

pub fn validate_user_id(user_id: &str) -> Result<()> {
    if user_id.is_empty() {
        return Err(StorefrontCoreError::InvalidUserId(
            "user_id cannot be empty".to_string(),
        ));
    }
    if user_id.len() > 255 {
        return Err(StorefrontCoreError::InvalidUserId(
            "user_id too long (max 255 chars)".to_string(),
        ));
    }
    if !user_id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(StorefrontCoreError::InvalidUserId(
            "user_id may only contain letters, numbers, dashes, and underscores".to_string(),
        ));
    }

    Ok(())
}

pub fn normalize_extension(filename: Option<&str>) -> Option<String> {
    let filename = filename?;
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())?;

    Some(extension.to_ascii_lowercase())
}

pub fn parse_path(path: &str) -> Result<PathParts> {
    let segments: Vec<&str> = path.split('/').collect();
    if segments.len() != 4 {
        return Err(StorefrontCoreError::InvalidPath(
            "path must contain 4 segments".to_string(),
        ));
    }

    validate_user_id(segments[0])?;
    let category = segments[1].trim();
    if category.is_empty() {
        return Err(StorefrontCoreError::InvalidPath(
            "category segment cannot be empty".to_string(),
        ));
    }

    let object_segment = segments[3];
    let (object_id, extension) = match object_segment.rsplit_once('.') {
        Some((id, ext)) if !id.is_empty() && !ext.is_empty() => {
            (id.to_string(), Some(ext.to_ascii_lowercase()))
        }
        _ => (object_segment.to_string(), None),
    };

    Ok(PathParts {
        user_id: segments[0].to_string(),
        category: category.to_string(),
        month: segments[2].to_string(),
        object_id,
        extension,
    })
}

