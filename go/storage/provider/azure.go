package provider

import (
	"bytes"
	"context"
	b64 "encoding/base64"
	"fmt"
	"io"
	"reflect"
	"strings"
	"time"

	"github.com/Azure/azure-sdk-for-go/sdk/azcore/streaming"
	"github.com/Azure/azure-sdk-for-go/sdk/azidentity"
	"github.com/Azure/azure-sdk-for-go/sdk/storage/azblob/blob"
	"github.com/Azure/azure-sdk-for-go/sdk/storage/azblob/bloberror"
	"github.com/Azure/azure-sdk-for-go/sdk/storage/azblob/blockblob"
	"github.com/Azure/azure-sdk-for-go/sdk/storage/azblob/container"
	"github.com/Azure/azure-sdk-for-go/sdk/storage/azblob/service"
)

// AzureProvider implements the native Azure Blob backend.
type AzureProvider struct {
	container string
	client    *service.Client
}

// AzureConfig holds Azure Blob configuration.
type AzureConfig struct {
	Container        string
	AccountName      string
	Endpoint         string
	ConnectionString string
}

// NewAzureProvider creates a new Azure Blob provider.
func NewAzureProvider(cfg AzureConfig) (*AzureProvider, error) {
	if cfg.Container == "" {
		return nil, fmt.Errorf("azure container name is required")
	}

	if cfg.ConnectionString != "" {
		client, err := service.NewClientFromConnectionString(cfg.ConnectionString, nil)
		if err != nil {
			return nil, fmt.Errorf("failed to initialize azure service client from connection string: %w", err)
		}

		serviceURL := cfg.Endpoint
		if serviceURL == "" && cfg.AccountName != "" {
			serviceURL = fmt.Sprintf("https://%s.blob.core.windows.net/", cfg.AccountName)
		}

		return &AzureProvider{
			container: cfg.Container,
			client:    client,
		}, nil
	}

	serviceURL := cfg.Endpoint
	if serviceURL == "" && cfg.AccountName != "" {
		serviceURL = fmt.Sprintf("https://%s.blob.core.windows.net/", cfg.AccountName)
	}
	if serviceURL == "" {
		return nil, fmt.Errorf("azure requires credentials.connection_string or config.endpoint/credentials.account_name")
	}
	if !strings.HasSuffix(serviceURL, "/") {
		serviceURL += "/"
	}

	cred, err := azidentity.NewDefaultAzureCredential(nil)
	if err != nil {
		return nil, fmt.Errorf("failed to initialize azure credential chain: %w", err)
	}

	client, err := service.NewClient(serviceURL, cred, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to initialize azure service client: %w", err)
	}

	return &AzureProvider{
		container: cfg.Container,
		client:    client,
	}, nil
}

func (p *AzureProvider) containerClient(containerName string) *container.Client {
	if containerName == "" {
		containerName = p.container
	}
	return p.client.NewContainerClient(containerName)
}

func (p *AzureProvider) blockBlobClient(containerName, path string) *blockblob.Client {
	return p.containerClient(containerName).NewBlockBlobClient(strings.TrimPrefix(path, "/"))
}

func (p *AzureProvider) blobClient(containerName, path string) *blob.Client {
	return p.containerClient(containerName).NewBlobClient(strings.TrimPrefix(path, "/"))
}

func azureTierName(tier StorageTier) string {
	switch tier {
	case StorageTierHot:
		return "Hot"
	case StorageTierWarm:
		return "Cool"
	case StorageTierCold:
		return "Cold"
	case StorageTierArchive:
		return "Archive"
	default:
		return ""
	}
}

func azureTierValue(tier StorageTier) blob.AccessTier {
	switch tier {
	case StorageTierHot:
		return blob.AccessTierHot
	case StorageTierWarm:
		return blob.AccessTierCool
	case StorageTierCold:
		return blob.AccessTierCold
	case StorageTierArchive:
		return blob.AccessTierArchive
	default:
		return blob.AccessTierHot
	}
}

func reflectedField(value any, names ...string) reflect.Value {
	current := reflect.ValueOf(value)
	for current.IsValid() && (current.Kind() == reflect.Pointer || current.Kind() == reflect.Interface) {
		if current.IsNil() {
			return reflect.Value{}
		}
		current = current.Elem()
	}

	if !current.IsValid() || current.Kind() != reflect.Struct {
		return reflect.Value{}
	}

	for _, name := range names {
		field := current.FieldByName(name)
		if field.IsValid() {
			return field
		}
	}

	return reflect.Value{}
}

func reflectedString(value reflect.Value) string {
	for value.IsValid() && (value.Kind() == reflect.Pointer || value.Kind() == reflect.Interface) {
		if value.IsNil() {
			return ""
		}
		value = value.Elem()
	}

	if !value.IsValid() {
		return ""
	}

	switch value.Kind() {
	case reflect.String:
		return value.String()
	default:
		return fmt.Sprint(value.Interface())
	}
}

func reflectedTime(value reflect.Value) *time.Time {
	for value.IsValid() && (value.Kind() == reflect.Pointer || value.Kind() == reflect.Interface) {
		if value.IsNil() {
			return nil
		}
		value = value.Elem()
	}

	if !value.IsValid() {
		return nil
	}

	if timeValue, ok := value.Interface().(time.Time); ok {
		copy := timeValue
		return &copy
	}

	return nil
}

func reflectedUint64(value reflect.Value) uint64 {
	for value.IsValid() && (value.Kind() == reflect.Pointer || value.Kind() == reflect.Interface) {
		if value.IsNil() {
			return 0
		}
		value = value.Elem()
	}

	if !value.IsValid() {
		return 0
	}

	switch value.Kind() {
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		if value.Int() < 0 {
			return 0
		}
		return uint64(value.Int())
	case reflect.Uint, reflect.Uint8, reflect.Uint16, reflect.Uint32, reflect.Uint64:
		return value.Uint()
	default:
		return 0
	}
}

func reflectedMetadata(value reflect.Value) map[string]string {
	for value.IsValid() && (value.Kind() == reflect.Pointer || value.Kind() == reflect.Interface) {
		if value.IsNil() {
			return map[string]string{}
		}
		value = value.Elem()
	}

	if !value.IsValid() || value.Kind() != reflect.Map {
		return map[string]string{}
	}

	metadata := make(map[string]string, value.Len())
	iter := value.MapRange()
	for iter.Next() {
		metadata[fmt.Sprint(iter.Key().Interface())] = reflectedString(iter.Value())
	}
	return metadata
}

func (p *AzureProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	path = strings.TrimPrefix(path, "/")
	if _, err := p.blockBlobClient(p.container, path).UploadStream(ctx, data, nil); err != nil {
		return "", fmt.Errorf("failed to upload to azure blob: %w", err)
	}
	return fmt.Sprintf("azure://%s/%s", p.container, path), nil
}

func (p *AzureProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	response, err := p.blobClient(p.container, path).DownloadStream(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to download from azure blob: %w", err)
	}

	reader := response.NewRetryReader(ctx, nil)
	defer reader.Close()

	// data, err := io.ReadAll(reader)
	// if err != nil {
	// 	return nil, fmt.Errorf("failed to read azure blob body: %w", err)
	// }
	pr, pw := io.Pipe()
	go func() {
		defer pw.Close()
		_, err := io.Copy(pw, reader)
		if err != nil {
			pw.CloseWithError(err)
		}
	}()
	return io.NopCloser(pr), nil
}

func (p *AzureProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
    // Calculate Count from start and end parameters
	// Example: start 0, end 99 means you want 100 bytes total.
	count := (end - start) + 1

	// Map to the Azure SDK HTTPRange struct
	byteRange := blob.HTTPRange{
		Offset: start,
		Count:  count,
	}

	// Execute the range request
	response, err := p.blobClient(p.container, path).DownloadStream(ctx, &blob.DownloadStreamOptions{
		Range: byteRange,
	})
	if err != nil {
		return nil, fmt.Errorf("failed range download: %w", err)
	}
	
	bodyStream := response.Body
	defer bodyStream.Close()

	// 4. Read the stream data
	data, err := io.ReadAll(bodyStream)
	if err != nil {
		return nil, fmt.Errorf("failed to read stream data: %w", err)
	}
   readCloser := io.NopCloser(bytes.NewReader(data))
	return readCloser, nil
}

func (p *AzureProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return nil, fmt.Errorf("azure provider does not support batch byte-range downloads for %s", strings.TrimPrefix(path, "/"))
}

func (p *AzureProvider) Delete(ctx context.Context, path string) error {
	_, err := p.blobClient(p.container, path).Delete(ctx, nil)
	if bloberror.HasCode(err, bloberror.BlobNotFound) {
		return nil
	}
	if err != nil {
		return fmt.Errorf("failed to delete azure blob: %w", err)
	}
	return nil
}

func (p *AzureProvider) Exists(ctx context.Context, path string) (bool, error) {
	_, err := p.blobClient(p.container, path).GetProperties(ctx, nil)
	if bloberror.HasCode(err, bloberror.BlobNotFound) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("failed to stat azure blob: %w", err)
	}
	return true, nil
}

func (p *AzureProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	options := &container.ListBlobsFlatOptions{}
	if prefix != "" {
		trimmed := strings.TrimPrefix(prefix, "/")
		options.Prefix = &trimmed
	}

	pager := p.containerClient(p.container).NewListBlobsFlatPager(options)
	objects := make([]ObjectInfo, 0)

	for pager.More() {
		page, err := pager.NextPage(ctx)
		if err != nil {
			return nil, fmt.Errorf("failed to list azure blobs: %w", err)
		}

		segment := reflectedField(page, "Segment")
		if !segment.IsValid() {
			continue
		}

		items := reflectedField(segment.Interface(), "BlobItems")
		for i := 0; items.IsValid() && i < items.Len(); i++ {
			item := items.Index(i)
			properties := reflectedField(item.Interface(), "Properties")
			sizeBytes := uint64(0)
			lastModified := (*time.Time)(nil)
			etag := ""
			storageClass := ""
			if properties.IsValid() {
				sizeBytes = reflectedUint64(reflectedField(properties.Interface(), "ContentLength"))
				lastModified = reflectedTime(reflectedField(properties.Interface(), "LastModified"))
				etag = reflectedString(reflectedField(properties.Interface(), "ETag"))
				storageClass = reflectedString(reflectedField(properties.Interface(), "AccessTier"))
			}

			objects = append(objects, ObjectInfo{
				Path:         reflectedString(reflectedField(item.Interface(), "Name")),
				SizeBytes:    sizeBytes,
				LastModified: lastModified,
				ETag:         etag,
				StorageClass: storageClass,
			})
		}
	}

	return objects, nil
}

func (p *AzureProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	response, err := p.blobClient(p.container, path).GetProperties(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to stat azure blob: %w", err)
	}

	return &ObjectMetadata{
		Path:         strings.TrimPrefix(path, "/"),
		SizeBytes:    reflectedUint64(reflectedField(response, "ContentLength")),
		LastModified: reflectedTime(reflectedField(response, "LastModified")),
		ETag:         reflectedString(reflectedField(response, "ETag")),
		StorageClass: reflectedString(reflectedField(response, "AccessTier")),
		Metadata:     reflectedMetadata(reflectedField(response, "Metadata")),
	}, nil
}

func (p *AzureProvider) Copy(ctx context.Context, request CopyRequest) error {
	sourceContainer := p.container
	if request.SourceBucket != "" {
		sourceContainer = request.SourceBucket
	}

	destinationContainer := p.container
	if request.DestinationBucket != "" {
		destinationContainer = request.DestinationBucket
	}

	if request.FromPath == request.ToPath &&
		sourceContainer == destinationContainer &&
		request.StorageTier != "" {
		_, err := p.blobClient(destinationContainer, request.ToPath).SetTier(
			ctx,
			azureTierValue(request.StorageTier),
			nil,
		)
		if err != nil {
			return fmt.Errorf("failed to change azure blob access tier: %w", err)
		}
		return nil
	}

	sourceURL := p.blobClient(sourceContainer, request.FromPath).URL()
	options := &blob.StartCopyFromURLOptions{}
	if request.StorageTier != "" {
		tier := azureTierValue(request.StorageTier)
		options.Tier = &tier
	}

	_, err := p.blobClient(destinationContainer, request.ToPath).StartCopyFromURL(ctx, sourceURL, options)
	if err != nil {
		return fmt.Errorf("failed to copy azure blob: %w", err)
	}

	return nil
}

func (p *AzureProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassAzureNative,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               true,
		RestoreSupported:            true,
		PresignSupported:            false,
		MultipartUpload:             false,
		RangeFetchSupported:         false,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *AzureProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	properties, err := p.blobClient(p.container, path).GetProperties(ctx, nil)
	if err != nil {
		return nil, fmt.Errorf("failed to inspect azure restore status: %w", err)
	}

	archiveStatus := strings.ToLower(reflectedString(reflectedField(properties, "ArchiveStatus")))
	if strings.Contains(archiveStatus, "rehydrate") {
		return &RestoreStatus{
			State:   RestoreStatePending,
			Message: fmt.Sprintf("azure archive rehydration is already in progress (%s)", archiveStatus),
		}, nil
	}

	accessTier := strings.ToLower(reflectedString(reflectedField(properties, "AccessTier")))
	if accessTier != strings.ToLower(azureTierName(StorageTierArchive)) {
		if accessTier == "" {
			accessTier = "unknown"
		}
		return &RestoreStatus{
			State:   RestoreStateReady,
			Message: fmt.Sprintf("blob is already online in the %s tier", accessTier),
		}, nil
	}

	priority := blob.RehydratePriorityStandard
	_, err = p.blobClient(p.container, path).SetTier(
		ctx,
		blob.AccessTierHot,
		&blob.SetTierOptions{RehydratePriority: &priority},
	)
	if err != nil {
		return nil, fmt.Errorf("failed to request azure archive rehydration: %w", err)
	}

	return &RestoreStatus{
		State:   RestoreStatePending,
		Message: "azure archive rehydration requested to the hot tier",
	}, nil
}

func (p *AzureProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return nil, fmt.Errorf("azure sas/presign support is not implemented yet for %s", strings.TrimPrefix(path, "/"))
}

// Begin initiates a multipart upload. For Azure Block Blobs, this just returns the path as the ID.
func (p *AzureProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return &MultipartUploadID{
		UploadID: "azure-block-blob", // Azure doesn't have a separate UploadID for block blobs
		Path:     strings.TrimPrefix(path, "/"),
	}, nil
}

// UploadPart uploads a block (stage block) to Azure.
func (p *AzureProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	// Generate a block ID. Must be base64 encoded and same length for all blocks in a blob.
	blockID := base64EncodeBlockID(partNumber)

	client := p.blockBlobClient(p.container, uploadID.Path)
	_, err := client.StageBlock(ctx, blockID, streaming.NopCloser(bytes.NewReader(data)), nil)
	if err != nil {
		return nil, fmt.Errorf("failed to stage block %d: %w", partNumber, err)
	}

	return &MultipartPart{
		PartNumber: partNumber,
		ETag:       blockID, // Using blockID as ETag for consistency
	}, nil
}

// Commit finalizes the block list for the blob.
func (p *AzureProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	blockIDs := make([]string, len(parts))
	for i, part := range parts {
		blockIDs[i] = part.ETag
	}

	client := p.blockBlobClient(p.container, uploadID.Path)
	_, err := client.CommitBlockList(ctx, blockIDs, nil)
	if err != nil {
		return fmt.Errorf("failed to commit block list: %w", err)
	}
	return nil
}

// Abort is a no-op for Azure as staged blocks expire automatically,
// but we implement it to satisfy the interface.
func (p *AzureProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	return nil
}

// base64EncodeBlockID generates a 64-character base64 string from a part number.
func base64EncodeBlockID(partNumber int32) string {
	// Block IDs must be same length for all blocks in a blob.
	// We use a 10-digit zero-padded string.
	raw := fmt.Sprintf("%010d", partNumber)
	return strings.TrimRight(fmt.Sprintf("%s", b64.StdEncoding.EncodeToString([]byte(raw))), "=")
}
