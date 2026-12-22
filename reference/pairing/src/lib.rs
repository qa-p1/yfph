//! A small working proof of yfph pairing: QR pairing, typed-code pairing and reconnecting.
//! Copy the ideas into rust/src/link; the names there follow docs/architecture.md.
use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity, Password, Spake2};

const PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const RECONNECT: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

pub fn keypair() -> snow::Keypair {
    Builder::new(PAIR.parse().unwrap()).generate_keypair().unwrap()
}

/// `psk` is Some while pairing and None when a known device comes back.
pub fn handshake(key: &[u8], psk: Option<&[u8; 32]>, prologue: &[u8], initiator: bool) -> HandshakeState {
    let name = if psk.is_some() { PAIR } else { RECONNECT };
    let mut b = Builder::new(name.parse().unwrap()).local_private_key(key).unwrap().prologue(prologue).unwrap();
    if let Some(p) = psk {
        b = b.psk(3, p).unwrap();
    }
    if initiator { b.build_initiator().unwrap() } else { b.build_responder().unwrap() }
}

/// Turns the six digits both people see into a strong shared key. Someone listening on the network
/// learns nothing, and each wrong guess costs them a whole attempt.
pub struct CodeExchange(Spake2<Ed25519Group>);

impl CodeExchange {
    /// The phone types the code (side A); the computer shows it (side B).
    pub fn start(code: &str, session: &str, phone: bool) -> (Self, Vec<u8>) {
        let (pw, a, b) = (Password::new(code.as_bytes()), id("phone", session), id("computer", session));
        let (s, msg) = if phone { Spake2::start_a(&pw, &a, &b) } else { Spake2::start_b(&pw, &a, &b) };
        (Self(s), msg)
    }
    pub fn finish(self, theirs: &[u8]) -> Option<[u8; 32]> {
        self.0.finish(theirs).ok().map(|k| *blake3::hash(&k).as_bytes())
    }
}

fn id(role: &str, session: &str) -> Identity {
    Identity::new(format!("yfph/1/{role}/{session}").as_bytes())
}

/// Runs a handshake in memory. Err means the two sides did not share the same secret.
pub fn run(mut a: HandshakeState, mut b: HandshakeState) -> Result<(TransportState, TransportState, Vec<u8>, Vec<u8>), snow::Error> {
    let (mut x, mut y) = ([0u8; 1024], [0u8; 1024]);
    while !a.is_handshake_finished() {
        let (w, r) = if a.is_my_turn() { (&mut a, &mut b) } else { (&mut b, &mut a) };
        let n = w.write_message(&[], &mut x)?;
        r.read_message(&x[..n], &mut y)?;
    }
    let seen_by_a = a.get_remote_static().unwrap().to_vec();
    let seen_by_b = b.get_remote_static().unwrap().to_vec();
    Ok((a.into_transport_mode()?, b.into_transport_mode()?, seen_by_a, seen_by_b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(pa: [u8; 32], pb: [u8; 32]) -> bool {
        let (phone, pc) = (keypair(), keypair());
        run(handshake(&phone.private, Some(&pa), b"yfph/1/pair/s1", true), handshake(&pc.private, Some(&pb), b"yfph/1/pair/s1", false))
            .map(|(_, _, a, b)| a == pc.public && b == phone.public)
            .unwrap_or(false)
    }

    #[test]
    fn qr_secret_pairs_and_a_wrong_one_does_not() {
        assert!(pair([7; 32], [7; 32]));
        assert!(!pair([7; 32], [8; 32]));
    }

    fn code(phone: &str, pc: &str, session: (&str, &str)) -> bool {
        let (a, ma) = CodeExchange::start(phone, session.0, true);
        let (b, mb) = CodeExchange::start(pc, session.1, false);
        match (a.finish(&mb), b.finish(&ma)) {
            (Some(x), Some(y)) => pair(x, y),
            _ => false,
        }
    }

    #[test]
    fn typed_code_pairs_only_when_it_matches() {
        assert!(code("482917", "482917", ("s1", "s1")));
        assert!(!code("482916", "482917", ("s1", "s1")));
        assert!(!code("482917", "482917", ("s1", "s2")));
    }

    #[test]
    fn a_known_device_reconnects_and_traffic_is_encrypted_and_ordered() {
        let (phone, pc) = (keypair(), keypair());
        let (mut a, mut b, _, seen) = run(handshake(&phone.private, None, b"yfph/1/link", true), handshake(&pc.private, None, b"yfph/1/link", false)).unwrap();
        assert_eq!(seen, phone.public);
        let (mut buf, mut out) = ([0u8; 256], [0u8; 256]);
        let n = a.write_message(b"hello", &mut buf).unwrap();
        assert!(!buf[..n].windows(5).any(|w| w == b"hello"));
        let m = b.read_message(&buf[..n], &mut out).unwrap();
        assert_eq!(&out[..m], b"hello");
        assert!(b.read_message(&buf[..n], &mut out).is_err(), "a repeated frame must fail");
    }
}
