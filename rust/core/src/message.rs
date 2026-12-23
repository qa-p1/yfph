use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::model::{
    AppFailure, ByeReason, ComputerInfo, Deck, DeviceId, DeviceKind, FoundDevice, JsonMap,
    MediaKey, MouseButton, Preset, RoleId, RoleRun,
};

/// Generates a `"t"`-tagged enum with an `Unknown { tag, payload }` fallback that:
/// - decodes every known tag while ignoring unrecognized extra fields (even on empty variants),
/// - decodes any unrecognized or missing tag into `Unknown` without erroring, and
/// - serializes known variants without cloning.
macro_rules! tagged_wire_enum {
    (
        $(#[$enum_meta:meta])*
        pub enum $EnumName:ident ($kind_label:literal) {
            $(
                $tag:literal => $Variant:ident $({
                    $(
                        $(#[$field_meta:meta])*
                        $field:ident : $ftype:ty
                    ),* $(,)?
                })?
            ),* $(,)?
        }
    ) => {
        $(#[$enum_meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub enum $EnumName {
            $(
                $Variant $({
                    $( $field : $ftype ),*
                })?,
            )*
            Unknown {
                tag: String,
                payload: Map<String, Value>,
            },
        }

        impl $EnumName {
            pub fn tag(&self) -> &str {
                match self {
                    $(
                        tagged_wire_enum!(@pat Self::$Variant $({ $($field),* })?) => $tag,
                    )*
                    Self::Unknown { tag, .. } => tag.as_str(),
                }
            }
        }

        const _: () = {
            #[derive(Deserialize)]
            #[serde(tag = "t")]
            enum Known {
                $(
                    #[serde(rename = $tag)]
                    $Variant {
                        $(
                            $(
                                $(#[$field_meta])*
                                $field : $ftype,
                            )*
                        )?
                    },
                )*
            }

            #[derive(Serialize)]
            #[serde(tag = "t")]
            enum KnownRef<'a> {
                $(
                    #[serde(rename = $tag)]
                    $Variant {
                        $(
                            $(
                                $(#[$field_meta])*
                                $field : &'a $ftype,
                            )*
                        )?
                    },
                )*
            }

            impl From<Known> for $EnumName {
                fn from(known: Known) -> Self {
                    match known {
                        $(
                            Known::$Variant { $($($field),*)? } => {
                                tagged_wire_enum!(@ctor Self::$Variant $({ $($field),* })?)
                            }
                        )*
                    }
                }
            }

            impl Serialize for $EnumName {
                fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
                where
                    S: Serializer,
                {
                    match self {
                        $(
                            tagged_wire_enum!(@bind Self::$Variant $({ $($field),* })?) => {
                                KnownRef::$Variant { $($($field),*)? }.serialize(serializer)
                            }
                        )*
                        Self::Unknown { tag, payload } => {
                            if tag.is_empty()
                                || payload.get("t").and_then(Value::as_str) == Some(tag.as_str())
                            {
                                payload.serialize(serializer)
                            } else {
                                let mut obj = payload.clone();
                                obj.insert("t".to_owned(), Value::String(tag.clone()));
                                obj.serialize(serializer)
                            }
                        }
                    }
                }
            }

            impl<'de> Deserialize<'de> for $EnumName {
                fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
                where
                    D: Deserializer<'de>,
                {
                    let map = Map::<String, Value>::deserialize(deserializer)?;
                    let Some(tag) = map.get("t").and_then(Value::as_str) else {
                        log::debug!("ignoring {} with missing tag", $kind_label);
                        return Ok(Self::Unknown {
                            tag: String::new(),
                            payload: map,
                        });
                    };

                    let is_known = matches!(tag, $($tag)|*);
                    if !is_known {
                        log::debug!("ignoring unknown {} tag: {}", $kind_label, tag);
                        return Ok(Self::Unknown {
                            tag: tag.to_owned(),
                            payload: map,
                        });
                    }

                    serde_json::from_value::<Known>(Value::Object(map))
                        .map(Self::from)
                        .map_err(serde::de::Error::custom)
                }
            }
        };
    };

    (@pat Self::$Variant:ident { $($field:ident),* }) => {
        Self::$Variant { .. }
    };
    (@pat Self::$Variant:ident) => {
        Self::$Variant
    };

    (@bind Self::$Variant:ident { $($field:ident),* }) => {
        Self::$Variant { $($field),* }
    };
    (@bind Self::$Variant:ident) => {
        Self::$Variant
    };

    (@ctor Self::$Variant:ident { $($field:ident),* }) => {
        Self::$Variant { $($field),* }
    };
    (@ctor Self::$Variant:ident) => {
        Self::$Variant
    };
}

tagged_wire_enum! {
    /// Wire protocol messages exchanged over the encrypted link between paired devices.
    pub enum Message ("message") {
        "hello" => Hello {
            v: u32,
            id: DeviceId,
            name: String,
            kind: DeviceKind,
            app: String,
            #[serde(default, deserialize_with = "crate::model::deserialize_roles_lenient")]
            can: Vec<RoleId>,
        },
        "ping" => Ping {
            n: u64,
        },
        // `at` is the clock of the side that answers, in milliseconds.
        "pong" => Pong {
            n: u64,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            at: Option<f64>,
        },
        // Ten milliseconds of sound for phones that play together: left and right in turn, 16 bits each,
        // as base64. `at` is when it belongs, on the clock of the computer.
        "snd" => Sound {
            at: f64,
            pcm: String,
        },
        "bye" => Bye {
            why: ByeReason,
        },
        "role.start" => RoleStart {
            role: RoleId,
            #[serde(default)]
            settings: JsonMap,
        },
        "role.change" => RoleChange {
            role: RoleId,
            #[serde(default)]
            settings: JsonMap,
        },
        "role.stop" => RoleStop {
            role: RoleId,
        },
        "role.state" => RoleState {
            role: RoleId,
            run: RoleRun,
            #[serde(default)]
            settings: JsonMap,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            used_by: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            problem: Option<AppFailure>,
        },
        "rtc.offer" => RtcOffer {
            s: String,
            sdp: String,
        },
        // `of` is the `ice-ufrag` of the offer: a late answer or goodbye must not reach the connection
        // that came after it.
        "rtc.answer" => RtcAnswer {
            s: String,
            sdp: String,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            of: Option<String>,
        },
        "rtc.ice" => RtcIce {
            s: String,
            c: String,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            mid: Option<String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            line: Option<u32>,
        },
        "rtc.close" => RtcClose {
            s: String,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            of: Option<String>,
        },
        "in.move" => InMove {
            dx: f64,
            dy: f64,
        },
        // A place on the picture of the stream `on`, from 0 to 1.
        "in.point" => InPoint {
            x: f64,
            y: f64,
            #[serde(default)]
            on: String,
        },
        // The same with a pen: pressure 0 to 1, tilt in degrees, eraser, down, near.
        "in.pen" => InPen {
            x: f64,
            y: f64,
            #[serde(default)]
            p: f32,
            #[serde(default)]
            tx: f32,
            #[serde(default)]
            ty: f32,
            #[serde(default)]
            e: bool,
            #[serde(default)]
            d: bool,
            #[serde(default)]
            n: bool,
            #[serde(default)]
            on: String,
        },
        "in.scroll" => InScroll {
            dx: f64,
            dy: f64,
        },
        "in.zoom" => InZoom {
            d: f64,
        },
        "in.button" => InButton {
            b: MouseButton,
            down: bool,
        },
        "in.key" => InKey {
            code: u16,
            down: bool,
        },
        "in.combo" => InCombo {
            #[serde(default)]
            codes: Vec<u16>,
        },
        "in.text" => InText {
            s: String,
            #[serde(default)]
            back: u32,
        },
        "in.media" => InMedia {
            k: MediaKey,
        },
        "deck.state" => DeckState {
            deck: Deck,
        },
        "deck.put" => DeckPut {
            deck: Deck,
        },
        "deck.run" => DeckRun {
            id: String,
            #[serde(default)]
            long: bool,
        },
        "presets.state" => PresetsState {
            #[serde(default)]
            presets: Vec<Preset>,
        },
        "presets.put" => PresetsPut {
            #[serde(default)]
            presets: Vec<Preset>,
        },
        "preset.start" => PresetStart {
            id: String,
        },
        "preset.stop" => PresetStop,
        "computer" => Computer {
            info: ComputerInfo,
        },
        "phone" => Phone {
            #[serde(default, skip_serializing_if = "Option::is_none")]
            battery: Option<u8>,
            #[serde(default)]
            charging: bool,
            #[serde(default)]
            hot: bool,
            /// The link goes over a cable, which only the phone knows for sure.
            #[serde(default)]
            cable: bool,
        },
        "levels" => Levels {
            role: RoleId,
            #[serde(default)]
            v: Vec<f64>,
        },
        "ring" => Ring,
        "toast" => Toast {
            code: String,
        },
        "tell" => Tell {
            topic: String,
            #[serde(default)]
            v: JsonMap,
        },
    }
}

tagged_wire_enum! {
    /// Commands sent from the Flutter UI to the phone bridge or desktop engine.
    ///
    /// `Tell` is for one feature. An empty `to` is the engine of this computer, or on a phone the
    /// active computer.
    pub enum Command ("command") {
        "tell" => Tell {
            #[serde(default)]
            to: DeviceId,
            topic: String,
            #[serde(default)]
            v: JsonMap,
        },
        "pair.show" => ShowPairing,
        "pair.hide" => HidePairing,
        "pair.link" => PairWithLink {
            link: String,
        },
        "pair.code" => PairWithCode {
            device: FoundDevice,
            code: String,
        },
        "device.seen" => Seen {
            devices: Vec<FoundDevice>,
        },
        "device.use" => UseDevice {
            id: DeviceId,
        },
        "device.rename" => RenameDevice {
            id: DeviceId,
            name: String,
        },
        "device.forget" => ForgetDevice {
            id: DeviceId,
        },
        "device.ring" => RingDevice {
            id: DeviceId,
        },
        "role.start" => StartRole {
            phone_id: DeviceId,
            role: RoleId,
            #[serde(default)]
            settings: JsonMap,
        },
        "role.change" => ChangeRole {
            phone_id: DeviceId,
            role: RoleId,
            #[serde(default)]
            settings: JsonMap,
        },
        "role.stop" => StopRole {
            phone_id: DeviceId,
            role: RoleId,
        },
        "role.stop_all" => StopAll,
        "deck.put" => SaveDeck {
            deck: Deck,
        },
        "deck.run" => RunButton {
            id: String,
            #[serde(default)]
            long: bool,
        },
        "presets.put" => SavePresets {
            #[serde(default)]
            list: Vec<Preset>,
        },
        "preset.start" => StartPreset {
            id: String,
        },
        "preset.stop" => StopPreset,
        "setup.run" => RunSetup {
            id: String,
        },
        "setup.undo" => UndoSetup {
            id: String,
        },
        "setup.test" => TestSetup {
            id: String,
        },
        "volume.set" => SetVolume {
            v: f64,
        },
        "settings.put" => SaveSettings {
            #[serde(default)]
            map: JsonMap,
        },
        "quit" => Quit,
    }
}
