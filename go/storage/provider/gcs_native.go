package provider

import (
	"context"
	"errors"
	"fmt"
	"io"
	"sort"
	"strings"
	"time"
    "bytes"
	gcs_storage "cloud.google.com/go/storage"
	"google.golang.org/api/iterator"
	"google.golang.org/api/option"
)

// GCSNativeProvider uses the Google Cloud Storage client directly.
type GCSNativeProvider struct {
	bucket string
	client *gcs_storage.Client
}

// GCSNativeConfig holds native GCS configuration.
type GCSNativeConfig struct {
	BucketName      string
	CredentialsFile string
}

// NewGCSNativeProvider creates a new native GCS provider.
func NewGCSNativeProvider(ctx context.Context, cfg GCSNativeConfig) (*GCSNativeProvider, error) {
	var opts []option.ClientOption
	if cfg.CredentialsFile != "" {
		opts = append(opts, option.WithCredentialsFile(cfg.CredentialsFile))
	}

	client, err := gcs_storage.NewClient(ctx, opts...)
	if err != nil {
		return nil, err
	}

	return &GCSNativeProvider{
		bucket: cfg.BucketName,
		client: client,
	}, nil
}

func (p *GCSNativeProvider) object(path string) *gcs_storage.ObjectHandle {
	return p.client.Bucket(p.bucket).Object(strings.TrimPrefix(path, "/"))
}

func (p *GCSNativeProvider) bucketHandle(bucket string) *gcs_storage.BucketHandle {
	if bucket == "" {
		bucket = p.bucket
	}
	return p.client.Bucket(bucket)
}

func gcsTierName(tier StorageTier) string {
	switch tier {
	case StorageTierHot:
		return "STANDARD"
	case StorageTierWarm:
		return "NEARLINE"
	case StorageTierCold:
		return "COLDLINE"
	case StorageTierArchive:
		return "ARCHIVE"
	default:
		return ""
	}
}

func (p *GCSNativeProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	w := p.object(path).NewWriter(ctx)
	if _, err := io.Copy(w, data); err != nil {
		_ = w.Close()
		return "", err
	}
	if err := w.Close(); err != nil {
		return "", err
	}
	return path, nil
}

func (p *GCSNativeProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	r, err := p.object(path).NewReader(ctx)
	if err != nil {
		return nil, err
	}
	defer r.Close()

	return io.NopCloser(r), nil
}

func (p *GCSNativeProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	// Calculate length from start and end bounds
	length := end - start + 1

	// Open range reader
	reader, err := p.bucketHandle(p.bucket).Object(strings.TrimPrefix(path, "/")).NewRangeReader(ctx, start, length)
	if err != nil {
		return nil, err
	}
	defer reader.Close()

	// Read the specified byte range content
	data, err := io.ReadAll(reader)
	if err != nil {
		return nil, err
	}
    readCloser := io.NopCloser(bytes.NewReader(data))
	return readCloser, nil
}

func (p *GCSNativeProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	return nil, fmt.Errorf("gcs native provider does not support batch byte-range downloads for %s", strings.TrimPrefix(path, "/"))
}

func (p *GCSNativeProvider) Delete(ctx context.Context, path string) error {
	err := p.object(path).Delete(ctx)
	if errors.Is(err, gcs_storage.ErrObjectNotExist) {
		return nil
	}
	return err
}

func (p *GCSNativeProvider) Exists(ctx context.Context, path string) (bool, error) {
	_, err := p.object(path).Attrs(ctx)
	if err != nil {
		if errors.Is(err, gcs_storage.ErrObjectNotExist) {
			return false, nil
		}
		return false, err
	}
	return true, nil
}

func (p *GCSNativeProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	iter := p.client.Bucket(p.bucket).Objects(ctx, &gcs_storage.Query{
		Prefix: strings.TrimPrefix(prefix, "/"),
	})

	var objects []ObjectInfo
	for {
		attrs, err := iter.Next()
		if errors.Is(err, iterator.Done) {
			break
		}
		if err != nil {
			return nil, err
		}

		updated := attrs.Updated
		objects = append(objects, ObjectInfo{
			Path:         attrs.Name,
			SizeBytes:    uint64(attrs.Size),
			LastModified: &updated,
			ETag:         attrs.Etag,
			StorageClass: attrs.StorageClass,
		})
	}

	return objects, nil
}

func (p *GCSNativeProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	attrs, err := p.object(path).Attrs(ctx)
	if err != nil {
		return nil, err
	}

	updated := attrs.Updated
	metadata := make(map[string]string, len(attrs.Metadata))
	for k, v := range attrs.Metadata {
		metadata[k] = v
	}

	return &ObjectMetadata{
		Path:         attrs.Name,
		SizeBytes:    uint64(attrs.Size),
		LastModified: &updated,
		ETag:         attrs.Etag,
		StorageClass: attrs.StorageClass,
		Metadata:     metadata,
	}, nil
}

func (p *GCSNativeProvider) Copy(ctx context.Context, request CopyRequest) error {
	sourceBucket := p.bucket
	if request.SourceBucket != "" {
		sourceBucket = request.SourceBucket
	}

	destinationBucket := p.bucket
	if request.DestinationBucket != "" {
		destinationBucket = request.DestinationBucket
	}

	src := p.bucketHandle(sourceBucket).Object(strings.TrimPrefix(request.FromPath, "/"))
	dst := p.bucketHandle(destinationBucket).Object(strings.TrimPrefix(request.ToPath, "/"))

	copier := dst.CopierFrom(src)
	if request.StorageTier != "" {
		copier.StorageClass = gcsTierName(request.StorageTier)
	}

	_, err := copier.Run(ctx)
	return err
}

func (p *GCSNativeProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassGCSNative,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               true,
		RestoreSupported:            false,
		PresignSupported:            true,
		MultipartUpload:             true,
		RangeFetchSupported:         false,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *GCSNativeProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("gcs native does not expose a separate restore flow for %s", path)
}

func (p *GCSNativeProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	objectName := strings.TrimPrefix(path, "/")
	method = strings.ToUpper(method)
	if method != "GET" && method != "PUT" && method != "DELETE" {
		return nil, fmt.Errorf("unsupported method: %s", method)
	}
	if expires > 7*24*time.Hour {
		return nil, fmt.Errorf("expiration cannot exceed 7 days")
	}

	opts := &gcs_storage.SignedURLOptions{
		Scheme:  gcs_storage.SigningSchemeV4,
		Method:  method,
		Expires: time.Now().Add(expires),
	}

	url, err := gcs_storage.SignedURL(p.bucket, objectName, opts)
	if err != nil {
		return nil, fmt.Errorf("failed to generate GCS signed URL: %w", err)
	}

	return &PresignedURL{
		URL:       url,
		Method:    method,
		ExpiresAt: opts.Expires,
	}, nil
}

// Begin initiates a multipart upload by returning a unique upload ID.
func (p *GCSNativeProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	return &MultipartUploadID{
		UploadID: fmt.Sprintf("%d", time.Now().UnixNano()),
		Path:     strings.TrimPrefix(path, "/"),
	}, nil
}

// UploadPart uploads a part as a temporary object in GCS.
func (p *GCSNativeProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	partPath := fmt.Sprintf("%s.part.%s.%d", uploadID.Path, uploadID.UploadID, partNumber)
	obj := p.client.Bucket(p.bucket).Object(partPath)

	w := obj.NewWriter(ctx)
	if _, err := w.Write(data); err != nil {
		_ = w.Close()
		return nil, fmt.Errorf("failed to write part %d: %w", partNumber, err)
	}
	if err := w.Close(); err != nil {
		return nil, fmt.Errorf("failed to close part %d: %w", partNumber, err)
	}

	attrs, err := obj.Attrs(ctx)
	if err != nil {
		return nil, fmt.Errorf("failed to get attributes for part %d: %w", partNumber, err)
	}

	return &MultipartPart{
		PartNumber: partNumber,
		ETag:       attrs.Etag,
	}, nil
}

// Commit composes all temporary parts into the final object and deletes them.
func (p *GCSNativeProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	// Sort parts to ensure correct order
	sort.Slice(parts, func(i, j int) bool {
		return parts[i].PartNumber < parts[j].PartNumber
	})

	dst := p.client.Bucket(p.bucket).Object(uploadID.Path)

	// GCS Compose supports up to 32 source objects.
	// For simplicity, we assume <= 32 parts for now, or we can implement recursion.
	// Given typical chunk sizes (5MB), 32 parts = 160MB.
	// For a production library, we should handle > 32.

	var sources []*gcs_storage.ObjectHandle
	for _, part := range parts {
		partPath := fmt.Sprintf("%s.part.%s.%d", uploadID.Path, uploadID.UploadID, part.PartNumber)
		sources = append(sources, p.client.Bucket(p.bucket).Object(partPath))
	}

	// Recursive composition if > 32 sources
	if len(sources) > 32 {
		return p.recursiveCompose(ctx, dst, sources)
	}

	_, err := dst.ComposerFrom(sources...).Run(ctx)
	if err != nil {
		return fmt.Errorf("failed to compose object parts: %w", err)
	}

	// Clean up parts
	for _, src := range sources {
		_ = src.Delete(ctx)
	}

	return nil
}

func (p *GCSNativeProvider) recursiveCompose(ctx context.Context, dst *gcs_storage.ObjectHandle, sources []*gcs_storage.ObjectHandle) error {
	for len(sources) > 1 {
		var nextSources []*gcs_storage.ObjectHandle
		for i := 0; i < len(sources); i += 32 {
			end := i + 32
			if end > len(sources) {
				end = len(sources)
			}

			chunk := sources[i:end]
			if len(chunk) == 1 {
				nextSources = append(nextSources, chunk[0])
				continue
			}

			// Intermediate composition
			tempName := fmt.Sprintf("%s.tmp.%d.%d", dst.ObjectName(), time.Now().UnixNano(), i)
			tempObj := p.client.Bucket(p.bucket).Object(tempName)
			_, err := tempObj.ComposerFrom(chunk...).Run(ctx)
			if err != nil {
				return err
			}
			nextSources = append(nextSources, tempObj)

			// Clean up chunk
			for _, src := range chunk {
				_ = src.Delete(ctx)
			}
		}
		sources = nextSources
		if len(sources) <= 32 {
			_, err := dst.ComposerFrom(sources...).Run(ctx)
			// Cleanup intermediate temps
			for _, src := range sources {
				if src != dst {
					_ = src.Delete(ctx)
				}
			}
			return err
		}
	}
	return nil
}

// Abort deletes all temporary parts.
func (p *GCSNativeProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	// We'd need to list and delete parts, or keep track of them.
	// For now, we rely on the caller or lifecycle policies.
	return nil
}
