use std::time::Instant;

use yfph_core::model::{built_in_presets, RoleId, RoleRun};
use yfph_core::roles::RoleManager;

#[test]
fn ending_a_preset_leaves_what_was_on_before() {
    let all = built_in_presets();
    let get = |id: &str| &all.iter().find(|p| p.id == id).unwrap().roles;
    let phone = "phone".to_owned();
    let now = Instant::now();
    let mut m = RoleManager::new();
    m.start(&phone, RoleId::Mic, Default::default(), now);
    m.start_preset(&phone, get("meeting"), false, now);
    let on = |m: &RoleManager, r| m.status(&phone, r).run != RoleRun::Off;
    assert!(on(&m, RoleId::Camera) && on(&m, RoleId::Mic));
    // Another preset takes over: its own things stay, the camera goes.
    m.start_preset(&phone, get("gaming"), false, now);
    assert!(!on(&m, RoleId::Camera) && on(&m, RoleId::Gamepad));
    m.stop_preset();
    assert!(!on(&m, RoleId::Gamepad) && on(&m, RoleId::Mic));
    assert!(m.stop_preset().is_empty());
}
