package storage

import (
	"context"
	"io"
	"time"
)

// StorageProviderInterface defines storage operations
type StorageProviderInterface interface {
	// Upload stores data at the given path
	Upload(ctx context.Context, path string, data io.Reader) (string, error)

	// Download retrieves data from the given path
	Download(ctx context.Context, path string) ([]byte, error)

	// Delete removes data at the given path
	Delete(ctx context.Context, path string) error

	// Exists checks if an object exists
	Exists(ctx context.Context, path string) (bool, error)

	// PresignURL generates a presigned URL (if supported)
	PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error)
}

// Client provides unified storage operations
type Client struct {
	config   *Config
	resolver PathResolver
	// provider will be set based on config.Provider
}

// NewClient creates a new Storefront client
func NewClient(ctx context.Context, config *Config) (*Client, error) {
	if err := config.Validate(); err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "invalid configuration", err)
	}

	resolver := NewDefaultResolver()

	return &Client{
		config:   config,
		resolver: resolver,
	}, nil
}

// PathFor generates a storage path
func (c *Client) PathFor(userID string, category Category, filename string) (string, error) {
	return c.resolver.Resolve(userID, category, filename)
}

// Upload stores data in the configured provider
func (c *Client) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	// TODO: Route to appropriate provider
	return path, nil
}

// Download retrieves data from the configured provider
func (c *Client) Download(ctx context.Context, path string) ([]byte, error) {
	// TODO: Route to appropriate provider
	return nil, nil
}

// Delete removes data from the configured provider
func (c *Client) Delete(ctx context.Context, path string) error {
	// TODO: Route to appropriate provider
	return nil
}

// Exists checks if an object exists
func (c *Client) Exists(ctx context.Context, path string) (bool, error) {
	// TODO: Route to appropriate provider
	return false, nil
}

// PresignUpload generates a presigned URL for uploads
func (c *Client) PresignUpload(ctx context.Context, path string, expires time.Duration) (*PresignedURL, error) {
	// TODO: Route to appropriate provider
	return nil, nil
}

// PresignDownload generates a presigned URL for downloads
func (c *Client) PresignDownload(ctx context.Context, path string, expires time.Duration) (*PresignedURL, error) {
	// TODO: Route to appropriate provider
	return nil, nil
}

// Config returns the underlying configuration
func (c *Client) Config() *Config {
	return c.config
}
