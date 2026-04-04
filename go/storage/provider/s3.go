package provider

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"strings"
	"time"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/aws/signer/v4"
	"github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/credentials"
	"github.com/aws/aws-sdk-go-v2/service/s3"
)

// S3Provider implements Amazon S3 storage; endpoint optional for S3-compatible providers.
type S3Provider struct {
	client       *s3.Client
	bucket       string
	region       string
	endpoint     string
	accessKey    string
	secretKey    string
	usePathStyle bool
}

// S3Config holds S3 provider configuration.
type S3Config struct {
	Bucket       string
	Region       string
	Endpoint     string
	AccessKey    string
	SecretKey    string
	UsePathStyle bool
}

// NewS3Provider creates a new S3 provider from config.
func NewS3Provider(cfg S3Config) (*S3Provider, error) {
	if cfg.Bucket == "" {
		return nil, fmt.Errorf("bucket name is required")
	}

	loadOptions := []func(*config.LoadOptions) error{}
	if cfg.Region != "" {
		loadOptions = append(loadOptions, config.WithRegion(cfg.Region))
	}

	if cfg.AccessKey != "" && cfg.SecretKey != "" {
		loadOptions = append(loadOptions, config.WithCredentialsProvider(credentials.NewStaticCredentialsProvider(cfg.AccessKey, cfg.SecretKey, "")))
	}

	awsCfg, err := config.LoadDefaultConfig(context.Background(), loadOptions...)
	if err != nil {
		return nil, fmt.Errorf("failed to load AWS config: %w", err)
	}

	instance := &S3Provider{
		bucket:       cfg.Bucket,
		region:       cfg.Region,
		endpoint:     cfg.Endpoint,
		accessKey:    cfg.AccessKey,
		secretKey:    cfg.SecretKey,
		usePathStyle: cfg.UsePathStyle,
	}

	clientOptions := func(o *s3.Options) {
		if cfg.Endpoint != "" {
			o.BaseEndpoint = aws.String(cfg.Endpoint)
			o.UsePathStyle = cfg.UsePathStyle
		}
	}

	instance.client = s3.NewFromConfig(awsCfg, clientOptions)
	return instance, nil
}

func normalizePath(path string) string {
	return strings.TrimPrefix(path, "/")
}

// Upload stores data in S3.
func (p *S3Provider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	body, err := io.ReadAll(data)
	if err != nil {
		return "", fmt.Errorf("failed to read data: %w", err)
	}

	path = normalizePath(path)
	_, err = p.client.PutObject(ctx, &s3.PutObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
		Body:   bytes.NewReader(body),
	})
	if err != nil {
		return "", fmt.Errorf("failed to upload to s3: %w", err)
	}

	return fmt.Sprintf("s3://%s/%s", p.bucket, path), nil
}

// Download retrieves data from S3.
func (p *S3Provider) Download(ctx context.Context, path string) ([]byte, error) {
	path = normalizePath(path)
	result, err := p.client.GetObject(ctx, &s3.GetObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to download from s3: %w", err)
	}
	defer result.Body.Close()

	data, err := io.ReadAll(result.Body)
	if err != nil {
		return nil, fmt.Errorf("failed to read object body: %w", err)
	}
	return data, nil
}

// Delete removes data from S3.
func (p *S3Provider) Delete(ctx context.Context, path string) error {
	path = normalizePath(path)
	_, err := p.client.DeleteObject(ctx, &s3.DeleteObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return fmt.Errorf("failed to delete from s3: %w", err)
	}
	return nil
}

// Exists checks if object exists in S3.
func (p *S3Provider) Exists(ctx context.Context, path string) (bool, error) {
	path = normalizePath(path)
	_, err := p.client.HeadObject(ctx, &s3.HeadObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		if isNotFoundError(err, nil) {
			return false, nil
		}
		return false, fmt.Errorf("failed to check existence on s3: %w", err)
	}
	return true, nil
}

// PresignURL generates a presigned URL for S3.
func (p *S3Provider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	path = normalizePath(path)
	presignClient := s3.NewPresignClient(p.client)

	var req *v4.PresignedHTTPRequest
	var err error

	switch strings.ToUpper(method) {
	case "GET":
		req, err = presignClient.PresignGetObject(ctx, &s3.GetObjectInput{Bucket: aws.String(p.bucket), Key: aws.String(path)}, func(opts *s3.PresignOptions) { opts.Expires = expires })
	case "PUT":
		req, err = presignClient.PresignPutObject(ctx, &s3.PutObjectInput{Bucket: aws.String(p.bucket), Key: aws.String(path)}, func(opts *s3.PresignOptions) { opts.Expires = expires })
	case "DELETE":
		req, err = presignClient.PresignDeleteObject(ctx, &s3.DeleteObjectInput{Bucket: aws.String(p.bucket), Key: aws.String(path)}, func(opts *s3.PresignOptions) { opts.Expires = expires })
	default:
		return nil, fmt.Errorf("unsupported method: %s", method)
	}

	if err != nil {
		return nil, fmt.Errorf("failed to generate presigned URL: %w", err)
	}

	return &PresignedURL{URL: req.URL, Method: method, ExpiresAt: time.Now().Add(expires)}, nil
}
