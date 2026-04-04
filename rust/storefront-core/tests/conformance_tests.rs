//! Conformance tests driven by spec/conformance_fixtures.json.
//!
//! These ensure the Rust implementation matches every other language.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use storefront_core::{
    generate_path_with, normalize_category_name, normalize_extension, parse_path,
    validate_user_id, Category,
};
use uuid::Uuid;

#[derive(Deserialize)]
struct Fixtures {
    test_cases: TestCases,
}

#[derive(Deserialize)]
struct TestCases {
    generate_path: Vec<GeneratePathCase>,
    validate_user_id: Vec<ValidateUserIdCase>,
    normalize_category: Vec<NormalizeCategoryCase>,
    normalize_extension: Vec<NormalizeExtensionCase>,
    parse_path: Vec<ParsePathCase>,
}

#[derive(Deserialize)]
struct GeneratePathCase {
    name: String,
    input: GeneratePathInput,
    expected: String,
}

#[derive(Deserialize)]
struct GeneratePathInput {
    user_id: String,
    category: String,
    filename: Option<String>,
    timestamp: String,
    object_id: String,
}

#[derive(Deserialize)]
struct ValidateUserIdCase {
    input: String,
    valid: bool,
}

#[derive(Deserialize)]
struct NormalizeCategoryCase {
    input: String,
    expected: Option<String>,
    #[serde(default)]
    valid: Option<bool>,
}

#[derive(Deserialize)]
struct NormalizeExtensionCase {
    input: Option<String>,
    expected: Option<String>,
}

#[derive(Deserialize)]
struct ParsePathCase {
    name: String,
    input: String,
    expected: Option<ParsePathExpected>,
    #[serde(default)]
    valid: Option<bool>,
}

#[derive(Deserialize)]
struct ParsePathExpected {
    user_id: String,
    category: String,
    month: String,
    object_id: String,
    extension: Option<String>,
}

fn load_fixtures() -> Fixtures {
    let json = include_str!("../../storefront-rs/spec/conformance_fixtures.json");
    serde_json::from_str(json).expect("failed to parse conformance fixtures")
}

#[test]
fn conformance_generate_path() {
    let fixtures = load_fixtures();

    for case in &fixtures.test_cases.generate_path {
        let category = Category::parse(&case.input.category)
            .unwrap_or_else(|e| panic!("[{}] category parse failed: {}", case.name, e));
        let timestamp: DateTime<Utc> = case
            .input
            .timestamp
            .parse()
            .unwrap_or_else(|e| panic!("[{}] timestamp parse failed: {}", case.name, e));
        let object_id = Uuid::parse_str(&case.input.object_id)
            .unwrap_or_else(|e| panic!("[{}] uuid parse failed: {}", case.name, e));

        let result = generate_path_with(
            &case.input.user_id,
            category,
            case.input.filename.as_deref(),
            timestamp,
            object_id,
        )
        .unwrap_or_else(|e| panic!("[{}] generate_path failed: {}", case.name, e));

        assert_eq!(
            result, case.expected,
            "[{}] path mismatch",
            case.name
        );
    }
}

#[test]
fn conformance_validate_user_id() {
    let fixtures = load_fixtures();

    for case in &fixtures.test_cases.validate_user_id {
        let result = validate_user_id(&case.input);
        assert_eq!(
            result.is_ok(),
            case.valid,
            "validate_user_id({:?}) expected valid={}, got {:?}",
            case.input,
            case.valid,
            result
        );
    }
}

#[test]
fn conformance_normalize_category() {
    let fixtures = load_fixtures();

    for case in &fixtures.test_cases.normalize_category {
        let result = normalize_category_name(&case.input);
        if let Some(ref expected) = case.expected {
            let actual = result.unwrap_or_else(|e| {
                panic!(
                    "normalize_category({:?}) expected {:?} but got error: {}",
                    case.input, expected, e
                )
            });
            assert_eq!(
                actual, *expected,
                "normalize_category({:?}) mismatch",
                case.input
            );
        } else if case.valid == Some(false) {
            assert!(
                result.is_err(),
                "normalize_category({:?}) expected error but got {:?}",
                case.input,
                result
            );
        }
    }
}

#[test]
fn conformance_normalize_extension() {
    let fixtures = load_fixtures();

    for case in &fixtures.test_cases.normalize_extension {
        let result = normalize_extension(case.input.as_deref());
        assert_eq!(
            result, case.expected,
            "normalize_extension({:?}) mismatch",
            case.input
        );
    }
}

#[test]
fn conformance_parse_path() {
    let fixtures = load_fixtures();

    for case in &fixtures.test_cases.parse_path {
        let result = parse_path(&case.input);
        if let Some(ref expected) = case.expected {
            let parts = result.unwrap_or_else(|e| {
                panic!("[{}] parse_path failed: {}", case.name, e)
            });
            assert_eq!(parts.user_id, expected.user_id, "[{}] user_id", case.name);
            assert_eq!(parts.category, expected.category, "[{}] category", case.name);
            assert_eq!(parts.month, expected.month, "[{}] month", case.name);
            assert_eq!(parts.object_id, expected.object_id, "[{}] object_id", case.name);
            assert_eq!(parts.extension, expected.extension, "[{}] extension", case.name);
        } else if case.valid == Some(false) {
            assert!(
                result.is_err(),
                "[{}] expected parse error but got {:?}",
                case.name,
                result
            );
        }
    }
}
