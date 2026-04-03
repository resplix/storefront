use serde::{Deserialize, Serialize};

use crate::error::{Result, StorefrontCoreError};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Avatars,
    Uploads,
    Models,
    Temporary,
    Custom(String),
}

impl Category {
    pub fn parse(value: &str) -> Result<Self> {
        let normalized = normalize_category_name(value)?;
        Ok(match normalized.as_str() {
            "avatars" => Self::Avatars,
            "uploads" => Self::Uploads,
            "models" => Self::Models,
            "temporary" => Self::Temporary,
            _ => Self::Custom(normalized),
        })
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Avatars => "avatars",
            Self::Uploads => "uploads",
            Self::Models => "models",
            Self::Temporary => "temporary",
            Self::Custom(value) => value.as_str(),
        }
    }
}

pub fn normalize_category_name(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(StorefrontCoreError::InvalidCategory(
            "category cannot be empty".to_string(),
        ));
    }
    if trimmed.len() > 64 {
        return Err(StorefrontCoreError::InvalidCategory(
            "category too long (max 64 chars)".to_string(),
        ));
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(StorefrontCoreError::InvalidCategory(
            "category may only contain letters, numbers, dashes, and underscores".to_string(),
        ));
    }

    Ok(trimmed.to_ascii_lowercase())
}

