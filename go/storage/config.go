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

func (c *Config) Validate() error {
	if c.Bucket == "" {
		return fmt.Errorf("bucket name is required")
	}

	requireKeys := func(keys ...string) error {
		for _, key := range keys {
			val, ok := c.Credentials[key]
			if !ok || val == nil {
				return fmt.Errorf("%s provider requires '%s' in credentials", c.Provider, key)
			}
			str, isStr := val.(string)
			if !isStr || str == "" {
				return fmt.Errorf("%s provider requires '%s' in credentials", c.Provider, key)
			}
		}
		return nil
	}

	switch c.Provider {
	case ProviderR2:
		if err := requireKeys("account_id", "access_key", "secret_key"); err != nil {
			return err
		}
	case ProviderS3, ProviderDigitalOceanSpaces, ProviderWasabi, ProviderMinio, ProviderBackblazeB2:
		if err := requireKeys("access_key", "secret_key"); err != nil {
			return err
		}
	case ProviderAzure:
		if err := requireKeys("account_name"); err != nil {
			return err
		}
	case ProviderGCS:
		if c.GCSNative {
			if err := requireKeys("credentials_file"); err != nil {
				return err
			}
		} else {
			if err := requireKeys("access_key", "secret_key"); err != nil {
				return err
			}
		}
	case ProviderGoogleDrive:
		if err := requireKeys("oauth_access_token"); err != nil {
			return err
		}
	case ProviderDropbox:
		if err := requireKeys("token"); err != nil {
			return err
		}
	case ProviderOneDrive:
		if err := requireKeys("access_token"); err != nil {
			return err
		}
	}

	// Additional constraints
	switch c.Provider {
	case ProviderMinio:
		if c.Endpoint == "" {
			return fmt.Errorf("minio provider requires an endpoint")
		}
	case ProviderBackblazeB2:
		s3Endpoint, _ := c.Credentials["s3_endpoint"].(string)
		if c.Endpoint == "" && s3Endpoint == "" {
			return fmt.Errorf("backblaze_b2 provider requires an endpoint or 's3_endpoint' in credentials")
		}
	}

	return nil
}
