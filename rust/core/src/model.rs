use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::message::Message;

/// Unique identifier for a paired or local device.
pub type DeviceId = String;

/// Free-form JSON object used for role settings, deck step args, and app settings.
pub type JsonMap = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Windows,
    Macos,
    Linux,
    Android,
    Ios,
}

impl DeviceKind {
    pub fn is_phone(self) -> bool {
        matches!(self, Self::Android | Self::Ios)
    }

    pub fn is_computer(self) -> bool {
        !self.is_phone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    #[default]
    Off,
    Searching,
    Connecting,
    Connected,
    Reconnecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleId {
    Camera,
    Mic,
    Touchpad,
    Keyboard,
    Media,
    Deck,
    Slides,
    Gamepad,
    PcSound,
    PhoneSound,
    /// The phone's own screen, seen and used on the computer.
    PhoneScreen,
    Party,
    Screen,
    Remote,
    Stream,
    Draw,
    Wall,
    Watch,
    Scan,
    Shoot,
    Avatar,
    Dictate,
    Pads,
    Access,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleRun {
    #[default]
    Off,
    Starting,
    On,
    Paused,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    Ok,
    #[default]
    Needed,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    Play,
    Next,
    Prev,
    Mute,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByeReason {
    Closing,
    Forgotten,
    Switched,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCode {
    WrongCode,
    OldCode,
    NotOurs,
    NotFound,
    Refused,
    LinkLost,
    NoPermission,
    InUse,
    NotSupported,
    NeedsSetup,
    TooHot,
    EngineDown,
    #[default]
    #[serde(other)]
    Unknown,
}

impl FailureCode {
    pub fn default_message(self) -> &'static str {
        match self {
            Self::WrongCode => {
                "That code did not match. Try the six digits shown on your computer."
            }
            Self::OldCode => "That code is old. Make a new one on your computer.",
            Self::NotOurs => "That code isn't from yfph.",
            Self::NotFound => "Nothing found. Check that both are on the same Wi-Fi.",
            Self::Refused => "The other device refused the connection.",
            Self::LinkLost => "Connection lost. Reconnecting automatically.",
            Self::NoPermission => "Permission is needed before this can start.",
            Self::InUse => "Another app is already using this hardware.",
            Self::NotSupported => "This device does not support that feature.",
            Self::NeedsSetup => "One-time setup is needed on your computer.",
            Self::TooHot => "Your phone is warm, so video quality was lowered.",
            Self::EngineDown => "The yfph engine stopped. Try starting it again.",
            Self::Unknown => "Something went wrong. Try again.",
        }
    }

    pub fn default_fix(self) -> Option<&'static str> {
        match self {
            Self::WrongCode => Some("Try again"),
            Self::OldCode => Some("Scan again"),
            Self::NotFound => Some("Help and fixes"),
            Self::LinkLost => Some("Reconnect"),
            Self::NoPermission => Some("Open settings"),
            Self::NeedsSetup => Some("Set up"),
            Self::EngineDown => Some("Try again"),
            Self::NotOurs
            | Self::Refused
            | Self::InUse
            | Self::NotSupported
            | Self::TooHot
            | Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct AppFailure {
    pub code: FailureCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

impl AppFailure {
    pub fn new(code: FailureCode, message: impl Into<String>, fix: Option<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fix,
        }
    }

    pub fn of(code: FailureCode) -> Self {
        Self {
            code,
            message: code.default_message().to_owned(),
            fix: code.default_fix().map(str::to_owned),
        }
    }
}

pub(crate) fn deserialize_roles_lenient<'de, D>(deserializer: D) -> Result<Vec<RoleId>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Vec::<Value>::deserialize(deserializer)?;
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        match serde_json::from_value::<RoleId>(item) {
            Ok(role) => out.push(role),
            Err(_) => log::debug!("ignoring unknown role id in capability list"),
        }
    }
    Ok(out)
}

/// Local device identity metadata used by `Identity`, `Offer`, and `Hub`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Me {
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default, deserialize_with = "deserialize_roles_lenient")]
    pub can: Vec<RoleId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default)]
    pub link: LinkStatus,
    #[serde(default)]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<u8>,
    #[serde(default)]
    pub charging: bool,
    #[serde(default)]
    pub hot: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ping_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(default, deserialize_with = "deserialize_roles_lenient")]
    pub can: Vec<RoleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

fn default_port() -> u16 {
    47110
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundDevice {
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default)]
    pub addresses: Vec<String>,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RoleStatus {
    #[serde(default)]
    pub run: RoleRun,
    #[serde(default)]
    pub settings: JsonMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<AppFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairOffer {
    pub link: String,
    pub code: String,
    pub expires: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupItem {
    pub id: String,
    #[serde(default)]
    pub state: SetupState,
    pub title: String,
    pub why: String,
}

fn default_volume() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComputerInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front_app_name: Option<String>,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub muted: bool,
}

impl Default for ComputerInfo {
    fn default() -> Self {
        Self {
            front_app: None,
            front_app_name: None,
            volume: default_volume(),
            muted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckFace {
    pub label: String,
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckStep {
    pub kind: String,
    #[serde(default)]
    pub args: JsonMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckButton {
    pub id: String,
    pub label: String,
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<DeckFace>,
    #[serde(default)]
    pub tap: Vec<DeckStep>,
    #[serde(default)]
    pub hold: Vec<DeckStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<Vec<DeckButton>>,
    #[serde(default)]
    pub slider: bool,
    #[serde(default)]
    pub script_allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckPage {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default)]
    pub buttons: Vec<DeckButton>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    #[serde(default)]
    pub rev: u64,
    #[serde(default)]
    pub pages: Vec<DeckPage>,
    #[serde(default = "default_true")]
    pub follow_app: bool,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            rev: 0,
            pages: Vec::new(),
            follow_app: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetRole {
    pub role: RoleId,
    #[serde(default)]
    pub settings: JsonMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    #[serde(default)]
    pub built_in: bool,
    #[serde(default)]
    pub roles: Vec<PresetRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nfc: Option<String>,
}

/// The presets that everyone starts with.
pub fn built_in_presets() -> Vec<Preset> {
    serde_json::from_str(include_str!("../../../assets/presets.json")).unwrap_or_default()
}

/// The deck that everyone starts with. On a Mac the Command key does what Ctrl does elsewhere.
pub fn built_in_deck(mac: bool) -> Deck {
    let raw = include_str!("../../../assets/deck.json");
    let mut deck: Deck = serde_json::from_str(raw).unwrap_or_default();
    if mac {
        for step in deck
            .pages
            .iter_mut()
            .flat_map(|p| &mut p.buttons)
            .flat_map(|b| &mut b.tap)
        {
            if let Some(codes) = step.args.get_mut("codes").and_then(|c| c.as_array_mut()) {
                for c in codes.iter_mut().filter(|c| **c == 224) {
                    *c = 227.into();
                }
            }
        }
    }
    deck
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoreState {
    pub me: Device,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub found: Vec<FoundDevice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offer: Option<PairOffer>,
    #[serde(default)]
    pub roles: BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>,
    #[serde(default)]
    pub deck: Deck,
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<ComputerInfo>,
    #[serde(default)]
    pub setup: Vec<SetupItem>,
    /// Everything the pages remember, by name.
    #[serde(default, skip_serializing_if = "JsonMap::is_empty")]
    pub settings: JsonMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<AppFailure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum CoreEvent {
    #[serde(rename = "toast")]
    Toast {
        code: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    #[serde(rename = "ring")]
    RingRequest { from: DeviceId },
    #[serde(rename = "keyframe")]
    KeyframeNeeded { s: String },
    #[serde(rename = "rtc")]
    RtcSignal { device_id: DeviceId, msg: Message },
    /// News from one feature. `from` is empty when it comes from this computer's own engine.
    #[serde(rename = "told")]
    Told {
        #[serde(default)]
        from: DeviceId,
        topic: String,
        #[serde(default)]
        v: JsonMap,
    },
}
