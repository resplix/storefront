package provider

import (
	"context"
	"fmt"
	"io"
	"net/http"
	"strings"
	"time"

	msgraphsdk "github.com/microsoftgraph/msgraph-sdk-go"
	"github.com/microsoftgraph/msgraph-sdk-go/models"
	"github.com/microsoft/kiota-abstractions-go"
)

// OneDriveProvider implements OneDrive storage via Microsoft Graph.
type OneDriveProvider struct {
	client  *msgraphsdk.GraphServiceClient
	driveID string
}

// roundTripper is used for custom HTTP transport if needed, 
// though the SDK handles most things via the RequestAdapter.
type roundTripper struct {
	token string
	base  http.RoundTripper
}

func (rt *roundTripper) RoundTrip(req *http.Request) (*http.Response, error) {
	req.Header.Set("Authorization", "Bearer "+rt.token)
	return rt.base.RoundTrip(req)
}

// NewOneDriveProvider creates a new OneDrive provider.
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

func (p *OneDriveProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	content, err := io.ReadAll(data)
	if err != nil {
		return "", err
	}

	// Graph path: /drives/{drive-id}/items/root:/{path}:/content
	res, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Content().Put(ctx, content, nil)
	if err != nil {
		return "", fmt.Errorf("onedrive upload failed: %w", err)
	}

	return *res.GetId(), nil
}

func (p *OneDriveProvider) Download(ctx context.Context, path string) ([]byte, error) {
	res, err := p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(path)).Content().Get(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("onedrive download failed: %w", err)
	}
	defer res.Close()
	return io.ReadAll(res)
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
		return false, nil
	}
	return true, nil
}

func (p *OneDriveProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	var res models.DriveItemCollectionResponseable
	var err error

	if prefix == "" || prefix == "/" {
		res, err = p.client.Drives().ByDriveId(p.driveID).Root().Children().Get(ctx, nil)
	} else {
		res, err = p.client.Drives().ByDriveId(p.driveID).Items().ByDriveItemId(p.itemPath(prefix)).Children().Get(ctx, nil)
	}

	if err != nil {
		return nil, fmt.Errorf("onedrive list failed: %w", err)
	}

	objects := make([]ObjectInfo, 0)
	for _, item := range res.GetValue() {
		var modTime *time.Time
		if t := item.GetLastModifiedDateTime(); t != nil {
			modTime = t
		}

		objects = append(objects, ObjectInfo{
			Path:         *item.GetName(),
			SizeBytes:    uint64(*item.GetSize()),
			LastModified: modTime,
			ETag:         *item.GetETag(),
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
		Class:            ProviderClassConsumer,
		ListSupported:    true,
		StatSupported:    true,
		CopySupported:    false,
		DeleteSupported:  true,
		NativeTiering:    false,
		RestoreSupported: false,
		PresignSupported: true,
		MultipartUpload:  false,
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
