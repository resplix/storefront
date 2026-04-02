package provider

import (
	"context"
	"io"
	"time"

	"github.com/Mwangi-Derrick/storefront/go/storage"
)

// Provider interface for storage implementations
type Provider interface {
	Upload(ctx context.Context, path string, data io.Reader) (string, error)
	Download(ctx context.Context, path string) ([]byte, error)
	Delete(ctx context.Context, path string) error
	Exists(ctx context.Context, path string) (bool, error)
	PresignURL(ctx context.Context, path, method string, expires time.Duration) (*storage.PresignedURL, error)
}
