// @resplix/storefront-node
//
// This file is the JS entry point. After building with `napi build`,
// a platform-specific .node file is produced. This file loads it.

const { existsSync } = require('fs');
const { join } = require('path');

// The napi-rs CLI generates the .node binary with a platform suffix.
// In development, the file is at the crate root after `napi build`.
const nativeBinding = require('./storefront-node.node');

module.exports = nativeBinding;
