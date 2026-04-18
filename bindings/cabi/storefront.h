/* Storefront C ABI header */

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * Opaque handle to a Storefront client.
 */
struct SfClient;

/**
 * Opaque handle to a Storefront error.
 */
struct SfError;

const char *sf_error_message(const struct SfError *err);

void sf_error_free(struct SfError *err);

void sf_bytes_free(uint8_t *ptr, uintptr_t len);

void sf_string_free(char *ptr);

/**
 * Create a new Storefront client from a JSON configuration string.
 */
struct SfClient *sf_client_new(const char *config_json,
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
