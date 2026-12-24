//! Whether the cursor stands in something that takes text.

/// None when this system does not say.
pub fn takes_text() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        windows_field()
    }
    #[cfg(target_os = "macos")]
    {
        mac_field()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
fn windows_field() -> Option<bool> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_DocumentControlTypeId,
        UIA_EditControlTypeId, UIA_ValuePatternId,
    };
    // SAFETY: plain COM calls on this thread; every object is released when it goes out of scope.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let e = a.GetFocusedElement().ok()?;
        let kind = e.CurrentControlType().ok()?;
        let value = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId);
        let locked = value
            .and_then(|v| v.CurrentIsReadOnly())
            .is_ok_and(|b| b.as_bool());
        let text = kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId;
        Some(text && !locked)
    }
}

#[cfg(target_os = "macos")]
fn mac_field() -> Option<bool> {
    use crate::media::screen::macos::{attribute, everything};
    let at = attribute(&*everything()?, "AXFocusedUIElement")?;
    let role = attribute(&at, "AXRole")?;
    let role = role
        .downcast::<objc2_foundation::NSString>()
        .ok()?
        .to_string();
    Some(matches!(
        role.as_str(),
        "AXTextField" | "AXTextArea" | "AXComboBox" | "AXSearchField" | "AXWebArea"
    ))
}
