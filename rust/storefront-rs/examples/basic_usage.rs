// Example: Basic upload and path generation
use storefront_rs::{Client, config::{Config, Provider}, Category};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Create configuration
    let config = Config::new(Provider::Local, "storage-bucket")
        .with_region("us-east-1");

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

    Ok(())
}
