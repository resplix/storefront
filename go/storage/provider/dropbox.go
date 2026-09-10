package provider

import (
	"context"
	"fmt"
	"io"
	"strings"
	"time"

	"github.com/dropbox/dropbox-sdk-go-unofficial/v6/dropbox"
	"github.com/dropbox/dropbox-sdk-go-unofficial/v6/dropbox/files"
)

// DropboxProvider implements Dropbox storage.
type DropboxProvider struct {
	client files.Client
}

// NewDropboxProvider creates a new Dropbox provider.
func NewDropboxProvider(token string) *DropboxProvider {
	config := dropbox.Config{
		Token: token,
	}
	return &DropboxProvider{
		client: files.New(config),
	}
}

func (p *DropboxProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	path = normalizeDropboxPath(path)
	arg := files.NewUploadArg(path)

	res, err := p.client.Upload(arg, data)
	if err != nil {
		return "", fmt.Errorf("dropbox upload failed: %w", err)
	}

	return res.PathDisplay, nil
}

func (p *DropboxProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	path = normalizeDropboxPath(path)
	arg := files.NewDownloadArg(path)

	_, content, err := p.client.Download(arg)
	if err != nil {
		return nil, fmt.Errorf("dropbox download failed: %w", err)
	}
	defer content.Close()

	return io.NopCloser(content), nil
}

func (p *DropboxProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return nil, fmt.Errorf("dropbox provider does not support byte-range downloads for %s", normalizeDropboxPath(path))
}

func (p *DropboxProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return nil, fmt.Errorf("dropbox provider does not support batch byte-range downloads for %s", normalizeDropboxPath(path))
}

func (p *DropboxProvider) Delete(ctx context.Context, path string) error {
	path = normalizeDropboxPath(path)
	arg := files.NewDeleteArg(path)

	_, err := p.client.DeleteV2(arg)
	if err != nil {
		return fmt.Errorf("dropbox delete failed: %w", err)
	}
	return nil
}

func (p *DropboxProvider) Exists(ctx context.Context, path string) (bool, error) {
	path = normalizeDropboxPath(path)
	arg := files.NewGetMetadataArg(path)

	_, err := p.client.GetMetadata(arg)
	if err != nil {
		// Check if it's a not found error
		return false, nil
	}
	return true, nil
}

func (p *DropboxProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	path := normalizeDropboxPath(prefix)
	if path == "/" {
		path = ""
	}

	arg := files.NewListFolderArg(path)
	res, err := p.client.ListFolder(arg)
	if err != nil {
		return nil, fmt.Errorf("dropbox list failed: %w", err)
	}

	objects := make([]ObjectInfo, 0, len(res.Entries))
	for _, entry := range res.Entries {
		switch f := entry.(type) {
		case *files.FileMetadata:
			objects = append(objects, ObjectInfo{
				Path:         f.PathDisplay,
				SizeBytes:    f.Size,
				LastModified: &f.ServerModified,
				ETag:         f.Rev,
			})
		}
	}

	return objects, nil
}

func (p *DropboxProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	path = normalizeDropboxPath(path)
	arg := files.NewGetMetadataArg(path)

	res, err := p.client.GetMetadata(arg)
	if err != nil {
		return nil, fmt.Errorf("dropbox stat failed: %w", err)
	}

	switch f := res.(type) {
	case *files.FileMetadata:
		return &ObjectMetadata{
			Path:         f.PathDisplay,
			SizeBytes:    f.Size,
			LastModified: &f.ServerModified,
			ETag:         f.Rev,
			Metadata:     make(map[string]string),
		}, nil
	default:
		return nil, fmt.Errorf("path is not a file")
	}
}

func (p *DropboxProvider) Copy(ctx context.Context, request CopyRequest) error {
	arg := files.NewRelocationArg(normalizeDropboxPath(request.FromPath), normalizeDropboxPath(request.ToPath))
	_, err := p.client.CopyV2(arg)
	if err != nil {
		return fmt.Errorf("dropbox copy failed: %w", err)
	}
	return nil
}

func (p *DropboxProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassConsumer,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               false,
		RestoreSupported:            false,
		PresignSupported:            true,
		MultipartUpload:             false,
		RangeFetchSupported:         false,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *DropboxProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("dropbox restore not supported")
}

func (p *DropboxProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	if strings.ToUpper(method) != "GET" {
		return nil, fmt.Errorf("dropbox only supports presigned GET URLs (temporary links)")
	}

	path = normalizeDropboxPath(path)
	arg := files.NewGetTemporaryLinkArg(path)
	res, err := p.client.GetTemporaryLink(arg)
	if err != nil {
		return nil, fmt.Errorf("dropbox presign failed: %w", err)
	}

	return &PresignedURL{
		URL:    res.Link,
		Method: "GET",
		// Dropbox doesn't provide exact expiration for temporary links in this API call,
		// but they usually last 4 hours.
		ExpiresAt: time.Now().Add(4 * time.Hour),
	}, nil
}

func normalizeDropboxPath(path string) string {
	if path == "" || path == "/" {
		return ""
	}
	if !strings.HasPrefix(path, "/") {
		return "/" + path
	}
	return path
}
