//! Path resolution interface and implementations.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use once_cell::sync::Lazy;

/// Content category for path organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Custom category
    Custom(String),
}

static CUSTOM_CATEGORIES: Lazy<std::sync::Mutex<HashMap<String, Category>>> = Lazy::new(|| {
    std::sync::Mutex::new(HashMap::new())
});

impl Category {
    pub fn as_str(&self) -> &str {
        match self {
            Category::Avatars => "avatars",
            Category::Uploads => "uploads",
            Category::Models => "models",
            Category::Temporary => "temporary",
            Category::Custom(s) => s,
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "avatars" => Category::Avatars,
            "uploads" => Category::Uploads,
            "models" => Category::Models,
            "temporary" => Category::Temporary,
            _ => {
                let categories = CUSTOM_CATEGORIES.lock().unwrap();
                if let Some(cat) = categories.get(s) {
                    cat.clone()
                } else {
                    Category::Custom(s.to_string())
                }
            }
        }
    }

    /// Register a custom category
    pub fn register(name: &str) -> Self {
        let cat = Category::Custom(name.to_string());
        CUSTOM_CATEGORIES.lock().unwrap().insert(name.to_string(), cat.clone());
        cat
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
