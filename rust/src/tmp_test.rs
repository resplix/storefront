use std::io::Result;
use tokio::io::AsyncRead;
use tokio_util::io::ReaderStream;
use aws_sdk_s3::primitives::ByteStream;
use aws_smithy_types::body::SdkBody;
use futures::StreamExt;

pub fn async_read_to_s3_body(data: impl AsyncRead + Send + Sync + Unpin + 'static) -> ByteStream {
    let stream = ReaderStream::new(data);
    // Try to convert to ByteStream
    ByteStream::from(SdkBody::from_body_0_4(stream))
}
