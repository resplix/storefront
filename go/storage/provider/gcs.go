package provider

import (
	"context"
	"errors"
	"fmt"
	"io"
	"time"

	"cloud.google.com/go/storage"
	"github.com/Mwangi-Derrick/storefront/go/storage"
	"google.golang.org/api/option"
)

// GCSProvider implements Google Cloud Storage
type GCSProvider struct {
	bucketName    string
	bucket		*storage.BucketHandle
	projectID string
	chunkSizeMB int
	// credentials to be implemented
}

// NewGCSProvider creates a new GCS provider
func NewGCSProvider(bucket, projectID string) *GCSProvider {
	return &GCSProvider{
		bucket:    bucket,
		projectID: projectID,
		chunkSizeMB: 5, // Default chunk size
	}
}

// Upload stores data in GCS
func (p *GCSProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
        // Create object handle
		//get objectname from path
		objectName := path
    obj := p.bucket.Object(objectName)

    // Create writer
    writer := obj.NewWriter(ctx)
    writer.ChunkSize = p.chunkSizeMB * 1024 * 1024
    writer.ContentType = "application/octet-stream"

    // Copy data
    if _, err := io.Copy(writer, data); err != nil {
        writer.Close()
        return "", errors.New(fmt.Sprintf("failed to write to GCS: %w", err))
    }

    // Close writer
    if err := writer.Close(); err != nil {
        return "", errors.New(fmt.Sprintf("failed to close GCS writer: %w", err))
    }

    return "", nil
	// TODO: Implement GCS upload
	return fmt.Sprintf("gcs://%s/%s", p.bucketName, path), nil
}

// Download retrieves data from GCS
func (p *GCSProvider) Download(ctx context.Context, path string) ([]byte, error) {
	// TODO: Implement GCS download
	objectName := path
	obj := p.bucket.Object(objectName)
    reader, err := obj.NewReader(ctx)
    if err != nil {
        return nil, fmt.Errorf("failed to create GCS reader: %w", err)
    }
    defer reader.Close()
   //TODO: We should consider streaming this data instead of reading it all into memory at once, especially for large files
    return io.ReadAll(reader)
	return nil, nil
}

// Delete removes data from GCS
func (p *GCSProvider) Delete(ctx context.Context, path string) error {
	// TODO: Implement GCS delete
	objectName := path
	obj := p.bucket.Object(objectName)
    if err := obj.Delete(ctx); err != nil {
        return fmt.Errorf("failed to delete object: %w", err)
    }
	return nil
}

// Exists checks if object exists in GCS
func (p *GCSProvider) Exists(ctx context.Context, path string) (bool, error) {
	// TODO: Implement GCS exists check
	return false, nil
}

// PresignURL generates a presigned URL for GCS
func (p *GCSProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*storage.PresignedURL, error) {
	objectName := path
	//gauge the depth of the time duration and convert to minutes for the GCS presigning function
	expirationMinutes := int(expires.Minutes())
	opts := &storage.SignedURLOptions{
		Scheme:  storage.SigningSchemeV4,
		Method:  "GET",
		Expires: time.Now().Add(time.Duration(expirationMinutes) * time.Minute),
	}

	url, err := p.bucket.SignedURL(objectName, opts)
	if err != nil {
		return "", fmt.Errorf("failed to generate signed URL: %w", err)
	}

	return url, nil
	// TODO: Implement GCS presigning
	return &storage.PresignedURL{
		URL:       fmt.Sprintf("https://storage.googleapis.com/%s/%s", p.bucketName, path),
		ExpiresAt: time.Now().Add(expires),
	}, nil
}
