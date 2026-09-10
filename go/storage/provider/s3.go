package provider

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"strings"
	"time"

	"github.com/aws/aws-sdk-go-v2/aws"
	v4 "github.com/aws/aws-sdk-go-v2/aws/signer/v4"
	"github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/credentials"
	"github.com/aws/aws-sdk-go-v2/service/s3"
	"github.com/aws/aws-sdk-go-v2/service/s3/types"
	smithy "github.com/aws/smithy-go"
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
		loadOptions = append(loadOptions, config.WithCredentialsProvider(
			credentials.NewStaticCredentialsProvider(cfg.AccessKey, cfg.SecretKey, ""),
		))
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
		}
		o.UsePathStyle = cfg.UsePathStyle
	}

	instance.client = s3.NewFromConfig(awsCfg, clientOptions)
	return instance, nil
}

func normalizePath(path string) string {
	return strings.TrimPrefix(path, "/")
}

func optionalString(value *string) string {
	if value == nil {
		return ""
	}
	return *value
}

func optionalTime(value *time.Time) *time.Time {
	if value == nil {
		return nil
	}
	copy := *value
	return &copy
}

func tierToStorageClass(tier StorageTier) types.StorageClass {
	switch tier {
	case StorageTierHot:
		return types.StorageClass("STANDARD")
	case StorageTierWarm:
		return types.StorageClass("STANDARD_IA")
	case StorageTierCold:
		return types.StorageClass("GLACIER_IR")
	case StorageTierArchive:
		return types.StorageClass("DEEP_ARCHIVE")
	default:
		return types.StorageClass("STANDARD")
	}
}

func parseRestoreStatus(value string) *RestoreStatus {
	switch {
	case strings.Contains(value, `ongoing-request="true"`):
		return &RestoreStatus{
			State:   RestoreStatePending,
			Message: "archive restore is in progress",
		}
	case strings.Contains(value, `ongoing-request="false"`):
		return &RestoreStatus{
			State:   RestoreStateReady,
			Message: "archived object already has a restored copy available",
		}
	default:
		return &RestoreStatus{
			State:   RestoreStatePending,
			Message: fmt.Sprintf("restore status reported by provider: %s", value),
		}
	}
}

func isNotFoundError(err error) bool {
	if err == nil {
		return false
	}

	var apiErr smithy.APIError
	if errors.As(err, &apiErr) {
		switch apiErr.ErrorCode() {
		case "NoSuchKey", "NotFound", "404":
			return true
		}
	}

	return strings.Contains(strings.ToLower(err.Error()), "not found") ||
		strings.Contains(err.Error(), "404")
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
func (p *S3Provider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	path = normalizePath(path)
	result, err := p.client.GetObject(ctx, &s3.GetObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to download from s3: %w", err)
	}
	defer result.Body.Close()

	pr, pw := io.Pipe()
	go func() {
		defer pw.Close()
		_, err = io.Copy(pw, result.Body)
		if err != nil {
			pw.CloseWithError(fmt.Errorf("failed to read object body: %w", err))
		}
	}()
	return io.NopCloser(pr), nil
}

func (p *S3Provider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	if start < 0 || end < start {
		return nil, fmt.Errorf("invalid s3 range request: start=%d end=%d", start, end)
	}

	path = normalizePath(path)
	result, err := p.client.GetObject(ctx, &s3.GetObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
		Range:  aws.String(fmt.Sprintf("bytes=%d-%d", start, end)),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to download range from s3: %w", err)
	}

	pr, pw := io.Pipe()
	go func() {
		defer pw.Close()
		defer result.Body.Close()
		_, err = io.Copy(pw, result.Body)
		if err != nil {
			pw.CloseWithError(fmt.Errorf("failed to read ranged object body: %w", err))
		}
	}()
	return io.NopCloser(pr), nil
}

func (p *S3Provider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
	if len(ranges) == 0 {
		return nil, nil
	}

	out := make([]RangeData, 0, len(ranges))
	for _, r := range ranges {
		body, err := p.DownloadRange(ctx, path, r.Start, r.End)
		if err != nil {
			return nil, err
		}
		data, err := io.ReadAll(body)
		if err != nil {
			return nil, fmt.Errorf("failed to read ranged object body: %w", err)
		}
		if err := body.Close(); err != nil {
			return nil, fmt.Errorf("failed to close range reader: %w", err)
		}
		out = append(out, RangeData{Range: r, Data: data})
	}
	return out, nil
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
		if isNotFoundError(err) {
			return false, nil
		}
		return false, fmt.Errorf("failed to check existence on s3: %w", err)
	}
	return true, nil
}

// List returns objects for lifecycle and inventory operations.
func (p *S3Provider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	input := &s3.ListObjectsV2Input{
		Bucket: aws.String(p.bucket),
	}
	if prefix != "" {
		input.Prefix = aws.String(normalizePath(prefix))
	}

	paginator := s3.NewListObjectsV2Paginator(p.client, input)
	objects := make([]ObjectInfo, 0)

	for paginator.HasMorePages() {
		page, err := paginator.NextPage(ctx)
		if err != nil {
			return nil, fmt.Errorf("failed to list objects: %w", err)
		}

		for _, object := range page.Contents {
			objects = append(objects, ObjectInfo{
				Path:         optionalString(object.Key),
				SizeBytes:    uint64(aws.ToInt64(object.Size)),
				LastModified: optionalTime(object.LastModified),
				ETag:         optionalString(object.ETag),
				StorageClass: string(object.StorageClass),
			})
		}
	}

	return objects, nil
}

// Stat returns detailed object metadata.
func (p *S3Provider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	path = normalizePath(path)
	result, err := p.client.HeadObject(ctx, &s3.HeadObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to stat s3 object: %w", err)
	}

	metadata := make(map[string]string, len(result.Metadata))
	for k, v := range result.Metadata {
		metadata[k] = v
	}

	return &ObjectMetadata{
		Path:         path,
		SizeBytes:    uint64(aws.ToInt64(result.ContentLength)),
		LastModified: optionalTime(result.LastModified),
		ETag:         optionalString(result.ETag),
		StorageClass: string(result.StorageClass),
		Metadata:     metadata,
	}, nil
}

// Copy copies an object, optionally across buckets or into another storage tier.
func (p *S3Provider) Copy(ctx context.Context, request CopyRequest) error {
	sourceBucket := p.bucket
	if request.SourceBucket != "" {
		sourceBucket = request.SourceBucket
	}

	destinationBucket := p.bucket
	if request.DestinationBucket != "" {
		destinationBucket = request.DestinationBucket
	}

	input := &s3.CopyObjectInput{
		Bucket:     aws.String(destinationBucket),
		CopySource: aws.String(fmt.Sprintf("%s/%s", sourceBucket, normalizePath(request.FromPath))),
		Key:        aws.String(normalizePath(request.ToPath)),
	}

	if request.StorageTier != "" {
		input.StorageClass = tierToStorageClass(request.StorageTier)
	}

	_, err := p.client.CopyObject(ctx, input)
	if err != nil {
		return fmt.Errorf("failed to copy object in s3: %w", err)
	}

	return nil
}

// Capabilities reports the provider lifecycle surface.
func (p *S3Provider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassS3Compatible,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               true,
		RestoreSupported:            true,
		PresignSupported:            true,
		MultipartUpload:             true,
		RangeFetchSupported:         true,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

// Restore triggers or inspects a native restore flow.
func (p *S3Provider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	path = normalizePath(path)
	head, err := p.client.HeadObject(ctx, &s3.HeadObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to inspect restore status: %w", err)
	}

	if value := optionalString(head.Restore); value != "" {
		return parseRestoreStatus(value), nil
	}

	_, err = p.client.RestoreObject(ctx, &s3.RestoreObjectInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
		RestoreRequest: &types.RestoreRequest{
			Days: aws.Int32(7),
			GlacierJobParameters: &types.GlacierJobParameters{
				Tier: types.TierStandard,
			},
		},
	})
	if err != nil {
		if strings.Contains(err.Error(), "ObjectAlreadyInActiveTierError") {
			return &RestoreStatus{
				State:   RestoreStateReady,
				Message: "object is already available in an active tier",
			}, nil
		}
		return nil, fmt.Errorf("failed to restore object: %w", err)
	}

	return &RestoreStatus{
		State:   RestoreStatePending,
		Message: "archive restore requested from the provider",
	}, nil
}

// PresignURL generates a presigned URL for S3.
func (p *S3Provider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	path = normalizePath(path)
	presignClient := s3.NewPresignClient(p.client)

	var req *v4.PresignedHTTPRequest
	var err error

	switch strings.ToUpper(method) {
	case "GET":
		req, err = presignClient.PresignGetObject(ctx, &s3.GetObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}, func(opts *s3.PresignOptions) {
			opts.Expires = expires
		})
	case "PUT":
		req, err = presignClient.PresignPutObject(ctx, &s3.PutObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}, func(opts *s3.PresignOptions) {
			opts.Expires = expires
		})
	case "DELETE":
		req, err = presignClient.PresignDeleteObject(ctx, &s3.DeleteObjectInput{
			Bucket: aws.String(p.bucket),
			Key:    aws.String(path),
		}, func(opts *s3.PresignOptions) {
			opts.Expires = expires
		})
	default:
		return nil, fmt.Errorf("unsupported method: %s", method)
	}

	if err != nil {
		return nil, fmt.Errorf("failed to generate presigned URL: %w", err)
	}

	return &PresignedURL{
		URL:       req.URL,
		Method:    strings.ToUpper(method),
		ExpiresAt: time.Now().Add(expires),
	}, nil
}

// Begin initiates a multipart upload.
func (p *S3Provider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	path = normalizePath(path)
	out, err := p.client.CreateMultipartUpload(ctx, &s3.CreateMultipartUploadInput{
		Bucket: aws.String(p.bucket),
		Key:    aws.String(path),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to begin multipart upload on s3: %w", err)
	}
	return &MultipartUploadID{
		UploadID: *out.UploadId,
		Path:     path,
	}, nil
}

// UploadPart uploads a single chunk of data as part of a multipart upload.
func (p *S3Provider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	out, err := p.client.UploadPart(ctx, &s3.UploadPartInput{
		Bucket:     aws.String(p.bucket),
		Key:        aws.String(uploadID.Path),
		UploadId:   aws.String(uploadID.UploadID),
		PartNumber: aws.Int32(partNumber),
		Body:       bytes.NewReader(data),
	})
	if err != nil {
		return nil, fmt.Errorf("failed to upload part %d: %w", partNumber, err)
	}

	return &MultipartPart{
		PartNumber: partNumber,
		ETag:       optionalString(out.ETag),
	}, nil
}

// Commit finalizes the multipart upload using all the uploaded parts.
func (p *S3Provider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	completedParts := make([]types.CompletedPart, len(parts))
	for i, part := range parts {
		completedParts[i] = types.CompletedPart{
			PartNumber: aws.Int32(part.PartNumber),
			ETag:       aws.String(part.ETag),
		}
	}

	_, err := p.client.CompleteMultipartUpload(ctx, &s3.CompleteMultipartUploadInput{
		Bucket:   aws.String(p.bucket),
		Key:      aws.String(uploadID.Path),
		UploadId: aws.String(uploadID.UploadID),
		MultipartUpload: &types.CompletedMultipartUpload{
			Parts: completedParts,
		},
	})
	if err != nil {
		return fmt.Errorf("failed to commit multipart upload: %w", err)
	}
	return nil
}

// Abort cancels a multipart upload and frees the associated storage.
func (p *S3Provider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	_, err := p.client.AbortMultipartUpload(ctx, &s3.AbortMultipartUploadInput{
		Bucket:   aws.String(p.bucket),
		Key:      aws.String(uploadID.Path),
		UploadId: aws.String(uploadID.UploadID),
	})
	if err != nil {
		return fmt.Errorf("failed to abort multipart upload: %w", err)
	}
	return nil
}
