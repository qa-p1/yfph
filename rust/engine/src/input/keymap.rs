//! USB HID Usage Page 0x07 (Keyboard/Keypad) and Media Key mappings for
//! Windows (VK + scan code), macOS (`CGKeyCode`), and Linux (`evdev` key codes).

use yfph_core::model::MediaKey;

/// Cross-platform key code triple for one USB HID usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMapping {
    pub hid: u16,
    /// Windows Virtual-Key code (and hardware scan code where applicable).
    pub win_vk: u16,
    pub win_scan: u16,
    /// macOS `CGKeyCode`.
    pub mac_code: u16,
    /// Linux `evdev` `KEY_*` numeric code.
    pub linux_evdev: u16,
}

/// Complete mapping table covering letters A–Z, digits 0–9, punctuation,
/// editing/navigation keys, F1–F24, numpad, and all 8 modifiers.
pub const HID_KEYMAP: &[KeyMapping] = &[
    // Letters A (0x04) .. Z (0x1D)
    KeyMapping {
        hid: 0x04,
        win_vk: 0x41,
        win_scan: 0x1E,
        mac_code: 0x00,
        linux_evdev: 30,
    }, // A
    KeyMapping {
        hid: 0x05,
        win_vk: 0x42,
        win_scan: 0x30,
        mac_code: 0x0B,
        linux_evdev: 48,
    }, // B
    KeyMapping {
        hid: 0x06,
        win_vk: 0x43,
        win_scan: 0x2E,
        mac_code: 0x08,
        linux_evdev: 46,
    }, // C
    KeyMapping {
        hid: 0x07,
        win_vk: 0x44,
        win_scan: 0x20,
        mac_code: 0x02,
        linux_evdev: 32,
    }, // D
    KeyMapping {
        hid: 0x08,
        win_vk: 0x45,
        win_scan: 0x12,
        mac_code: 0x0E,
        linux_evdev: 18,
    }, // E
    KeyMapping {
        hid: 0x09,
        win_vk: 0x46,
        win_scan: 0x21,
        mac_code: 0x03,
        linux_evdev: 33,
    }, // F
    KeyMapping {
        hid: 0x0A,
        win_vk: 0x47,
        win_scan: 0x22,
        mac_code: 0x05,
        linux_evdev: 34,
    }, // G
    KeyMapping {
        hid: 0x0B,
        win_vk: 0x48,
        win_scan: 0x23,
        mac_code: 0x04,
        linux_evdev: 35,
    }, // H
    KeyMapping {
        hid: 0x0C,
        win_vk: 0x49,
        win_scan: 0x17,
        mac_code: 0x22,
        linux_evdev: 23,
    }, // I
    KeyMapping {
        hid: 0x0D,
        win_vk: 0x4A,
        win_scan: 0x24,
        mac_code: 0x26,
        linux_evdev: 36,
    }, // J
    KeyMapping {
        hid: 0x0E,
        win_vk: 0x4B,
        win_scan: 0x25,
        mac_code: 0x28,
        linux_evdev: 37,
    }, // K
    KeyMapping {
        hid: 0x0F,
        win_vk: 0x4C,
        win_scan: 0x26,
        mac_code: 0x25,
        linux_evdev: 38,
    }, // L
    KeyMapping {
        hid: 0x10,
        win_vk: 0x4D,
        win_scan: 0x32,
        mac_code: 0x2E,
        linux_evdev: 50,
    }, // M
    KeyMapping {
        hid: 0x11,
        win_vk: 0x4E,
        win_scan: 0x31,
        mac_code: 0x2D,
        linux_evdev: 49,
    }, // N
    KeyMapping {
        hid: 0x12,
        win_vk: 0x4F,
        win_scan: 0x18,
        mac_code: 0x1F,
        linux_evdev: 24,
    }, // O
    KeyMapping {
        hid: 0x13,
        win_vk: 0x50,
        win_scan: 0x19,
        mac_code: 0x23,
        linux_evdev: 25,
    }, // P
    KeyMapping {
        hid: 0x14,
        win_vk: 0x51,
        win_scan: 0x10,
        mac_code: 0x0C,
        linux_evdev: 16,
    }, // Q
    KeyMapping {
        hid: 0x15,
        win_vk: 0x52,
        win_scan: 0x13,
        mac_code: 0x0F,
        linux_evdev: 19,
    }, // R
    KeyMapping {
        hid: 0x16,
        win_vk: 0x53,
        win_scan: 0x1F,
        mac_code: 0x01,
        linux_evdev: 31,
    }, // S
    KeyMapping {
        hid: 0x17,
        win_vk: 0x54,
        win_scan: 0x14,
        mac_code: 0x11,
        linux_evdev: 20,
    }, // T
    KeyMapping {
        hid: 0x18,
        win_vk: 0x55,
        win_scan: 0x16,
        mac_code: 0x20,
        linux_evdev: 22,
    }, // U
    KeyMapping {
        hid: 0x19,
        win_vk: 0x56,
        win_scan: 0x2F,
        mac_code: 0x09,
        linux_evdev: 47,
    }, // V
    KeyMapping {
        hid: 0x1A,
        win_vk: 0x57,
        win_scan: 0x11,
        mac_code: 0x0D,
        linux_evdev: 17,
    }, // W
    KeyMapping {
        hid: 0x1B,
        win_vk: 0x58,
        win_scan: 0x2D,
        mac_code: 0x07,
        linux_evdev: 45,
    }, // X
    KeyMapping {
        hid: 0x1C,
        win_vk: 0x59,
        win_scan: 0x15,
        mac_code: 0x10,
        linux_evdev: 21,
    }, // Y
    KeyMapping {
        hid: 0x1D,
        win_vk: 0x5A,
        win_scan: 0x2C,
        mac_code: 0x06,
        linux_evdev: 44,
    }, // Z
    // Digits 1..9, 0 (0x1E..0x27)
    KeyMapping {
        hid: 0x1E,
        win_vk: 0x31,
        win_scan: 0x02,
        mac_code: 0x12,
        linux_evdev: 2,
    }, // 1
    KeyMapping {
        hid: 0x1F,
        win_vk: 0x32,
        win_scan: 0x03,
        mac_code: 0x13,
        linux_evdev: 3,
    }, // 2
    KeyMapping {
        hid: 0x20,
        win_vk: 0x33,
        win_scan: 0x04,
        mac_code: 0x14,
        linux_evdev: 4,
    }, // 3
    KeyMapping {
        hid: 0x21,
        win_vk: 0x34,
        win_scan: 0x05,
        mac_code: 0x15,
        linux_evdev: 5,
    }, // 4
    KeyMapping {
        hid: 0x22,
        win_vk: 0x35,
        win_scan: 0x06,
        mac_code: 0x17,
        linux_evdev: 6,
    }, // 5
    KeyMapping {
        hid: 0x23,
        win_vk: 0x36,
        win_scan: 0x07,
        mac_code: 0x16,
        linux_evdev: 7,
    }, // 6
    KeyMapping {
        hid: 0x24,
        win_vk: 0x37,
        win_scan: 0x08,
        mac_code: 0x1A,
        linux_evdev: 8,
    }, // 7
    KeyMapping {
        hid: 0x25,
        win_vk: 0x38,
        win_scan: 0x09,
        mac_code: 0x1C,
        linux_evdev: 9,
    }, // 8
    KeyMapping {
        hid: 0x26,
        win_vk: 0x39,
        win_scan: 0x0A,
        mac_code: 0x19,
        linux_evdev: 10,
    }, // 9
    KeyMapping {
        hid: 0x27,
        win_vk: 0x30,
        win_scan: 0x0B,
        mac_code: 0x1D,
        linux_evdev: 11,
    }, // 0
    // Editing & punctuation (0x28..0x39)
    KeyMapping {
        hid: 0x28,
        win_vk: 0x0D,
        win_scan: 0x1C,
        mac_code: 0x24,
        linux_evdev: 28,
    }, // Enter
    KeyMapping {
        hid: 0x29,
        win_vk: 0x1B,
        win_scan: 0x01,
        mac_code: 0x35,
        linux_evdev: 1,
    }, // Esc
    KeyMapping {
        hid: 0x2A,
        win_vk: 0x08,
        win_scan: 0x0E,
        mac_code: 0x33,
        linux_evdev: 14,
    }, // Backspace
    KeyMapping {
        hid: 0x2B,
        win_vk: 0x09,
        win_scan: 0x0F,
        mac_code: 0x30,
        linux_evdev: 15,
    }, // Tab
    KeyMapping {
        hid: 0x2C,
        win_vk: 0x20,
        win_scan: 0x39,
        mac_code: 0x31,
        linux_evdev: 57,
    }, // Space
    KeyMapping {
        hid: 0x2D,
        win_vk: 0xBD,
        win_scan: 0x0C,
        mac_code: 0x1B,
        linux_evdev: 12,
    }, // -
    KeyMapping {
        hid: 0x2E,
        win_vk: 0xBB,
        win_scan: 0x0D,
        mac_code: 0x18,
        linux_evdev: 13,
    }, // =
    KeyMapping {
        hid: 0x2F,
        win_vk: 0xDB,
        win_scan: 0x1A,
        mac_code: 0x21,
        linux_evdev: 26,
    }, // [
    KeyMapping {
        hid: 0x30,
        win_vk: 0xDD,
        win_scan: 0x1B,
        mac_code: 0x1E,
        linux_evdev: 27,
    }, // ]
    KeyMapping {
        hid: 0x31,
        win_vk: 0xDC,
        win_scan: 0x2B,
        mac_code: 0x2A,
        linux_evdev: 43,
    }, // \
    KeyMapping {
        hid: 0x33,
        win_vk: 0xBA,
        win_scan: 0x27,
        mac_code: 0x29,
        linux_evdev: 39,
    }, // ;
    KeyMapping {
        hid: 0x34,
        win_vk: 0xDE,
        win_scan: 0x28,
        mac_code: 0x27,
        linux_evdev: 40,
    }, // '
    KeyMapping {
        hid: 0x35,
        win_vk: 0xC0,
        win_scan: 0x29,
        mac_code: 0x32,
        linux_evdev: 41,
    }, // `
    KeyMapping {
        hid: 0x36,
        win_vk: 0xBC,
        win_scan: 0x33,
        mac_code: 0x2B,
        linux_evdev: 51,
    }, // ,
    KeyMapping {
        hid: 0x37,
        win_vk: 0xBE,
        win_scan: 0x34,
        mac_code: 0x2F,
        linux_evdev: 52,
    }, // .
    KeyMapping {
        hid: 0x38,
        win_vk: 0xBF,
        win_scan: 0x35,
        mac_code: 0x2C,
        linux_evdev: 53,
    }, // /
    KeyMapping {
        hid: 0x39,
        win_vk: 0x14,
        win_scan: 0x3A,
        mac_code: 0x39,
        linux_evdev: 58,
    }, // CapsLock
    // F1..F12 (0x3A..0x45)
    KeyMapping {
        hid: 0x3A,
        win_vk: 0x70,
        win_scan: 0x3B,
        mac_code: 0x7A,
        linux_evdev: 59,
    },
    KeyMapping {
        hid: 0x3B,
        win_vk: 0x71,
        win_scan: 0x3C,
        mac_code: 0x78,
        linux_evdev: 60,
    },
    KeyMapping {
        hid: 0x3C,
        win_vk: 0x72,
        win_scan: 0x3D,
        mac_code: 0x63,
        linux_evdev: 61,
    },
    KeyMapping {
        hid: 0x3D,
        win_vk: 0x73,
        win_scan: 0x3E,
        mac_code: 0x76,
        linux_evdev: 62,
    },
    KeyMapping {
        hid: 0x3E,
        win_vk: 0x74,
        win_scan: 0x3F,
        mac_code: 0x60,
        linux_evdev: 63,
    },
    KeyMapping {
        hid: 0x3F,
        win_vk: 0x75,
        win_scan: 0x40,
        mac_code: 0x61,
        linux_evdev: 64,
    },
    KeyMapping {
        hid: 0x40,
        win_vk: 0x76,
        win_scan: 0x41,
        mac_code: 0x62,
        linux_evdev: 65,
    },
    KeyMapping {
        hid: 0x41,
        win_vk: 0x77,
        win_scan: 0x42,
        mac_code: 0x64,
        linux_evdev: 66,
    },
    KeyMapping {
        hid: 0x42,
        win_vk: 0x78,
        win_scan: 0x43,
        mac_code: 0x65,
        linux_evdev: 67,
    },
    KeyMapping {
        hid: 0x43,
        win_vk: 0x79,
        win_scan: 0x44,
        mac_code: 0x6D,
        linux_evdev: 68,
    },
    KeyMapping {
        hid: 0x44,
        win_vk: 0x7A,
        win_scan: 0x57,
        mac_code: 0x67,
        linux_evdev: 87,
    },
    KeyMapping {
        hid: 0x45,
        win_vk: 0x7B,
        win_scan: 0x58,
        mac_code: 0x6F,
        linux_evdev: 88,
    },
    // System & navigation (0x46..0x52)
    KeyMapping {
        hid: 0x46,
        win_vk: 0x2C,
        win_scan: 0x37,
        mac_code: 0x69,
        linux_evdev: 99,
    }, // PrintScreen
    KeyMapping {
        hid: 0x47,
        win_vk: 0x91,
        win_scan: 0x46,
        mac_code: 0x6B,
        linux_evdev: 70,
    }, // ScrollLock
    KeyMapping {
        hid: 0x48,
        win_vk: 0x13,
        win_scan: 0x45,
        mac_code: 0x71,
        linux_evdev: 119,
    }, // Pause
    KeyMapping {
        hid: 0x49,
        win_vk: 0x2D,
        win_scan: 0x52,
        mac_code: 0x72,
        linux_evdev: 110,
    }, // Insert
    KeyMapping {
        hid: 0x4A,
        win_vk: 0x24,
        win_scan: 0x47,
        mac_code: 0x73,
        linux_evdev: 102,
    }, // Home
    KeyMapping {
        hid: 0x4B,
        win_vk: 0x21,
        win_scan: 0x49,
        mac_code: 0x74,
        linux_evdev: 104,
    }, // PageUp
    KeyMapping {
        hid: 0x4C,
        win_vk: 0x2E,
        win_scan: 0x53,
        mac_code: 0x75,
        linux_evdev: 111,
    }, // Delete
    KeyMapping {
        hid: 0x4D,
        win_vk: 0x23,
        win_scan: 0x4F,
        mac_code: 0x77,
        linux_evdev: 107,
    }, // End
    KeyMapping {
        hid: 0x4E,
        win_vk: 0x22,
        win_scan: 0x51,
        mac_code: 0x79,
        linux_evdev: 109,
    }, // PageDown
    KeyMapping {
        hid: 0x4F,
        win_vk: 0x27,
        win_scan: 0x4D,
        mac_code: 0x7C,
        linux_evdev: 106,
    }, // Right
    KeyMapping {
        hid: 0x50,
        win_vk: 0x25,
        win_scan: 0x4B,
        mac_code: 0x7B,
        linux_evdev: 105,
    }, // Left
    KeyMapping {
        hid: 0x51,
        win_vk: 0x28,
        win_scan: 0x50,
        mac_code: 0x7D,
        linux_evdev: 108,
    }, // Down
    KeyMapping {
        hid: 0x52,
        win_vk: 0x26,
        win_scan: 0x48,
        mac_code: 0x7E,
        linux_evdev: 103,
    }, // Up
    // Numpad (0x53..0x63)
    KeyMapping {
        hid: 0x53,
        win_vk: 0x90,
        win_scan: 0x45,
        mac_code: 0x47,
        linux_evdev: 69,
    }, // NumLock
    KeyMapping {
        hid: 0x54,
        win_vk: 0x6F,
        win_scan: 0x35,
        mac_code: 0x4B,
        linux_evdev: 98,
    }, // KP /
    KeyMapping {
        hid: 0x55,
        win_vk: 0x6A,
        win_scan: 0x37,
        mac_code: 0x43,
        linux_evdev: 55,
    }, // KP *
    KeyMapping {
        hid: 0x56,
        win_vk: 0x6D,
        win_scan: 0x4A,
        mac_code: 0x4E,
        linux_evdev: 74,
    }, // KP -
    KeyMapping {
        hid: 0x57,
        win_vk: 0x6B,
        win_scan: 0x4E,
        mac_code: 0x45,
        linux_evdev: 78,
    }, // KP +
    KeyMapping {
        hid: 0x58,
        win_vk: 0x0D,
        win_scan: 0x1C,
        mac_code: 0x4C,
        linux_evdev: 96,
    }, // KP Enter
    KeyMapping {
        hid: 0x59,
        win_vk: 0x61,
        win_scan: 0x4F,
        mac_code: 0x53,
        linux_evdev: 79,
    }, // KP 1
    KeyMapping {
        hid: 0x5A,
        win_vk: 0x62,
        win_scan: 0x50,
        mac_code: 0x54,
        linux_evdev: 80,
    }, // KP 2
    KeyMapping {
        hid: 0x5B,
        win_vk: 0x63,
        win_scan: 0x51,
        mac_code: 0x55,
        linux_evdev: 81,
    }, // KP 3
    KeyMapping {
        hid: 0x5C,
        win_vk: 0x64,
        win_scan: 0x4B,
        mac_code: 0x56,
        linux_evdev: 75,
    }, // KP 4
    KeyMapping {
        hid: 0x5D,
        win_vk: 0x65,
        win_scan: 0x4C,
        mac_code: 0x57,
        linux_evdev: 76,
    }, // KP 5
    KeyMapping {
        hid: 0x5E,
        win_vk: 0x66,
        win_scan: 0x4D,
        mac_code: 0x58,
        linux_evdev: 77,
    }, // KP 6
    KeyMapping {
        hid: 0x5F,
        win_vk: 0x67,
        win_scan: 0x47,
        mac_code: 0x59,
        linux_evdev: 71,
    }, // KP 7
    KeyMapping {
        hid: 0x60,
        win_vk: 0x68,
        win_scan: 0x48,
        mac_code: 0x5B,
        linux_evdev: 72,
    }, // KP 8
    KeyMapping {
        hid: 0x61,
        win_vk: 0x69,
        win_scan: 0x49,
        mac_code: 0x5C,
        linux_evdev: 73,
    }, // KP 9
    KeyMapping {
        hid: 0x62,
        win_vk: 0x60,
        win_scan: 0x52,
        mac_code: 0x52,
        linux_evdev: 82,
    }, // KP 0
    KeyMapping {
        hid: 0x63,
        win_vk: 0x6E,
        win_scan: 0x53,
        mac_code: 0x41,
        linux_evdev: 83,
    }, // KP .
    // F13..F24 (0x68..0x73)
    KeyMapping {
        hid: 0x68,
        win_vk: 0x7C,
        win_scan: 0x64,
        mac_code: 0x69,
        linux_evdev: 183,
    },
    KeyMapping {
        hid: 0x69,
        win_vk: 0x7D,
        win_scan: 0x65,
        mac_code: 0x6B,
        linux_evdev: 184,
    },
    KeyMapping {
        hid: 0x6A,
        win_vk: 0x7E,
        win_scan: 0x66,
        mac_code: 0x71,
        linux_evdev: 185,
    },
    KeyMapping {
        hid: 0x6B,
        win_vk: 0x7F,
        win_scan: 0x67,
        mac_code: 0x6A,
        linux_evdev: 186,
    },
    KeyMapping {
        hid: 0x6C,
        win_vk: 0x80,
        win_scan: 0x68,
        mac_code: 0x40,
        linux_evdev: 187,
    },
    KeyMapping {
        hid: 0x6D,
        win_vk: 0x81,
        win_scan: 0x69,
        mac_code: 0x4F,
        linux_evdev: 188,
    },
    KeyMapping {
        hid: 0x6E,
        win_vk: 0x82,
        win_scan: 0x6A,
        mac_code: 0x50,
        linux_evdev: 189,
    },
    KeyMapping {
        hid: 0x6F,
        win_vk: 0x83,
        win_scan: 0x6B,
        mac_code: 0x5A,
        linux_evdev: 190,
    },
    KeyMapping {
        hid: 0x70,
        win_vk: 0x84,
        win_scan: 0x6C,
        mac_code: 0x6E,
        linux_evdev: 191,
    },
    KeyMapping {
        hid: 0x71,
        win_vk: 0x85,
        win_scan: 0x6D,
        mac_code: 0x6F,
        linux_evdev: 192,
    },
    KeyMapping {
        hid: 0x72,
        win_vk: 0x86,
        win_scan: 0x6E,
        mac_code: 0x70,
        linux_evdev: 193,
    },
    KeyMapping {
        hid: 0x73,
        win_vk: 0x87,
        win_scan: 0x6F,
        mac_code: 0x71,
        linux_evdev: 194,
    },
    // Modifiers (0xE0..0xE7)
    KeyMapping {
        hid: 0xE0,
        win_vk: 0xA2,
        win_scan: 0x1D,
        mac_code: 0x3B,
        linux_evdev: 29,
    }, // LCtrl
    KeyMapping {
        hid: 0xE1,
        win_vk: 0xA0,
        win_scan: 0x2A,
        mac_code: 0x38,
        linux_evdev: 42,
    }, // LShift
    KeyMapping {
        hid: 0xE2,
        win_vk: 0xA4,
        win_scan: 0x38,
        mac_code: 0x3A,
        linux_evdev: 56,
    }, // LAlt
    KeyMapping {
        hid: 0xE3,
        win_vk: 0x5B,
        win_scan: 0x5B,
        mac_code: 0x37,
        linux_evdev: 125,
    }, // LMeta
    KeyMapping {
        hid: 0xE4,
        win_vk: 0xA3,
        win_scan: 0x1D,
        mac_code: 0x3E,
        linux_evdev: 97,
    }, // RCtrl
    KeyMapping {
        hid: 0xE5,
        win_vk: 0xA1,
        win_scan: 0x36,
        mac_code: 0x3C,
        linux_evdev: 54,
    }, // RShift
    KeyMapping {
        hid: 0xE6,
        win_vk: 0xA5,
        win_scan: 0x38,
        mac_code: 0x3D,
        linux_evdev: 100,
    }, // RAlt
    KeyMapping {
        hid: 0xE7,
        win_vk: 0x5C,
        win_scan: 0x5C,
        mac_code: 0x36,
        linux_evdev: 126,
    }, // RMeta
];

pub fn lookup_hid(hid: u16) -> Option<KeyMapping> {
    HID_KEYMAP.iter().copied().find(|m| m.hid == hid)
}

pub fn media_codes(k: MediaKey) -> (u16, u16, u16) {
    // Returns (win_vk, mac_nx_keytype, linux_evdev)
    match k {
        MediaKey::Play => (0xB3, 16, 164), // VK_MEDIA_PLAY_PAUSE, NX_KEYTYPE_PLAY, KEY_PLAYPAUSE
        MediaKey::Next => (0xB0, 17, 163), // VK_MEDIA_NEXT_TRACK, NX_KEYTYPE_NEXT, KEY_NEXTSONG
        MediaKey::Prev => (0xB1, 18, 165), // VK_MEDIA_PREV_TRACK, NX_KEYTYPE_PREVIOUS, KEY_PREVIOUSSONG
        MediaKey::Mute => (0xAD, 7, 113),  // VK_VOLUME_MUTE, NX_KEYTYPE_MUTE, KEY_MUTE
        MediaKey::Up => (0xAF, 0, 115),    // VK_VOLUME_UP, NX_KEYTYPE_SOUND_UP, KEY_VOLUMEUP
        MediaKey::Down => (0xAE, 1, 114),  // VK_VOLUME_DOWN, NX_KEYTYPE_SOUND_DOWN, KEY_VOLUMEDOWN
    }
}
