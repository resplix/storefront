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
	s3 := provider.NewS3Provider("media-bucket", "us-west-2")
	local := provider.NewLocalProvider("/tmp/storage")

	fmt.Println("Available providers:")
	//fmt.Printf("R2:    %v\n", r2)
	fmt.Printf("GCS:   %v\n", gcs)
	fmt.Printf("S3:    %v\n", s3)
	fmt.Printf("Local: %v\n", local)

	// In production, routing logic would select the appropriate provider
	// based on configuration or request headers
}
