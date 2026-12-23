use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::RngCore;
use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};

use crate::error::CoreError;
use crate::model::{DeviceKind, Me};

const IDENTITY_FILE: &str = "identity.key";

/// Long-term Curve25519 identity keypair and local device metadata.
#[derive(Clone)]
pub struct Identity {
    private: [u8; 32],
    public: [u8; 32],
    me: Me,
}

impl Identity {
    /// Loads `identity.key` from `dir`, or generates and persists a new key (mode `0600` on Unix).
    pub fn load_or_create(dir: &Path) -> Result<Identity, CoreError> {
        let key = load_or_create_key(dir)?;
        let public = derive_public_key(&key);
        let id = default_device_id(&public);
        let me = Me {
            id,
            name: "yfph".to_owned(),
            kind: current_device_kind(),
            can: Vec::new(),
        };
        Ok(Self {
            private: key,
            public,
            me,
        })
    }

    /// Loads or creates `identity.key` in `dir` and attaches the caller's [`Me`] metadata.
    pub fn load_or_create_with_me(dir: &Path, me: Me) -> Result<Identity, CoreError> {
        let key = load_or_create_key(dir)?;
        Ok(Self::from_key(key, me))
    }

    /// Constructs an [`Identity`] from a 32-byte Curve25519 private key and [`Me`] metadata.
    pub fn from_key(key: [u8; 32], me: Me) -> Identity {
        let public = derive_public_key(&key);
        Self {
            private: key,
            public,
            me,
        }
    }

    /// Returns the 32-byte Curve25519 public key.
    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    /// Returns the 32-byte Curve25519 private key.
    pub fn private(&self) -> &[u8; 32] {
        &self.private
    }

    /// Returns this device's metadata.
    pub fn me(&self) -> &Me {
        &self.me
    }

    /// Returns a copy with updated [`Me`] metadata.
    pub fn with_me(mut self, me: Me) -> Self {
        self.me = me;
        self
    }
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identity")
            .field("id", &self.me.id)
            .field("kind", &self.me.kind)
            .field("public", &URL_SAFE_NO_PAD.encode(self.public))
            .field("private", &"<redacted>")
            .finish()
    }
}

fn load_or_create_key(dir: &Path) -> Result<[u8; 32], CoreError> {
    fs::create_dir_all(dir)?;
    let path = dir.join(IDENTITY_FILE);
    if path.exists() {
        let bytes = fs::read(&path)?;
        if bytes.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            ensure_owner_only(&path)?;
            return Ok(key);
        }
        let broken = dir.join(format!("{IDENTITY_FILE}.broken"));
        log::warn!("corrupt identity key file; renaming to identity.key.broken");
        let _ = fs::rename(&path, &broken);
    }

    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    write_key_atomic(dir, &path, &key)?;
    Ok(key)
}

fn write_key_atomic(dir: &Path, target: &Path, key: &[u8; 32]) -> Result<(), CoreError> {
    let tmp = dir.join(format!("{IDENTITY_FILE}.tmp"));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(key)?;
        file.sync_all()?;
    }
    ensure_owner_only(&tmp)?;
    fs::rename(&tmp, target)?;
    Ok(())
}

fn ensure_owner_only(path: &Path) -> Result<(), CoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn derive_public_key(private: &[u8; 32]) -> [u8; 32] {
    let resolver = DefaultResolver;
    let mut out = [0u8; 32];
    if let Some(mut dh) = resolver.resolve_dh(&DHChoice::Curve25519) {
        dh.set(private);
        let pk = dh.pubkey();
        let len = pk.len().min(32);
        out[..len].copy_from_slice(&pk[..len]);
    }
    out
}

fn default_device_id(public: &[u8; 32]) -> String {
    let hash = blake3::hash(public);
    URL_SAFE_NO_PAD.encode(&hash.as_bytes()[..12])
}

fn current_device_kind() -> DeviceKind {
    if cfg!(target_os = "windows") {
        DeviceKind::Windows
    } else if cfg!(target_os = "macos") {
        DeviceKind::Macos
    } else if cfg!(target_os = "android") {
        DeviceKind::Android
    } else if cfg!(target_os = "ios") {
        DeviceKind::Ios
    } else {
        DeviceKind::Linux
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("yfph_id_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn key_persists_across_reopen_and_has_0600_mode_on_unix() {
        let dir = temp_dir("persist");
        let first = Identity::load_or_create(&dir).expect("create identity");
        let second = Identity::load_or_create(&dir).expect("reload identity");
        assert_eq!(first.public(), second.public());
        assert_eq!(first.private(), second.private());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(dir.join(IDENTITY_FILE)).expect("metadata");
            assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn from_key_matches_snow_public_key() {
        let params: snow::params::NoiseParams = "Noise_XX_25519_ChaChaPoly_BLAKE2s"
            .parse()
            .expect("noise params");
        let kp = snow::Builder::new(params)
            .generate_keypair()
            .expect("generate keypair");
        let priv_arr: [u8; 32] = kp.private.as_slice().try_into().expect("32-byte priv");
        let me = Me {
            id: "dev-1".into(),
            name: "Test".into(),
            kind: DeviceKind::Linux,
            can: Vec::new(),
        };
        let id = Identity::from_key(priv_arr, me);
        assert_eq!(id.public().as_slice(), kp.public.as_slice());
    }

    #[test]
    fn debug_never_exposes_private_key() {
        let secret = [0xA5u8; 32];
        let me = Me {
            id: "dev-1".into(),
            name: "SecretBox".into(),
            kind: DeviceKind::Linux,
            can: Vec::new(),
        };
        let id = Identity::from_key(secret, me);
        let dbg = format!("{id:?}");
        let encoded_secret = URL_SAFE_NO_PAD.encode(secret);
        assert!(!dbg.contains(&encoded_secret));
        assert!(!dbg.contains("165, 165, 165"));
        assert!(dbg.contains("<redacted>"));
    }
}
