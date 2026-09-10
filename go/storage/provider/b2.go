package provider

import (
	"context"
	"fmt"
	"io"
	"time"
)

// B2Provider wraps the shared S3 provider for Backblaze B2 S3 API.
type B2Provider struct {
	inner *S3Provider
}

type B2Config struct {
	Bucket    string
	Region    string
	AccessKey string
	SecretKey string
	Endpoint  string
}

func NewB2Provider(bucket string, cfg B2Config) (*B2Provider, error) {
	if cfg.Endpoint == "" {
		return nil, fmt.Errorf("backblaze b2 requires an explicit S3 endpoint")
	}
	if cfg.Region == "" {
		cfg.Region = "us-west-004"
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

	return &B2Provider{inner: inner}, nil
}

func (p *B2Provider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	return p.inner.Upload(ctx, path, data)
}
func (p *B2Provider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return p.inner.Download(ctx, path)
}
func (p *B2Provider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return p.inner.DownloadRange(ctx, path, start, end)
}
func (p *B2Provider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return p.inner.DownloadRanges(ctx, path, ranges)
}
func (p *B2Provider) Delete(ctx context.Context, path string) error {
	return p.inner.Delete(ctx, path)
}
func (p *B2Provider) Exists(ctx context.Context, path string) (bool, error) {
	return p.inner.Exists(ctx, path)
}
func (p *B2Provider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return p.inner.List(ctx, prefix)
}
func (p *B2Provider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	return p.inner.Stat(ctx, path)
}
func (p *B2Provider) Copy(ctx context.Context, request CopyRequest) error {
	return p.inner.Copy(ctx, request)
}
func (p *B2Provider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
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
func (p *B2Provider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("backblaze b2 does not expose a native restore flow through the current storefront preset for %s", path)
}
func (p *B2Provider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return p.inner.PresignURL(ctx, path, method, expires)
}

func (p *B2Provider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return p.inner.Begin(ctx, path)
}
func (p *B2Provider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	return p.inner.UploadPart(ctx, uploadID, partNumber, data)
}
func (p *B2Provider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	return p.inner.Commit(ctx, uploadID, parts)
}
func (p *B2Provider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return p.inner.Abort(ctx, uploadID)
}
