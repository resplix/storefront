//! # Storefront
//!
//! Polyglot storage abstraction for R2, GCS, and S3 with unified path logic.

pub mod client;
pub mod config;
pub mod error;
pub mod path;
pub mod presign;
pub mod provider;

pub use client::Client;
pub use config::Config;
pub use error::{Error, Result};
pub use path::{Category, PathResolver};
pub use presign::PresignedUrl;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        assert_eq!(2 + 2, 4);
    }
}