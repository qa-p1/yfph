//! A notification of the system, for what happens while the window is closed.

/// Shows it. Nothing happens where the system or the person does not want any.
pub fn show(title: &str, text: &str) {
    let (title, text) = (title.to_owned(), text.to_owned());
    std::thread::spawn(move || {
        if let Err(e) = system::show(&title, &text) {
            log::info!("notification: {e}");
        }
    });
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use zbus::blocking::Connection;
    use zbus::zvariant::Value;

    pub fn show(title: &str, text: &str) -> Result<(), String> {
        let c = Connection::session().map_err(|e| e.to_string())?;
        // The body may hold simple marks, so signs of them are written out.
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let hints: HashMap<&str, Value<'_>> = HashMap::from([("desktop-entry", "yfph".into())]);
        let actions: Vec<&str> = Vec::new();
        c.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &("yfph", 0u32, "yfph", title, text, actions, hints, -1i32),
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "macos")]
mod system {
    pub fn show(title: &str, text: &str) -> Result<(), String> {
        // The words are given as arguments, so nothing in them can be run.
        let script =
            "on run a\ndisplay notification (item 2 of a) with title (item 1 of a)\nend run";
        crate::apps::audio::tool("osascript", &["-e", script, title, text]).map(|_| ())
    }
}

#[cfg(target_os = "windows")]
mod system {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::UI::Notifications::{
        ToastNotification, ToastNotificationManager, ToastTemplateType,
    };

    const NAME: &str = "yfph";

    pub fn show(title: &str, text: &str) -> Result<(), String> {
        // Windows shows notifications of apps that it knows by name.
        let wide: Vec<u16> = NAME.encode_utf16().chain([0]).collect();
        // SAFETY: the text ends with a zero and its length in bytes is right.
        let _ = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(format!(r"Software\Classes\AppUserModelId\{NAME}")),
                &HSTRING::from("DisplayName"),
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                (wide.len() * 2) as u32,
            )
        };
        let go = || -> windows::core::Result<()> {
            let xml = ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02)?;
            let lines = xml.GetElementsByTagName(&HSTRING::from("text"))?;
            for (i, t) in [title, text].into_iter().enumerate() {
                let node = xml.CreateTextNode(&HSTRING::from(t))?;
                lines.Item(i as u32)?.AppendChild(&node)?;
            }
            let toast = ToastNotification::CreateToastNotification(&xml)?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAME))?.Show(&toast)
        };
        go().map_err(|e| e.message())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod system {
    pub fn show(_: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}
