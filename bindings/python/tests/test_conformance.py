import json
import os
import pytest
from datetime import datetime
from storefront_py import (
    validate_user_id,
    normalize_category,
    generate_path_with_parts,
    parse_path
)

def get_fixtures():
    fixtures_path = os.path.join(
        os.path.dirname(__file__),
        "../../../spec/conformance_fixtures.json"
    )
    with open(fixtures_path, 'r') as f:
        return json.load(f)["test_cases"]

FIXTURES = get_fixtures()

def test_validate_user_id():
    for case in FIXTURES["validate_user_id"]:
        input_str = case["input"]
        is_valid = case.get("valid", True)
        
        if is_valid:
            # Should not raise
            validate_user_id(input_str)
        else:
            with pytest.raises(Exception):
                validate_user_id(input_str)

def test_normalize_category():
    for case in FIXTURES["normalize_category"]:
        input_str = case["input"]
        expected = case.get("expected")
        is_valid = case.get("valid", True)
        
        if is_valid:
            assert normalize_category(input_str) == expected
        else:
            with pytest.raises(Exception):
                normalize_category(input_str)

def test_generate_path():
    for case in FIXTURES["generate_path"]:
        input_data = case["input"]
        expected = case["expected"]
        
        actual = generate_path_with_parts(
            input_data["user_id"],
            input_data["category"],
            input_data["timestamp"],
            input_data["object_id"],
            input_data.get("filename")
        )
        assert actual == expected

def test_parse_path():
    for case in FIXTURES["parse_path"]:
        input_str = case["input"]
        expected = case.get("expected")
        is_valid = case.get("valid", True)
        
        if is_valid:
            result = parse_path(input_str)
            assert result.user_id == expected["user_id"]
            assert result.category == expected["category"]
            assert result.month == expected["month"]
            assert result.object_id == expected["object_id"]
            assert result.extension == expected.get("extension")
        else:
            with pytest.raises(Exception):
                parse_path(input_str)
