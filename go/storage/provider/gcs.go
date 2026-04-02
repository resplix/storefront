package provider

import (
	"context"
	"fmt"
	"io"
	"time"

	"github.com/Mwangi-Derrick/storefront/go/storage"
)

// GCSProvider implements Google Cloud Storage
type GCSProvider struct {
	bucket    string
	projectID string
	// credentials to be implemented
}

// NewGCSProvider creates a new GCS provider
func NewGCSProvider(bucket, projectID string) *GCSProvider {
	return &GCSProvider{
		bucket:    bucket,
		projectID: projectID,
	}
}

// Upload stores data in GCS
func (p *GCSProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	// TODO: Implement GCS upload
	return fmt.Sprintf("gcs://%s/%s", p.bucket, path), nil
}

// Download retrieves data from GCS
func (p *GCSProvider) Download(ctx context.Context, path string) ([]byte, error) {
	// TODO: Implement GCS download
	return nil, nil
}

// Delete removes data from GCS
func (p *GCSProvider) Delete(ctx context.Context, path string) error {
	// TODO: Implement GCS delete
	return nil
}

// Exists checks if object exists in GCS
func (p *GCSProvider) Exists(ctx context.Context, path string) (bool, error) {
	// TODO: Implement GCS exists check
	return false, nil
}

// PresignURL generates a presigned URL for GCS
func (p *GCSProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*storage.PresignedURL, error) {
	// TODO: Implement GCS presigning
	return &storage.PresignedURL{
		URL:       fmt.Sprintf("https://storage.googleapis.com/%s/%s", p.bucket, path),
		ExpiresAt: time.Now().Add(expires),
	}, nil
}
