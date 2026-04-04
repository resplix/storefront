// Integration tests
#[cfg(test)]
mod tests {
    use storefront_rs::{Client, config::{Config, Provider}, Category};

    #[tokio::test]
    async fn test_client_creation() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await.unwrap();
        assert_eq!(client.config().bucket, "test-bucket");
    }

    #[tokio::test]
    async fn test_path_for() {
        let config = Config::new(Provider::Local, "test-bucket");
        let client = Client::new(config).await.unwrap();

        let path = client.path_for("user-123", Category::Avatars, Some("avatar.jpg"));
        assert!(!path.is_empty());
        assert!(path.contains("user-123"));
    }
}
