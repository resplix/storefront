/* Storefront C ABI header */

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * Opaque handle to a Storefront client.
 */
struct sf_client;

/**
 * Opaque handle to a Storefront error.
 */
struct sf_error;

const char *sf_error_message(const struct sf_error *err);

void sf_error_free(struct sf_error *err);

void sf_bytes_free(uint8_t *ptr, uintptr_t len);

void sf_string_free(char *ptr);

/**
 * Create a new Storefront client from a JSON configuration string.
 */
struct sf_client *sf_client_new(const char *config_json,
                                struct sf_error **err_out);

void sf_client_free(struct sf_client *client);

char *sf_generate_path(const char *user_id,
                       const char *category,
                       const char *filename,
                       struct sf_error **err_out);

int32_t sf_client_upload(struct sf_client *client,
                         const char *path,
                         const uint8_t *data,
                         uintptr_t len,
                         struct sf_error **err_out);

uint8_t *sf_client_download(struct sf_client *client,
                            const char *path,
                            uintptr_t *len_out,
                            struct sf_error **err_out);

int32_t sf_client_delete(struct sf_client *client,
                         const char *path,
                         struct sf_error **err_out);

int32_t sf_client_exists(struct sf_client *client,
                         const char *path,
                         struct sf_error **err_out);
