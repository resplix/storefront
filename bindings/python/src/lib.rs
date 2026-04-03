use chrono::{DateTime, Utc};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use storefront_core::{
    generate_path, generate_path_with, normalize_category_name, parse_path, validate_user_id,
    Category,
};
use uuid::Uuid;

fn to_py_value_error(message: impl Into<String>) -> PyErr {
    PyValueError::new_err(message.into())
}

#[pyfunction]
fn validate_user_id_py(user_id: &str) -> PyResult<()> {
    validate_user_id(user_id).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn normalize_category_py(category: &str) -> PyResult<String> {
    normalize_category_name(category).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn generate_path_py(user_id: &str, category: &str, filename: Option<&str>) -> PyResult<String> {
    let category = Category::parse(category).map_err(|err| to_py_value_error(err.to_string()))?;
    generate_path(user_id, category, filename).map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
#[pyo3(signature = (user_id, category, iso_timestamp, object_id, filename=None))]
fn generate_path_with_parts_py(
    user_id: &str,
    category: &str,
    iso_timestamp: &str,
    object_id: &str,
    filename: Option<&str>,
) -> PyResult<String> {
    let category = Category::parse(category).map_err(|err| to_py_value_error(err.to_string()))?;
    let timestamp = iso_timestamp
        .parse::<DateTime<Utc>>()
        .map_err(|err| to_py_value_error(format!("invalid timestamp: {}", err)))?;
    let object_id =
        Uuid::parse_str(object_id).map_err(|err| to_py_value_error(format!("invalid uuid: {}", err)))?;

    generate_path_with(user_id, category, filename, timestamp, object_id)
        .map_err(|err| to_py_value_error(err.to_string()))
}

#[pyfunction]
fn parse_path_py(py: Python<'_>, path: &str) -> PyResult<PyObject> {
    let parts = parse_path(path).map_err(|err| to_py_value_error(err.to_string()))?;
    let dict = PyDict::new_bound(py);
    dict.set_item("user_id", parts.user_id)?;
    dict.set_item("category", parts.category)?;
    dict.set_item("month", parts.month)?;
    dict.set_item("object_id", parts.object_id)?;
    dict.set_item("extension", parts.extension)?;
    Ok(dict.into())
}

#[pymodule]
fn _storefront_py(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(validate_user_id_py, module)?)?;
    module.add_function(wrap_pyfunction!(normalize_category_py, module)?)?;
    module.add_function(wrap_pyfunction!(generate_path_py, module)?)?;
    module.add_function(wrap_pyfunction!(generate_path_with_parts_py, module)?)?;
    module.add_function(wrap_pyfunction!(parse_path_py, module)?)?;
    Ok(())
}
