package provider

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"time"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/credentials"
	"github.com/aws/aws-sdk-go-v2/service/s3"
	"github.com/aws/aws-sdk-go-v2/service/s3/types"
	"github.com/Mwangi-Derrick/storefront/go/storage"
)

// R2Provider implements Cloudflare R2 storage using AWS SDK v2
type R2Provider struct {
	client   *s3.Client
	bucket   string
	endpoint string
	accountID string
}

// R2Config holds configuration for R2 provider
type R2Config struct {
	Bucket    string
	Endpoint  string
	AccountID string
	AccessKey string
	SecretKey string
}

// NewR2Provider creates a new R2 provider with credentials
func NewR2Provider(cfg R2Config) (*R2Provider, error) {
	// Construct R2 endpoint
	endpoint := fmt.Sprintf("https://%s.r2.cloudflarestorage.com", cfg.AccountID)
	if cfg.Endpoint != "" {
		endpoint = cfg.Endpoint
	}

	// Create AWS config for R2
	awsCfg, err := config.LoadDefaultConfig(context.Background(),
		config.WithCredentialsProvider(credentials.NewStaticCredentialsProvider(
			cfg.AccessKey,
			cfg.SecretKey,
			"",
		)),
		config.WithRegion("auto"),
	)
	if err != nil {
		return nil, fmt.Errorf("failed to load AWS config: %w", err)
	}

	// Create S3 client with custom endpoint
	client := s3.NewFromConfig(awsCfg, func(o *s3.Options) {
		o.BaseEndpoint = aws.String(endpoint)
		o.UsePathStyle = true // Required for R2
	})

	return &R2Provider{
		client:    client,
		bucket:    cfg.Bucket,
		endpoint:  endpoint,
		accountID: cfg.AccountID,
	}, nil
}

// Upload stores data in R2
func (p *R2Provider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	// Read data to determine size and for retries
	body, err := io.ReadAll(data)
	if err != nil {
		return "", fmt.Errorf("failed to read data: %w", err)
	}

	// Prepare upload input
	input := &s3.PutObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
		Body:   bytes.NewReader(body),
	}

	// Upload to R2
	_, err = p.client.PutObject(ctx, input)
	if err != nil {
		return "", fmt.Errorf("failed to upload to R2: %w", err)
	}

	// Return R2 URI
	return fmt.Sprintf("r2://%s/%s", p.bucket, path), nil
}

// Download retrieves data from R2
func (p *R2Provider) Download(ctx context.Context, path string) ([]byte, error) {
	input := &s3.GetObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	}

	result, err := p.client.GetObject(ctx, input)
	if err != nil {
		return nil, fmt.Errorf("failed to download from R2: %w", err)
	}
	defer result.Body.Close()

	// Read entire object
	data, err := io.ReadAll(result.Body)
	if err != nil {
		return nil, fmt.Errorf("failed to read object body: %w", err)
	}

	return data, nil
}

// Delete removes data from R2
func (p *R2Provider) Delete(ctx context.Context, path string) error {
	input := &s3.DeleteObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	}

	_, err := p.client.DeleteObject(ctx, input)
	if err != nil {
		return fmt.Errorf("failed to delete from R2: %w", err)
	}

	return nil
}

// Exists checks if object exists in R2
func (p *R2Provider) Exists(ctx context.Context, path string) (bool, error) {
	input := &s3.HeadObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	}

	_, err := p.client.HeadObject(ctx, input)
	if err != nil {
		// Check if error is due to object not found
		var notFound *types.NotFound
		if ok := isNotFoundError(err, &notFound); ok {
			return false, nil
		}
		return false, fmt.Errorf("failed to check existence: %w", err)
	}

	return true, nil
}

// PresignURL generates a presigned URL for R2
func (p *R2Provider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*storage.PresignedURL, error) {
	// Create presign client
	presignClient := s3.NewPresignClient(p.client)

	var input interface{}
	var presignFunc func(context.Context, interface{}, ...func(*s3.PresignOptions)) (*s3.PresignHTTPRequest, error)

	switch method {
	case "GET":
		input = &s3.GetObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}
		presignFunc = func(ctx context.Context, params interface{}, optFns ...func(*s3.PresignOptions)) (*s3.PresignHTTPRequest, error) {
			return presignClient.PresignGetObject(ctx, params.(*s3.GetObjectInput), optFns...)
		}
	case "PUT":
		input = &s3.PutObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}
		presignFunc = func(ctx context.Context, params interface{}, optFns ...func(*s3.PresignOptions)) (*s3.PresignHTTPRequest, error) {
			return presignClient.PresignPutObject(ctx, params.(*s3.PutObjectInput), optFns...)
		}
	case "DELETE":
		input = &s3.DeleteObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}
		presignFunc = func(ctx context.Context, params interface{}, optFns ...func(*s3.PresignOptions)) (*s3.PresignHTTPRequest, error) {
			return presignClient.PresignDeleteObject(ctx, params.(*s3.DeleteObjectInput), optFns...)
		}
	default:
		return nil, fmt.Errorf("unsupported method: %s", method)
	}

	// Generate presigned request
	req, err := presignFunc(ctx, input, func(opts *s3.PresignOptions) {
		opts.Expires = expires
	})
	if err != nil {
		return nil, fmt.Errorf("failed to generate presigned URL: %w", err)
	}

	return &storage.PresignedURL{
		URL:       req.URL,
		ExpiresAt: time.Now().Add(expires),
		Method:    method,
	}, nil
}

// ListObjects lists objects in R2 bucket with optional prefix
func (p *R2Provider) ListObjects(ctx context.Context, prefix string) ([]string, error) {
	input := &s3.ListObjectsV2Input{
		Bucket: aws.String(p.bucket),
		Prefix: aws.String(prefix),
	}

	var objects []string
	paginator := s3.NewListObjectsV2Paginator(p.client, input)

	for paginator.HasMorePages() {
		page, err := paginator.NextPage(ctx)
		if err != nil {
			return nil, fmt.Errorf("failed to list objects: %w", err)
		}

		for _, obj := range page.Contents {
			objects = append(objects, *obj.Key)
		}
	}

	return objects, nil
}

// GetMetadata retrieves object metadata from R2
func (p *R2Provider) GetMetadata(ctx context.Context, path string) (map[string]string, error) {
	input := &s3.HeadObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	}

	result, err := p.client.HeadObject(ctx, input)
	if err != nil {
		return nil, fmt.Errorf("failed to get metadata: %w", err)
	}

	metadata := make(map[string]string)
	for k, v := range result.Metadata {
		metadata[k] = v
	}

	// Add standard metadata
	if result.ContentLength != nil {
		metadata["content-length"] = fmt.Sprintf("%d", *result.ContentLength)
	}
	if result.ContentType != nil {
		metadata["content-type"] = *result.ContentType
	}
	if result.LastModified != nil {
		metadata["last-modified"] = result.LastModified.Format(time.RFC3339)
	}

	return metadata, nil
}

// CopyObject copies an object within R2 bucket
func (p *R2Provider) CopyObject(ctx context.Context, sourcePath, destPath string) error {
	source := fmt.Sprintf("%s/%s", p.bucket, sourcePath)
	
	input := &s3.CopyObjectInput{
		Bucket:     aws.String(p.bucket),
		CopySource: aws.String(source),
		Key:        aws.String(destPath),
	}

	_, err := p.client.CopyObject(ctx, input)
	if err != nil {
		return fmt.Errorf("failed to copy object: %w", err)
	}

	return nil
}

// helper function to check for not found errors
func isNotFoundError(err error, target *types.NotFound) bool {
	var noSuchKey *types.NoSuchKey
	if ok := isTypeError(err, &noSuchKey); ok {
		return true
	}
	
	if ok := isTypeError(err, target); ok {
		return true
	}
	
	return false
}

func isTypeError(err error, target interface{}) bool {
	// Type assertion for AWS errors
	if awsErr, ok := err.(interface{ Code() string }); ok {
		switch awsErr.Code() {
		case "NoSuchKey", "NotFound":
			return true
		}
	}
	return false
}