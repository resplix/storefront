//! Path resolution and generation for Storefront.
//!
//! Delegates to `storefront-core` for canonical path logic and re-exports
//! the `PathResolver` trait for pluggable resolvers.

pub mod resolver;

pub use resolver::{DefaultResolver, PathResolver};

// Re-export core path/category types so the rest of storefront-rs can use them
// without importing storefront_core directly.
pub use storefront_core::{
    generate_path, generate_path_with, normalize_extension, parse_path, validate_user_id,
    Category, PathInput, PathParts,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_path() {
        let path =
            generate_path("user-123", Category::Avatars, Some("avatar.jpg")).unwrap();
        assert!(path.starts_with("user-123/avatars/"));
        assert!(path.ends_with(".jpg"));
    }

    #[test]
    fn test_invalid_user_id() {
        let result = generate_path("", Category::Avatars, Some("file.jpg"));
        assert!(result.is_err());
    }
}
