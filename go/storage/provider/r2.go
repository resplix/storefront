package provider

import (
	"context"
	"fmt"
	"io"
	"time"
)

// R2Provider wraps the generic S3 provider for Cloudflare R2.
type R2Provider struct {
	inner *S3Provider
}

// R2Config holds configuration for the R2 provider.
type R2Config struct {
	Bucket    string
	Endpoint  string
	AccountID string
	AccessKey string
	SecretKey string
	IsEU      bool
	IsFedRAMP bool
}

// NewR2Provider creates a new R2 provider backed by the shared S3 implementation.
func NewR2Provider(cfg R2Config) (*R2Provider, error) {
	endpoint := cfg.Endpoint
	if endpoint == "" {
		switch {
		case cfg.IsEU:
			endpoint = fmt.Sprintf("https://%s.r2.eu.cloudflarestorage.com", cfg.AccountID)
		case cfg.IsFedRAMP:
			endpoint = fmt.Sprintf("https://%s.r2.fedramp.cloudflarestorage.com", cfg.AccountID)
		default:
			endpoint = fmt.Sprintf("https://%s.r2.cloudflarestorage.com", cfg.AccountID)
		}
	}

	inner, err := NewS3Provider(S3Config{
		Bucket:       cfg.Bucket,
		Region:       "auto",
		Endpoint:     endpoint,
		AccessKey:    cfg.AccessKey,
		SecretKey:    cfg.SecretKey,
		UsePathStyle: true,
	})
	if err != nil {
		return nil, err
	}

	return &R2Provider{inner: inner}, nil
}

func (p *R2Provider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	return p.inner.Upload(ctx, path, data)
}

func (p *R2Provider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return p.inner.Download(ctx, path)
}

func (p *R2Provider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return p.inner.DownloadRange(ctx, path, start, end)
}

func (p *R2Provider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return p.inner.DownloadRanges(ctx, path, ranges)
}

func (p *R2Provider) Delete(ctx context.Context, path string) error {
	return p.inner.Delete(ctx, path)
}

func (p *R2Provider) Exists(ctx context.Context, path string) (bool, error) {
	return p.inner.Exists(ctx, path)
}

func (p *R2Provider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return p.inner.List(ctx, prefix)
}

func (p *R2Provider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	return p.inner.Stat(ctx, path)
}

func (p *R2Provider) Copy(ctx context.Context, request CopyRequest) error {
	return p.inner.Copy(ctx, request)
}

func (p *R2Provider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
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

func (p *R2Provider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("r2 does not expose a native restore flow for %s", path)
}

func (p *R2Provider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return p.inner.PresignURL(ctx, path, method, expires)
}

func (p *R2Provider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return p.inner.Begin(ctx, path)
}
func (p *R2Provider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	return p.inner.UploadPart(ctx, uploadID, partNumber, data)
}
func (p *R2Provider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	return p.inner.Commit(ctx, uploadID, parts)
}
func (p *R2Provider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return p.inner.Abort(ctx, uploadID)
}
