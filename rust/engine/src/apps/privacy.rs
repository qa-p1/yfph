//! Which app uses the camera or microphone, from the list Windows keeps for its privacy page.

/// `what` is `webcam` or `microphone`.
#[cfg(target_os = "windows")]
pub fn app_using(what: &str) -> Option<String> {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        RRF_RT_REG_QWORD,
    };

    fn children(path: &str) -> Vec<String> {
        let mut key = HKEY::default();
        let mut names = Vec::new();
        // SAFETY: every buffer outlives its call and its length is passed along.
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                KEY_READ,
                &mut key,
            ) != ERROR_SUCCESS
            {
                return names;
            }
            for i in 0.. {
                let mut name = [0u16; 512];
                let mut len = name.len() as u32;
                let r = RegEnumKeyExW(
                    key,
                    i,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                );
                if r != ERROR_SUCCESS {
                    break;
                }
                names.push(String::from_utf16_lossy(&name[..len as usize]));
            }
            let _ = RegCloseKey(key);
        }
        names
    }

    fn stopped(path: &str) -> Option<u64> {
        let mut v = 0u64;
        let mut size = 8u32;
        // SAFETY: `v` is eight bytes, as asked for.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                &HSTRING::from("LastUsedTimeStop"),
                RRF_RT_REG_QWORD,
                None,
                Some(std::ptr::from_mut(&mut v).cast()),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then_some(v)
    }

    let base = format!(
        r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{what}"
    );
    let free = format!(r"{base}\NonPackaged");
    let programs = children(&free).into_iter().map(|n| {
        let name = n
            .rsplit('#')
            .next()
            .unwrap_or(&n)
            .trim_end_matches(".exe")
            .to_owned();
        (format!(r"{free}\{n}"), name)
    });
    let store = children(&base)
        .into_iter()
        .filter(|n| n != "NonPackaged")
        .map(|n| {
            let name = n
                .split('_')
                .next()
                .unwrap_or(&n)
                .rsplit('.')
                .next()
                .unwrap_or(&n);
            (format!(r"{base}\{n}"), name.to_owned())
        });
    programs
        .chain(store)
        .filter(|(_, name)| !name.to_lowercase().starts_with("yfph"))
        .find(|(path, _)| stopped(path) == Some(0))
        .map(|(_, name)| nice(&name))
}

/// `ms-teams` becomes `Teams`, `chrome` becomes `Chrome`.
pub fn nice(name: &str) -> String {
    let known = match name.to_lowercase().as_str() {
        "msteams" | "ms-teams" | "teams" => "Teams",
        "obs64" | "obs32" | "obs" => "OBS",
        "msedge" => "Edge",
        "windowscamera" => "Camera",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    let mut c = name.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}
