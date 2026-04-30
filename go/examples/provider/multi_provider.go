// Example: Multi-provider setup with automatic routing
package main

import (
	"context"
	"encoding/base64"
	"fmt"

	"github.com/Resplix/storefront/go/storage/provider"
)

func main() {
	// Initialize different providers
	r2, _ := provider.NewR2Provider(provider.R2Config{
		Bucket:    "media-bucket",
		AccountID: "account-id",
		AccessKey: "access-key",
		SecretKey: "secret-key",
	})
	gcsInterop, _ := provider.NewGCSProvider(provider.GCSConfig{
		BucketName: "media-bucket",
		AccessKey:  "hmac-access-key",
		SecretKey:  "hmac-secret-key",
	})
	gcsNative, _ := provider.NewGCSNativeProvider(context.Background(), provider.GCSNativeConfig{
		BucketName:      "media-bucket",
		CredentialsFile: "/path/to/service-account.json",
	})
	azure, _ := provider.NewAzureProvider(provider.AzureConfig{
		Container:   "media-container",
		AccountName: "storage-account-name",
	})
	s3, err := provider.NewS3Provider(provider.S3Config{
		Bucket:    "media-bucket",
		Region:    "us-east-1",
		Endpoint:  "https://s3.amazonaws.com",
		AccessKey: "AKIA...",
		SecretKey: "abc123...",
	})
	if err != nil {
		fmt.Println("Error initializing S3 provider:", err)
		return
	}
	spaces, _ := provider.NewSpacesProvider("media-bucket",provider.DigitalOceanSpacesConfig{
		Bucket:    "media-bucket",
		Region:    "nyc3",
		AccessKey: "access-key",
		SecretKey: "secret-key",
		Endpoint:  "https://nyc3.digitaloceanspaces.com",
	},
)
	wasabi, _ := provider.NewWasabiProvider(
		"media-bucket",
		provider.WasabiConfig{
		Bucket:    "media-bucket",
		Region:    "us-east-1",
		AccessKey: "access-key",
		SecretKey: "secret-key",
	},
)
	minio, _ := provider.NewMinioProvider(
		"media-bucket",
		provider.MinioConfig{
			Bucket:    "media-bucket",
			Region:    "us-east-1",
			AccessKey: "access-key",
			SecretKey: "secret-key",
			Endpoint:  "http://127.0.0.1:9000",
	})
	b2, _ := provider.NewB2Provider(
		"media-bucket",
		provider.B2Config{
			Bucket:          "media-bucket",
			Region:          "us-west-004",
		    AccessKey:        "access-key",
		    SecretKey:        "secret-key",
		  Endpoint:        "https://s3.us-west-004.backblazeb2.com",
	})
	local := provider.NewLocalProvider("./storage-dev","media-bucket"){
		BasePath: "./storage-dev",
		Bucket:   "media-bucket",
	}
)

	fmt.Println("Available providers:")
	fmt.Printf("R2:           %v\n", r2)
	fmt.Printf("GCS Interop:  %v\n", gcsInterop)
	fmt.Printf("GCS Native:   %v\n", gcsNative)
	fmt.Printf("Azure Blob:   %v\n", azure)
	fmt.Printf("S3:           %v\n", s3)
	fmt.Printf("Spaces:       %v\n", spaces)
	fmt.Printf("Wasabi:       %v\n", wasabi)
	fmt.Printf("MinIO:        %v\n", minio)
	fmt.Printf("Backblaze B2: %v\n", b2)
	fmt.Printf("Local:        %v\n", local)

	// In production, routing logic would select the appropriate provider
	// based on configuration or request headers
}
