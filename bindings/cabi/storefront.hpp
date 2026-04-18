#pragma once

#include <string>
#include <vector>
#include <stdexcept>
#include <memory>
#include <string_view>
#include <span>
#include <optional>
#include "storefront.h"

namespace storefront {

/**
 * @brief Exception thrown for Storefront errors.
 */
class Error : public std::runtime_error {
public:
    explicit Error(SfError* err) 
        : std::runtime_error(err ? sf_error_message(err) : "Unknown storefront error") {
        if (err) sf_error_free(err);
    }
    
    explicit Error(const std::string& msg) : std::runtime_error(msg) {}
};

    /**
     * @brief Opaque handle for errors.
     */
    using ErrorHandle = sf_error;

    /**
     * @brief Represents the available capabilities of the Storefront binary.
     */
    struct Capabilities {
        uint64_t mask;
        bool has_s3() const { return mask & SF_CAP_S3; }
        bool has_gcs() const { return mask & SF_CAP_GCS; }
        bool has_azure() const { return mask & SF_CAP_AZURE; }
        bool has_local() const { return mask & SF_CAP_LOCAL; }
        bool has_drive() const { return mask & SF_CAP_DRIVE; }
        bool has_dropbox() const { return mask & SF_CAP_DROPBOX; }
        bool has_onedrive() const { return mask & SF_CAP_ONEDRIVE; }
    };

    /**
     * @brief Returns the capabilities of the current Storefront binary.
     */
    static Capabilities capabilities() {
        return Capabilities{ sf_capabilities() };
    }

/**
 * @brief RAII wrapper for a Storefront client.
 */
class Client {
public:
    /**
     * @brief Construct a client from a JSON configuration string.
     */
    explicit Client(std::string_view config_json) {
        SfError* raw_err = nullptr;
        m_handle = sf_client_new(std::string(config_json).c_str(), &raw_err);
        if (!m_handle) {
            throw Error(raw_err);
        }
    }

    /**
     * @brief Construct a client with explicit parameters.
     */
    Client(std::string_view provider,
           std::string_view bucket,
           std::optional<std::string_view> credentials_json = std::nullopt,
           std::optional<std::string_view> region = std::nullopt,
           std::optional<std::string_view> endpoint = std::nullopt,
           std::optional<std::string_view> gcs_backend = std::nullopt) {
        
        auto to_ptr = [](std::optional<std::string_view> opt) -> const char* {
            return opt ? std::string(*opt).c_str() : nullptr;
        };

        SfError* raw_err = nullptr;
        m_handle = sf_client_new_with_params(
            std::string(provider).c_str(),
            std::string(bucket).c_str(),
            to_ptr(credentials_json),
            to_ptr(region),
            to_ptr(endpoint),
            to_ptr(gcs_backend),
            &raw_err
        );

        if (!m_handle) {
            throw Error(raw_err);
        }
    }

    ~Client() {
        if (m_handle) {
            sf_client_free(m_handle);
        }
    }

    // Disable copying due to unique ownership of the SfClient handle
    Client(const Client&) = delete;
    Client& operator=(const Client&) = delete;

    // Enable moving
    Client(Client&& other) noexcept : m_handle(other.m_handle) {
        other.m_handle = nullptr;
    }
    Client& operator=(Client&& other) noexcept {
        if (this != &other) {
            if (m_handle) sf_client_free(m_handle);
            m_handle = other.m_handle;
            other.m_handle = nullptr;
        }
        return *this;
    }

    /**
     * @brief Upload data to the specified storage path.
     */
    void upload(std::string_view path, std::span<const uint8_t> data) {
        SfError* raw_err = nullptr;
        int res = sf_client_upload(m_handle, std::string(path).c_str(), data.data(), data.size(), &raw_err);
        if (res != 0) {
            throw Error(raw_err);
        }
    }

    /**
     * @brief Download data from the specified storage path.
     */
    std::vector<uint8_t> download(std::string_view path) {
        SfError* raw_err = nullptr;
        size_t len = 0;
        uint8_t* ptr = sf_client_download(m_handle, std::string(path).c_str(), &len, &raw_err);
        
        if (!ptr) {
            throw Error(raw_err);
        }

        std::vector<uint8_t> result(ptr, ptr + len);
        sf_bytes_free(ptr, len);
        return result;
    }

    /**
     * @brief Delete an object from storage.
     */
    void remove(std::string_view path) {
        SfError* raw_err = nullptr;
        int res = sf_client_delete(m_handle, std::string(path).c_str(), &raw_err);
        if (res != 0) {
            throw Error(raw_err);
        }
    }

    /**
     * @brief Check if an object exists in storage.
     */
    bool exists(std::string_view path) {
        SfError* raw_err = nullptr;
        int res = sf_client_exists(m_handle, std::string(path).c_str(), &raw_err);
        if (res < 0) {
            throw Error(raw_err);
        }
        return res > 0;
    }

    /**
     * @brief Generate a presigned URL for temporary access.
     */
    std::string presign_url(std::string_view path, std::string_view method = "GET", uint64_t expires_in_secs = 3600) {
        SfError* raw_err = nullptr;
        char* ptr = sf_client_presign_url(m_handle, std::string(path).c_str(), std::string(method).c_str(), expires_in_secs, &raw_err);
        
        if (!ptr) {
            throw Error(raw_err);
        }

        std::string result(ptr);
        sf_string_free(ptr);
        return result;
    }

private:
    SfClient* m_handle = nullptr;
};

/**
 * @brief Helper functions for path logic and validation.
 */
namespace core {
    inline bool validate_user_id(std::string_view user_id) {
        return sf_validate_user_id(std::string(user_id).c_str()) != 0;
    }

    inline std::string normalize_category(std::string_view category) {
        char* ptr = sf_normalize_category(std::string(category).c_str());
        if (!ptr) return "";
        std::string res(ptr);
        sf_string_free(ptr);
        return res;
    }

    inline std::string generate_path(std::string_view user_id, 
                                     std::string_view category, 
                                     std::optional<std::string_view> filename = std::nullopt) {
        SfError* raw_err = nullptr;
        const char* fname = filename ? std::string(*filename).c_str() : nullptr;
        char* ptr = sf_generate_path(std::string(user_id).c_str(), std::string(category).c_str(), fname, &raw_err);
        
        if (!ptr) {
            throw Error(raw_err);
        }

        std::string result(ptr);
        sf_string_free(ptr);
        return result;
    }
}

} // namespace storefront
