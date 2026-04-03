package provider

import (
	"context"
	"io"
	"time"
)

// PresignedURL represents a provider-agnostic temporary URL
type PresignedURL struct {
	URL       string
	Method    string
	ExpiresAt time.Time
}

// Provider interface for storage implementations
type Provider interface {
	Upload(ctx context.Context, path string, data io.Reader) (string, error)
	Download(ctx context.Context, path string) ([]byte, error)
	Delete(ctx context.Context, path string) error
	Exists(ctx context.Context, path string) (bool, error)
	PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error)
}
