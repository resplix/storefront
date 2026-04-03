use chrono::{TimeZone, Utc};
use storefront_core::{
    generate_path_with, normalize_category_name, normalize_extension, parse_path, validate_user_id,
    Category,
};
use uuid::Uuid;

#[test]
fn generates_expected_path_with_fixed_inputs() {
    let now = Utc.with_ymd_and_hms(2026, 4, 3, 12, 0, 0).unwrap();
    let object_id =
        Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").expect("valid uuid");

    let path = generate_path_with(
        "user_123",
        Category::Avatars,
        Some("Avatar.JPG"),
        now,
        object_id,
    )
    .expect("path should generate");

    assert_eq!(
        path,
        "user_123/avatars/2026-04/550e8400-e29b-41d4-a716-446655440000.jpg"
    );
}

#[test]
fn validates_user_ids_against_the_spec() {
    assert!(validate_user_id("tenant-123_ok").is_ok());
    assert!(validate_user_id("bad/user").is_err());
}

#[test]
fn normalizes_category_and_extensions() {
    assert_eq!(
        normalize_category_name("Uploads").expect("category should normalize"),
        "uploads"
    );
    assert_eq!(normalize_extension(Some("photo.PNG")), Some("png".to_string()));
}

#[test]
fn parses_paths_back_into_parts() {
    let parts = parse_path("user-7/uploads/2026-04/1234abcd.png").expect("path should parse");

    assert_eq!(parts.user_id, "user-7");
    assert_eq!(parts.category, "uploads");
    assert_eq!(parts.month, "2026-04");
    assert_eq!(parts.object_id, "1234abcd");
    assert_eq!(parts.extension.as_deref(), Some("png"));
}
