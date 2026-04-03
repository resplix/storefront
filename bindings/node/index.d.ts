// TypeScript type definitions for @resplix/storefront-node
// Generated from the Rust napi bindings

/**
 * Validate a user ID against the Storefront spec.
 * Throws if the user ID is empty, too long, or contains invalid characters.
 */
export function validateUserIdJs(userId: string): void;

/**
 * Normalize a category name to lowercase.
 * Throws if the category is empty, too long, or contains invalid characters.
 */
export function normalizeCategoryJs(category: string): string;

/**
 * Generate a canonical storage path.
 */
export function generatePathJs(
  userId: string,
  category: string,
  filename?: string | null,
): string;

/**
 * Generate a canonical storage path with explicit timestamp and object ID.
 */
export function generatePathWithPartsJs(
  userId: string,
  category: string,
  isoTimestamp: string,
  objectId: string,
  filename?: string | null,
): string;

/** Parsed path components. */
export interface PathParts {
  userId: string;
  category: string;
  month: string;
  objectId: string;
  extension?: string | null;
}

/** Parse a storage path back into its components. */
export function parsePathJs(path: string): PathParts;

/** Configuration options for creating a StorefrontClient. */
export interface ClientOptions {
  /** Provider: "s3", "r2", "gcs", or "local" */
  provider: string;
  /** Bucket name */
  bucket: string;
  /** Provider-specific credentials */
  credentials?: Record<string, string> | null;
  /** Region (optional) */
  region?: string | null;
  /** Endpoint URL (optional) */
  endpoint?: string | null;
  /** GCS backend: "s3" or "google_native" (optional) */
  gcsBackend?: string | null;
}

/** Presigned URL result. */
export interface PresignedUrlResult {
  url: string;
  expiresAt: string;
}

/**
 * Storefront storage client with full provider support.
 *
 * ```ts
 * const client = await StorefrontClient.create({
 *   provider: 's3',
 *   bucket: 'my-bucket',
 *   credentials: { accessKey: '...', secretKey: '...' },
 * });
 *
 * const path = client.generatePath('user-123', 'uploads', 'report.pdf');
 * await client.upload(path, Buffer.from('hello'));
 * const data = await client.download(path);
 * ```
 */
export class StorefrontClient {
  /** Create a new StorefrontClient. */
  static create(options: ClientOptions): Promise<StorefrontClient>;

  /** Generate a storage path using the client's path resolver. */
  generatePath(
    userId: string,
    category: string,
    filename?: string | null,
  ): string;

  /** Upload data to storage. */
  upload(path: string, data: Buffer): Promise<string>;

  /** Download data from storage. */
  download(path: string): Promise<Buffer>;

  /** Delete an object from storage. */
  delete(path: string): Promise<void>;

  /** Check if an object exists in storage. */
  exists(path: string): Promise<boolean>;

  /** Generate a presigned URL for temporary access. */
  presignUrl(
    path: string,
    method: string,
    expiresIn: number,
  ): Promise<PresignedUrlResult>;
}
