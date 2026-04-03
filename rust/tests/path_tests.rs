// Path generation tests
#[cfg(test)]
mod tests {
    use storefront_rs::{path::Category, Client, config::{Config, Provider}};

    #[tokio::test]
    async fn test_path_generation() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await.unwrap();

        let path = client.path_for("user-123", Category::Avatars, Some("avatar.jpg"));
        assert!(path.contains("user-123"));
        assert!(path.contains("avatars"));
        assert!(path.ends_with(".jpg"));
    }

    #[tokio::test]
    async fn test_path_without_filename() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await.unwrap();

        let path = client.path_for("user-456", Category::Uploads, None);
        assert!(path.contains("user-456"));
        assert!(path.contains("uploads"));
    }

    #[test]
    fn test_category_display() {
        assert_eq!(Category::Avatars.as_str(), "avatars");
        assert_eq!(Category::Uploads.as_str(), "uploads");
        assert_eq!(Category::Models.as_str(), "models");
        assert_eq!(Category::Temporary.as_str(), "temporary");
    }
}
