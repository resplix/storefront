package provider

import (
	"context"
	"errors"
	"fmt"
	"io"
	"strings"
	"time"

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

func (p *GCSNativeProvider) Download(ctx context.Context, path string) ([]byte, error) {
	r, err := p.object(path).NewReader(ctx)
	if err != nil {
		return nil, err
	}
	defer r.Close()

	return io.ReadAll(r)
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
		Class:            ProviderClassGCSNative,
		ListSupported:    true,
		StatSupported:    true,
		CopySupported:    true,
		DeleteSupported:  true,
		NativeTiering:    true,
		RestoreSupported: false,
		PresignSupported: true,
		MultipartUpload:  true,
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
