package storage_test

import (
	"context"
	"testing"

	"github.com/Mwangi-Derrick/storefront/go/storage"
)

func TestClientCreation(t *testing.T) {
	config := storage.NewConfig(storage.ProviderLocal, "test-bucket")
	client, err := storage.NewClient(context.Background(), config)

	if err != nil {
		t.Errorf("NewClient() error = %v", err)
		return
	}

	if client == nil {
		t.Error("NewClient() returned nil client")
	}

	if client.Config().Bucket != "test-bucket" {
		t.Errorf("Expected bucket 'test-bucket', got %s", client.Config().Bucket)
	}
}

func TestClientPathFor(t *testing.T) {
	config := storage.NewConfig(storage.ProviderLocal, "test-bucket")
	client, _ := storage.NewClient(context.Background(), config)

	path, err := client.PathFor("user-123", storage.CategoryAvatars, "avatar.jpg")
	if err != nil {
		t.Errorf("PathFor() error = %v", err)
		return
	}

	if path == "" {
		t.Error("PathFor() returned empty path")
	}

	// Verify path format
	if !contains(path, "user-123") {
		t.Errorf("Path does not contain user_id: %s", path)
	}
	if !contains(path, "avatars") {
		t.Errorf("Path does not contain category: %s", path)
	}
}

func contains(s, substr string) bool {
	for i := 0; i < len(s)-len(substr)+1; i++ {
		if s[i:i+len(substr)] == substr {
			return true
		}
	}
	return false
}
