// Example: Multi-provider setup
use storefront_rs::{Client, Config, Provider};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize different provider configurations
    let r2_config = Config::new(Provider::R2, "media-bucket")
        .with_endpoint("https://r2.example.com");

    let gcs_config = Config::new(Provider::GCS, "media-bucket");

    let s3_config = Config::new(Provider::S3, "media-bucket")
        .with_region("us-west-2");

    let local_config = Config::new(Provider::Local, "storage-bucket");

    // Create clients
    let _r2_client = Client::new(r2_config);
    let _gcs_client = Client::new(gcs_config);
    let _s3_client = Client::new(s3_config);
    let _local_client = Client::new(local_config);

    println!("All providers configured successfully!");

    Ok(())
}
