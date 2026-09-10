package provider

import (
	"context"
	"fmt"
	"io"
	"time"
)

// WasabiProvider wraps the shared S3 provider for Wasabi.
type WasabiProvider struct {
	inner *S3Provider
}

type WasabiConfig struct {
	Bucket    string
	Region    string
	AccessKey string
	SecretKey string
	Endpoint  string
}

func NewWasabiProvider(bucket string, cfg WasabiConfig) (*WasabiProvider, error) {
	if cfg.Endpoint == "" {
		cfg.Endpoint = fmt.Sprintf("https://s3.%s.wasabisys.com", cfg.Region)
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

	return &WasabiProvider{inner: inner}, nil
}

func (p *WasabiProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	return p.inner.Upload(ctx, path, data)
}
func (p *WasabiProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return p.inner.Download(ctx, path)
}
func (p *WasabiProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return p.inner.DownloadRange(ctx, path, start, end)
}
func (p *WasabiProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return p.inner.DownloadRanges(ctx, path, ranges)
}
func (p *WasabiProvider) Delete(ctx context.Context, path string) error {
	return p.inner.Delete(ctx, path)
}
func (p *WasabiProvider) Exists(ctx context.Context, path string) (bool, error) {
	return p.inner.Exists(ctx, path)
}
func (p *WasabiProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return p.inner.List(ctx, prefix)
}
func (p *WasabiProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	return p.inner.Stat(ctx, path)
}
func (p *WasabiProvider) Copy(ctx context.Context, request CopyRequest) error {
	return p.inner.Copy(ctx, request)
}
func (p *WasabiProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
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
func (p *WasabiProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("wasabi does not expose a native restore flow through the current storefront backend for %s", path)
}
func (p *WasabiProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return p.inner.PresignURL(ctx, path, method, expires)
}

func (p *WasabiProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return p.inner.Begin(ctx, path)
}
func (p *WasabiProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	return p.inner.UploadPart(ctx, uploadID, partNumber, data)
}
func (p *WasabiProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	return p.inner.Commit(ctx, uploadID, parts)
}
func (p *WasabiProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return p.inner.Abort(ctx, uploadID)
}
