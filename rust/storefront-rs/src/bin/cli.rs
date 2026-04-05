use clap::{Arg, Command};
use storefront_rs::{Client, config::{Config, Provider}};
use std::collections::HashMap;
use tracing_subscriber::fmt::init;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init();

    let matches = Command::new("storefront-cli")
        .version("0.1.0")
        .author("Resplix, Inc.")
        .about("Storefront CLI for object storage operations")
        .subcommand(
            Command::new("upload")
                .about("Upload a file")
                .arg(Arg::new("provider").short('p').long("provider").value_name("PROVIDER").help("Storage provider (s3, r2, gcs, azure, spaces, wasabi, minio, b2)").required(true))
                .arg(Arg::new("bucket").short('b').long("bucket").value_name("BUCKET").help("Bucket name").required(true))
                .arg(Arg::new("file").short('f').long("file").value_name("FILE").help("File to upload").required(true))
                .arg(Arg::new("path").short('t').long("path").value_name("PATH").help("Storage path").required(true))
                .arg(Arg::new("access_key").long("access-key").value_name("KEY").help("Access key"))
                .arg(Arg::new("secret_key").long("secret-key").value_name("KEY").help("Secret key"))
                .arg(Arg::new("account_name").long("account-name").value_name("NAME").help("Azure Storage account name"))
                .arg(Arg::new("region").long("region").value_name("REGION").help("Provider region"))
                .arg(Arg::new("endpoint").long("endpoint").value_name("URL").help("Custom S3-compatible endpoint"))
        )
        .subcommand(
            Command::new("download")
                .about("Download a file")
                .arg(Arg::new("provider").short('p').long("provider").value_name("PROVIDER").help("Storage provider").required(true))
                .arg(Arg::new("bucket").short('b').long("bucket").value_name("BUCKET").help("Bucket name").required(true))
                .arg(Arg::new("path").short('t').long("path").value_name("PATH").help("Storage path").required(true))
                .arg(Arg::new("output").short('o').long("output").value_name("FILE").help("Output file").required(true))
                .arg(Arg::new("access_key").long("access-key").value_name("KEY").help("Access key"))
                .arg(Arg::new("secret_key").long("secret-key").value_name("KEY").help("Secret key"))
                .arg(Arg::new("account_name").long("account-name").value_name("NAME").help("Azure Storage account name"))
                .arg(Arg::new("region").long("region").value_name("REGION").help("Provider region"))
                .arg(Arg::new("endpoint").long("endpoint").value_name("URL").help("Custom S3-compatible endpoint"))
        )
        .get_matches();

    match matches.subcommand() {
        Some(("upload", sub_matches)) => {
            let provider_str = sub_matches.get_one::<String>("provider").unwrap();
            let bucket = sub_matches.get_one::<String>("bucket").unwrap();
            let file_path = sub_matches.get_one::<String>("file").unwrap();
            let storage_path = sub_matches.get_one::<String>("path").unwrap();

            let provider = match provider_str.as_str() {
                "s3" => Provider::S3,
                "r2" => Provider::R2,
                "gcs" => Provider::GCS,
                "azure" => Provider::Azure,
                "spaces" | "digitalocean-spaces" | "digitalocean_spaces" => Provider::DigitalOceanSpaces,
                "wasabi" => Provider::Wasabi,
                "minio" => Provider::Minio,
                "b2" | "backblaze-b2" | "backblaze_b2" => Provider::BackblazeB2,
                _ => return Err("Unsupported provider".into()),
            };

            let mut credentials = HashMap::new();
            if let Some(key) = sub_matches.get_one::<String>("access_key") {
                credentials.insert("access_key".to_string(), key.clone());
            }
            if let Some(key) = sub_matches.get_one::<String>("secret_key") {
                credentials.insert("secret_key".to_string(), key.clone());
            }
            if let Some(account_name) = sub_matches.get_one::<String>("account_name") {
                credentials.insert("account_name".to_string(), account_name.clone());
            }
            if let Some(endpoint) = sub_matches.get_one::<String>("endpoint") {
                credentials.insert("s3_endpoint".to_string(), endpoint.clone());
            }

            let mut config = Config {
                provider,
                bucket: bucket.clone(),
                credentials: serde_json::to_value(credentials).unwrap(),
                ..Default::default()
            };
            if let Some(region) = sub_matches.get_one::<String>("region") {
                config.region = Some(region.clone());
            }
            if let Some(endpoint) = sub_matches.get_one::<String>("endpoint") {
                config.endpoint = Some(endpoint.clone());
            }

            let client: Client = Client::new(config).await?;
            let file = tokio::fs::File::open(file_path).await?;
            let metadata = file.metadata().await?;
            client.upload(storage_path, file, Some(metadata.len())).await?;
            println!("Upload successful");
        }
        Some(("download", sub_matches)) => {
            let provider_str = sub_matches.get_one::<String>("provider").unwrap();
            let bucket = sub_matches.get_one::<String>("bucket").unwrap();
            let storage_path = sub_matches.get_one::<String>("path").unwrap();
            let output_path = sub_matches.get_one::<String>("output").unwrap();

            let provider = match provider_str.as_str() {
                "s3" => Provider::S3,
                "r2" => Provider::R2,
                "gcs" => Provider::GCS,
                "azure" => Provider::Azure,
                "spaces" | "digitalocean-spaces" | "digitalocean_spaces" => Provider::DigitalOceanSpaces,
                "wasabi" => Provider::Wasabi,
                "minio" => Provider::Minio,
                "b2" | "backblaze-b2" | "backblaze_b2" => Provider::BackblazeB2,
                _ => return Err("Unsupported provider".into()),
            };

            let mut credentials = HashMap::new();
            if let Some(key) = sub_matches.get_one::<String>("access_key") {
                credentials.insert("access_key".to_string(), key.clone());
            }
            if let Some(key) = sub_matches.get_one::<String>("secret_key") {
                credentials.insert("secret_key".to_string(), key.clone());
            }
            if let Some(account_name) = sub_matches.get_one::<String>("account_name") {
                credentials.insert("account_name".to_string(), account_name.clone());
            }
            if let Some(endpoint) = sub_matches.get_one::<String>("endpoint") {
                credentials.insert("s3_endpoint".to_string(), endpoint.clone());
            }

            let mut config = Config {
                provider,
                bucket: bucket.clone(),
                credentials: serde_json::to_value(credentials).unwrap(),
                ..Default::default()
            };
            if let Some(region) = sub_matches.get_one::<String>("region") {
                config.region = Some(region.clone());
            }
            if let Some(endpoint) = sub_matches.get_one::<String>("endpoint") {
                config.endpoint = Some(endpoint.clone());
            }

            let client: Client = Client::new(config).await?;
            let mut reader = client.download(storage_path).await?;
            let mut file = tokio::fs::File::create(output_path).await?;
            tokio::io::copy(&mut reader, &mut file).await?;
            println!("Download successful");
        }
        _ => {
            println!("Use --help for usage information");
        }
    }

    Ok(())
}
