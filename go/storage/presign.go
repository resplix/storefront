package storage

import (
	"context"
	"time"
)

// PresignedURL represents a URL with expiration
type PresignedURL struct {
	URL       string
	ExpiresAt time.Time
}

// IsExpired checks if the URL has expired
func (p *PresignedURL) IsExpired() bool {
	return time.Now().After(p.ExpiresAt)
}

// TTLSeconds returns remaining time until expiration
func (p *PresignedURL) TTLSeconds() int64 {
	ttl := time.Until(p.ExpiresAt).Seconds()
	if ttl < 0 {
		return 0
	}
	return int64(ttl)
}

// PresignProvider defines presigning operations
type PresignProvider interface {
	// PresignURL generates a presigned URL for temporary access
	PresignURL(ctx context.Context, path, method string, expiresIn time.Duration) (*PresignedURL, error)
}
