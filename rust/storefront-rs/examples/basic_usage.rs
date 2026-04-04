// Example: Basic upload and path generation
use storefront_rs::{Client, config::{Config, Provider}, Category};
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Create configuration
    let config = Config::new(Provider::Local, "storage-bucket")
        .with_credentials(json!({
            "base_path": "./storage-dev"
        }));

    // Create client
    let client = Client::new(config).await?;

    // Generate a path
    let path = client.path_for(
        "user-789",
        Category::Avatars,
        Some("profile.jpg"),
    );

    println!("Generated path: {}", path);
    println!("Bucket: {}", client.config().bucket);
    println!("Local objects will be stored under ./storage-dev/storage-bucket");

    Ok(())
}
