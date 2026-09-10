package provider

import (
	"context"
	"fmt"
	"io"
	"time"
)

// GCSProvider wraps the shared S3 provider for the GCS interoperability path.
type GCSProvider struct {
	inner *S3Provider
}

// GCSConfig holds configuration for the interoperability backend.
type GCSConfig struct {
	BucketName string
	AccessKey  string
	SecretKey  string
	Endpoint   string
}

// NewGCSProvider creates a new GCS interoperability provider backed by the shared S3 implementation.
func NewGCSProvider(cfg GCSConfig) (*GCSProvider, error) {
	endpoint := cfg.Endpoint
	if endpoint == "" {
		endpoint = "https://storage.googleapis.com"
	}

	inner, err := NewS3Provider(S3Config{
		Bucket:       cfg.BucketName,
		Region:       "auto",
		Endpoint:     endpoint,
		AccessKey:    cfg.AccessKey,
		SecretKey:    cfg.SecretKey,
		UsePathStyle: false,
	})
	if err != nil {
		return nil, err
	}

	return &GCSProvider{inner: inner}, nil
}

func (p *GCSProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	return p.inner.Upload(ctx, path, data)
}

func (p *GCSProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return p.inner.Download(ctx, path)
}

func (p *GCSProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return p.inner.DownloadRange(ctx, path, start, end)
}

func (p *GCSProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return p.inner.DownloadRanges(ctx, path, ranges)
}

func (p *GCSProvider) Delete(ctx context.Context, path string) error {
	return p.inner.Delete(ctx, path)
}

func (p *GCSProvider) Exists(ctx context.Context, path string) (bool, error) {
	return p.inner.Exists(ctx, path)
}

func (p *GCSProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return p.inner.List(ctx, prefix)
}

func (p *GCSProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	return p.inner.Stat(ctx, path)
}

func (p *GCSProvider) Copy(ctx context.Context, request CopyRequest) error {
	return p.inner.Copy(ctx, request)
}

func (p *GCSProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassS3Compatible,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               false,
		RestoreSupported:            false,
		PresignSupported:            true,
		MultipartUpload:             true,
		RangeFetchSupported:         true,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *GCSProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("gcs interoperability backend does not expose a native restore flow for %s", path)
}

func (p *GCSProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return p.inner.PresignURL(ctx, path, method, expires)
}

func (p *GCSProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return p.inner.Begin(ctx, path)
}
func (p *GCSProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	return p.inner.UploadPart(ctx, uploadID, partNumber, data)
}
func (p *GCSProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	return p.inner.Commit(ctx, uploadID, parts)
}
func (p *GCSProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return p.inner.Abort(ctx, uploadID)
}
