package provider

import (
	"context"
	"io"
	"time"
)

// PresignedURL represents a provider-agnostic temporary URL.
type PresignedURL struct {
	URL       string
	Method    string
	ExpiresAt time.Time
}

// ProviderClass groups providers by implementation family.
type ProviderClass string

const (
	ProviderClassS3Compatible ProviderClass = "s3_compatible"
	ProviderClassGCSNative    ProviderClass = "gcs_native"
	ProviderClassAzureNative  ProviderClass = "azure_native"
	ProviderClassConsumer     ProviderClass = "consumer"
	ProviderClassLocal        ProviderClass = "local"
)

// StorageTier represents a lifecycle storage tier.
type StorageTier string

const (
	StorageTierHot     StorageTier = "hot"
	StorageTierWarm    StorageTier = "warm"
	StorageTierCold    StorageTier = "cold"
	StorageTierArchive StorageTier = "archive"
)

// ObjectInfo captures list-friendly object metadata.
type ObjectInfo struct {
	Path         string     `json:"path"`
	SizeBytes    uint64     `json:"size_bytes"`
	LastModified *time.Time `json:"last_modified,omitempty"`
	ETag         string     `json:"etag,omitempty"`
	StorageClass string     `json:"storage_class,omitempty"`
}

// ObjectMetadata captures detailed object metadata.
type ObjectMetadata struct {
	Path         string            `json:"path"`
	SizeBytes    uint64            `json:"size_bytes"`
	LastModified *time.Time        `json:"last_modified,omitempty"`
	ETag         string            `json:"etag,omitempty"`
	StorageClass string            `json:"storage_class,omitempty"`
	Metadata     map[string]string `json:"metadata,omitempty"`
}

// CopyRequest describes a copy operation.
type CopyRequest struct {
	FromPath          string      `json:"from_path"`
	ToPath            string      `json:"to_path"`
	SourceBucket      string      `json:"source_bucket,omitempty"`
	DestinationBucket string      `json:"destination_bucket,omitempty"`
	StorageTier       StorageTier `json:"storage_tier,omitempty"`
}

// RestoreState represents restore status.
type RestoreState string

const (
	RestoreStateReady   RestoreState = "ready"
	RestoreStatePending RestoreState = "pending"
)

// RestoreStatus describes the current restore state.
type RestoreStatus struct {
	State   RestoreState `json:"state"`
	Message string       `json:"message"`
}

// ProviderCapabilities captures the current provider surface.
type ProviderCapabilities struct {
	Class            ProviderClass `json:"class"`
	ListSupported    bool          `json:"list_supported"`
	StatSupported    bool          `json:"stat_supported"`
	CopySupported    bool          `json:"copy_supported"`
	DeleteSupported  bool          `json:"delete_supported"`
	NativeTiering    bool          `json:"native_tiering"`
	RestoreSupported bool          `json:"restore_supported"`
	PresignSupported bool          `json:"presign_supported"`
	MultipartUpload  bool          `json:"multipart_upload"`
}

// SupportsLifecycleUtility reports whether lifecycle transitions can work at all.
func (c ProviderCapabilities) SupportsLifecycleUtility() bool {
	return c.StatSupported && c.DeleteSupported && (c.CopySupported || c.NativeTiering)
}

// Provider interface for storage implementations.
type Provider interface {
	Upload(ctx context.Context, path string, data io.Reader) (string, error)
	Download(ctx context.Context, path string) (io.ReadCloser, error)
	Delete(ctx context.Context, path string) error
	Exists(ctx context.Context, path string) (bool, error)
	List(ctx context.Context, prefix string) ([]ObjectInfo, error)
	Stat(ctx context.Context, path string) (*ObjectMetadata, error)
	Copy(ctx context.Context, request CopyRequest) error
	Capabilities(ctx context.Context) (ProviderCapabilities, error)
	Restore(ctx context.Context, path string) (*RestoreStatus, error)
	PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error)
}

// MultipartUploadID identifies an active multipart upload.
type MultipartUploadID struct {
	UploadID string
	Path     string
}

// MultipartPart identifies an uploaded chunk in a multipart upload.
type MultipartPart struct {
	PartNumber int32
	ETag       string
}

// MultipartSink allows advanced pipelines (like zero-copy fanout broadcast)
// to push raw chunked byte slices bypassing io.Reader overheads.
type MultipartSink interface {
	Begin(ctx context.Context, path string) (*MultipartUploadID, error)
	UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error)
	Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error
	Abort(ctx context.Context, uploadID *MultipartUploadID) error
}
