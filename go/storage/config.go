package storage

import "fmt"

// Provider type enum
type Provider string

const (
	ProviderR2                Provider = "r2"
	ProviderGCS               Provider = "gcs"
	ProviderS3                Provider = "s3"
	ProviderAzure             Provider = "azure"
	ProviderDigitalOceanSpaces Provider = "digitalocean_spaces"
	ProviderWasabi            Provider = "wasabi"
	ProviderMinio             Provider = "minio"
	ProviderBackblazeB2       Provider = "backblaze_b2"
	ProviderLocal             Provider = "local"
	ProviderGoogleDrive       Provider = "google_drive"
	ProviderDropbox           Provider = "dropbox"
	ProviderOneDrive          Provider = "onedrive"
)

// Config holds client configuration
type Config struct {
	Provider    Provider               `json:"provider"`
	Bucket      string                 `json:"bucket"`
	Credentials map[string]interface{} `json:"credentials,omitempty"`
	Region      string                 `json:"region,omitempty"`
	Endpoint    string                 `json:"endpoint,omitempty"`
	GCSNative   bool                   `json:"gcs_native,omitempty"`
}

// NewConfig creates a new configuration
func NewConfig(provider Provider, bucket string) *Config {
	return &Config{
		Provider:    provider,
		Bucket:      bucket,
		Credentials: make(map[string]interface{}),
	}
}

// WithCredentials sets credentials
func (c *Config) WithCredentials(creds map[string]interface{}) *Config {
	c.Credentials = creds
	return c
}

// WithRegion sets region
func (c *Config) WithRegion(region string) *Config {
	c.Region = region
	return c
}

// WithEndpoint sets custom endpoint
func (c *Config) WithEndpoint(endpoint string) *Config {
	c.Endpoint = endpoint
	return c
}

func (c *Config) WithGCSNative(useNative bool) *Config {
	c.GCSNative = useNative
	return c
}

// Validate checks if configuration is valid
func (c *Config) Validate() error {
	if c.Bucket == "" {
		return fmt.Errorf("bucket name is required")
	}
	return nil
}
