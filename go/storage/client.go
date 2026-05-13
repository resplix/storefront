package storage

import (
	"context"
	"io"
	"time"

	"github.com/resplix/storefront/go/storage/provider"
)

// StorageProviderInterface defines storage operations.
type StorageProviderInterface interface {
	Upload(ctx context.Context, path string, data io.Reader) (string, error)
	Download(ctx context.Context, path string) ([]byte, error)
	Delete(ctx context.Context, path string) error
	Exists(ctx context.Context, path string) (bool, error)
	List(ctx context.Context, prefix string) ([]provider.ObjectInfo, error)
	Stat(ctx context.Context, path string) (*provider.ObjectMetadata, error)
	Copy(ctx context.Context, request provider.CopyRequest) error
	Capabilities(ctx context.Context) (provider.ProviderCapabilities, error)
	Restore(ctx context.Context, path string) (*provider.RestoreStatus, error)
	PresignURL(ctx context.Context, path, method string, expires time.Duration) (*provider.PresignedURL, error)
}

// Client provides unified storage operations.
type Client struct {
	config   *Config
	resolver PathResolver
	provider provider.Provider
}

func credentialString(config *Config, key string) string {
	if config == nil || config.Credentials == nil {
		return ""
	}
	value, ok := config.Credentials[key]
	if !ok || value == nil {
		return ""
	}
	str, _ := value.(string)
	return str
}

func credentialBool(config *Config, key string) bool {
	if config == nil || config.Credentials == nil {
		return false
	}
	value, ok := config.Credentials[key]
	if !ok || value == nil {
		return false
	}
	boolean, _ := value.(bool)
	return boolean
}

func buildProvider(ctx context.Context, config *Config) (provider.Provider, error) {
	accessKey := credentialString(config, "access_key")
	secretKey := credentialString(config, "secret_key")

	switch config.Provider {
	case ProviderR2:
		return provider.NewR2Provider(provider.R2Config{
			Bucket:    config.Bucket,
			Endpoint:  config.Endpoint,
			AccountID: credentialString(config, "account_id"),
			AccessKey: accessKey,
			SecretKey: secretKey,
			IsEU:      credentialBool(config, "is_eu"),
			IsFedRAMP: credentialBool(config, "is_fedramp"),
		})
	case ProviderS3:
		return provider.NewS3Provider(provider.S3Config{
			Bucket:       config.Bucket,
			Region:       config.Region,
			Endpoint:     config.Endpoint,
			AccessKey:    accessKey,
			SecretKey:    secretKey,
			UsePathStyle: true,
		})
	case ProviderAzure:
		return provider.NewAzureProvider(provider.AzureConfig{
			Container:        config.Bucket,
			AccountName:      credentialString(config, "account_name"),
			Endpoint:         config.Endpoint,
			ConnectionString: credentialString(config, "connection_string"),
		})
	case ProviderGCS:
		if config.GCSNative {
			return provider.NewGCSNativeProvider(ctx, provider.GCSNativeConfig{
				BucketName:      config.Bucket,
				CredentialsFile: credentialString(config, "credentials_file"),
			})
		}
		return provider.NewGCSProvider(provider.GCSConfig{
			BucketName: config.Bucket,
			AccessKey:  accessKey,
			SecretKey:  secretKey,
			Endpoint:   config.Endpoint,
		})
	case ProviderDigitalOceanSpaces:
		region := config.Region
		if region == "" {
			region = "nyc3"
		}
		return provider.NewSpacesProvider(
			config.Bucket,
			provider.DigitalOceanSpacesConfig{
				Bucket:    config.Bucket,
				Region:    region,
				AccessKey: accessKey,
				SecretKey: secretKey,
				Endpoint:  config.Endpoint,
			},
		)
	case ProviderWasabi:
		region := config.Region
		if region == "" {
			region = "us-east-1"
		}
		return provider.NewWasabiProvider(
			config.Bucket,
			provider.WasabiConfig{
				Bucket:    config.Bucket,
				Region:    region,
				AccessKey: accessKey,
				SecretKey: secretKey,
				Endpoint:  config.Endpoint,
			},
		)
	case ProviderMinio:
		return provider.NewMinioProvider(
			config.Bucket,
			provider.MinioConfig{
				Bucket:    config.Bucket,
				Region:    config.Region,
				AccessKey: accessKey,
				SecretKey: secretKey,
				Endpoint:  config.Endpoint,
			},
		)
	case ProviderBackblazeB2:
		endpoint := config.Endpoint
		if endpoint == "" {
			endpoint = credentialString(config, "s3_endpoint")
		}
		return provider.NewB2Provider(
			config.Bucket,
			provider.B2Config{
				Bucket:    config.Bucket,
				Region:    config.Region,
				AccessKey: accessKey,
				SecretKey: secretKey,
				Endpoint:  endpoint,
			},
		)
	case ProviderLocal:
		basePath := credentialString(config, "base_path")
		if basePath == "" {
			basePath = "./data"
		}
		return provider.NewLocalProvider(basePath, config.Bucket), nil
	case ProviderGoogleDrive:
		return provider.NewDriveProvider(ctx, provider.GoogleDriveConfig{
			AccessToken: credentialString(config, "access_token"),
			RootFolderID: credentialString(config, "root_folder_id"),
		})
	case ProviderDropbox:
		return provider.NewDropboxProvider(credentialString(config, "token")), nil
	case ProviderOneDrive:
		return provider.NewOneDriveProvider(credentialString(config, "access_token"), credentialString(config, "drive_id"))
	default:
		return nil, NewError(ErrorTypeConfig, "unsupported provider")
	}
}

// NewClient creates a new Storefront client.
func NewClient(ctx context.Context, config *Config) (*Client, error) {
	if err := config.Validate(); err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "invalid configuration", err)
	}

	providerInst, err := buildProvider(ctx, config)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeProvider, "provider init failed", err)
	}

	return &Client{
		config:   config,
		resolver: NewDefaultResolver(),
		provider: providerInst,
	}, nil
}

// NewClientWithResolver creates a new Storefront client with a custom path resolver.
func NewClientWithResolver(ctx context.Context, config *Config, resolver PathResolver) (*Client, error) {
	if err := config.Validate(); err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "invalid configuration", err)
	}

	providerInst, err := buildProvider(ctx, config)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeProvider, "provider init failed", err)
	}

	return &Client{
		config:   config,
		resolver: resolver,
		provider: providerInst,
	}, nil
}

// PathFor generates a storage path.
func (c *Client) PathFor(userID string, category Category, filename string) (string, error) {
	return c.resolver.Resolve(userID, category, filename)
}

// Upload stores data in the configured provider.
func (c *Client) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	if c.provider == nil {
		return "", NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Upload(ctx, path, data)
}

// Download retrieves data from the configured provider.
func (c *Client) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Download(ctx, path)
}

// Delete removes data from the configured provider.
func (c *Client) Delete(ctx context.Context, path string) error {
	if c.provider == nil {
		return NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Delete(ctx, path)
}

// Exists checks if an object exists.
func (c *Client) Exists(ctx context.Context, path string) (bool, error) {
	if c.provider == nil {
		return false, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Exists(ctx, path)
}

// List exposes provider inventory for lifecycle work.
func (c *Client) List(ctx context.Context, prefix string) ([]provider.ObjectInfo, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.List(ctx, prefix)
}

// Stat retrieves metadata for a single object.
func (c *Client) Stat(ctx context.Context, path string) (*provider.ObjectMetadata, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Stat(ctx, path)
}

// Copy copies an object, optionally across buckets or into another storage tier.
func (c *Client) Copy(ctx context.Context, request provider.CopyRequest) error {
	if c.provider == nil {
		return NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Copy(ctx, request)
}

// Capabilities reports the active provider capabilities.
func (c *Client) Capabilities(ctx context.Context) (provider.ProviderCapabilities, error) {
	if c.provider == nil {
		return provider.ProviderCapabilities{}, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Capabilities(ctx)
}

// Restore triggers or inspects a provider-native restore flow.
func (c *Client) Restore(ctx context.Context, path string) (*provider.RestoreStatus, error) {
	if c.provider == nil {
		return nil, NewError(ErrorTypeProvider, "no provider configured")
	}
	return c.provider.Restore(ctx, path)
}

// PresignUpload generates a presigned URL for uploads.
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

// PresignDownload generates a presigned URL for downloads.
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

// Config returns the underlying configuration.
func (c *Client) Config() *Config {
	return c.config
}

// NewWithFallback creates a client with primary and fallback providers.
func NewWithFallback(ctx context.Context, primaryConfig, fallbackConfig *Config) (*Client, error) {
	primaryClient, err := NewClient(ctx, primaryConfig)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "primary client creation failed", err)
	}

	_, err = NewClient(ctx, fallbackConfig)
	if err != nil {
		return nil, NewErrorWithCause(ErrorTypeConfig, "fallback client creation failed", err)
	}

	// TODO: Implement failover provider that tries primary first, then fallback on failure.
	return primaryClient, nil
}
