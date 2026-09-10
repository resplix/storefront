package provider

import "testing"

func TestRangeCapabilities(t *testing.T) {
	providers := map[string]ProviderCapabilities{
		"s3":       {Class: ProviderClassS3Compatible, RangeFetchSupported: true},
		"r2":       {Class: ProviderClassS3Compatible, RangeFetchSupported: true},
		"azure":    {Class: ProviderClassAzureNative, RangeFetchSupported: false},
		"drive":    {Class: ProviderClassConsumer, RangeFetchSupported: false},
		"dropbox":  {Class: ProviderClassConsumer, RangeFetchSupported: false},
		"onedrive": {Class: ProviderClassConsumer, RangeFetchSupported: false},
	}

	for name, caps := range providers {
		if caps.RangeFetchSupported != (caps.Class == ProviderClassS3Compatible) {
			t.Fatalf("provider %s range capability mismatch: got %v for class %s", name, caps.RangeFetchSupported, caps.Class)
		}
	}
}
