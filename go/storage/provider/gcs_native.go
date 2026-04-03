package provider

import (
	"context"
	"fmt"
	"io"
	"strings"
	"time"

	gcs_storage "cloud.google.com/go/storage"
	"google.golang.org/api/option"
)

// GCSNativeProvider uses google cloud storage client directly.
type GCSNativeProvider struct {
	bucket string
	client *gcs_storage.Client
}

// NewGCSNativeProvider creates a new native GCS provider.
func NewGCSNativeProvider(ctx context.Context, bucket, credentialsFile string) (*GCSNativeProvider, error) {
	var opts []option.ClientOption
	if credentialsFile != "" {
		opts = append(opts, option.WithCredentialsFile(credentialsFile))
	}

	client, err := gcs_storage.NewClient(ctx, opts...)
	if err != nil {
		return nil, err
	}

	return &GCSNativeProvider{bucket: bucket, client: client}, nil
}

func (p *GCSNativeProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	w := p.client.Bucket(p.bucket).Object(path).NewWriter(ctx)
	if _, err := io.Copy(w, data); err != nil {
		_ = w.Close()
		return "", err
	}
	if err := w.Close(); err != nil {
		return "", err
	}
	return path, nil
}

func (p *GCSNativeProvider) Download(ctx context.Context, path string) ([]byte, error) {
	r,_ := p.client.Bucket(p.bucket).Object(path).NewReader(ctx)
	if err := r.Err(); err != nil {
		return nil, err
	}
	defer r.Close()

	data, err := io.ReadAll(r)
	if err != nil {
		return nil, err
	}
	return data, nil
}

func (p *GCSNativeProvider) Delete(ctx context.Context, path string) error {
	return p.client.Bucket(p.bucket).Object(path).Delete(ctx)
}

func (p *GCSNativeProvider) Exists(ctx context.Context, path string) (bool, error) {
	_, err := p.client.Bucket(p.bucket).Object(path).Attrs(ctx)
	if err != nil {
		if err == gcs_storage.ErrObjectNotExist {
			return false, nil
		}
		return false, err
	}
	return true, nil
}

func (p *GCSNativeProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	objectName := strings.TrimPrefix(path, "/")
	method = strings.ToUpper(method)
	if method != "GET" && method != "PUT" && method != "DELETE" {
		return nil, fmt.Errorf("unsupported method: %s", method)
	}
	if expires > 7*24*time.Hour {
		return nil, fmt.Errorf("expiration cannot exceed 7 days")
	}

	// GCS signed URL requires credentials with signing capability
	opts := &gcs_storage.SignedURLOptions{
		Scheme:  gcs_storage.SigningSchemeV4,
		Method:  method,
		Expires: time.Now().Add(expires),
	}

	url, err := gcs_storage.SignedURL(p.bucket, objectName, opts)
	if err != nil {
		return nil, fmt.Errorf("failed to generate GCS signed URL: %w", err)
	}

	return &PresignedURL{
		URL:       url,
		Method:    method,
		ExpiresAt: opts.Expires,
	}, nil
}
