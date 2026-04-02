package provider

import (
	"context"
	"errors"
	"fmt"
	"io"
	"mime"
	"path/filepath"
	"strings"
	"time"

	gcs_storage "cloud.google.com/go/storage"
	"google.golang.org/api/option"
)

// GCSProvider implements Google Cloud Storage
type GCSProvider struct {
	client      *gcs_storage.Client
	bucketName  string
	bucket      *gcs_storage.BucketHandle
	projectID   string
	chunkSizeMB int
}

// GCSConfig holds configuration for GCS provider
type GCSConfig struct {
	BucketName    string
	ProjectID     string
	CredentialsJSON []byte // Optional: use service account JSON
	CredentialsFile string // Optional: path to service account JSON file
	ChunkSizeMB   int      // Optional: default 5MB
}

// NewGCSProvider creates a new GCS provider
func NewGCSProvider(ctx context.Context, cfg GCSConfig) (*GCSProvider, error) {
	var clientOpts []option.ClientOption
	
	// Set up authentication
	if cfg.CredentialsJSON != nil {
		clientOpts = append(clientOpts, option.WithCredentialsJSON(cfg.CredentialsJSON))
	} else if cfg.CredentialsFile != "" {
		clientOpts = append(clientOpts, option.WithCredentialsFile(cfg.CredentialsFile))
	}
	
	// Create GCS client
	client, err := gcs_storage.NewClient(ctx, clientOpts...)
	if err != nil {
		return nil, fmt.Errorf("failed to create GCS client: %w", err)
	}
	
	// Set chunk size (default 5MB)
	chunkSizeMB := cfg.ChunkSizeMB
	if chunkSizeMB <= 0 {
		chunkSizeMB = 5
	}
	
	// Get bucket handle
	bucket := client.Bucket(cfg.BucketName)
	
	// Verify bucket exists
	if _, err := bucket.Attrs(ctx); err != nil {
		return nil, fmt.Errorf("bucket %s does not exist or is inaccessible: %w", cfg.BucketName, err)
	}
	
	return &GCSProvider{
		client:      client,
		bucketName:  cfg.BucketName,
		bucket:      bucket,
		projectID:   cfg.ProjectID,
		chunkSizeMB: chunkSizeMB,
	}, nil
}

// Upload stores data in GCS
func (p *GCSProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	// Clean path
	objectName := strings.TrimPrefix(path, "/")
	
	// Create object handle
	obj := p.bucket.Object(objectName)
	
	// Create writer
	writer := obj.NewWriter(ctx)
	writer.ChunkSize = p.chunkSizeMB * 1024 * 1024
	
	// Auto-detect content type from file extension
	ext := filepath.Ext(objectName)
	if contentType := mime.TypeByExtension(ext); contentType != "" {
		writer.ContentType = contentType
	} else {
		writer.ContentType = "application/octet-stream"
	}
	
	// Set cache control for static assets
	if ext == ".css" || ext == ".js" || ext == ".jpg" || ext == ".png" || ext == ".webp" {
		writer.CacheControl = "public, max-age=31536000"
	}
	
	// Copy data to GCS
	if _, err := io.Copy(writer, data); err != nil {
		writer.Close()
		return "", fmt.Errorf("failed to write to GCS: %w", err)
	}
	
	// Close writer to finalize upload
	if err := writer.Close(); err != nil {
		return "", fmt.Errorf("failed to close GCS writer: %w", err)
	}
	
	// Return GCS URI
	return fmt.Sprintf("gs://%s/%s", p.bucketName, objectName), nil
}

// UploadFile uploads a file with custom metadata and ACL
func (p *GCSProvider) UploadFile(ctx context.Context, path string, data io.Reader, metadata map[string]string, public bool) (string, error) {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	writer := obj.NewWriter(ctx)
	writer.ChunkSize = p.chunkSizeMB * 1024 * 1024
	writer.Metadata = metadata
	
	ext := filepath.Ext(objectName)
	if contentType := mime.TypeByExtension(ext); contentType != "" {
		writer.ContentType = contentType
	}
	
	if _, err := io.Copy(writer, data); err != nil {
		writer.Close()
		return "", fmt.Errorf("failed to upload with metadata: %w", err)
	}
	
	if err := writer.Close(); err != nil {
		return "", fmt.Errorf("failed to close writer: %w", err)
	}
	
	// Make object public if requested
	if public {
		if err := obj.ACL().Set(ctx, gcs_storage.AllUsers, gcs_storage.RoleReader); err != nil {
			return "", fmt.Errorf("failed to set public ACL: %w", err)
		}
	}
	
	return fmt.Sprintf("gs://%s/%s", p.bucketName, objectName), nil
}

// Download retrieves data from GCS
func (p *GCSProvider) Download(ctx context.Context, path string) ([]byte, error) {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	reader, err := obj.NewReader(ctx)
	if err != nil {
		return nil, fmt.Errorf("failed to create GCS reader: %w", err)
	}
	defer reader.Close()
	
	// For large files, consider using io.Copy with a buffer
	// But for API compatibility, we'll read all at once
	data, err := io.ReadAll(reader)
	if err != nil {
		return nil, fmt.Errorf("failed to read object data: %w", err)
	}
	
	return data, nil
}

// DownloadStream streams data from GCS to a writer (for large files)
func (p *GCSProvider) DownloadStream(ctx context.Context, path string, writer io.Writer) error {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	reader, err := obj.NewReader(ctx)
	if err != nil {
		return fmt.Errorf("failed to create GCS reader: %w", err)
	}
	defer reader.Close()
	
	if _, err := io.Copy(writer, reader); err != nil {
		return fmt.Errorf("failed to stream data: %w", err)
	}
	
	return nil
}

// Delete removes data from GCS
func (p *GCSProvider) Delete(ctx context.Context, path string) error {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	if err := obj.Delete(ctx); err != nil {
		// Check if object doesn't exist
		if errors.Is(err, gcs_storage.ErrObjectNotExist) {
			return nil // Already deleted, return success
		}
		return fmt.Errorf("failed to delete object: %w", err)
	}
	
	return nil
}

// DeletePrefix deletes all objects with a given prefix
func (p *GCSProvider) DeletePrefix(ctx context.Context, prefix string) error {
	prefix = strings.TrimPrefix(prefix, "/")
	query := &gcs_storage.Query{Prefix: prefix}
	
	iter := p.bucket.Objects(ctx, query)
	
	var errs []error
	for {
		objAttrs, err := iter.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return fmt.Errorf("failed to list objects: %w", err)
		}
		
		if err := p.bucket.Object(objAttrs.Name).Delete(ctx); err != nil {
			errs = append(errs, fmt.Errorf("failed to delete %s: %w", objAttrs.Name, err))
		}
	}
	
	if len(errs) > 0 {
		return fmt.Errorf("encountered %d errors during deletion: %v", len(errs), errs[0])
	}
	
	return nil
}

// Exists checks if object exists in GCS
func (p *GCSProvider) Exists(ctx context.Context, path string) (bool, error) {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	_, err := obj.Attrs(ctx)
	if err != nil {
		if errors.Is(err, gcs_storage.ErrObjectNotExist) {
			return false, nil
		}
		return false, fmt.Errorf("failed to check object existence: %w", err)
	}
	
	return true, nil
}

// PresignURL generates a presigned URL for GCS
func (p *GCSProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*gcs_storage.PresignedURL, error) {
	objectName := strings.TrimPrefix(path, "/")
	
	// Validate method
	method = strings.ToUpper(method)
	if method != "GET" && method != "PUT" && method != "DELETE" {
		return nil, fmt.Errorf("unsupported method: %s, only GET, PUT, DELETE allowed", method)
	}
	
	// Set expiration (max 7 days for GCS signed URLs)
	if expires > 7*24*time.Hour {
		return nil, fmt.Errorf("expiration cannot exceed 7 days")
	}
	
	// Create signed URL options
	opts := &gcs_storage.SignedURLOptions{
		Scheme:  gcs_storage.SigningSchemeV4,
		Method:  method,
		Expires: time.Now().Add(expires),
	}
	
	// Add content type for PUT requests
	if method == "PUT" {
		opts.Headers = []string{"Content-Type: application/octet-stream"}
	}
	
	// Generate signed URL
	url, err := p.bucket.SignedURL(objectName, opts)
	if err != nil {
		return nil, fmt.Errorf("failed to generate signed URL: %w", err)
	}
	
	return &gcs_storage.PresignedURL{
		URL:       url,
		ExpiresAt: opts.Expires,
		Method:    method,
	}, nil
}

// GetMetadata retrieves object metadata
func (p *GCSProvider) GetMetadata(ctx context.Context, path string) (map[string]string, error) {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	attrs, err := obj.Attrs(ctx)
	if err != nil {
		return nil, fmt.Errorf("failed to get object attributes: %w", err)
	}
	
	metadata := make(map[string]string)
	for k, v := range attrs.Metadata {
		metadata[k] = v
	}
	
	// Add standard metadata
	metadata["content-type"] = attrs.ContentType
	metadata["content-length"] = fmt.Sprintf("%d", attrs.Size)
	metadata["updated"] = attrs.Updated.Format(time.RFC3339)
	metadata["created"] = attrs.Created.Format(time.RFC3339)
	metadata["etag"] = attrs.Etag
	metadata["generation"] = fmt.Sprintf("%d", attrs.Generation)
	
	if attrs.CacheControl != "" {
		metadata["cache-control"] = attrs.CacheControl
	}
	
	return metadata, nil
}

// ListObjects lists objects in bucket with optional prefix
func (p *GCSProvider) ListObjects(ctx context.Context, prefix string) ([]string, error) {
	prefix = strings.TrimPrefix(prefix, "/")
	query := &gcs_storage.Query{
		Prefix: prefix,
		// Add Versioning: false if you don't want to see generations
	}
	
	var objects []string
	iter := p.bucket.Objects(ctx, query)
	
	for {
		obj, err := iter.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return nil, fmt.Errorf("failed to list objects: %w", err)
		}
		objects = append(objects, obj.Name)
	}
	
	return objects, nil
}

// CopyObject copies an object within the same bucket or across buckets
func (p *GCSProvider) CopyObject(ctx context.Context, srcPath, dstPath string, dstBucket ...string) error {
	srcPath = strings.TrimPrefix(srcPath, "/")
	dstPath = strings.TrimPrefix(dstPath, "/")
	
	src := p.bucket.Object(srcPath)
	
	var dstBucketName string
	if len(dstBucket) > 0 && dstBucket[0] != "" {
		dstBucketName = dstBucket[0]
	} else {
		dstBucketName = p.bucketName
	}
	
	// If copying to different bucket, get the appropriate client
	var dstObj *gcs_storage.ObjectHandle
	if dstBucketName == p.bucketName {
		dstObj = p.bucket.Object(dstPath)
	} else {
		// Need to get the other bucket
		dstBucket := p.client.Bucket(dstBucketName)
		dstObj = dstBucket.Object(dstPath)
	}
	
	// Copy the object
	if _, err := dstObj.CopierFrom(src).Run(ctx); err != nil {
		return fmt.Errorf("failed to copy object: %w", err)
	}
	
	return nil
}

// SetObjectACL sets ACL for an object
func (p *GCSProvider) SetObjectACL(ctx context.Context, path string, public bool) error {
	objectName := strings.TrimPrefix(path, "/")
	obj := p.bucket.Object(objectName)
	
	if public {
		if err := obj.ACL().Set(ctx, gcs_storage.AllUsers, gcs_storage.RoleReader); err != nil {
			return fmt.Errorf("failed to make object public: %w", err)
		}
	} else {
		if err := obj.ACL().Delete(ctx, gcs_storage.AllUsers); err != nil {
			return fmt.Errorf("failed to make object private: %w", err)
		}
	}
	
	return nil
}

// Close closes the GCS client connection
func (p *GCSProvider) Close() error {
	if p.client != nil {
		return p.client.Close()
	}
	return nil
}