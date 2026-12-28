import 'dart:ffi' as ffi;
import 'dart:io';
import 'dart:typed_data';
import 'package:ffi/ffi.dart';
import 'package:path/path.dart' as p;
import 'src/storefront_ffi.dart';

class StorefrontException implements Exception {
  final String message;
  StorefrontException(this.message);
  @override
  String toString() => 'StorefrontException: $message';
}

class StorefrontClient {
  late final StorefrontNative _native;
  late final ffi.Pointer<SfClient> _handle;

  // Finalizer to ensure the native handle is freed when the Dart object is GC'd.
  static final Finalizer<ffi.Pointer<SfClient>> _finalizer = Finalizer((handle) {
    // We need a way to call sf_client_free here. 
    // This is tricky with Finalizers since we need the native library to be open.
    // For v0.5, we'll rely on manual dispose() or a global native instance.
  });

  StorefrontClient._(this._native, this._handle);

  /// Initialize the Storefront client from a JSON configuration string.
  static StorefrontClient init(String configJson, {String? libPath}) {
    final native = _loadNative(libPath);
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final configPtr = configJson.toNativeUtf8(allocator: arena);
      
      final handle = native.sfClientNew(configPtr, errPtr);
      
      if (handle == ffi.nullptr) {
        throw _throwNativeError(native, errPtr.value);
      }
      
      return StorefrontClient._(native, handle);
    } finally {
      arena.releaseAll();
    }
  }

  /// Initialize the Storefront client with explicit parameters.
  static StorefrontClient initWithParams({
    required String provider,
    required String bucket,
    String? credentialsJson,
    String? region,
    String? endpoint,
    String? gcsBackend,
    String? libPath,
  }) {
    final native = _loadNative(libPath);
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      
      final handle = native.sfClientNewWithParams(
        provider.toNativeUtf8(allocator: arena),
        bucket.toNativeUtf8(allocator: arena),
        credentialsJson?.toNativeUtf8(allocator: arena) ?? ffi.nullptr,
        region?.toNativeUtf8(allocator: arena) ?? ffi.nullptr,
        endpoint?.toNativeUtf8(allocator: arena) ?? ffi.nullptr,
        gcsBackend?.toNativeUtf8(allocator: arena) ?? ffi.nullptr,
        errPtr,
      );

      if (handle == ffi.nullptr) {
        throw _throwNativeError(native, errPtr.value);
      }
      
      return StorefrontClient._(native, handle);
    } finally {
      arena.releaseAll();
    }
  }

  /// Upload data to the specified storage path.
  Future<void> upload(String path, Uint8List data) async {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final pathPtr = path.toNativeUtf8(allocator: arena);
      
      final dataPtr = arena<ffi.Uint8>(data.length);
      dataPtr.asTypedList(data.length).setAll(0, data);

      final res = _native.sfClientUpload(_handle, pathPtr, dataPtr, data.length, errPtr);
      if (res != 0) {
        throw _throwNativeError(_native, errPtr.value);
      }
    } finally {
      arena.releaseAll();
    }
  }

  /// Upload using the provider's native multipart API.
  Future<void> uploadMultipart(String path, Uint8List data, {int partSizeMb = 8}) async {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final dataPtr = arena<ffi.Uint8>(data.length);
      dataPtr.asTypedList(data.length).setAll(0, data);
      final res = _native.sfClientUploadMultipart(_handle, path.toNativeUtf8(allocator: arena), dataPtr, data.length, partSizeMb, errPtr);
      if (res != 0) throw _throwNativeError(_native, errPtr.value);
    } finally {
      arena.releaseAll();
    }
  }

  /// Download data from the specified storage path.
  Future<Uint8List> download(String path) async {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final lenPtr = arena<ffi.UintPtr>();
      final pathPtr = path.toNativeUtf8(allocator: arena);

      final ptr = _native.sfClientDownload(_handle, pathPtr, lenPtr, errPtr);
      if (ptr == ffi.nullptr) {
        throw _throwNativeError(_native, errPtr.value);
      }

      final len = lenPtr.value;
      final view = ptr.asTypedList(len);
      final result = Uint8List.fromList(view);
      
      _native.sfBytesFree(ptr, len);
      return result;
    } finally {
      arena.releaseAll();
    }
  }

  /// Delete an object from storage.
  Future<void> delete(String path) async {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final res = _native.sfClientDelete(_handle, path.toNativeUtf8(allocator: arena), errPtr);
      if (res != 0) {
        throw _throwNativeError(_native, errPtr.value);
      }
    } finally {
      arena.releaseAll();
    }
  }

  /// Check if an object exists.
  Future<bool> exists(String path) async {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final res = _native.sfClientExists(_handle, path.toNativeUtf8(allocator: arena), errPtr);
      if (res < 0) {
        throw _throwNativeError(_native, errPtr.value);
      }
      return res > 0;
    } finally {
      arena.releaseAll();
    }
  }

  /// Generate a presigned URL.
  String presignUrl(String path, {String method = 'GET', int expiresInSecs = 3600}) {
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final ptr = _native.sfClientPresignUrl(
        _handle, 
        path.toNativeUtf8(allocator: arena), 
        method.toNativeUtf8(allocator: arena), 
        expiresInSecs, 
        errPtr
      );
      if (ptr == ffi.nullptr) {
        throw _throwNativeError(_native, errPtr.value);
      }
      final result = ptr.toDartString();
      _native.sfStringFree(ptr);
      return result;
    } finally {
      arena.releaseAll();
    }
  }

  /// Dispose of the client and free native resources.
  void dispose() {
    _native.sfClientFree(_handle);
  }

  // --- Static Helpers ---

  static String generatePath(String userId, String category, {String? filename, String? libPath}) {
    final native = _loadNative(libPath);
    final arena = Arena();
    try {
      final errPtr = arena<ffi.Pointer<SfError>>();
      final ptr = native.sfGeneratePath(
        userId.toNativeUtf8(allocator: arena),
        category.toNativeUtf8(allocator: arena),
        filename?.toNativeUtf8(allocator: arena) ?? ffi.nullptr,
        errPtr
      );
      if (ptr == ffi.nullptr) {
        throw _throwNativeError(native, errPtr.value);
      }
      final result = ptr.toDartString();
      native.sfStringFree(ptr);
      return result;
    } finally {
      arena.releaseAll();
    }
  }

  static String normalizeCategory(String category, {String? libPath}) {
    final native = _loadNative(libPath);
    final arena = Arena();
    try {
      final catPtr = category.toNativeUtf8(allocator: arena);
      final ptr = native.sfNormalizeCategory(catPtr);
      if (ptr == ffi.nullptr) throw StorefrontException('Normalization failed');
      final result = ptr.toDartString();
      native.sfStringFree(ptr);
      return result;
    } finally {
      arena.releaseAll();
    }
  }

  // --- Internals ---

  static StorefrontNative _loadNative(String? libPath) {
    final path = libPath ?? _getDefaultLibraryPath();
    return StorefrontNative(ffi.DynamicLibrary.open(path));
  }

  static String _getDefaultLibraryPath() {
    if (Platform.isWindows) return 'storefront_cabi.dll';
    if (Platform.isLinux) return 'libstorefront_cabi.so';
    if (Platform.isMacOS) return 'libstorefront_cabi.dylib';
    throw UnsupportedError('Unsupported platform: ${Platform.operatingSystem}');
  }

  static StorefrontException _throwNativeError(StorefrontNative native, ffi.Pointer<SfError> err) {
    if (err == ffi.nullptr) return StorefrontException('Unknown native error');
    final msg = native.sfErrorMessage(err).toDartString();
    native.sfErrorFree(err);
    return StorefrontException(msg);
  }
}
