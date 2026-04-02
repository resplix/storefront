//! Path resolution interface and implementations.

use serde::{Deserialize, Serialize};

/// Content category for path organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// User avatars and profile pictures
    Avatars,
    /// General file uploads
    Uploads,
    /// ML models and weights
    Models,
    /// Temporary/scratch storage
    Temporary,
}

impl Category {
    pub fn as_str(&self) -> &'static str {
        match self {
            Category::Avatars => "avatars",
            Category::Uploads => "uploads",
            Category::Models => "models",
            Category::Temporary => "temporary",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "avatars" => Some(Category::Avatars),
            "uploads" => Some(Category::Uploads),
            "models" => Some(Category::Models),
            "temporary" => Some(Category::Temporary),
            _ => None,
        }
    }
}

/// Trait for resolving storage paths.
pub trait PathResolver: Send + Sync {
    /// Resolve a path given user_id, category, and filename.
    fn resolve(&self, user_id: &str, category: Category, filename: Option<&str>) -> String;
}

/// Default path resolver implementing canonical Storefront schema.
#[derive(Debug, Clone, Copy)]
pub struct DefaultResolver;

impl PathResolver for DefaultResolver {
    fn resolve(&self, user_id: &str, category: Category, filename: Option<&str>) -> String {
        // This will delegate to the path generation logic
        super::generate_path(user_id, &category, filename)
            .unwrap_or_else(|_| format!("{}/{}", user_id, category.as_str()))
    }
}
