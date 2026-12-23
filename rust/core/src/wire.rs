use std::sync::Arc;

use snow::StatelessTransportState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::CoreError;
use crate::message::Message;

/// Maximum Noise transport ciphertext length per frame (65,535 bytes).
pub const MAX_NOISE_FRAME: usize = 65_535;

/// Poly1305 AEAD authentication tag length in bytes.
pub const NOISE_TAG_LEN: usize = 16;

/// Maximum message payload bytes carried inside a single encrypted frame:
/// 1 continuation flag byte + 65,518 payload bytes + 16 AEAD tag bytes = 65,535 bytes.
pub const MAX_PLAINTEXT_CHUNK: usize = MAX_NOISE_FRAME - NOISE_TAG_LEN - 1;

/// Maximum assembled plaintext message size (4 MiB). Larger messages close the link.
pub const MAX_MESSAGE_SIZE: usize = 4 * 1024 * 1024;

/// Maximum unencrypted/handshake frame size (4 KiB).
pub const MAX_HANDSHAKE_FRAME: usize = 4096;

/// Writes a 4-byte big-endian length prefix followed by `data`.
pub async fn write_raw_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    data: &[u8],
) -> Result<(), CoreError> {
    if data.is_empty() || data.len() > MAX_NOISE_FRAME {
        return Err(CoreError::Protocol("raw frame length out of bounds".into()));
    }
    let len = u32::try_from(data.len())
        .map_err(|_| CoreError::Protocol("raw frame length overflow".into()))?;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(data).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads a 4-byte big-endian length prefix and then the frame body, enforcing `max_len`.
pub async fn read_raw_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    max_len: usize,
) -> Result<Vec<u8>, CoreError> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > max_len {
        return Err(CoreError::Protocol(format!(
            "frame length {len} outside 1..={max_len}"
        )));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Encrypted outbound frame writer backed by a lock-free Noise [`StatelessTransportState`].
pub struct NoiseWriter<W> {
    writer: W,
    transport: Arc<StatelessTransportState>,
    nonce: u64,
    plain_buf: Vec<u8>,
    cipher_buf: Vec<u8>,
}

impl<W: AsyncWrite + Unpin> NoiseWriter<W> {
    pub fn new(writer: W, transport: Arc<StatelessTransportState>) -> Self {
        Self {
            writer,
            transport,
            nonce: 0,
            plain_buf: Vec::with_capacity(MAX_PLAINTEXT_CHUNK + 1),
            cipher_buf: vec![0u8; MAX_NOISE_FRAME],
        }
    }

    /// Encrypts and writes a JSON-encoded [`Message`], enforcing the 4 MiB limit.
    pub async fn write_message(&mut self, msg: &Message) -> Result<(), CoreError> {
        let bytes = serde_json::to_vec(msg)?;
        self.write_bytes(&bytes).await
    }

    /// Encrypts and writes an arbitrary byte payload, chunking into <=65,535-byte Noise frames.
    /// Rejects payloads larger than [`MAX_MESSAGE_SIZE`] (4 MiB).
    pub async fn write_bytes(&mut self, payload: &[u8]) -> Result<(), CoreError> {
        if payload.len() > MAX_MESSAGE_SIZE {
            return Err(CoreError::Protocol("outbound message exceeds 4 MiB".into()));
        }
        self.write_bytes_chunked(payload).await
    }

    /// Writes chunks without checking [`MAX_MESSAGE_SIZE`]; useful for verifying peer rejection.
    pub async fn write_bytes_unchecked(&mut self, payload: &[u8]) -> Result<(), CoreError> {
        self.write_bytes_chunked(payload).await
    }

    async fn write_bytes_chunked(&mut self, payload: &[u8]) -> Result<(), CoreError> {
        if payload.is_empty() {
            return self.write_single_chunk(0, &[]).await;
        }

        let total_chunks = payload.len().div_ceil(MAX_PLAINTEXT_CHUNK);
        for (idx, chunk) in payload.chunks(MAX_PLAINTEXT_CHUNK).enumerate() {
            let cont = u8::from(idx + 1 < total_chunks);
            self.write_single_chunk(cont, chunk).await?;
        }
        Ok(())
    }

    async fn write_single_chunk(&mut self, cont: u8, chunk: &[u8]) -> Result<(), CoreError> {
        if self.nonce == u64::MAX {
            return Err(CoreError::Crypto("noise send nonce exhausted".into()));
        }
        self.plain_buf.clear();
        self.plain_buf.push(cont);
        self.plain_buf.extend_from_slice(chunk);

        let n = self
            .transport
            .write_message(self.nonce, &self.plain_buf, &mut self.cipher_buf)
            .map_err(|e| CoreError::Crypto(format!("noise encrypt failed: {e}")))?;
        self.nonce += 1;

        write_raw_frame(&mut self.writer, &self.cipher_buf[..n]).await
    }

    /// Flushes and shuts down the underlying write half cleanly.
    pub async fn shutdown(&mut self) -> Result<(), CoreError> {
        self.writer.flush().await?;
        self.writer.shutdown().await?;
        Ok(())
    }
}

/// Encrypted inbound frame reader backed by a lock-free Noise [`StatelessTransportState`].
pub struct NoiseReader<R> {
    reader: R,
    transport: Arc<StatelessTransportState>,
    nonce: u64,
    plain_buf: Vec<u8>,
}

impl<R: AsyncRead + Unpin> NoiseReader<R> {
    pub fn new(reader: R, transport: Arc<StatelessTransportState>) -> Self {
        Self {
            reader,
            transport,
            nonce: 0,
            plain_buf: vec![0u8; MAX_NOISE_FRAME],
        }
    }

    /// Reads and decrypts a complete chunked payload, rejecting messages larger than 4 MiB.
    pub async fn read_bytes(&mut self) -> Result<Vec<u8>, CoreError> {
        let mut assembled = Vec::new();
        loop {
            if self.nonce == u64::MAX {
                return Err(CoreError::Crypto("noise recv nonce exhausted".into()));
            }
            let cipher = read_raw_frame(&mut self.reader, MAX_NOISE_FRAME).await?;
            let n = self
                .transport
                .read_message(self.nonce, &cipher, &mut self.plain_buf)
                .map_err(|e| CoreError::Crypto(format!("noise decrypt failed: {e}")))?;
            self.nonce += 1;

            if n == 0 {
                return Err(CoreError::Protocol("empty plaintext frame".into()));
            }
            let cont = self.plain_buf[0];
            if cont != 0 && cont != 1 {
                return Err(CoreError::Protocol(
                    "invalid frame continuation byte".into(),
                ));
            }
            let chunk = &self.plain_buf[1..n];
            if assembled.len().saturating_add(chunk.len()) > MAX_MESSAGE_SIZE {
                return Err(CoreError::Protocol("inbound message exceeds 4 MiB".into()));
            }
            assembled.extend_from_slice(chunk);

            if cont == 0 {
                return Ok(assembled);
            }
        }
    }

    /// Reads, decrypts, and JSON-decodes a [`Message`].
    pub async fn read_message(&mut self) -> Result<Message, CoreError> {
        let bytes = self.read_bytes().await?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transport_pair() -> (Arc<StatelessTransportState>, Arc<StatelessTransportState>) {
        let params: snow::params::NoiseParams =
            "Noise_XX_25519_ChaChaPoly_BLAKE2s".parse().expect("params");
        let kp_a = snow::Builder::new(params.clone())
            .generate_keypair()
            .expect("kp a");
        let kp_b = snow::Builder::new(params.clone())
            .generate_keypair()
            .expect("kp b");
        let mut a = snow::Builder::new(params.clone())
            .local_private_key(&kp_a.private)
            .expect("priv a")
            .build_initiator()
            .expect("init a");
        let mut b = snow::Builder::new(params)
            .local_private_key(&kp_b.private)
            .expect("priv b")
            .build_responder()
            .expect("resp b");
        let (mut x, mut y) = ([0u8; 1024], [0u8; 1024]);
        while !a.is_handshake_finished() {
            let (w, r) = if a.is_my_turn() {
                (&mut a, &mut b)
            } else {
                (&mut b, &mut a)
            };
            let n = w.write_message(&[], &mut x).expect("write hs");
            r.read_message(&x[..n], &mut y).expect("read hs");
        }
        (
            Arc::new(a.into_stateless_transport_mode().expect("stateless a")),
            Arc::new(b.into_stateless_transport_mode().expect("stateless b")),
        )
    }

    #[tokio::test]
    async fn one_mib_message_chunks_and_reassembles_and_five_mib_is_rejected() {
        let (ta, tb) = transport_pair();
        let (a_stream, b_stream) = tokio::io::duplex(256 * 1024);
        let (_, a_write) = tokio::io::split(a_stream);
        let (b_read, _) = tokio::io::split(b_stream);

        let mut writer = NoiseWriter::new(a_write, ta);
        let mut reader = NoiseReader::new(b_read, tb);

        let one_mib = vec![0x5Au8; 1024 * 1024];
        let payload = one_mib.clone();
        let send_task = tokio::spawn(async move {
            writer.write_bytes(&payload).await.expect("write 1 MiB");
            // Next send 5 MiB raw chunks to verify reader enforces 4 MiB ceiling.
            let five_mib = vec![0x33u8; 5 * 1024 * 1024];
            let _ = writer.write_bytes_unchecked(&five_mib).await;
        });

        let received = reader.read_bytes().await.expect("read 1 MiB");
        assert_eq!(received, one_mib);

        let err = reader.read_bytes().await.expect_err("5 MiB must fail");
        assert!(matches!(err, CoreError::Protocol(_)));
        drop(reader);
        let _ = send_task.await;
    }
}
