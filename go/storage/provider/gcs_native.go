package provider

import (
	"context"
	"fmt"
	"io"
	"time"

	gcs_storage "cloud.google.com/go/storage"
	"github.com/Mwangi-Derrick/storefront/go/storage"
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
	r := p.client.Bucket(p.bucket).Object(path).NewReader(ctx)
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
		if err == storage.ErrObjectNotExist {
			return false, nil
		}
		return false, err
	}
	return true, nil
}

func (p *GCSNativeProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*storage.PresignedURL, error) {
	// TODO: implement object signed URL generation with google cloud storage.
	return nil, fmt.Errorf("gcs native presign url not yet implemented")
}
