package provider

import (
	"context"
	"fmt"
	"io"
	"net/http"
	"strings"
	"time"

	"google.golang.org/api/drive/v3"
	"google.golang.org/api/option"
)

// DriveProvider implements Google Drive storage.
type DriveProvider struct {
	service *drive.Service
	rootID  string
}

type GoogleDriveConfig struct {
	AccessToken  string
	RootFolderID string
}

// NewDriveProvider creates a new Google Drive provider.
func NewDriveProvider(ctx context.Context, cfg GoogleDriveConfig) (*DriveProvider, error) {
	if cfg.RootFolderID == "" {
		cfg.RootFolderID = "root"
	}

	// Simple static token source for prototype
	httpClient := &http.Client{
		Transport: &roundTripper{
			token: cfg.AccessToken,
			base:  http.DefaultTransport,
		},
	}

	srv, err := drive.NewService(ctx, option.WithHTTPClient(httpClient))
	if err != nil {
		return nil, fmt.Errorf("failed to create drive service: %w", err)
	}

	return &DriveProvider{
		service: srv,
		rootID:  cfg.RootFolderID,
	}, nil
}

type roundTripper struct {
	token string
	base  http.RoundTripper
}

func (r *roundTripper) RoundTrip(req *http.Request) (*http.Response, error) {
	req.Header.Set("Authorization", "Bearer "+r.token)
	return r.base.RoundTrip(req)
}

func (p *DriveProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	filename := filepathBase(path)

	// Create file metadata
	f := &drive.File{
		Name:    filename,
		Parents: []string{p.rootID}, // Simplified: always upload to root for now
	}

	res, err := p.service.Files.Create(f).Media(data).Context(ctx).Do()
	if err != nil {
		return "", fmt.Errorf("drive upload failed: %w", err)
	}

	return res.Id, nil
}

func (p *DriveProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	// In Drive, 'path' here is expected to be the File ID for simplicity in this prototype,
	// or we'd need a path resolver similar to the Rust implementation.
	res, err := p.service.Files.Get(path).Download()
	if err != nil {
		return nil, fmt.Errorf("drive download failed: %w", err)
	}
	defer res.Body.Close()

	return res.Body, nil
}

func (p *DriveProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return nil, fmt.Errorf("drive provider does not support byte-range downloads for %s", path)
}

func (p *DriveProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return nil, fmt.Errorf("drive provider does not support batch byte-range downloads for %s", path)
}

func (p *DriveProvider) Delete(ctx context.Context, path string) error {
	err := p.service.Files.Delete(path).Context(ctx).Do()
	if err != nil {
		return fmt.Errorf("drive delete failed: %w", err)
	}
	return nil
}

func (p *DriveProvider) Exists(ctx context.Context, path string) (bool, error) {
	_, err := p.service.Files.Get(path).Context(ctx).Do()
	if err != nil {
		// Check for 404
		return false, nil
	}
	return true, nil
}

func (p *DriveProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	q := fmt.Sprintf("'%s' in parents and trashed = false", p.rootID)
	res, err := p.service.Files.List().Q(q).Fields("files(id, name, size, modifiedTime, md5Checksum, mimeType)").Context(ctx).Do()
	if err != nil {
		return nil, fmt.Errorf("drive list failed: %w", err)
	}

	objects := make([]ObjectInfo, 0, len(res.Files))
	for _, f := range res.Files {
		var modTime *time.Time
		if t, err := time.Parse(time.RFC3339, f.ModifiedTime); err == nil {
			modTime = &t
		}

		objects = append(objects, ObjectInfo{
			Path:         f.Name,
			SizeBytes:    uint64(f.Size),
			LastModified: modTime,
			ETag:         f.Md5Checksum,
			StorageClass: f.MimeType,
		})
	}

	return objects, nil
}

func (p *DriveProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	f, err := p.service.Files.Get(path).Fields("id, name, size, modifiedTime, md5Checksum, mimeType").Context(ctx).Do()
	if err != nil {
		return nil, fmt.Errorf("drive stat failed: %w", err)
	}

	var modTime *time.Time
	if t, err := time.Parse(time.RFC3339, f.ModifiedTime); err == nil {
		modTime = &t
	}

	return &ObjectMetadata{
		Path:         f.Name,
		SizeBytes:    uint64(f.Size),
		LastModified: modTime,
		ETag:         f.Md5Checksum,
		StorageClass: f.MimeType,
		Metadata:     make(map[string]string),
	}, nil
}

func (p *DriveProvider) Copy(ctx context.Context, request CopyRequest) error {
	return fmt.Errorf("drive copy not implemented")
}

func (p *DriveProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassConsumer,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               false,
		DeleteSupported:             true,
		NativeTiering:               false,
		RestoreSupported:            false,
		PresignSupported:            false,
		MultipartUpload:             false,
		RangeFetchSupported:         false,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *DriveProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("drive restore not supported")
}

func (p *DriveProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return nil, fmt.Errorf("drive presign not supported")
}

func filepathBase(path string) string {
	parts := strings.Split(path, "/")
	return parts[len(parts)-1]
}
