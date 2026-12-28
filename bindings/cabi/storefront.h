/* Storefront C ABI header */

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * Bitmask for Storefront capabilities (Providers enabled in this build).
 */
#define SF_CAP_S3 (1 << 0)

#define SF_CAP_GCS (1 << 1)

#define SF_CAP_AZURE (1 << 2)

#define SF_CAP_LOCAL (1 << 3)

#define SF_CAP_DRIVE (1 << 4)

#define SF_CAP_DROPBOX (1 << 5)

#define SF_CAP_ONEDRIVE (1 << 6)

/**
 * Opaque handle to a Storefront client.
 */
struct SfClient;

/**
 * Opaque handle to a Storefront error.
 */
struct SfError;

const char *sf_error_message(const struct SfError *err);

/**
 * Returns a bitmask of capabilities/providers enabled in this binary.
 */
uint64_t sf_capabilities(void);

void sf_error_free(struct SfError *err);

void sf_bytes_free(uint8_t *ptr, uintptr_t len);

void sf_string_free(char *ptr);

/**
 * Create a new Storefront client from a JSON configuration string.
 */
struct SfClient *sf_client_new(const char *config_json,
                               struct SfError **err_out);

/**
 * Create a new Storefront client with explicit parameters.
 * This matches the logic used in high-level bindings (Python/Node).
 */
struct SfClient *sf_client_new_with_params(const char *provider,
                                           const char *bucket,
                                           const char *credentials_json,
                                           const char *region,
                                           const char *endpoint,
                                           const char *gcs_backend,
                                           struct SfError **err_out);

void sf_client_free(struct SfClient *client);

char *sf_generate_path(const char *user_id,
                       const char *category,
                       const char *filename,
                       struct SfError **err_out);

int32_t sf_client_upload(struct SfClient *client,
                         const char *path,
                         const uint8_t *data,
                         uintptr_t len,
                         struct SfError **err_out);

int32_t sf_client_upload_multipart(struct SfClient *client,
                                   const char *path,
                                   const uint8_t *data,
                                   uintptr_t len,
                                   uint64_t part_size_mb,
                                   struct SfError **err_out);

uint8_t *sf_client_download(struct SfClient *client,
                            const char *path,
                            uintptr_t *len_out,
                            struct SfError **err_out);

int32_t sf_client_delete(struct SfClient *client,
                         const char *path,
                         struct SfError **err_out);

int32_t sf_client_exists(struct SfClient *client,
                         const char *path,
                         struct SfError **err_out);

char *sf_client_presign_url(struct SfClient *client,
                            const char *path,
                            const char *method,
                            uint64_t expires_in_secs,
                            struct SfError **err_out);

int32_t sf_validate_user_id(const char *user_id);

char *sf_normalize_category(const char *category);
