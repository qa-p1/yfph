use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::message::Message;
use crate::model::{
    AppFailure, ByeReason, DeviceId, FailureCode, JsonMap, PresetRole, RoleId, RoleRun, RoleStatus,
};

/// Maximum time a role may remain in `starting` before failing.
pub const ROLE_START_TIMEOUT: Duration = Duration::from_secs(10);

/// Side effects emitted by [`RoleManager`] transitions for the host runtime to execute.
#[derive(Debug, Clone, PartialEq)]
pub enum RoleAction {
    /// Send a wire message to the peer device.
    Send { to: DeviceId, msg: Message },
    /// Start the local hardware/media driver for `(device_id, role)`.
    StartLocal {
        device_id: DeviceId,
        role: RoleId,
        settings: JsonMap,
    },
    /// Apply updated settings to an active local driver.
    ChangeLocal {
        device_id: DeviceId,
        role: RoleId,
        settings: JsonMap,
    },
    /// Stop the local hardware/media driver for `(device_id, role)`.
    StopLocal { device_id: DeviceId, role: RoleId },
}

#[derive(Debug, Clone, Default)]
struct RoleEntry {
    status: RoleStatus,
    started_at: Option<Instant>,
    paused_from_active: bool,
    stop_pending: bool,
}

/// Pure state machine governing role lifecycles across all paired devices.
///
/// Enforces:
/// - Transitions `off -> starting -> on | paused | failed | off`
/// - 10-second timeout on `starting`
/// - Stop during `starting` ends `off` even if a stale `on` arrives
/// - Link loss moves live roles to `paused` and reconnect restores them
/// - `stop_all` stops every role across all phones
/// - `use_device` sends `bye (switched)` to the previous computer so two computers never hold one phone
#[derive(Debug, Default)]
pub struct RoleManager {
    entries: BTreeMap<DeviceId, BTreeMap<RoleId, RoleEntry>>,
    active_device: Option<DeviceId>,
    /// What the running preset turned on.
    by_preset: Vec<(DeviceId, RoleId)>,
}

impl RoleManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the currently selected peer device, if any.
    pub fn active_device(&self) -> Option<&DeviceId> {
        self.active_device.as_ref()
    }

    /// Returns the current [`RoleStatus`] for `(device_id, role)`.
    pub fn status(&self, device_id: &DeviceId, role: RoleId) -> RoleStatus {
        self.entries
            .get(device_id)
            .and_then(|m| m.get(&role))
            .map(|e| e.status.clone())
            .unwrap_or_default()
    }

    /// Produces a full snapshot suitable for `CoreState.roles`.
    pub fn snapshot(&self) -> BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>> {
        self.entries
            .iter()
            .map(|(dev, roles)| {
                let inner = roles
                    .iter()
                    .map(|(role, entry)| (*role, entry.status.clone()))
                    .collect();
                (dev.clone(), inner)
            })
            .collect()
    }

    /// Switches the active peer device; if another device was active, stops its roles and sends `bye switched`.
    pub fn use_device(&mut self, target_id: &DeviceId) -> Vec<RoleAction> {
        let mut actions = Vec::new();
        if let Some(prev) = self.active_device.clone() {
            if &prev != target_id {
                actions.extend(self.stop_device_local_only(&prev));
                actions.push(RoleAction::Send {
                    to: prev,
                    msg: Message::Bye {
                        why: ByeReason::Switched,
                    },
                });
            }
        }
        self.active_device = Some(target_id.clone());
        actions
    }

    /// Requests starting a role (initiated locally via UI command).
    pub fn start(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        settings: JsonMap,
        now: Instant,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        entry.status = RoleStatus {
            run: RoleRun::Starting,
            settings: settings.clone(),
            used_by: None,
            problem: None,
        };
        entry.started_at = Some(now);
        entry.paused_from_active = false;
        entry.stop_pending = false;

        vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleStart { role, settings },
        }]
    }

    /// Handles an incoming `role.start` message from a peer device.
    pub fn on_remote_start(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        settings: JsonMap,
        now: Instant,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        entry.status = RoleStatus {
            run: RoleRun::Starting,
            settings: settings.clone(),
            used_by: None,
            problem: None,
        };
        entry.started_at = Some(now);
        entry.paused_from_active = false;
        entry.stop_pending = false;

        vec![
            // Said before it starts: a fast camera is on at once, and its "on" has to come last.
            RoleAction::Send {
                to: device_id.clone(),
                msg: Message::RoleState {
                    role,
                    run: RoleRun::Starting,
                    settings: settings.clone(),
                    used_by: None,
                    problem: None,
                },
            },
            RoleAction::StartLocal {
                device_id: device_id.clone(),
                role,
                settings,
            },
        ]
    }

    /// Marks a role as running (`on`) once the local driver succeeds.
    /// If `stop` was called while starting, the role stays `off` and the driver is stopped.
    pub fn mark_on(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        used_by: Option<String>,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        if entry.stop_pending || entry.status.run == RoleRun::Off {
            entry.status.run = RoleRun::Off;
            entry.started_at = None;
            return vec![RoleAction::StopLocal {
                device_id: device_id.clone(),
                role,
            }];
        }

        entry.status.run = RoleRun::On;
        // What the computer found out while this was starting still holds.
        let used_by = used_by.or(entry.status.used_by.take());
        entry.status.used_by = used_by.clone();
        entry.started_at = None;
        entry.paused_from_active = false;

        vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleState {
                role,
                run: RoleRun::On,
                settings: entry.status.settings.clone(),
                used_by,
                problem: None,
            },
        }]
    }

    /// This phone cannot go on right now, like an iPhone camera while another app is open. Starting
    /// the role again ends the pause.
    pub fn mark_paused(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        why: Option<AppFailure>,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        if entry.status.run == RoleRun::Off {
            return Vec::new();
        }
        entry.status.run = RoleRun::Paused;
        entry.status.problem = why;
        entry.started_at = None;
        entry.paused_from_active = false;
        vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleState {
                role,
                run: RoleRun::Paused,
                settings: entry.status.settings.clone(),
                used_by: None,
                problem: entry.status.problem.clone(),
            },
        }]
    }

    /// Marks a role as `failed` with its [`AppFailure`] (e.g. when a driver throws).
    pub fn mark_failed(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        failure: AppFailure,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        entry.status.run = RoleRun::Failed;
        entry.status.used_by = None;
        entry.status.problem = Some(failure.clone());
        entry.started_at = None;
        entry.paused_from_active = false;
        entry.stop_pending = false;

        vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleState {
                role,
                run: RoleRun::Failed,
                settings: entry.status.settings.clone(),
                used_by: None,
                problem: Some(failure),
            },
        }]
    }

    /// Updates role settings locally and forwards `role.change` to the peer.
    pub fn change(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        settings: JsonMap,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        for (k, v) in &settings {
            entry.status.settings.insert(k.clone(), v.clone());
        }
        let mut actions = vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleChange {
                role,
                settings: settings.clone(),
            },
        }];
        if matches!(entry.status.run, RoleRun::On | RoleRun::Starting) {
            actions.push(RoleAction::ChangeLocal {
                device_id: device_id.clone(),
                role,
                settings,
            });
        }
        actions
    }

    /// Handles an incoming `role.change` from a peer.
    pub fn on_remote_change(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        settings: JsonMap,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        for (k, v) in &settings {
            entry.status.settings.insert(k.clone(), v.clone());
        }
        let mut actions = Vec::new();
        if matches!(entry.status.run, RoleRun::On | RoleRun::Starting) {
            actions.push(RoleAction::ChangeLocal {
                device_id: device_id.clone(),
                role,
                settings,
            });
            actions.push(RoleAction::Send {
                to: device_id.clone(),
                msg: Message::RoleState {
                    role,
                    run: entry.status.run,
                    settings: entry.status.settings.clone(),
                    used_by: entry.status.used_by.clone(),
                    problem: entry.status.problem.clone(),
                },
            });
        }
        actions
    }

    /// Stops a single role locally and notifies the peer with `role.stop`.
    pub fn stop(&mut self, device_id: &DeviceId, role: RoleId) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        let was_active = entry.status.run != RoleRun::Off;
        let was_starting = entry.status.run == RoleRun::Starting;
        entry.status.run = RoleRun::Off;
        entry.status.used_by = None;
        entry.status.problem = None;
        entry.started_at = None;
        entry.paused_from_active = false;
        entry.stop_pending = was_starting;

        let mut actions = Vec::new();
        if was_active {
            actions.push(RoleAction::StopLocal {
                device_id: device_id.clone(),
                role,
            });
        }
        actions.push(RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleStop { role },
        });
        actions
    }

    /// Handles an incoming `role.stop` from a peer.
    pub fn on_remote_stop(&mut self, device_id: &DeviceId, role: RoleId) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        let was_active = entry.status.run != RoleRun::Off;
        entry.status.run = RoleRun::Off;
        entry.status.used_by = None;
        entry.status.problem = None;
        entry.started_at = None;
        entry.paused_from_active = false;
        entry.stop_pending = false;

        let mut actions = Vec::new();
        if was_active {
            actions.push(RoleAction::StopLocal {
                device_id: device_id.clone(),
                role,
            });
        }
        actions.push(RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleState {
                role,
                run: RoleRun::Off,
                settings: entry.status.settings.clone(),
                used_by: None,
                problem: None,
            },
        });
        actions
    }

    /// Synchronizes state reported by the peer's `role.state` message.
    pub fn on_remote_state(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        status: RoleStatus,
        now: Instant,
    ) {
        let entry = self.entry_mut(device_id, role);
        if entry.stop_pending {
            if status.run == RoleRun::Off || status.run == RoleRun::Failed {
                entry.stop_pending = false;
            } else {
                // Ignore stale `starting` / `on` arriving while our stop is in flight.
                return;
            }
        }
        let run = status.run;
        let (used_by, problem) = (entry.status.used_by.take(), entry.status.problem.take());
        entry.status = status;
        if run == RoleRun::On && entry.status.problem.is_none() {
            // The phone repeats its state after a change. What this computer found out still holds.
            entry.status.used_by = entry.status.used_by.take().or(used_by);
            entry.status.problem = problem;
        }
        entry.started_at = (run == RoleRun::Starting).then_some(now);
        if run != RoleRun::Paused {
            entry.paused_from_active = false;
        }
    }

    /// Starts a role on this phone and tells the computer. The phone runs the hardware, so its word
    /// about a role is the one that counts.
    pub fn start_here(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        settings: JsonMap,
        now: Instant,
    ) -> Vec<RoleAction> {
        self.on_remote_start(device_id, role, settings, now)
    }

    /// Starts the roles of a preset. `here` is true on the phone itself. What an earlier preset
    /// turned on and this one does not want is stopped.
    pub fn start_preset(
        &mut self,
        device_id: &DeviceId,
        roles: &[PresetRole],
        here: bool,
        now: Instant,
    ) -> Vec<RoleAction> {
        let mut actions = Vec::new();
        for (dev, role) in std::mem::take(&mut self.by_preset) {
            if dev == *device_id && roles.iter().any(|r| r.role == role) {
                self.by_preset.push((dev, role));
            } else {
                actions.extend(self.stop(&dev, role));
            }
        }
        for r in roles {
            if self.status(device_id, r.role).run == RoleRun::Off {
                self.by_preset.push((device_id.clone(), r.role));
            }
            actions.extend(if here {
                self.start_here(device_id, r.role, r.settings.clone(), now)
            } else {
                self.start(device_id, r.role, r.settings.clone(), now)
            });
        }
        actions
    }

    /// Stops what the preset turned on. What was on before it stays on.
    pub fn stop_preset(&mut self) -> Vec<RoleAction> {
        std::mem::take(&mut self.by_preset)
            .into_iter()
            .filter(|(d, r)| self.status(d, *r).run != RoleRun::Off)
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|(d, r)| self.stop(&d, r))
            .collect()
    }

    /// Stops everything for a device that is no longer trusted, and forgets about it.
    pub fn forget(&mut self, device_id: &DeviceId) -> Vec<RoleAction> {
        let actions = self.stop_device_local_only(device_id);
        self.entries.remove(device_id);
        if self.active_device.as_ref() == Some(device_id) {
            self.active_device = None;
        }
        actions
    }

    /// Takes up again on this phone what a lost link paused.
    pub fn resume_here(&mut self, device_id: &DeviceId, now: Instant) -> Vec<RoleAction> {
        let paused: Vec<(RoleId, JsonMap)> = self
            .entries
            .get(device_id)
            .into_iter()
            .flatten()
            .filter(|(_, e)| e.status.run == RoleRun::Paused && e.paused_from_active)
            .map(|(&role, e)| (role, e.status.settings.clone()))
            .collect();
        paused
            .into_iter()
            .flat_map(|(role, s)| self.start_here(device_id, role, s, now))
            .collect()
    }

    /// Adds facts about a running role that only the computer knows. Nothing happens when they are
    /// not new or the role is off.
    pub fn note(
        &mut self,
        device_id: &DeviceId,
        role: RoleId,
        used_by: Option<String>,
        problem: Option<AppFailure>,
    ) -> Vec<RoleAction> {
        let entry = self.entry_mut(device_id, role);
        let st = &mut entry.status;
        if !matches!(st.run, RoleRun::On | RoleRun::Starting)
            || (st.used_by == used_by && st.problem == problem)
        {
            return Vec::new();
        }
        st.used_by = used_by;
        st.problem = problem;
        vec![RoleAction::Send {
            to: device_id.clone(),
            msg: Message::RoleState {
                role,
                run: st.run,
                settings: st.settings.clone(),
                used_by: st.used_by.clone(),
                problem: st.problem.clone(),
            },
        }]
    }

    /// The computer's `role.state`, seen from the phone: only who uses it and what is missing.
    pub fn on_host_state(&mut self, device_id: &DeviceId, role: RoleId, status: RoleStatus) {
        let entry = self.entry_mut(device_id, role);
        if entry.status.run != RoleRun::Off && entry.status.run != RoleRun::Failed {
            entry.status.used_by = status.used_by;
            entry.status.problem = status.problem;
        }
    }

    /// Roles the phone never took up again after a lost link are off.
    pub fn drop_paused(&mut self, device_id: &DeviceId) -> bool {
        let mut any = false;
        if let Some(roles) = self.entries.get_mut(device_id) {
            for e in roles.values_mut() {
                if e.status.run == RoleRun::Paused && e.paused_from_active {
                    e.status.run = RoleRun::Off;
                    e.paused_from_active = false;
                    any = true;
                }
            }
        }
        any
    }

    /// Stops every active/paused/failed role across every paired phone (`StopAll`).
    pub fn stop_all(&mut self) -> Vec<RoleAction> {
        self.by_preset.clear();
        let targets: Vec<(DeviceId, RoleId)> = self
            .entries
            .iter()
            .flat_map(|(dev, roles)| {
                roles
                    .iter()
                    .filter(|(_, e)| e.status.run != RoleRun::Off)
                    .map(|(role, _)| (dev.clone(), *role))
            })
            .collect();

        let mut actions = Vec::new();
        for (dev, role) in targets {
            actions.extend(self.stop(&dev, role));
        }
        actions
    }

    /// Fails any role that has remained in `starting` for at least 10 seconds.
    pub fn tick(&mut self, now: Instant) -> Vec<RoleAction> {
        let timed_out: Vec<(DeviceId, RoleId)> = self
            .entries
            .iter()
            .flat_map(|(dev, roles)| {
                roles.iter().filter_map(|(role, entry)| {
                    if entry.status.run == RoleRun::Starting {
                        if let Some(started) = entry.started_at {
                            if now.saturating_duration_since(started) >= ROLE_START_TIMEOUT {
                                return Some((dev.clone(), *role));
                            }
                        }
                    }
                    None
                })
            })
            .collect();

        let mut actions = Vec::new();
        for (dev, role) in timed_out {
            actions.push(RoleAction::StopLocal {
                device_id: dev.clone(),
                role,
            });
            actions.extend(self.mark_failed(&dev, role, AppFailure::of(FailureCode::LinkLost)));
        }
        actions
    }

    /// Transitions all live roles for `device_id` to `paused` when the link drops.
    pub fn on_link_lost(&mut self, device_id: &DeviceId) -> Vec<RoleAction> {
        let mut actions = Vec::new();
        if let Some(roles) = self.entries.get_mut(device_id) {
            for (&role, entry) in roles.iter_mut() {
                if matches!(entry.status.run, RoleRun::On | RoleRun::Starting) {
                    entry.status.run = RoleRun::Paused;
                    entry.started_at = None;
                    entry.paused_from_active = true;
                    actions.push(RoleAction::StopLocal {
                        device_id: device_id.clone(),
                        role,
                    });
                }
            }
        }
        actions
    }

    /// Resumes roles that were `paused` due to link loss when `device_id` reconnects.
    pub fn on_link_restored(&mut self, device_id: &DeviceId, now: Instant) -> Vec<RoleAction> {
        let to_resume: Vec<(RoleId, JsonMap)> = self
            .entries
            .get(device_id)
            .map(|roles| {
                roles
                    .iter()
                    .filter(|(_, e)| e.status.run == RoleRun::Paused && e.paused_from_active)
                    .map(|(&role, e)| (role, e.status.settings.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let mut actions = Vec::new();
        for (role, settings) in to_resume {
            actions.extend(self.start(device_id, role, settings, now));
        }
        actions
    }

    fn stop_device_local_only(&mut self, device_id: &DeviceId) -> Vec<RoleAction> {
        let mut actions = Vec::new();
        if let Some(roles) = self.entries.get_mut(device_id) {
            for (&role, entry) in roles.iter_mut() {
                if entry.status.run != RoleRun::Off {
                    entry.status.run = RoleRun::Off;
                    entry.status.used_by = None;
                    entry.status.problem = None;
                    entry.started_at = None;
                    entry.paused_from_active = false;
                    entry.stop_pending = false;
                    actions.push(RoleAction::StopLocal {
                        device_id: device_id.clone(),
                        role,
                    });
                }
            }
        }
        actions
    }

    fn entry_mut(&mut self, device_id: &DeviceId, role: RoleId) -> &mut RoleEntry {
        self.entries
            .entry(device_id.clone())
            .or_default()
            .entry(role)
            .or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn start_from_either_side_reaches_on() {
        let now = Instant::now();
        let phone = "phone-1".to_owned();
        let pc = "pc-1".to_owned();
        let mut settings = JsonMap::new();
        settings.insert("res".into(), json!(1080));

        // Side A (computer) starts camera on phone.
        let mut pc_mgr = RoleManager::new();
        let actions = pc_mgr.start(&phone, RoleId::Camera, settings.clone(), now);
        assert_eq!(pc_mgr.status(&phone, RoleId::Camera).run, RoleRun::Starting);
        assert!(actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                msg: Message::RoleStart {
                    role: RoleId::Camera,
                    ..
                },
                ..
            }
        )));

        // Side B (phone) receives RoleStart and starts local driver.
        let mut phone_mgr = RoleManager::new();
        let p_actions = phone_mgr.on_remote_start(&pc, RoleId::Camera, settings.clone(), now);
        assert_eq!(phone_mgr.status(&pc, RoleId::Camera).run, RoleRun::Starting);
        assert!(p_actions.iter().any(|a| matches!(
            a,
            RoleAction::StartLocal {
                role: RoleId::Camera,
                ..
            }
        )));

        // Driver reports on -> phone notifies computer -> computer marks on.
        let on_actions = phone_mgr.mark_on(&pc, RoleId::Camera, Some("Zoom".into()));
        assert_eq!(phone_mgr.status(&pc, RoleId::Camera).run, RoleRun::On);
        assert!(on_actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                msg: Message::RoleState {
                    role: RoleId::Camera,
                    run: RoleRun::On,
                    ..
                },
                ..
            }
        )));

        pc_mgr.on_remote_state(
            &phone,
            RoleId::Camera,
            RoleStatus {
                run: RoleRun::On,
                settings,
                used_by: Some("Zoom".into()),
                problem: None,
            },
            now,
        );
        assert_eq!(pc_mgr.status(&phone, RoleId::Camera).run, RoleRun::On);
    }

    #[test]
    fn stop_during_starting_ends_off() {
        let now = Instant::now();
        let phone = "phone-1".to_owned();
        let mut mgr = RoleManager::new();

        mgr.start(&phone, RoleId::Camera, JsonMap::new(), now);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Starting);

        mgr.stop(&phone, RoleId::Camera);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Off);

        // A late `mark_on` or remote `on` must not flip it back to on.
        let late_local = mgr.mark_on(&phone, RoleId::Camera, None);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Off);
        assert!(late_local.iter().any(|a| matches!(
            a,
            RoleAction::StopLocal {
                role: RoleId::Camera,
                ..
            }
        )));

        mgr.on_remote_state(
            &phone,
            RoleId::Camera,
            RoleStatus {
                run: RoleRun::On,
                settings: JsonMap::new(),
                used_by: None,
                problem: None,
            },
            now,
        );
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Off);
    }

    #[test]
    fn starting_longer_than_ten_seconds_fails() {
        let t0 = Instant::now();
        let phone = "phone-1".to_owned();
        let mut mgr = RoleManager::new();

        mgr.start(&phone, RoleId::Mic, JsonMap::new(), t0);
        assert!(mgr.tick(t0 + Duration::from_secs(9)).is_empty());
        assert_eq!(mgr.status(&phone, RoleId::Mic).run, RoleRun::Starting);

        let actions = mgr.tick(t0 + Duration::from_secs(10));
        assert!(!actions.is_empty());
        let st = mgr.status(&phone, RoleId::Mic);
        assert_eq!(st.run, RoleRun::Failed);
        assert!(st.problem.is_some());
    }

    #[test]
    fn stop_all_stops_roles_of_every_phone() {
        let now = Instant::now();
        let p1 = "phone-1".to_owned();
        let p2 = "phone-2".to_owned();
        let mut mgr = RoleManager::new();

        mgr.start(&p1, RoleId::Camera, JsonMap::new(), now);
        mgr.mark_on(&p1, RoleId::Camera, None);
        mgr.start(&p2, RoleId::Mic, JsonMap::new(), now);
        mgr.mark_on(&p2, RoleId::Mic, None);

        let actions = mgr.stop_all();
        assert_eq!(mgr.status(&p1, RoleId::Camera).run, RoleRun::Off);
        assert_eq!(mgr.status(&p2, RoleId::Mic).run, RoleRun::Off);
        assert!(actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                to,
                msg: Message::RoleStop { role: RoleId::Camera }
            } if to == &p1
        )));
        assert!(actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                to,
                msg: Message::RoleStop { role: RoleId::Mic }
            } if to == &p2
        )));
    }

    #[test]
    fn link_lost_pauses_and_reconnect_resumes_to_on() {
        let now = Instant::now();
        let phone = "phone-1".to_owned();
        let mut mgr = RoleManager::new();

        mgr.start(&phone, RoleId::Camera, JsonMap::new(), now);
        mgr.mark_on(&phone, RoleId::Camera, None);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::On);

        let lost_actions = mgr.on_link_lost(&phone);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Paused);
        assert!(lost_actions.iter().any(|a| matches!(
            a,
            RoleAction::StopLocal {
                role: RoleId::Camera,
                ..
            }
        )));

        let resume_actions = mgr.on_link_restored(&phone, now + Duration::from_secs(2));
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::Starting);
        assert!(resume_actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                to,
                msg: Message::RoleStart { role: RoleId::Camera, .. }
            } if to == &phone
        )));

        mgr.mark_on(&phone, RoleId::Camera, None);
        assert_eq!(mgr.status(&phone, RoleId::Camera).run, RoleRun::On);
    }

    #[test]
    fn driver_error_gives_failed_with_code() {
        let now = Instant::now();
        let pc = "pc-1".to_owned();
        let mut mgr = RoleManager::new();

        mgr.on_remote_start(&pc, RoleId::Camera, JsonMap::new(), now);
        let actions = mgr.mark_failed(
            &pc,
            RoleId::Camera,
            AppFailure::of(FailureCode::NoPermission),
        );

        let st = mgr.status(&pc, RoleId::Camera);
        assert_eq!(st.run, RoleRun::Failed);
        assert_eq!(
            st.problem.as_ref().map(|p| p.code),
            Some(FailureCode::NoPermission)
        );
        assert!(actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                msg: Message::RoleState {
                    run: RoleRun::Failed,
                    problem: Some(p),
                    ..
                },
                ..
            } if p.code == FailureCode::NoPermission
        )));
    }

    #[test]
    fn use_device_sends_bye_switched_to_previous_computer() {
        let now = Instant::now();
        let pc1 = "pc-1".to_owned();
        let pc2 = "pc-2".to_owned();
        let mut mgr = RoleManager::new();

        assert!(mgr.use_device(&pc1).is_empty());
        mgr.on_remote_start(&pc1, RoleId::Mic, JsonMap::new(), now);
        mgr.mark_on(&pc1, RoleId::Mic, None);

        let actions = mgr.use_device(&pc2);
        assert_eq!(mgr.active_device(), Some(&pc2));
        assert_eq!(mgr.status(&pc1, RoleId::Mic).run, RoleRun::Off);
        assert!(actions.iter().any(|a| matches!(
            a,
            RoleAction::Send {
                to,
                msg: Message::Bye { why: ByeReason::Switched }
            } if to == &pc1
        )));
    }
}
