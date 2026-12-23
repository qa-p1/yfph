use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use snow::{Builder, HandshakeState, StatelessTransportState};
use spake2::{Ed25519Group, Identity as SpakeId, Password, Spake2};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

use crate::error::CoreError;
use crate::identity::Identity;
use crate::message::Message;
use crate::model::{DeviceId, DeviceKind, RoleId};
use crate::wire::{read_raw_frame, write_raw_frame, NoiseReader, NoiseWriter, MAX_HANDSHAKE_FRAME};
use crate::{PROTOCOL, VERSION};

/// Noise pattern used for QR and typed-code pairing handshakes.
pub const NOISE_PAIR_PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";

/// Noise pattern used when reconnecting to an already trusted device.
pub const NOISE_LINK_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

/// Maximum duration allowed for any incoming or outgoing handshake.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum concurrent unfinished handshakes accepted by a listener.
pub const MAX_UNFINISHED_HANDSHAKES: usize = 8;

/// Handshake authentication mode carried in the unencrypted opening frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandshakeMode {
    Qr,
    Code,
    Link,
}

/// Unencrypted opening frame: `{"v":1,"mode":"qr"|"code"|"link","s":session}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitFrame {
    pub v: u32,
    pub mode: HandshakeMode,
    #[serde(default)]
    pub s: String,
}

/// Peer metadata received in the initial encrypted `hello` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerHello {
    pub v: u32,
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    pub app: String,
    pub can: Vec<RoleId>,
}

/// Completed encrypted session ready to be handed to the link reader/writer tasks.
pub struct EstablishedLink {
    pub remote_static: [u8; 32],
    pub peer: PeerHello,
    pub reader: NoiseReader<OwnedReadHalf>,
    pub writer: NoiseWriter<OwnedWriteHalf>,
}

/// Turns the six-digit pairing code into a 32-byte PSK via SPAKE2 + BLAKE3.
pub struct CodeExchange(Spake2<Ed25519Group>);

impl CodeExchange {
    /// Starts SPAKE2; the phone is side A (`phone = true`), the computer is side B (`false`).
    pub fn start(code: &str, session: &str, phone: bool) -> (Self, Vec<u8>) {
        let pw = Password::new(code.as_bytes());
        let id_a = SpakeId::new(format!("yfph/1/phone/{session}").as_bytes());
        let id_b = SpakeId::new(format!("yfph/1/computer/{session}").as_bytes());
        let (state, msg) = if phone {
            Spake2::start_a(&pw, &id_a, &id_b)
        } else {
            Spake2::start_b(&pw, &id_a, &id_b)
        };
        (Self(state), msg)
    }

    /// Completes SPAKE2 with the peer's message and hashes the shared secret with BLAKE3.
    pub fn finish(self, theirs: &[u8]) -> Option<[u8; 32]> {
        self.0
            .finish(theirs)
            .ok()
            .map(|k| *blake3::hash(&k).as_bytes())
    }
}

pub fn build_handshake(
    private_key: &[u8; 32],
    psk: Option<&[u8; 32]>,
    prologue: &[u8],
    initiator: bool,
) -> Result<HandshakeState, CoreError> {
    let pattern = if psk.is_some() {
        NOISE_PAIR_PATTERN
    } else {
        NOISE_LINK_PATTERN
    };
    let params: snow::params::NoiseParams = pattern
        .parse()
        .map_err(|e| CoreError::Crypto(format!("invalid noise pattern: {e}")))?;
    let mut builder = Builder::new(params)
        .local_private_key(private_key)
        .map_err(|e| CoreError::Crypto(format!("invalid private key: {e}")))?
        .prologue(prologue)
        .map_err(|e| CoreError::Crypto(format!("invalid prologue: {e}")))?;
    if let Some(key) = psk {
        builder = builder
            .psk(3, key)
            .map_err(|e| CoreError::Crypto(format!("invalid psk: {e}")))?;
    }
    if initiator {
        builder
            .build_initiator()
            .map_err(|e| CoreError::Crypto(format!("build initiator failed: {e}")))
    } else {
        builder
            .build_responder()
            .map_err(|e| CoreError::Crypto(format!("build responder failed: {e}")))
    }
}

pub fn pair_prologue(session: &str) -> Vec<u8> {
    format!("yfph/1/pair/{session}").into_bytes()
}

pub fn link_prologue() -> &'static [u8] {
    b"yfph/1/link"
}

/// Runs the Noise handshake message exchange over `stream` and transitions to stateless transport.
pub async fn run_noise_handshake(
    stream: &mut TcpStream,
    mut state: HandshakeState,
) -> Result<(Arc<StatelessTransportState>, [u8; 32]), CoreError> {
    let mut out_buf = [0u8; MAX_HANDSHAKE_FRAME];
    let mut payload_buf = [0u8; MAX_HANDSHAKE_FRAME];

    while !state.is_handshake_finished() {
        if state.is_my_turn() {
            let n = state
                .write_message(&[], &mut out_buf)
                .map_err(|e| CoreError::Crypto(format!("noise write failed: {e}")))?;
            write_raw_frame(stream, &out_buf[..n]).await?;
        } else {
            let frame = read_raw_frame(stream, MAX_HANDSHAKE_FRAME).await?;
            state
                .read_message(&frame, &mut payload_buf)
                .map_err(|e| CoreError::Crypto(format!("noise read failed: {e}")))?;
        }
    }

    let remote_slice = state
        .get_remote_static()
        .ok_or_else(|| CoreError::Crypto("missing remote static key".into()))?;
    let remote_static: [u8; 32] = remote_slice
        .try_into()
        .map_err(|_| CoreError::Crypto("unexpected remote static key length".into()))?;

    let transport = state
        .into_stateless_transport_mode()
        .map_err(|e| CoreError::Crypto(format!("transport transition failed: {e}")))?;

    Ok((Arc::new(transport), remote_static))
}

/// Sends the local `hello` and reads the peer's `hello` concurrently over the encrypted link.
pub async fn exchange_hello(
    stream: TcpStream,
    transport: Arc<StatelessTransportState>,
    identity: &Identity,
    remote_static: [u8; 32],
) -> Result<EstablishedLink, CoreError> {
    let (read_half, write_half) = stream.into_split();
    let mut reader = NoiseReader::new(read_half, Arc::clone(&transport));
    let mut writer = NoiseWriter::new(write_half, transport);

    let me = identity.me();
    let local_hello = Message::Hello {
        v: PROTOCOL,
        id: me.id.clone(),
        name: me.name.clone(),
        kind: me.kind,
        app: VERSION.to_owned(),
        can: me.can.clone(),
    };

    let (_, peer_msg) =
        tokio::try_join!(writer.write_message(&local_hello), reader.read_message())?;

    let peer = match peer_msg {
        Message::Hello {
            v,
            id,
            name,
            kind,
            app,
            can,
        } => PeerHello {
            v,
            id,
            name,
            kind,
            app,
            can,
        },
        _ => return Err(CoreError::Protocol("expected hello message".into())),
    };

    Ok(EstablishedLink {
        remote_static,
        peer,
        reader,
        writer,
    })
}

/// Runs the initiator side of a QR pairing handshake over an open TCP connection.
pub async fn initiate_qr(
    mut stream: TcpStream,
    identity: &Identity,
    session: &str,
    secret: &[u8; 32],
    expected_pk: &[u8; 32],
) -> Result<EstablishedLink, CoreError> {
    stream.set_nodelay(true)?;
    let init = InitFrame {
        v: PROTOCOL,
        mode: HandshakeMode::Qr,
        s: session.to_owned(),
    };
    let init_bytes = serde_json::to_vec(&init)?;
    write_raw_frame(&mut stream, &init_bytes).await?;

    let prologue = pair_prologue(session);
    let hs = build_handshake(identity.private(), Some(secret), &prologue, true)?;
    let (transport, remote_static) = run_noise_handshake(&mut stream, hs)
        .await
        .map_err(|_| CoreError::Refused)?;

    if &remote_static != expected_pk {
        return Err(CoreError::Refused);
    }

    exchange_hello(stream, transport, identity, remote_static)
        .await
        .map_err(|_| CoreError::Refused)
}

/// Runs the initiator side of a 6-digit code pairing handshake over an open TCP connection.
pub async fn initiate_code(
    mut stream: TcpStream,
    identity: &Identity,
    session: &str,
    code: &str,
) -> Result<EstablishedLink, CoreError> {
    stream.set_nodelay(true)?;
    let init = InitFrame {
        v: PROTOCOL,
        mode: HandshakeMode::Code,
        s: session.to_owned(),
    };
    let init_bytes = serde_json::to_vec(&init)?;
    write_raw_frame(&mut stream, &init_bytes).await?;

    let (spake, msg_a) = CodeExchange::start(code, session, true);
    write_raw_frame(&mut stream, &msg_a).await?;

    // If the responder closed before sending SPAKE2 msg_b, the offer was absent, expired, or replaced.
    let msg_b = read_raw_frame(&mut stream, MAX_HANDSHAKE_FRAME)
        .await
        .map_err(|_| CoreError::Refused)?;

    let psk = spake.finish(&msg_b).ok_or(CoreError::WrongCode)?;
    let prologue = pair_prologue(session);
    let hs = build_handshake(identity.private(), Some(&psk), &prologue, true)?;
    let (transport, remote_static) = run_noise_handshake(&mut stream, hs)
        .await
        .map_err(|_| CoreError::WrongCode)?;

    // In Noise_XXpsk3, the responder verifies the PSK on message 3; if the code was wrong,
    // the responder closes the socket right before `hello`.
    exchange_hello(stream, transport, identity, remote_static)
        .await
        .map_err(|_| CoreError::WrongCode)
}

/// Runs the initiator side of a trusted-device reconnect (`link` mode).
pub async fn initiate_link(
    mut stream: TcpStream,
    identity: &Identity,
    expected_pk: &[u8; 32],
) -> Result<EstablishedLink, CoreError> {
    stream.set_nodelay(true)?;
    let init = InitFrame {
        v: PROTOCOL,
        mode: HandshakeMode::Link,
        s: String::new(),
    };
    let init_bytes = serde_json::to_vec(&init)?;
    write_raw_frame(&mut stream, &init_bytes).await?;

    let hs = build_handshake(identity.private(), None, link_prologue(), true)?;
    let (transport, remote_static) = run_noise_handshake(&mut stream, hs)
        .await
        .map_err(|_| CoreError::Refused)?;

    if &remote_static != expected_pk {
        return Err(CoreError::Refused);
    }

    exchange_hello(stream, transport, identity, remote_static)
        .await
        .map_err(|_| CoreError::Refused)
}

/// Reads and parses the unencrypted opening frame from a newly accepted connection.
pub async fn read_init_frame(stream: &mut TcpStream) -> Result<InitFrame, CoreError> {
    let raw = read_raw_frame(stream, MAX_HANDSHAKE_FRAME).await?;
    let init: InitFrame = serde_json::from_slice(&raw)?;
    if init.v != PROTOCOL {
        return Err(CoreError::Protocol(format!(
            "unsupported protocol version {}",
            init.v
        )));
    }
    Ok(init)
}
