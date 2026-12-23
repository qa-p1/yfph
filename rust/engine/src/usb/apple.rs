//! Apple usbmuxd / iPhone USB tunnel address discovery helper (K1).

/// Standard usbmuxd control endpoint per OS.
pub fn usbmuxd_endpoint() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "127.0.0.1:27015"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "/var/run/usbmuxd"
    }
}

/// Checks whether the local Apple USB multiplexing service appears available.
pub fn usbmuxd_available() -> bool {
    #[cfg(target_os = "windows")]
    {
        std::net::TcpStream::connect_timeout(
            &"127.0.0.1:27015"
                .parse()
                .unwrap_or_else(|_| std::net::SocketAddr::from(([127, 0, 0, 1], 27015))),
            std::time::Duration::from_millis(80),
        )
        .is_ok()
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::path::Path::new("/var/run/usbmuxd").exists()
    }
}
