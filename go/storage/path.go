package storage

import (
	"fmt"
	"time"

	"github.com/google/uuid"
)

// Category represents content category
type Category string

const (
	CategoryAvatars   Category = "avatars"
	CategoryUploads   Category = "uploads"
	CategoryModels    Category = "models"
	CategoryTemporary Category = "temporary"
)

var customCategories = make(map[string]Category)

// RegisterCategory registers a custom category
func RegisterCategory(name string) Category {
	cat := Category(name)
	customCategories[name] = cat
	return cat
}

// GetCategory returns a category by name, including custom ones
func GetCategory(name string) (Category, bool) {
	if cat, ok := customCategories[name]; ok {
		return cat, true
	}
	switch name {
	case "avatars":
		return CategoryAvatars, true
	case "uploads":
		return CategoryUploads, true
	case "models":
		return CategoryModels, true
	case "temporary":
		return CategoryTemporary, true
	default:
		return "", false
	}
}

// String returns the string representation
func (c Category) String() string {
	return string(c)
}

// PathResolver defines the interface for path generation
type PathResolver interface {
	// Resolve generates a storage path
	Resolve(userID string, category Category, filename string) (string, error)
}

// DefaultResolver implements the canonical Storefront path schema
type DefaultResolver struct{}

// NewDefaultResolver creates a new default path resolver
func NewDefaultResolver() PathResolver {
	return &DefaultResolver{}
}

// Resolve generates a path in format: {user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
func (r *DefaultResolver) Resolve(userID string, category Category, filename string) (string, error) {
	if err := ValidateUserID(userID); err != nil {
		return "", err
	}

	// Generate UUID v4
	id := uuid.New()

	// Get current date in YYYY-MM format
	now := time.Now().UTC()
	datePrefix := now.Format("2006-01")

	// Extract file extension
	ext := ""
	if filename != "" {
		// Simple extension extraction
		for i := len(filename) - 1; i >= 0; i-- {
			if filename[i] == '.' {
				ext = filename[i+1:]
				break
			}
		}
	}

	// Build path
	if ext != "" {
		return fmt.Sprintf("%s/%s/%s/%s.%s", userID, category, datePrefix, id, ext), nil
	}
	return fmt.Sprintf("%s/%s/%s/%s", userID, category, datePrefix, id), nil
}

// ValidateUserID validates user ID format
func ValidateUserID(userID string) error {
	if userID == "" {
		return NewError(ErrorTypeInvalidInput, "user_id cannot be empty")
	}
	if len(userID) > 255 {
		return NewError(ErrorTypeInvalidInput, "user_id too long (max 255 chars)")
	}
	return nil
}
