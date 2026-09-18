package provider

import (
	"context"
	"fmt"
	"io"
	"strings"
	"time"

	msgraphsdk "github.com/microsoftgraph/msgraph-sdk-go"
	"github.com/microsoftgraph/msgraph-sdk-go/models"
	abstractions "github.com/microsoft/kiota-abstractions-go"
	// drives "github.com/microsoftgraph/msgraph-sdk-go/drives"
)

type OneDriveProvider struct {
	client  *msgraphsdk.GraphServiceClient
	driveID string
}

func NewOneDriveProvider(accessToken string, driveID string) (*OneDriveProvider, error) {
	authProvider := &staticTokenCredential{token: accessToken}
	adapter, err := msgraphsdk.NewGraphRequestAdapter(authProvider)
	if err != nil {
		return nil, err
	}
	client := msgraphsdk.NewGraphServiceClient(adapter)

	if driveID == "" {
		driveID = "me"
	}

	return &OneDriveProvider{
		client:  client,
		driveID: driveID,
	}, nil
}

type staticTokenCredential struct {
	token string
}

func (c *staticTokenCredential) AuthenticateRequest(ctx context.Context, request *abstractions.RequestInformation, additionalAuthenticationContext map[string]interface{}) error {
	if request.Headers == nil {
		request.Headers = abstractions.NewRequestHeaders()
	}
	request.Headers.Add("Authorization", "Bearer "+c.token)
	return nil
}

// func (p *OneDriveProvider) itemPath(path string) string {
//     // Remove leading slash if present
//     return strings.TrimPrefix(path, "/")
// }

func (p *OneDriveProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	content, err := io.ReadAll(data)
	if err != nil {
		return "", err
	}

	// For large files (>4MB), use createUploadSession instead
	res, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Content().Put(ctx, content, nil)
	if err != nil {
		return "", fmt.Errorf("onedrive upload failed: %w", err)
	}

	if res == nil || res.GetId() == nil {
		return "", fmt.Errorf("upload succeeded but no ID returned")
	}

	return *res.GetId(), nil
}

func (p *OneDriveProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	res, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Content().Get(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("onedrive download failed: %w", err)
	}
	// res is already io.Reader, return directly
	pr, pw := io.Pipe()
	go func() {
		defer pw.Close()
		pw.Write(res)
		if err != nil {
			pw.CloseWithError(err)
		}
	}()
	return io.NopCloser(pr), nil
}

func (p *OneDriveProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	return nil, fmt.Errorf("onedrive provider does not support byte-range downloads for %s", p.itemPath(path))
}

func (p *OneDriveProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return nil, fmt.Errorf("onedrive provider does not support batch byte-range downloads for %s", p.itemPath(path))
}

func (p *OneDriveProvider) Delete(ctx context.Context, path string) error {
	err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Delete(ctx, nil)
	if err != nil {
		return fmt.Errorf("onedrive delete failed: %w", err)
	}
	return nil
}

func (p *OneDriveProvider) Exists(ctx context.Context, path string) (bool, error) {
	_, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Get(ctx, nil)
	if err != nil {
		// Check if it's a 404 error
		return false, nil
	}
	return true, nil
}

func (p *OneDriveProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	var children models.DriveItemCollectionResponseable
	var err error

	if prefix == "" || prefix == "/" {
		// For root, we need to use Root() and then request children
		rootItem, err := p.client.Drives().ByDriveId(p.driveID).Root().Get(ctx, nil)
		if err != nil {
			return nil, fmt.Errorf("failed to get root: %w", err)
		}
		children, err = p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(*rootItem.GetId()).Children().Get(ctx, nil)
	} else {
		// Get the folder first to get its ID
		item, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(prefix)).Get(ctx, nil)
		if err != nil {
			return nil, fmt.Errorf("failed to get folder: %w", err)
		}
		children, err = p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(*item.GetId()).Children().Get(ctx, nil)
	}

	if err != nil {
		return nil, fmt.Errorf("onedrive list failed: %w", err)
	}

	if children == nil || children.GetValue() == nil {
		return []ObjectInfo{}, nil
	}

	objects := make([]ObjectInfo, 0)
	for _, item := range children.GetValue() {
		name := ""
		if item.GetName() != nil {
			name = *item.GetName()
		}

		var size uint64 = 0
		if item.GetSize() != nil {
			size = uint64(*item.GetSize())
		}

		var modTime *time.Time
		if t := item.GetLastModifiedDateTime(); t != nil {
			modTime = t
		}

		etag := ""
		if item.GetETag() != nil {
			etag = *item.GetETag()
		}

		objects = append(objects, ObjectInfo{
			Path:         name,
			SizeBytes:    size,
			LastModified: modTime,
			ETag:         etag,
		})
	}

	return objects, nil
}

func (p *OneDriveProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	item, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Get(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("onedrive stat failed: %w", err)
	}

	var modTime *time.Time
	if t := item.GetLastModifiedDateTime(); t != nil {
		modTime = t
	}

	return &ObjectMetadata{
		Path:         *item.GetName(),
		SizeBytes:    uint64(*item.GetSize()),
		LastModified: modTime,
		ETag:         *item.GetETag(),
		Metadata:     make(map[string]string),
	}, nil
}

func (p *OneDriveProvider) Copy(ctx context.Context, request CopyRequest) error {
	return fmt.Errorf("onedrive copy not implemented in prototype")
}

func (p *OneDriveProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassConsumer,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               false,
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

func (p *OneDriveProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("onedrive restore not supported")
}

func (p *OneDriveProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	if strings.ToUpper(method) != "GET" {
		return nil, fmt.Errorf("onedrive only supports presigned GET URLs in this prototype")
	}

	item, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Get(ctx, nil)
	if err != nil {
		return nil, err
	}

	// OneDrive "downloadUrl" is a short-lived URL
	val, ok := item.GetAdditionalData()["@microsoft.graph.downloadUrl"]
	if !ok {
		return nil, fmt.Errorf("download URL not found")
	}

	return &PresignedURL{
		URL:       val.(string),
		Method:    "GET",
		ExpiresAt: time.Now().Add(1 * time.Hour), // Usually valid for 1 hour
	}, nil
}

func (p *OneDriveProvider) itemPath(path string) string {
	path = strings.TrimPrefix(path, "/")
	if path == "" {
		return "root"
	}
	return "root:/" + path + ":"
}
