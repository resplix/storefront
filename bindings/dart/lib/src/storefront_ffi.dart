import 'dart:ffi' as ffi;
import 'package:ffi/ffi.dart';

// Opaque types
sealed class SfClient extends ffi.Opaque {}
sealed class SfError extends ffi.Opaque {}

// C Function signatures
typedef SfErrorMessageNative = ffi.Pointer<Utf8> Function(ffi.Pointer<SfError>);
typedef SfErrorMessageDart = ffi.Pointer<Utf8> Function(ffi.Pointer<SfError>);

typedef SfCapabilitiesNative = ffi.Uint64 Function();
typedef SfCapabilitiesDart = int Function();

typedef SfErrorFreeNative = ffi.Void Function(ffi.Pointer<SfError>);
typedef SfErrorFreeDart = void Function(ffi.Pointer<SfError>);

typedef SfBytesFreeNative = ffi.Void Function(ffi.Pointer<ffi.Uint8>, ffi.UintPtr);
typedef SfBytesFreeDart = void Function(ffi.Pointer<ffi.Uint8>, int);

typedef SfStringFreeNative = ffi.Void Function(ffi.Pointer<Utf8>);
typedef SfStringFreeDart = void Function(ffi.Pointer<Utf8>);

typedef SfClientNewNative = ffi.Pointer<SfClient> Function(ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);
typedef SfClientNewDart = ffi.Pointer<SfClient> Function(ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);

typedef SfClientNewWithParamsNative = ffi.Pointer<SfClient> Function(
  ffi.Pointer<Utf8>, // provider
  ffi.Pointer<Utf8>, // bucket
  ffi.Pointer<Utf8>, // credentials_json
  ffi.Pointer<Utf8>, // region
  ffi.Pointer<Utf8>, // endpoint
  ffi.Pointer<Utf8>, // gcs_backend
  ffi.Pointer<ffi.Pointer<SfError>>
);
typedef SfClientNewWithParamsDart = ffi.Pointer<SfClient> Function(
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.Pointer<SfError>>
);

typedef SfClientFreeNative = ffi.Void Function(ffi.Pointer<SfClient>);
typedef SfClientFreeDart = void Function(ffi.Pointer<SfClient>);

typedef SfGeneratePathNative = ffi.Pointer<Utf8> Function(
  ffi.Pointer<Utf8>, // user_id
  ffi.Pointer<Utf8>, // category
  ffi.Pointer<Utf8>, // filename
  ffi.Pointer<ffi.Pointer<SfError>>
);
typedef SfGeneratePathDart = ffi.Pointer<Utf8> Function(
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.Pointer<SfError>>
);

typedef SfClientUploadNative = ffi.Int32 Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.Uint8>,
  ffi.UintPtr,
  ffi.Pointer<ffi.Pointer<SfError>>
);
typedef SfClientUploadDart = int Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.Uint8>,
  int,
  ffi.Pointer<ffi.Pointer<SfError>>
);

typedef SfClientUploadMultipartNative = ffi.Int32 Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Uint8>, ffi.UintPtr, ffi.Uint64, ffi.Pointer<ffi.Pointer<SfError>>);
typedef SfClientUploadMultipartDart = int Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Uint8>, int, int, ffi.Pointer<ffi.Pointer<SfError>>);

typedef SfClientDownloadNative = ffi.Pointer<ffi.Uint8> Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.UintPtr>,
  ffi.Pointer<ffi.Pointer<SfError>>
);
typedef SfClientDownloadDart = ffi.Pointer<ffi.Uint8> Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<ffi.UintPtr>,
  ffi.Pointer<ffi.Pointer<SfError>>
);

typedef SfClientDeleteNative = ffi.Int32 Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);
typedef SfClientDeleteDart = int Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);

typedef SfClientExistsNative = ffi.Int32 Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);
typedef SfClientExistsDart = int Function(ffi.Pointer<SfClient>, ffi.Pointer<Utf8>, ffi.Pointer<ffi.Pointer<SfError>>);

typedef SfClientPresignUrlNative = ffi.Pointer<Utf8> Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  ffi.Uint64,
  ffi.Pointer<ffi.Pointer<SfError>>
);
typedef SfClientPresignUrlDart = ffi.Pointer<Utf8> Function(
  ffi.Pointer<SfClient>,
  ffi.Pointer<Utf8>,
  ffi.Pointer<Utf8>,
  int,
  ffi.Pointer<ffi.Pointer<SfError>>
);

typedef SfValidateUserIdNative = ffi.Int32 Function(ffi.Pointer<Utf8>);
typedef SfValidateUserIdDart = int Function(ffi.Pointer<Utf8>);

typedef SfNormalizeCategoryNative = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>);
typedef SfNormalizeCategoryDart = ffi.Pointer<Utf8> Function(ffi.Pointer<Utf8>);

class StorefrontNative {
  final ffi.Pointer<T> Function<T extends ffi.NativeType>(String symbolName) _lookup;

  StorefrontNative(ffi.DynamicLibrary library) : _lookup = library.lookup;

  StorefrontNative.fromLookup(this._lookup);

  late final SfErrorMessageDart sfErrorMessage = _lookup<ffi.NativeFunction<SfErrorMessageNative>>('sf_error_message').asFunction();
  late final SfCapabilitiesDart sfCapabilities = _lookup<ffi.NativeFunction<SfCapabilitiesNative>>('sf_capabilities').asFunction();
  late final SfErrorFreeDart sfErrorFree = _lookup<ffi.NativeFunction<SfErrorFreeNative>>('sf_error_free').asFunction();
  late final SfBytesFreeDart sfBytesFree = _lookup<ffi.NativeFunction<SfBytesFreeNative>>('sf_bytes_free').asFunction();
  late final SfStringFreeDart sfStringFree = _lookup<ffi.NativeFunction<SfStringFreeNative>>('sf_string_free').asFunction();
  late final SfClientNewDart sfClientNew = _lookup<ffi.NativeFunction<SfClientNewNative>>('sf_client_new').asFunction();
  late final SfClientNewWithParamsDart sfClientNewWithParams = _lookup<ffi.NativeFunction<SfClientNewWithParamsNative>>('sf_client_new_with_params').asFunction();
  late final SfClientFreeDart sfClientFree = _lookup<ffi.NativeFunction<SfClientFreeNative>>('sf_client_free').asFunction();
  late final SfGeneratePathDart sfGeneratePath = _lookup<ffi.NativeFunction<SfGeneratePathNative>>('sf_generate_path').asFunction();
  late final SfClientUploadDart sfClientUpload = _lookup<ffi.NativeFunction<SfClientUploadNative>>('sf_client_upload').asFunction();
  late final SfClientUploadMultipartDart sfClientUploadMultipart = _lookup<ffi.NativeFunction<SfClientUploadMultipartNative>>('sf_client_upload_multipart').asFunction();
  late final SfClientDownloadDart sfClientDownload = _lookup<ffi.NativeFunction<SfClientDownloadNative>>('sf_client_download').asFunction();
  late final SfClientDeleteDart sfClientDelete = _lookup<ffi.NativeFunction<SfClientDeleteNative>>('sf_client_delete').asFunction();
  late final SfClientExistsDart sfClientExists = _lookup<ffi.NativeFunction<SfClientExistsNative>>('sf_client_exists').asFunction();
  late final SfClientPresignUrlDart sfClientPresignUrl = _lookup<ffi.NativeFunction<SfClientPresignUrlNative>>('sf_client_presign_url').asFunction();
  late final SfValidateUserIdDart sfValidateUserId = _lookup<ffi.NativeFunction<SfValidateUserIdNative>>('sf_validate_user_id').asFunction();
  late final SfNormalizeCategoryDart sfNormalizeCategory = _lookup<ffi.NativeFunction<SfNormalizeCategoryNative>>('sf_normalize_category').asFunction();
}
