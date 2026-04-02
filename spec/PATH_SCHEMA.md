# Storefront Path Schema Specification

## Overview

Storefront enforces a deterministic, multi-tenant directory tree that ensures path generation is identical across all language implementations (Go, Rust, etc.).

## Canonical Path Format

```
{user_id}/{category}/{yyyy-mm}/{uuid}.{ext}
```

### Components

| Component | Type | Format | Example | Constraints |
|-----------|------|--------|---------|------------|
| `user_id` | String | Alphanumeric + dash/underscore | `user-123`, `tenant_abc` | 1-255 chars, required |
| `category` | Enum | Predefined | `avatars`, `uploads`, `models` | Must be registered |
| `yyyy-mm` | Date | ISO 8601 (UTC) | `2025-03` | Always current month |
| `uuid` | UUID | Version 4 | `550e8400-e29b-41d4-a716-446655440000` | Cryptographically random |
| `ext` | String | File extension (optional) | `jpg`, `pdf`, `webm` | Derived from filename |

## Categories

### Predefined

| Category | Purpose | Example Use |
|----------|---------|------------|
| `avatars` | User profile pictures | Profile photos, team icons |
| `uploads` | General user uploads | PDFs, documents, media |
| `models` | ML models and weights | ONNX, safetensors, checkpoints |
| `temporary` | Short-lived scratch space | Cache, processing buffers |

### Custom Categories

Implementations may support custom categories via `RegisterCategory()` or similar, but must validate and document them.

## Path Examples

### Complete Paths

```
user-123/avatars/2025-03/550e8400-e29b-41d4-a716-446655440000.jpg
user-456/uploads/2025-03/a1b2c3d4-e5f6-47a8-b9c0-d1e2f3a4b5c6.pdf
ml-team/models/2025-03/7f8e9d0c-1b2a-43f4-85e6-27d48f3g5h6i.safetensors
user-789/temporary/2025-03/9a8b7c6d-5e4f-46a7-b8c9-e0f1g2h3i4j5
```

### Without Extension

If no filename is provided:

```
user-123/uploads/2025-03/550e8400-e29b-41d4-a716-446655440000
```

## Date Handling

- **Format:** `YYYY-MM` (e.g., `2025-03`)
- **Timezone:** UTC
- **Behavior:** Reflects the current month when the path is generated
- **Purpose:** Enable prefix-based lifecycle policies (e.g., archive `2024-*` after 90 days)

## UUID Generation

- **Version:** UUIDv4 (random)
- **Purpose:** Ensure collision-free, distributed path generation
- **Implementation:** Language-native UUID libraries (Go: `github.com/google/uuid`, Rust: `uuid` crate)

## Extension Extraction

- **Source:** Filename parameter (e.g., `avatar.jpg` → ext = `jpg`)
- **Behavior:** Everything after the last `.`
- **Special Case:** If no extension, omit the dot in the path
- **Note:** Extension MUST be lowercase in path

## Multi-Tenancy

Paths are naturally multi-tenant via the `user_id` prefix:

```
bucket/
├── user-123/
│   ├── avatars/2025-03/...
│   ├── uploads/2025-03/...
├── user-456/
│   ├── avatars/2025-03/...
│   ├── uploads/2025-03/...
```

Lifecycle policies can operate at any level:
- Delete all of a user's data: `bucket/user-123/*`
- Archive old uploads: `bucket/*/uploads/2024-*`
- Clean temporary storage: `bucket/*/temporary/2024-*`

## Validation

### User ID

- Must be non-empty
- Max 255 characters
- Allowed characters: `a-z`, `A-Z`, `0-9`, `-`, `_`

### Category

- Must match registered categories
- Case-insensitive in registration, lowercase in paths

### Filename

- If provided, must be non-empty
- Extension extracted automatically (case-insensitive source → lowercase path)

## Collision Avoidance

Path collisions are prevented by:

1. **UUIDs:** 2^122 possible values (≈ 5.3 × 10^36)
2. **Monthly rotation:** Different months = different prefix
3. **User isolation:** User_id is part of path

**Collision probability:** Negligible within practical use cases.

## Lifecycle Policy Examples

### Archive uploads older than 90 days

```yaml
Rules:
  - Prefix: bucket/*/uploads/2024-*
    Action: MOVE_TO_ARCHIVE_TIER
    Description: Archive uploads older than Jan 2025
```

### Delete temporary storage older than 7 days

```yaml
Rules:
  - Prefix: bucket/*/temporary/2024-*
    Action: DELETE
    Description: Clean old temporary storage
```

### Cleanup old models

```yaml
Rules:
  - Prefix: bucket/*/models/2024-*
    Action: DELETE
    Description: Remove models older than 1 year
```

## Implementation Checklist

- [ ] UUID v4 generation (cryptographically random)
- [ ] UTC datetime formatting as YYYY-MM
- [ ] User ID validation (1-255 chars, alphanumeric + dash/underscore)
- [ ] Category enumeration
- [ ] Extension extraction from filename (lowercase)
- [ ] Path concatenation: `{user}/{cat}/{date}/{uuid}.{ext}`
- [ ] Presigned URL generation (provider-specific)
- [ ] Tests for all components

## Compliance

All language implementations MUST:

1. Generate identical paths for identical inputs
2. Validate user IDs consistently
3. Use UTC for date formatting
4. Support all predefined categories
5. Pass cross-language path tests

## Version

Specification Version: **1.0**
Last Updated: **2025-03**
