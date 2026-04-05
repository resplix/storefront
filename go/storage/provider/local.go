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

func (p *LocalProvider) Download(ctx context.Context, path string) ([]byte, error) {
	return os.ReadFile(p.resolve(path))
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
		Class:            ProviderClassLocal,
		ListSupported:    true,
		StatSupported:    true,
		CopySupported:    true,
		DeleteSupported:  true,
		NativeTiering:    false,
		RestoreSupported: false,
		PresignSupported: false,
		MultipartUpload:  true,
	}, nil
}

func (p *LocalProvider) Restore(ctx context.Context, path string) (*RestoreStatus, error) {
	return nil, fmt.Errorf("local provider does not expose a native restore flow for %s", path)
}

func (p *LocalProvider) PresignURL(ctx context.Context, path, method string, expires time.Duration) (*PresignedURL, error) {
	return nil, fmt.Errorf("local provider does not support presigned URLs for %s", path)
}
