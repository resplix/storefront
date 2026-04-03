package storage

import (
	"context"
	"io"
	"time"

	"github.com/Mwangi-Derrick/storefront/go/storage/provider"
)

// LifecyclePolicy represents a lifecycle management rule
type LifecyclePolicy struct {
	Prefix     string        // Path prefix to match (e.g., "uploads/2024-*")
	Action     string        // Action: "ARCHIVE", "DELETE", "TIER_CHANGE"
	DaysOld    int           // Age threshold in days
	TargetTier string        // Target storage tier (e.g., "COLD_LINE", "ARCHIVE")
}

// LifecyclePolicies is a slice of lifecycle policies
type LifecyclePolicies []LifecyclePolicy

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
	provider provider.Provider
}

// NewClient creates a new Storefront client
func NewClient(ctx context.Context, config *Config) (*Client, error) {
	if err := config.Validate(); err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "invalid configuration", err)
	}

	var providerInst provider.Provider

	switch config.Provider {
	case ProviderR2:
		p,err := provider.NewR2Provider(provider.R2Config{
			Bucket:   config.Bucket,
			Endpoint: config.Endpoint,
			AccountID: config.Credentials["account_id"].(string),
			AccessKey: config.Credentials["access_key_id"].(string),
			SecretKey: config.Credentials["secret_access_key"].(string),
		})
		if err != nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "r2 provider init failed", err)
		}
		providerInst = p
	case ProviderS3:
		p, err := provider.NewS3Provider(
			provider.S3Config{
				Bucket:      config.Bucket,
				Region:          config.Region,
				Endpoint:        config.Endpoint,
				AccessKey:     config.Credentials["access_key_id"].(string),
				SecretKey: config.Credentials["secret_access_key"].(string),
			})
		if err != nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "s3 provider init failed", err)
		}
		providerInst = p
	case ProviderGCS:
		if config.GCSNative {
			p, err := provider.NewGCSProvider(ctx, provider.GCSConfig{
				BucketName:      config.Bucket,
				ProjectID:       config.Credentials["project_id"].(string),
				CredentialsFile: config.Credentials["credentials_file"].(string),
				ChunkSizeMB:     5,
			})
			if err != nil {
				return nil, NewErrorWithCause(ErrorTypeProvider, "gcs native provider init failed", err)
			}
			providerInst = p
		} else {
			p, err := provider.NewS3Provider(
				provider.S3Config{
					Bucket:      config.Bucket,
					Region:          config.Region,
					Endpoint:        "https://storage.googleapis.com",
					AccessKey:     config.Credentials["access_key_id"].(string),
					SecretKey: config.Credentials["secret_access_key"].(string),
				})
			if err != nil {
				return nil, NewErrorWithCause(ErrorTypeProvider, "s3 provider init failed", err)
			}
			providerInst = p

		}
	case ProviderLocal:
		p := provider.NewLocalProvider("./data")
		if p == nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "local provider init failed", nil)
		}
		providerInst = p
	default:
		return nil, NewError(ErrorTypeConfig, "unsupported provider")
	}

	resolver := NewDefaultResolver()

	return &Client{
		config:   config,
		resolver: resolver,
		provider: providerInst,
	}, nil
}

// NewClientWithResolver creates a new Storefront client with a custom path resolver
func NewClientWithResolver(ctx context.Context, config *Config, resolver PathResolver) (*Client, error) {
	if err := config.Validate(); err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "invalid configuration", err)
	}

	var providerInst provider.Provider

	switch config.Provider {
	case ProviderR2:
		p,err := provider.NewR2Provider(provider.R2Config{
			Bucket:   config.Bucket,
			Endpoint: config.Endpoint,
			AccountID: config.Credentials["account_id"].(string),
			AccessKey: config.Credentials["access_key_id"].(string),
			SecretKey: config.Credentials["secret_access_key"].(string),
		})
		if err != nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "r2 provider init failed", err)
		}
		providerInst = p
	case ProviderS3:
		p, err := provider.NewS3Provider(
			provider.S3Config{
				Bucket:      config.Bucket,
				Region:          config.Region,
				Endpoint:        config.Endpoint,
				AccessKey:     config.Credentials["access_key_id"].(string),
				SecretKey: config.Credentials["secret_access_key"].(string),
			})
		if err != nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "s3 provider init failed", err)
		}
		providerInst = p
	case ProviderGCS:
		if config.GCSNative {
			p, err := provider.NewGCSProvider(ctx, provider.GCSConfig{
				BucketName:      config.Bucket,
				ProjectID:       config.Credentials["project_id"].(string),
				CredentialsFile: config.Credentials["credentials_file"].(string),
				ChunkSizeMB:     5,
			})
			if err != nil {
				return nil, NewErrorWithCause(ErrorTypeProvider, "gcs native provider init failed", err)
			}
			providerInst = p
		} else {
			p, err := provider.NewS3Provider(
				provider.S3Config{
					Bucket:      config.Bucket,
					Region:          config.Region,
					Endpoint:        "https://storage.googleapis.com",
					AccessKey:     config.Credentials["access_key_id"].(string),
					SecretKey: config.Credentials["secret_access_key"].(string),
				})
			if err != nil {
				return nil, NewErrorWithCause(ErrorTypeProvider, "s3 provider init failed", err)
			}
			providerInst = p

		}
	case ProviderLocal:
		p := provider.NewLocalProvider("./data")
		if p == nil {
			return nil, NewErrorWithCause(ErrorTypeProvider, "local provider init failed", nil)
		}
		providerInst = p
	default:
		return nil, NewError(ErrorTypeConfig, "unsupported provider")
	}

	return &Client{
		config:   config,
		resolver: resolver,
		provider: providerInst,
	}, nil
}

// PathFor generates a storage path
func (c *Client) PathFor(userID string, category Category, filename string) (string, error) {
	return c.resolver.Resolve(userID, category, filename)
}

// Upload stores data in the configured provider
func (c *Client) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	if c.provider == nil {
		return "", NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Upload(ctx, path, data)
}

// Download retrieves data from the configured provider
func (c *Client) Download(ctx context.Context, path string) ([]byte, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Download(ctx, path)
}

// Delete removes data from the configured provider
func (c *Client) Delete(ctx context.Context, path string) error {
	if c.provider == nil {
		return NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Delete(ctx, path)
}

// Exists checks if an object exists
func (c *Client) Exists(ctx context.Context, path string) (bool, error) {
	if c.provider == nil {
		return false, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Exists(ctx, path)
}

// PresignUpload generates a presigned URL for uploads
func (c *Client) PresignUpload(ctx context.Context, path string, expires time.Duration) (*PresignedURL, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	purl, err := c.provider.PresignURL(ctx, path, "PUT", expires)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeProvider, "presign upload failed", err)
	}
	return &PresignedURL{URL: purl.URL, ExpiresAt: purl.ExpiresAt}, nil
}

// PresignDownload generates a presigned URL for downloads
func (c *Client) PresignDownload(ctx context.Context, path string, expires time.Duration) (*PresignedURL, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	purl, err := c.provider.PresignURL(ctx, path, "GET", expires)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeProvider, "presign download failed", err)
	}
	return &PresignedURL{URL: purl.URL, ExpiresAt: purl.ExpiresAt}, nil
}

// Config returns the underlying configuration
func (c *Client) Config() *Config {
	return c.config
}

// ApplyPolicies applies lifecycle management policies to the storage provider
func (c *Client) ApplyPolicies(ctx context.Context, policies LifecyclePolicies) error {
	if c.provider == nil {
		return NewError(ErrorTypeProvider, "no provider configured")
	}
	// Note: This is a placeholder. Actual implementation depends on provider capabilities.
	// For S3-compatible providers, this would use bucket lifecycle configurations.
	// For now, return not implemented error.
	return NewError(ErrorTypeProvider, "lifecycle policies not implemented for this provider")
}

// NewWithFallback creates a client with primary and fallback providers
func NewWithFallback(ctx context.Context, primaryConfig, fallbackConfig *Config) (*Client, error) {
	primaryClient, err := NewClient(ctx, primaryConfig)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "primary client creation failed", err)
	}

	fallbackClient, err := NewClient(ctx, fallbackConfig)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "fallback client creation failed", err)
	}

	// For now, return primary client. Full failover logic would require a wrapper provider.
	// TODO: Implement failover provider that tries primary first, then fallback on failure.
	return primaryClient, nil
}
