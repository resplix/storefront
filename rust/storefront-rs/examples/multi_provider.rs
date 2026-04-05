// Example: Multi-provider setup
use serde_json::json;
use storefront_rs::{Client, config::{Config, Provider}};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize different provider configurations
    let r2_config = Config::new(Provider::R2, "media-bucket")
        .with_endpoint("https://r2.example.com");

    let gcs_config = Config::new(Provider::GCS, "media-bucket");

    let azure_config = Config::new(Provider::Azure, "media-container")
        .with_credentials(json!({
            "account_name": "your-storage-account"
        }));

    let s3_config = Config::new(Provider::S3, "media-bucket")
        .with_region("us-west-2");

    let local_config = Config::new(Provider::Local, "storage-bucket")
        .with_credentials(json!({
            "base_path": "./storage-dev"
        }));

    // Create clients
    let _r2_client = Client::new(r2_config).await?;
    let _gcs_client = Client::new(gcs_config).await?;
    let _azure_client = Client::new(azure_config).await?;
    let _s3_client = Client::new(s3_config).await?;
    let _local_client = Client::new(local_config).await?;

    println!("All providers configured successfully!");

    Ok(())
}
