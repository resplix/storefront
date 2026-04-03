// Example: Multi-provider setup with automatic routing
package main

import (
	"fmt"
    "context"
	"github.com/Mwangi-Derrick/storefront/go/storage/provider"
)

func main() {
	// Initialize different providers
	// r2,_ := provider.NewR2Provider("media-bucket", "https://r2.example.com")
	gcs, _ := provider.NewGCSProvider(context.Background(), provider.GCSConfig{
		BucketName: "media-bucket",
		ProjectID:  "my-project",
	})
	s3, err := provider.NewS3Provider(provider.S3Config{
		Bucket:      "media-bucket",
		Region:      "us-east-1",
		Endpoint:    "https://s3.amazonaws.com",
		AccessKey: "AKIA...",
		SecretKey: "abc123...",
	})
	if err != nil {
		fmt.Println("Error initializing S3 provider:", err)
		return
	}
	local := provider.NewLocalProvider("/tmp/storage")

	fmt.Println("Available providers:")
	//fmt.Printf("R2:    %v\n", r2)
	fmt.Printf("GCS:   %v\n", gcs)
	fmt.Printf("S3:    %v\n", s3)
	fmt.Printf("Local: %v\n", local)

	// In production, routing logic would select the appropriate provider
	// based on configuration or request headers
}
