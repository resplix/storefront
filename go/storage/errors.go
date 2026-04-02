package storage

import "fmt"

// Error types
type ErrorType string

const (
	ErrorTypeConfig       ErrorType = "config_error"
	ErrorTypeProvider     ErrorType = "provider_error"
	ErrorTypePathGen      ErrorType = "path_generation_error"
	ErrorTypeUpload       ErrorType = "upload_error"
	ErrorTypeDownload     ErrorType = "download_error"
	ErrorTypeNotFound     ErrorType = "not_found"
	ErrorTypeInvalidInput ErrorType = "invalid_input"
	ErrorTypeInternal     ErrorType = "internal_error"
)

// Error represents a Storefront error
type Error struct {
	Type    ErrorType
	Message string
	Cause   error
}

// Error implements the error interface
func (e *Error) Error() string {
	if e.Cause != nil {
		return fmt.Sprintf("[%s] %s: %v", e.Type, e.Message, e.Cause)
	}
	return fmt.Sprintf("[%s] %s", e.Type, e.Message)
}

// NewError creates a new Storefront error
func NewError(errType ErrorType, message string) *Error {
	return &Error{Type: errType, Message: message}
}

// NewErrorWithCause creates a new error with underlying cause
func NewErrorWithCause(errType ErrorType, message string, cause error) *Error {
	return &Error{Type: errType, Message: message, Cause: cause}
}
