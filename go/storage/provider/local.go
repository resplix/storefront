package provider

import (
	"context"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

// LocalProvider implements local filesystem storage for development.
type LocalProvider struct {
	root string
}

// NewLocalProvider creates a new local provider.
func NewLocalProvider(basePath, bucket string) *LocalProvider {
	return &LocalProvider{
		root: filepath.Join(basePath, bucket),
	}
}

func (p *LocalProvider) resolve(path string) string {
	cleaned := filepath.Clean(strings.TrimPrefix(path, "/"))
	return filepath.Join(p.root, cleaned)
}

func (p *LocalProvider) Upload(ctx context.Context, path string, data io.Reader) (string, error) {
	fullPath := p.resolve(path)
	if err := os.MkdirAll(filepath.Dir(fullPath), 0o755); err != nil {
		return "", err
	}

	file, err := os.Create(fullPath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	if _, err := io.Copy(file, data); err != nil {
		return "", err
	}

	return path, nil
}

func (p *LocalProvider) Download(ctx context.Context, path string) (io.ReadCloser, error) {
	return os.Open(p.resolve(path))
}

func (p *LocalProvider) DownloadRange(ctx context.Context, path string, start, end int64) (io.ReadCloser, error) {
	if start < 0 || end < start {
		return nil, fmt.Errorf("invalid local range request: start=%d end=%d", start, end)
	}

	file, err := os.Open(p.resolve(path))
	if err != nil {
		return nil, err
	}

	length := end - start + 1
	if _, err := file.Seek(start, io.SeekStart); err != nil {
		_ = file.Close()
		return nil, err
	}
	return &sectionReadCloser{Reader: io.NewSectionReader(file, start, length), Closer: file}, nil
}

func (p *LocalProvider) DownloadRanges(ctx context.Context, path string, ranges []RangeSpec) ([]RangeData, error) {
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
			_ = body.Close()
			return nil, fmt.Errorf("failed to read ranged local object body: %w", err)
		}
		if err := body.Close(); err != nil {
			return nil, fmt.Errorf("failed to close range reader: %w", err)
		}
		out = append(out, RangeData{Range: r, Data: data})
	}
	return out, nil
}

type sectionReadCloser struct {
	io.Reader
	io.Closer
}

func (p *LocalProvider) Delete(ctx context.Context, path string) error {
	err := os.Remove(p.resolve(path))
	if os.IsNotExist(err) {
		return nil
	}
	return err
}

func (p *LocalProvider) Exists(ctx context.Context, path string) (bool, error) {
	info, err := os.Stat(p.resolve(path))
	if os.IsNotExist(err) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	return !info.IsDir(), nil
}

func (p *LocalProvider) List(ctx context.Context, prefix string) ([]ObjectInfo, error) {
	var objects []ObjectInfo
	err := filepath.Walk(p.root, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		if info.IsDir() {
			return nil
		}

		relative, err := filepath.Rel(p.root, path)
		if err != nil {
			return err
		}
		relative = filepath.ToSlash(relative)
		if prefix != "" && !strings.HasPrefix(relative, strings.TrimPrefix(prefix, "/")) {
			return nil
		}

		modified := info.ModTime()
		objects = append(objects, ObjectInfo{
			Path:         relative,
			SizeBytes:    uint64(info.Size()),
			LastModified: &modified,
			StorageClass: "local",
		})
		return nil
	})
	if os.IsNotExist(err) {
		return []ObjectInfo{}, nil
	}
	if err != nil {
		return nil, err
	}

	sort.Slice(objects, func(i, j int) bool {
		return objects[i].Path < objects[j].Path
	})
	return objects, nil
}

func (p *LocalProvider) Stat(ctx context.Context, path string) (*ObjectMetadata, error) {
	info, err := os.Stat(p.resolve(path))
	if err != nil {
		return nil, err
	}
	modified := info.ModTime()
	return &ObjectMetadata{
		Path:         strings.TrimPrefix(path, "/"),
		SizeBytes:    uint64(info.Size()),
		LastModified: &modified,
		StorageClass: "local",
		Metadata:     map[string]string{},
	}, nil
}

func (p *LocalProvider) Copy(ctx context.Context, request CopyRequest) error {
	sourceRoot := p.root
	if request.SourceBucket != "" {
		sourceRoot = filepath.Join(filepath.Dir(p.root), request.SourceBucket)
	}

	destinationRoot := p.root
	if request.DestinationBucket != "" {
		destinationRoot = filepath.Join(filepath.Dir(p.root), request.DestinationBucket)
	}

	sourcePath := filepath.Join(sourceRoot, filepath.Clean(strings.TrimPrefix(request.FromPath, "/")))
	destinationPath := filepath.Join(destinationRoot, filepath.Clean(strings.TrimPrefix(request.ToPath, "/")))

	data, err := os.ReadFile(sourcePath)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(destinationPath), 0o755); err != nil {
		return err
	}
	return os.WriteFile(destinationPath, data, 0o644)
}

func (p *LocalProvider) Capabilities(ctx context.Context) (ProviderCapabilities, error) {
	return ProviderCapabilities{
		Class:                       ProviderClassLocal,
		ListSupported:               true,
		StatSupported:               true,
		CopySupported:               true,
		DeleteSupported:             true,
		NativeTiering:               false,
		RestoreSupported:            false,
		PresignSupported:            false,
		MultipartUpload:             true,
		RangeFetchSupported:         true,
		BatchRangeFetchSupported:    false,
		ParallelRangeFetchSupported: false,
		RangeUploadSupported:        false,
	}, nil
}

func (p *LocalProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("local provider does not expose a native restore flow for %s", path)
}

func (p *LocalProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return nil, fmt.Errorf("local provider does not support presigned URLs for %s", path)
}

// Begin initiates a multipart upload by creating a temporary directory for parts.
func (p *LocalProvider) Begin(ctx context.Context, path string) (*MultipartUploadID, error) {
	fullPath := p.resolve(path)
	uploadID := fmt.Sprintf("%d", time.Now().UnixNano())
	tempDir := filepath.Join(filepath.Dir(fullPath), ".tmp_"+uploadID)

	if err := os.MkdirAll(tempDir, 0o755); err != nil {
		return nil, err
	}

	return &MultipartUploadID{
		UploadID: uploadID,
		Path:     path,
	}, nil
}

// UploadPart writes a chunk to a numbered file in the temp directory.
func (p *LocalProvider) UploadPart(ctx context.Context, uploadID *MultipartUploadID, partNumber int32, data []byte) (*MultipartPart, error) {
	fullPath := p.resolve(uploadID.Path)
	tempDir := filepath.Join(filepath.Dir(fullPath), ".tmp_"+uploadID.UploadID)
	partPath := filepath.Join(tempDir, fmt.Sprintf("part_%d", partNumber))

	if err := os.WriteFile(partPath, data, 0o644); err != nil {
		return nil, err
	}

	return &MultipartPart{
		PartNumber: partNumber,
		ETag:       fmt.Sprintf("local-part-%d", partNumber),
	}, nil
}

// Commit concatenates all parts into the final file and removes the temp directory.
func (p *LocalProvider) Commit(ctx context.Context, uploadID *MultipartUploadID, parts []MultipartPart) error {
	fullPath := p.resolve(uploadID.Path)
	tempDir := filepath.Join(filepath.Dir(fullPath), ".tmp_"+uploadID.UploadID)
	defer os.RemoveAll(tempDir)

	if err := os.MkdirAll(filepath.Dir(fullPath), 0o755); err != nil {
		return err
	}

	dest, err := os.Create(fullPath)
	if err != nil {
		return err
	}
	defer dest.Close()

	// Sort parts to ensure correct order
	sort.Slice(parts, func(i, j int) bool {
		return parts[i].PartNumber < parts[j].PartNumber
	})

	for _, part := range parts {
		partPath := filepath.Join(tempDir, fmt.Sprintf("part_%d", part.PartNumber))
		src, err := os.Open(partPath)
		if err != nil {
			return fmt.Errorf("missing part %d: %w", part.PartNumber, err)
		}
		_, err = io.Copy(dest, src)
		src.Close()
		if err != nil {
			return err
		}
	}

	return nil
}

// Abort removes the temporary directory of parts.
func (p *LocalProvider) Abort(ctx context.Context, uploadID *MultipartUploadID) error {
	fullPath := p.resolve(uploadID.Path)
	tempDir := filepath.Join(filepath.Dir(fullPath), ".tmp_"+uploadID.UploadID)
	return os.RemoveAll(tempDir)
}
