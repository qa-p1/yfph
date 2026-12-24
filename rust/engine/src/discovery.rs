use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use yfph_core::error::CoreError;
use yfph_core::model::{DeviceKind, FoundDevice, Me};
use yfph_core::offer::local_addrs;
use yfph_core::PROTOCOL;

/// DNS-SD service type announced by yfph computers.
pub const SERVICE_TYPE: &str = "_yfph._tcp.local.";

const IFACE_POLL_INTERVAL: Duration = Duration::from_secs(2);
const STOP_POLL_SLICE: Duration = Duration::from_millis(100);

struct AnnouncerState {
    session: Option<String>,
    addrs: Vec<IpAddr>,
    fullname: String,
    current_info: ServiceInfo,
}

/// Announces this computer on `_yfph._tcp.local.` via mDNS-SD and keeps addresses updated
/// when network interfaces come up or change.
pub struct Announcer {
    daemon: ServiceDaemon,
    me: Me,
    port: u16,
    state: Arc<Mutex<AnnouncerState>>,
    stop: Arc<AtomicBool>,
    watcher: Option<JoinHandle<()>>,
}

impl Announcer {
    /// Starts announcing `_yfph._tcp.local.` for `me` on `port` (initially without a pairing session).
    pub fn start(me: Me, port: u16) -> Result<Self, CoreError> {
        let addrs = initial_addrs();
        Self::start_with_addrs(me, port, addrs, true)
    }

    fn start_with_addrs(
        me: Me,
        port: u16,
        addrs: Vec<IpAddr>,
        watch_interfaces: bool,
    ) -> Result<Self, CoreError> {
        let daemon = ServiceDaemon::new()
            .map_err(|e| CoreError::Protocol(format!("mdns daemon start failed: {e}")))?;
        let _ = daemon.set_ip_check_interval(5);

        let info = build_service_info(&me, port, &addrs, None, true)?;
        let fullname = info.get_fullname().to_owned();
        daemon
            .register(info.clone())
            .map_err(|e| CoreError::Protocol(format!("mdns register failed: {e}")))?;

        let state = Arc::new(Mutex::new(AnnouncerState {
            session: None,
            addrs,
            fullname,
            current_info: info,
        }));
        let stop = Arc::new(AtomicBool::new(false));

        let watcher = if watch_interfaces {
            let daemon_bg = daemon.clone();
            let me_bg = me.clone();
            let state_bg = Arc::clone(&state);
            let stop_bg = Arc::clone(&stop);
            Some(thread::spawn(move || {
                let slices = (IFACE_POLL_INTERVAL.as_millis() / STOP_POLL_SLICE.as_millis()).max(1);
                while !stop_bg.load(Ordering::Relaxed) {
                    for _ in 0..slices {
                        if stop_bg.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(STOP_POLL_SLICE);
                    }
                    let next = initial_addrs();
                    let _ = apply_addrs_update(&daemon_bg, &me_bg, port, &state_bg, next);
                }
            }))
        } else {
            None
        };

        Ok(Self {
            daemon,
            me,
            port,
            state,
            stop,
            watcher,
        })
    }

    /// Sets or clears the pairing `s=<session>` TXT property (present only while pairing is open).
    pub fn set_session(&self, session: Option<&str>) -> Result<(), CoreError> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.session = session
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let info = build_service_info(
            &self.me,
            self.port,
            &guard.addrs,
            guard.session.as_deref(),
            true,
        )?;
        self.daemon
            .register(info.clone())
            .map_err(|e| CoreError::Protocol(format!("mdns session update failed: {e}")))?;
        guard.fullname = info.get_fullname().to_owned();
        guard.current_info = info;
        Ok(())
    }

    /// Re-announces the service if the set of local interface addresses changed.
    /// Returns `Ok(true)` when the announcement was updated with new addresses.
    pub fn refresh_addrs(&self, addrs: Vec<IpAddr>) -> Result<bool, CoreError> {
        apply_addrs_update(&self.daemon, &self.me, self.port, &self.state, addrs)
    }

    /// Returns a snapshot of the currently registered [`ServiceInfo`].
    pub fn current_service_info(&self) -> ServiceInfo {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.current_info.clone()
    }
}

impl Drop for Announcer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.watcher.take() {
            let _ = handle.join();
        }
        let fullname = {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.fullname.clone()
        };
        let _ = self.daemon.unregister(&fullname);
        let _ = self.daemon.shutdown();
    }
}

fn apply_addrs_update(
    daemon: &ServiceDaemon,
    me: &Me,
    port: u16,
    state: &Arc<Mutex<AnnouncerState>>,
    addrs: Vec<IpAddr>,
) -> Result<bool, CoreError> {
    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.addrs == addrs {
        return Ok(false);
    }
    guard.addrs = addrs;
    let info = build_service_info(me, port, &guard.addrs, guard.session.as_deref(), true)?;
    daemon
        .register(info.clone())
        .map_err(|e| CoreError::Protocol(format!("mdns addr refresh failed: {e}")))?;
    guard.fullname = info.get_fullname().to_owned();
    guard.current_info = info;
    Ok(true)
}

fn initial_addrs() -> Vec<IpAddr> {
    let mut addrs = local_addrs();
    if addrs.is_empty() {
        addrs.push(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    addrs
}

/// Builds the `_yfph._tcp.local.` TXT record map (`id`, `name`, `kind`, `v=1`, and optional `s`).
pub fn build_txt_properties(me: &Me, session: Option<&str>) -> HashMap<String, String> {
    let mut props = HashMap::with_capacity(5);
    props.insert("id".to_owned(), me.id.clone());
    props.insert("name".to_owned(), me.name.clone());
    props.insert("kind".to_owned(), device_kind_wire(me.kind).to_owned());
    props.insert("v".to_owned(), PROTOCOL.to_string());
    if let Some(s) = session.filter(|s| !s.is_empty()) {
        props.insert("s".to_owned(), s.to_owned());
    }
    props
}

/// Builds an mDNS [`ServiceInfo`] for `_yfph._tcp.local.`.
pub fn build_service_info(
    me: &Me,
    port: u16,
    addrs: &[IpAddr],
    session: Option<&str>,
    auto_addr: bool,
) -> Result<ServiceInfo, CoreError> {
    let instance_raw = if me.name.trim().is_empty() {
        me.id.as_str()
    } else {
        me.name.as_str()
    };
    let instance = truncate_utf8(instance_raw, 60);
    let host_label = sanitize_host_label(&me.id);
    let hostname = format!("yfph-{host_label}.local.");
    let props = build_txt_properties(me, session);

    let info = ServiceInfo::new(SERVICE_TYPE, instance, &hostname, addrs, port, props)
        .map_err(|e| CoreError::Protocol(format!("invalid mdns service info: {e}")))?;
    Ok(if auto_addr {
        info.enable_addr_auto()
    } else {
        info
    })
}

fn device_kind_wire(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Windows => "windows",
        DeviceKind::Macos => "macos",
        DeviceKind::Linux => "linux",
        DeviceKind::Android => "android",
        DeviceKind::Ios => "ios",
    }
}

fn sanitize_host_label(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(32)
        .collect();
    if clean.is_empty() {
        "device".to_owned()
    } else {
        clean.to_ascii_lowercase()
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Looks for other computers with yfph on this network.
pub struct Finder {
    daemon: ServiceDaemon,
    found: Arc<Mutex<HashMap<String, FoundDevice>>>,
}

impl Finder {
    pub fn start() -> Option<Self> {
        let daemon = ServiceDaemon::new().ok()?;
        let events = daemon.browse(SERVICE_TYPE).ok()?;
        let found = Arc::new(Mutex::new(HashMap::new()));
        let all = Arc::clone(&found);
        thread::spawn(move || {
            while let Ok(e) = events.recv() {
                let mut g = all.lock().unwrap_or_else(|e| e.into_inner());
                match e {
                    ServiceEvent::ServiceResolved(info) => {
                        let text = |k| info.get_property_val_str(k).unwrap_or_default();
                        let f = found_device(
                            text("id"),
                            text("name"),
                            text("kind"),
                            text("s"),
                            info.get_addresses()
                                .iter()
                                .map(ToString::to_string)
                                .collect(),
                            info.get_port(),
                        );
                        if let Some(f) = f {
                            g.insert(info.get_fullname().to_owned(), f);
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, name) => {
                        g.remove(&name);
                    }
                    _ => {}
                }
            }
        });
        Some(Self { daemon, found })
    }

    pub fn found(&self) -> Vec<FoundDevice> {
        let g = self.found.lock().unwrap_or_else(|e| e.into_inner());
        let mut all: Vec<_> = g.values().cloned().collect();
        all.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        all
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

fn found_device(
    id: &str,
    name: &str,
    kind: &str,
    session: &str,
    mut addresses: Vec<String>,
    port: u16,
) -> Option<FoundDevice> {
    if id.is_empty() || addresses.is_empty() {
        return None;
    }
    // Addresses of the first kind are the short ones, which always work at home.
    addresses.sort_by_key(|a| a.contains(':'));
    Some(FoundDevice {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: serde_json::from_value(serde_json::Value::String(kind.to_owned())).ok()?,
        addresses,
        port,
        session: (!session.is_empty()).then(|| session.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_me() -> Me {
        Me {
            id: "pc-42".into(),
            name: "Desk PC".into(),
            kind: DeviceKind::Linux,
            can: Vec::new(),
        }
    }

    #[test]
    fn txt_properties_include_session_only_when_set() {
        let me = sample_me();

        let idle = build_txt_properties(&me, None);
        assert_eq!(idle.get("id").map(String::as_str), Some("pc-42"));
        assert_eq!(idle.get("name").map(String::as_str), Some("Desk PC"));
        assert_eq!(idle.get("kind").map(String::as_str), Some("linux"));
        assert_eq!(idle.get("v").map(String::as_str), Some("1"));
        assert!(!idle.contains_key("s"));

        let pairing = build_txt_properties(&me, Some("sess-abc"));
        assert_eq!(pairing.get("s").map(String::as_str), Some("sess-abc"));
    }

    #[test]
    fn announcer_updates_session_and_adds_new_network_card_to_announcement() {
        let me = sample_me();
        let initial_ip: IpAddr = "192.168.1.10".parse().expect("ip");
        let added_ip: IpAddr = "10.0.0.25".parse().expect("ip");

        let announcer = Announcer::start_with_addrs(me, 47110, vec![initial_ip], false)
            .expect("start announcer");

        let info0 = announcer.current_service_info();
        assert_eq!(info0.get_type(), SERVICE_TYPE);
        assert_eq!(info0.get_property_val_str("id"), Some("pc-42"));
        assert_eq!(info0.get_property_val_str("v"), Some("1"));
        assert_eq!(info0.get_property_val_str("s"), None);
        assert!(info0
            .get_addresses_v4()
            .contains(&Ipv4Addr::new(192, 168, 1, 10)));

        // Setting session adds `s=<session>` TXT property; clearing removes it.
        announcer
            .set_session(Some("pair-session-1"))
            .expect("set session");
        assert_eq!(
            announcer.current_service_info().get_property_val_str("s"),
            Some("pair-session-1")
        );

        announcer.set_session(None).expect("clear session");
        assert_eq!(
            announcer.current_service_info().get_property_val_str("s"),
            None
        );

        // Unchanged addresses do not trigger re-registration.
        assert!(!announcer
            .refresh_addrs(vec![initial_ip])
            .expect("refresh unchanged"));

        // A new network card appearing later is added to the announcement.
        assert!(announcer
            .refresh_addrs(vec![initial_ip, added_ip])
            .expect("refresh with new card"));
        let info_updated = announcer.current_service_info();
        let v4s = info_updated.get_addresses_v4();
        assert!(v4s.contains(&Ipv4Addr::new(192, 168, 1, 10)));
        assert!(v4s.contains(&Ipv4Addr::new(10, 0, 0, 25)));
    }
}
