package main

import (
	"context"
	"fmt"
	"log"

	"github.com/resplix/storefront/go/storage"
)

func main() {
	// Create configuration
	config := storage.NewConfig(storage.ProviderLocal, "storage-bucket").
		WithCredentials(map[string]interface{}{
			"base_path": "./storage-dev",
		})

	// Create client
	client, err := storage.NewClient(context.Background(), config)
	if err != nil {
		log.Fatalf("Failed to create client: %v", err)
	}

	// Generate a path
	path, err := client.PathFor("user-789", storage.CategoryAvatars, "profile.jpg")
	if err != nil {
		log.Fatalf("Failed to generate path: %v", err)
	}

	fmt.Printf("Generated path: %s\n", path)
	fmt.Printf("Bucket: %s\n", client.Config().Bucket)
	fmt.Println("Local objects will be written under ./storage-dev/storage-bucket")
}
