use chrono::{DateTime, Utc};
use serde::Serialize;
use storefront_core::{
    generate_path, generate_path_with, normalize_category_name, parse_path, validate_user_id,
    Category,
};
use uuid::Uuid;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct WasmError {
    message: String,
}

fn js_error(message: impl Into<String>) -> JsValue {
    serde_wasm_bindgen::to_value(&WasmError {
        message: message.into(),
    })
    .unwrap_or_else(|_| JsValue::from_str("storefront wasm error"))
}

#[wasm_bindgen]
pub fn validate_user_id_js(user_id: &str) -> Result<(), JsValue> {
    validate_user_id(user_id).map_err(|err| js_error(err.to_string()))
}

#[wasm_bindgen]
pub fn normalize_category_js(category: &str) -> Result<String, JsValue> {
    normalize_category_name(category).map_err(|err| js_error(err.to_string()))
}

#[wasm_bindgen]
pub fn generate_path_js(
    user_id: &str,
    category: &str,
    filename: Option<String>,
) -> Result<String, JsValue> {
    let category = Category::parse(category).map_err(|err| js_error(err.to_string()))?;
    generate_path(user_id, category, filename.as_deref()).map_err(|err| js_error(err.to_string()))
}

#[wasm_bindgen]
pub fn generate_path_with_parts_js(
    user_id: &str,
    category: &str,
    filename: Option<String>,
    iso_timestamp: &str,
    object_id: &str,
) -> Result<String, JsValue> {
    let category = Category::parse(category).map_err(|err| js_error(err.to_string()))?;
    let timestamp = iso_timestamp
        .parse::<DateTime<Utc>>()
        .map_err(|err| js_error(format!("invalid timestamp: {}", err)))?;
    let object_id =
        Uuid::parse_str(object_id).map_err(|err| js_error(format!("invalid uuid: {}", err)))?;

    generate_path_with(user_id, category, filename.as_deref(), timestamp, object_id)
        .map_err(|err| js_error(err.to_string()))
}

#[wasm_bindgen]
pub fn parse_path_js(path: &str) -> Result<JsValue, JsValue> {
    let parts = parse_path(path).map_err(|err| js_error(err.to_string()))?;
    serde_wasm_bindgen::to_value(&parts).map_err(|err| js_error(err.to_string()))
}

