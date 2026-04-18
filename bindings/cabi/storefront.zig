const std = @import("std");
const c = @cImport({
    @cInclude("storefront.h");
});

pub const StorefrontError = error{
    ProviderError,
    InvalidConfig,
    RuntimeError,
    PathError,
    Unknown,
};

pub const Capabilities = struct {
    mask: u64,
    pub fn hasS3(self: Capabilities) bool { return self.mask & c.SF_CAP_S3 != 0; }
    pub fn hasGcs(self: Capabilities) bool { return self.mask & c.SF_CAP_GCS != 0; }
    pub fn hasAzure(self: Capabilities) bool { return self.mask & c.SF_CAP_AZURE != 0; }
    pub fn hasLocal(self: Capabilities) bool { return self.mask & c.SF_CAP_LOCAL != 0; }
    pub fn hasDrive(self: Capabilities) bool { return self.mask & c.SF_CAP_DRIVE != 0; }
    pub fn hasDropbox(self: Capabilities) bool { return self.mask & c.SF_CAP_DROPBOX != 0; }
    pub fn hasOnedrive(self: Capabilities) bool { return self.mask & c.SF_CAP_ONEDRIVE != 0; }
};

pub const Client = struct {
    handle: *c.SfClient,

    /// Create a new Storefront client from a JSON configuration string.
    pub fn init(config_json: [:0]const u8) !Client {
        var err: ?*c.SfError = null;
        const handle = c.sf_client_new(config_json.ptr, &err);
        if (handle == null) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
        return Client{ .handle = handle.? };
    }

    /// Create a new Storefront client with explicit parameters.
    pub fn initWithParams(
        provider: [:0]const u8,
        bucket: [:0]const u8,
        credentials_json: ?[:0]const u8,
        region: ?[:0]const u8,
        endpoint: ?[:0]const u8,
        gcs_backend: ?[:0]const u8,
    ) !Client {
        var err: ?*c.SfError = null;
        const handle = c.sf_client_new_with_params(
            provider.ptr,
            bucket.ptr,
            if (credentials_json) |p| p.ptr else null,
            if (region) |p| p.ptr else null,
            if (endpoint) |p| p.ptr else null,
            if (gcs_backend) |p| p.ptr else null,
            &err,
        );
        if (handle == null) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
        return Client{ .handle = handle.? };
    }

    /// Free the client and its internal runtime.
    pub fn deinit(self: *Client) void {
        c.sf_client_free(self.handle);
    }

    /// Upload data to the specified storage path.
    pub fn upload(self: *Client, path: [:0]const u8, data: []const u8) !void {
        var err: ?*c.SfError = null;
        const res = c.sf_client_upload(self.handle, path.ptr, data.ptr, data.len, &err);
        if (res != 0) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
    }

    /// Download data from the specified storage path into a new buffer.
    /// Caller owns the returned slice.
    pub fn download(self: *Client, allocator: std.mem.Allocator, path: [:0]const u8) ![]u8 {
        var err: ?*c.SfError = null;
        var len: usize = 0;
        const ptr = c.sf_client_download(self.handle, path.ptr, &len, &err);
        if (ptr == null) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
        defer c.sf_bytes_free(ptr, len);
        
        const result = try allocator.alloc(u8, len);
        @memcpy(result, ptr[0..len]);
        return result;
    }

    /// Delete an object from storage.
    pub fn delete(self: *Client, path: [:0]const u8) !void {
        var err: ?*c.SfError = null;
        const res = c.sf_client_delete(self.handle, path.ptr, &err);
        if (res != 0) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
    }

    /// Check if an object exists.
    pub fn exists(self: *Client, path: [:0]const u8) !bool {
        var err: ?*c.SfError = null;
        const res = c.sf_client_exists(self.handle, path.ptr, &err);
        if (res < 0) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
        return res > 0;
    }

    /// Generate a presigned URL for temporary access.
    pub fn presignUrl(self: *Client, path: [:0]const u8, method: [:0]const u8, expires_in_secs: u64) ![:0]u8 {
        var err: ?*c.SfError = null;
        const ptr = c.sf_client_presign_url(self.handle, path.ptr, method.ptr, expires_in_secs, &err);
        if (ptr == null) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.ProviderError;
            }
            return StorefrontError.Unknown;
        }
        const c_str = std.mem.span(ptr);
        return @as([:0]u8, @ptrCast(ptr[0..c_str.len]));
    }

    /// Generate a canonical storage path.
    pub fn generatePath(user_id: [:0]const u8, category: [:0]const u8, filename: ?[:0]const u8) ![:0]u8 {
        var err: ?*c.SfError = null;
        const fname_ptr = if (filename) |f| f.ptr else null;
        const ptr = c.sf_generate_path(user_id.ptr, category.ptr, fname_ptr, &err);
        
        if (ptr == null) {
            if (err) |e| {
                defer c.sf_error_free(e);
                return StorefrontError.PathError;
            }
            return StorefrontError.Unknown;
        }
        
        const c_str = std.mem.span(ptr);
        // We reuse the CString memory but Zig span makes it a slice.
        // The user must free it via c.sf_string_free.
        return @as([:0]u8, @ptrCast(ptr[0..c_str.len]));
    }
    
    pub fn freePath(path: [:0]u8) void {
        c.sf_string_free(@ptrCast(path.ptr));
    }

    /// Retrieve the capabilities of the current Storefront binary.
    pub fn getCapabilities() Capabilities {
        return Capabilities{ .mask = c.sf_capabilities() };
    }
};

/// Validate a user ID. Returns true if valid.
pub fn validateUserId(user_id: [:0]const u8) bool {
    return c.sf_validate_user_id(user_id.ptr) != 0;
}

/// Normalize a category string.
/// Caller must free the returned string via freeNormalizedCategory.
pub fn normalizeCategory(category: [:0]const u8) ![:0]u8 {
    const ptr = c.sf_normalize_category(category.ptr);
    if (ptr == null) return StorefrontError.Unknown;
    const c_str = std.mem.span(ptr);
    return @as([:0]u8, @ptrCast(ptr[0..c_str.len]));
}

pub fn freeNormalizedCategory(category: [:0]u8) void {
    c.sf_string_free(@ptrCast(category.ptr));
}

test "Storefront basic FFI" {
    // Test Category Normalization
    const normalized = try normalizeCategory("USER-avatars");
    defer freeNormalizedCategory(normalized);
    try std.testing.expectEqualStrings("user-avatars", normalized);

    // Test Path Generation
    const path = try Client.generatePath("user-123", "avatars", "test.jpg");
    defer Client.freePath(path);
    // Format is {user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
    try std.testing.expect(std.mem.startsWith(u8, path, "user-123/avatars/"));
}
