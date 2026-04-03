//! Path resolution interface and implementations.
//!
//! The `PathResolver` trait lets callers plug in custom path strategies.
//! `DefaultResolver` delegates to the canonical logic in `storefront-core`.

use super::Category;

/// Trait for resolving storage paths.
pub trait PathResolver: Send + Sync {
    /// Resolve a path given user_id, category, and filename.
    fn resolve(
        &self,
        user_id: &str,
        category: Category,
        filename: Option<&str>,
    ) -> Result<String, String>;
}

/// Default path resolver implementing canonical Storefront schema.
#[derive(Debug, Clone, Copy)]
pub struct DefaultResolver;

impl PathResolver for DefaultResolver {
    fn resolve(
        &self,
        user_id: &str,
        category: Category,
        filename: Option<&str>,
    ) -> Result<String, String> {
        storefront_core::generate_path(user_id, category, filename)
            .map_err(|e| e.to_string())
    }
}
