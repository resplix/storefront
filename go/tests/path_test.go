package storage_test

import (
	"testing"

	"github.com/Mwangi-Derrick/storefront/go/storage"
)

func TestPathGeneration(t *testing.T) {
	resolver := storage.NewDefaultResolver()

	tests := []struct {
		name     string
		userID   string
		category storage.Category
		filename string
		wantErr  bool
	}{
		{
			name:     "valid avatar path",
			userID:   "user-123",
			category: storage.CategoryAvatars,
			filename: "avatar.jpg",
			wantErr:  false,
		},
		{
			name:     "empty user id",
			userID:   "",
			category: storage.CategoryUploads,
			filename: "file.pdf",
			wantErr:  true,
		},
	}

	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			path, err := resolver.Resolve(tt.userID, tt.category, tt.filename)
			if (err != nil) != tt.wantErr {
				t.Errorf("Resolve() error = %v, wantErr %v", err, tt.wantErr)
				return
			}
			if !tt.wantErr && path == "" {
				t.Error("Resolve() returned empty path")
			}
		})
	}
}

func TestConfigValidation(t *testing.T) {
	tests := []struct {
		name    string
		config  *storage.Config
		wantErr bool
	}{
		{
			name:    "valid config",
			config:  storage.NewConfig(storage.ProviderR2, "test-bucket"),
			wantErr: false,
		},
		{
			name:    "empty bucket",
			config:  storage.NewConfig(storage.ProviderGCS, ""),
			wantErr: true,
		},
	}

	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			err := tt.config.Validate()
			if (err != nil) != tt.wantErr {
				t.Errorf("Validate() error = %v, wantErr %v", err, tt.wantErr)
			}
		})
	}
}
