package storage

import (
	"context"

	"github.com/Resplix/storefront/go/storage/provider"
)

type StorageTier = provider.StorageTier

const (
	StorageTierHot     = provider.StorageTierHot
	StorageTierWarm    = provider.StorageTierWarm
	StorageTierCold    = provider.StorageTierCold
	StorageTierArchive = provider.StorageTierArchive
)

type ObjectInfo = provider.ObjectInfo
type ObjectMetadata = provider.ObjectMetadata
type CopyRequest = provider.CopyRequest
type RestoreState = provider.RestoreState
type RestoreStatus = provider.RestoreStatus
type ProviderCapabilities = provider.ProviderCapabilities

// TierRouting maps logical tiers to managed tier buckets.
type TierRouting struct {
	WarmBucket    string `json:"warm_bucket,omitempty"`
	ColdBucket    string `json:"cold_bucket,omitempty"`
	ArchiveBucket string `json:"archive_bucket,omitempty"`
}

func (t TierRouting) BucketFor(tier StorageTier) string {
	switch tier {
	case StorageTierWarm:
		return t.WarmBucket
	case StorageTierCold:
		return t.ColdBucket
	case StorageTierArchive:
		return t.ArchiveBucket
	default:
		return ""
	}
}

// TransitionRequest describes a tier transition request.
type TransitionRequest struct {
	Path   string      `json:"path"`
	ToTier StorageTier `json:"to_tier"`
}

// RestoreRequest describes a restore request.
type RestoreRequest struct {
	Path     string      `json:"path"`
	FromTier StorageTier `json:"from_tier"`
}

// LifecycleService provides the boring lifecycle utility surface.
type LifecycleService struct {
	client  *Client
	routing TierRouting
}

func NewLifecycleService(client *Client, routing TierRouting) *LifecycleService {
	return &LifecycleService{
		client:  client,
		routing: routing,
	}
}

func (l *LifecycleService) Routing() TierRouting {
	return l.routing
}

func (l *LifecycleService) ListObjects(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	return l.client.List(ctx, prefix)
}

func (l *LifecycleService) InspectObject(ctx context.Context, path string) (*ObjectMetadata, error) {
	return l.client.Stat(ctx, path)
}

func (l *LifecycleService) DeleteObject(ctx context.Context, path string) error {
	return l.client.Delete(ctx, path)
}

func (l *LifecycleService) TransitionObject(ctx context.Context, request TransitionRequest) error {
	caps, err := l.client.Capabilities(ctx)
	if err != nil {
		return err
	}
	if !caps.SupportsLifecycleUtility() {
		return NewError(ErrorTypeProvider, "provider does not expose enough lifecycle capabilities")
	}

	if destinationBucket := l.routing.BucketFor(request.ToTier); destinationBucket != "" {
		if !caps.CopySupported {
			return NewError(ErrorTypeProvider, "provider cannot copy objects into a tier bucket")
		}

		if err := l.client.Copy(ctx, provider.CopyRequest{
			FromPath:          request.Path,
			ToPath:            request.Path,
			DestinationBucket: destinationBucket,
		}); err != nil {
			return err
		}
		return l.client.Delete(ctx, request.Path)
	}

	if caps.NativeTiering && caps.CopySupported {
		return l.client.Copy(ctx, provider.CopyRequest{
			FromPath:    request.Path,
			ToPath:      request.Path,
			StorageTier: request.ToTier,
		})
	}

	return NewError(ErrorTypeProvider, "no tier bucket configured and provider does not support native tiering")
}

func (l *LifecycleService) RestoreObject(ctx context.Context, request RestoreRequest) (*RestoreStatus, error) {
	caps, err := l.client.Capabilities(ctx)
	if err != nil {
		return nil, err
	}
	if caps.RestoreSupported {
		return l.client.Restore(ctx, request.Path)
	}
	if !caps.CopySupported {
		return nil, NewError(ErrorTypeProvider, "provider cannot restore natively or via copy-back workflow")
	}

	sourceBucket := l.routing.BucketFor(request.FromTier)
	if sourceBucket == "" {
		return nil, NewError(ErrorTypeProvider, "restore requires a configured source tier bucket")
	}

	if err := l.client.Copy(ctx, provider.CopyRequest{
		FromPath:     request.Path,
		ToPath:       request.Path,
		SourceBucket: sourceBucket,
		StorageTier:  StorageTierHot,
	}); err != nil {
		return nil, err
	}

	return &RestoreStatus{
		State:   provider.RestoreStateReady,
		Message: "object copied back to the hot bucket",
	}, nil
}
