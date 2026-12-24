//! Finds a button, link or field by the name it shows, and presses it.
//!
//! Every system tells screen readers what is in a window, and this asks the same way.

/// What was found.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    /// It was pressed without the mouse.
    Pressed(String),
    /// It has to be clicked here, in points of the desktop.
    At(String, f64, f64),
}

/// Something that can be pressed, or probably can.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub name: String,
    /// It is a button, link, field, tab or menu entry.
    pub able: bool,
}

fn plain(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which of them is meant: the same name first, then one that starts with it, then one that has it.
pub fn best(want: &str, all: &[Thing]) -> Option<usize> {
    let want = plain(want);
    if want.is_empty() {
        return None;
    }
    let rate = |t: &Thing| {
        let n = plain(&t.name);
        // Words that a screen reader adds, like "Send (Ctrl-Enter)", come after.
        let how = if n == want {
            0
        } else if n.starts_with(&format!("{want} ")) {
            1
        } else if format!(" {n} ").contains(&format!(" {want} ")) {
            2
        } else if n.replace(' ', "") == want.replace(' ', "") {
            1
        } else {
            return None;
        };
        Some((how, !t.able, n.len()))
    };
    all.iter()
        .enumerate()
        .filter_map(|(i, t)| rate(t).map(|r| (r, i)))
        .min()
        // A long text that has the word somewhere is not a button.
        .filter(|((how, unable, long), _)| *how < 2 || (!unable && *long < 80))
        .map(|(_, i)| i)
}

/// Presses what is called so in the window in front. None when there is nothing.
pub fn press(name: &str) -> Option<Hit> {
    #[cfg(target_os = "linux")]
    {
        linux::press(name)
    }
    #[cfg(target_os = "windows")]
    {
        windows::press(name)
    }
    #[cfg(target_os = "macos")]
    {
        macos::press(name)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = name;
        None
    }
}

/// Programs only tell what is in them when somebody asks for it, so this is told first.
pub fn get_ready() {
    #[cfg(target_os = "linux")]
    linux::get_ready();
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::OwnedObjectPath;

    use super::{best, Hit, Thing};

    type Place = (String, OwnedObjectPath);
    const A: &str = "org.a11y.atspi.Accessible";
    const ACTIVE: u32 = 1;
    const SHOWING: u32 = 25;

    pub fn get_ready() {
        let on = || -> zbus::Result<()> {
            let c = Connection::session()?;
            let p = Proxy::new(&c, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status")?;
            p.set_property("IsEnabled", true)?;
            Ok(())
        };
        if let Err(e) = on() {
            log::debug!("names of buttons: {e}");
        }
    }

    fn bus() -> zbus::Result<Connection> {
        let c = Connection::session()?;
        let p = Proxy::new(&c, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus")?;
        let at: String = p.call("GetAddress", &())?;
        zbus::blocking::connection::Builder::address(at.as_str())?.build()
    }

    fn at<'a>(c: &Connection, p: &'a Place, what: &'a str) -> zbus::Result<Proxy<'a>> {
        zbus::blocking::proxy::Builder::new(c)
            .destination(p.0.as_str())?
            .path(p.1.as_str())?
            .interface(what)?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
    }

    fn children(c: &Connection, p: &Place) -> Vec<Place> {
        at(c, p, A)
            .and_then(|x| x.call("GetChildren", &()))
            .unwrap_or_default()
    }

    fn has(c: &Connection, p: &Place, state: u32) -> bool {
        let s: Vec<u32> = at(c, p, A)
            .and_then(|x| x.call("GetState", &()))
            .unwrap_or_default();
        s.get((state / 32) as usize)
            .is_some_and(|w| w >> (state % 32) & 1 == 1)
    }

    /// Does what a click would do, where the part offers that.
    fn act(c: &Connection, p: &Place) -> bool {
        let Ok(a) = at(c, p, "org.a11y.atspi.Action") else {
            return false;
        };
        a.get_property("NActions").unwrap_or(0i32) > 0 && a.call("DoAction", &0i32).unwrap_or(false)
    }

    /// The window that is used. Newer programs do not say that of themselves, so there its title or
    /// the name of the program is compared.
    fn front(c: &Connection, root: &Place) -> Option<Place> {
        let label = |p: &Place| -> String {
            let n = at(c, p, A).and_then(|x| x.get_property("Name"));
            n.unwrap_or_default()
        };
        let apps = children(c, root);
        let all: Vec<(usize, Place)> = apps
            .iter()
            .enumerate()
            .flat_map(|(i, a)| children(c, a).into_iter().map(move |w| (i, w)))
            .collect();
        if let Some((_, w)) = all.iter().find(|(_, w)| has(c, w, ACTIVE)) {
            return Some(w.clone());
        }
        let now = crate::apps::current_front_app()?;
        let (title, id) = (now.title.trim(), now.id.to_lowercase());
        let same = |w: &Place| !title.is_empty() && label(w).trim() == title;
        if let Some((_, w)) = all.iter().find(|(_, w)| same(w)) {
            return Some(w.clone());
        }
        let theirs = all.iter().find(|(i, _)| {
            let n = label(&apps[*i]).to_lowercase();
            !n.is_empty() && (id.contains(&n) || now.name.to_lowercase() == n)
        });
        theirs.map(|(_, w)| w.clone())
    }

    pub fn press(name: &str) -> Option<Hit> {
        let c = bus()
            .map_err(|e| log::debug!("names of buttons: {e}"))
            .ok()?;
        let root = (
            "org.a11y.atspi.Registry".to_owned(),
            OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").ok()?,
        );
        let front = front(&c, &root)?;
        let until = Instant::now() + Duration::from_secs(2);
        let mut queue = VecDeque::from([front]);
        let (mut all, mut places) = (Vec::new(), Vec::new());
        while let Some(p) = queue.pop_front() {
            if Instant::now() > until || all.len() > 4_000 {
                break;
            }
            let Ok(x) = at(&c, &p, A) else { continue };
            let label: String = x.get_property("Name").unwrap_or_default();
            if !label.trim().is_empty() {
                let role: String = x.call("GetRoleName", &()).unwrap_or_default();
                let able = [
                    "button", "link", "entry", "menu", "tab", "check", "radio", "combo", "item",
                    "text", "slider",
                ];
                all.push(Thing {
                    name: label,
                    able: able.iter().any(|a| role.contains(a)),
                });
                places.push(p.clone());
            }
            queue.extend(children(&c, &p));
        }
        let i = best(name, &all)?;
        let (thing, mut p) = (all.swap_remove(i), places.swap_remove(i));
        // The name may stand on a label inside of the button.
        for _ in 0..3 {
            if act(&c, &p) {
                return Some(Hit::Pressed(thing.name));
            }
            let up: Option<Place> = at(&c, &p, A)
                .ok()
                .and_then(|x| x.get_property("Parent").ok());
            if thing.able {
                break;
            }
            match up {
                Some(u) => p = u,
                None => break,
            }
        }
        if !has(&c, &p, SHOWING) {
            return None;
        }
        // Places are told of the whole desktop with 0.
        let b: (i32, i32, i32, i32) = at(&c, &p, "org.a11y.atspi.Component")
            .and_then(|x| x.call("GetExtents", &0u32))
            .ok()?;
        (b.2 > 0 && b.3 > 0).then(|| {
            Hit::At(
                thing.name,
                f64::from(b.0) + f64::from(b.2) / 2.0,
                f64::from(b.1) + f64::from(b.3) / 2.0,
            )
        })
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use windows::core::BSTR;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, PropertyConditionFlags,
        PropertyConditionFlags_IgnoreCase, PropertyConditionFlags_MatchSubstring,
        TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
        UIA_ComboBoxControlTypeId, UIA_EditControlTypeId, UIA_HyperlinkControlTypeId,
        UIA_InvokePatternId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
        UIA_NamePropertyId, UIA_RadioButtonControlTypeId, UIA_SplitButtonControlTypeId,
        UIA_TabItemControlTypeId, UIA_TreeItemControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    use super::{best, Hit, Thing};

    pub fn press(name: &str) -> Option<Hit> {
        // The first word finds more than enough, and `best` compares the rest.
        let word = name.split_whitespace().max_by_key(|w| w.len())?;
        // SAFETY: plain COM calls on this thread; every object is released when it goes out of scope.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let a: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let front = a.ElementFromHandle(GetForegroundWindow()).ok()?;
            let flags = PropertyConditionFlags(
                PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0,
            );
            let want = VARIANT::from(BSTR::from(word));
            let c = a
                .CreatePropertyConditionEx(UIA_NamePropertyId, &want, flags)
                .ok()?;
            let found = front.FindAll(TreeScope_Descendants, &c).ok()?;
            let (mut all, mut parts) = (Vec::new(), Vec::new());
            for i in 0..found.Length().ok()?.min(500) {
                let Ok(e) = found.GetElement(i) else { continue };
                if e.CurrentIsOffscreen().is_ok_and(|b| b.as_bool()) {
                    continue;
                }
                let able = [
                    UIA_ButtonControlTypeId,
                    UIA_HyperlinkControlTypeId,
                    UIA_EditControlTypeId,
                    UIA_CheckBoxControlTypeId,
                    UIA_ComboBoxControlTypeId,
                    UIA_ListItemControlTypeId,
                    UIA_MenuItemControlTypeId,
                    UIA_RadioButtonControlTypeId,
                    UIA_SplitButtonControlTypeId,
                    UIA_TabItemControlTypeId,
                    UIA_TreeItemControlTypeId,
                ];
                all.push(Thing {
                    name: e.CurrentName().ok()?.to_string(),
                    able: e.CurrentControlType().is_ok_and(|t| able.contains(&t)),
                });
                parts.push(e);
            }
            let i = best(name, &all)?;
            let (thing, e) = (all.swap_remove(i), parts.swap_remove(i));
            let invoke = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId);
            if invoke.and_then(|p| p.Invoke()).is_ok() {
                return Some(Hit::Pressed(thing.name));
            }
            let r = e.CurrentBoundingRectangle().ok()?;
            Some(Hit::At(
                thing.name,
                f64::from(r.left + r.right) / 2.0,
                f64::from(r.top + r.bottom) / 2.0,
            ))
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    use super::{best, Hit, Thing};
    use crate::media::screen::macos::{app_part, attribute, bounds, do_press, list};

    pub fn press(name: &str) -> Option<Hit> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let app = app_part(app.processIdentifier())?;
        let front = attribute(&app, "AXFocusedWindow").or_else(|| attribute(&app, "AXMainWindow"));
        let mut queue = VecDeque::from([front?]);
        queue.extend(attribute(&app, "AXMenuBar"));
        let until = Instant::now() + Duration::from_secs(2);
        let (mut all, mut parts) = (Vec::new(), Vec::new());
        while let Some(p) = queue.pop_front() {
            if Instant::now() > until || all.len() > 4_000 {
                break;
            }
            let text = |what: &str| {
                attribute(&p, what)
                    .and_then(|v| v.downcast::<NSString>().ok())
                    .map(|s| s.to_string())
                    .filter(|s| !s.trim().is_empty())
            };
            let label = text("AXTitle")
                .or_else(|| text("AXDescription"))
                .or_else(|| text("AXPlaceholderValue"))
                .or_else(|| text("AXValue"));
            if let Some(name) = label {
                let role = text("AXRole").unwrap_or_default();
                let able = [
                    "Button", "Link", "Field", "TextArea", "Menu", "Tab", "Box", "Pop",
                ];
                all.push(Thing {
                    name,
                    able: able.iter().any(|a| role.contains(a)),
                });
                parts.push(p.clone());
            }
            queue.extend(list(&p, "AXChildren"));
        }
        let i = best(name, &all)?;
        let (thing, p) = (all.swap_remove(i), parts.swap_remove(i));
        if do_press(&p) {
            return Some(Hit::Pressed(thing.name));
        }
        let (x, y, w, h) = bounds(&p)?;
        Some(Hit::At(thing.name, x + w / 2.0, y + h / 2.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a window with a button "Send" in front, like
    /// `zenity --question --ok-label Send --text Really`.
    #[test]
    #[ignore = "needs a real window"]
    fn a_real_button_is_pressed() {
        get_ready();
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert_eq!(press("nothing like this"), None);
        let hit = press("send");
        println!("{hit:?}");
        assert!(hit.is_some());
    }

    #[test]
    fn the_right_one_of_many_is_meant() {
        let t = |name: &str, able| Thing {
            name: name.into(),
            able,
        };
        let all = [
            t("Please send me the file by Monday", false),
            t("Send (Ctrl-Enter)", true),
            t("Send later", true),
            t("Discard draft", true),
            t("Send", false),
            t("Sign in", true),
        ];
        assert_eq!(best("send", &all[..4]), Some(2), "the shorter name");
        assert_eq!(best("Send", &all), Some(4));
        assert_eq!(best("signin", &all), Some(5));
        assert_eq!(best("draft", &all), Some(3));
        assert_eq!(best("monday", &all), None, "that is no button");
        assert_eq!((best("cancel", &all), best("", &all)), (None, None));
    }
}
