package provider

import (
	"context"
	"fmt"
	"io"
	"time"
)

// MinioProvider wraps the shared S3 provider for MinIO.
type MinioProvider struct {
	inner *S3Provider
}

type MinioConfig struct {
	Bucket    string
	Region    string
	AccessKey string
	SecretKey string
	Endpoint  string
}

func NewMinioProvider(bucket string, cfg MinioConfig) (*MinioProvider, error) {
	if cfg.Endpoint == "" {
		return nil, fmt.Errorf("minio requires an explicit endpoint")
	}

	if cfg.Region == "" {
		cfg.Region = "us-east-1"
	}

	inner, err := NewS3Provider(S3Config{
		Bucket:       cfg.Bucket,
		Region:       cfg.Region,
		Endpoint:     cfg.Endpoint,
		AccessKey:    cfg.AccessKey,
		SecretKey:    cfg.SecretKey,
		UsePathStyle: true,
	})
	if err != nil {
		return nil, err
	}

	return &MinioProvider{inner: inner}, nil
}

func (p *MinioProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	return p.inner.Upload(ctx, path, data)
}
func (p *MinioProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return p.inner.Download(ctx, path)
}
func (p *MinioProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return p.inner.DownloadRange(ctx, path, start, end)
}
func (p *MinioProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return p.inner.DownloadRanges(ctx, path, ranges)
}
func (p *MinioProvider) Delete(ctx context.Context, path string) error {
	return p.inner.Delete(ctx, path)
}
func (p *MinioProvider) Exists(ctx context.Context, path string) (bool, error) {
	return p.inner.Exists(ctx, path)
}
func (p *MinioProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return p.inner.List(ctx, prefix)
}
func (p *MinioProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	return p.inner.Stat(ctx, path)
}
func (p *MinioProvider) Copy(ctx context.Context, request CopyRequest) error {
	return p.inner.Copy(ctx, request)
}
func (p *MinioProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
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
func (p *MinioProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("minio restore support is deployment-dependent and not enabled by the current storefront preset for %s", path)
}
func (p *MinioProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return p.inner.PresignURL(ctx, path, method, expires)
}

func (p *MinioProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return p.inner.Begin(ctx, path)
}
func (p *MinioProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	return p.inner.UploadPart(ctx, uploadID, partNumber, data)
}
func (p *MinioProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	return p.inner.Commit(ctx, uploadID, parts)
}
func (p *MinioProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return p.inner.Abort(ctx, uploadID)
}
