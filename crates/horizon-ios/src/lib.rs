//! The iOS system calls Horizon makes (UIKit and GameController through objc2): opening links,
//! the pasteboard, haptics, an alert, and game controllers. The game and its libraries forbid
//! unsafe code; these calls are unsafe in objc2's bindings, so they live here, behind safe
//! functions. Each does nothing on other platforms and off the main thread.
use horizon_client_input::gamepad::{GlyphStyle, PadState};
use std::path::PathBuf;

/// The result of the system document picker. A selected URL is an app-owned import copy.
#[derive(Debug)]
pub enum DocumentPickerResult {
    Selected(PathBuf),
    Cancelled,
    Failed(String),
}

#[cfg(target_os = "ios")]
mod ios;

/// The orientation requested for the iPhone app's active window scene.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InterfaceOrientation {
    Portrait,
    Landscape,
}

/// Request an interface orientation for the active iOS window scene.
///
/// Uses UIWindowScene geometry requests on iOS 16 and later. Returns false
/// when the controller/window/scene is unavailable or the OS lacks this API.
pub fn set_interface_orientation(
    view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>,
    orientation: InterfaceOrientation,
) -> bool {
    #[cfg(target_os = "ios")]
    return ios::set_interface_orientation(view_controller, orientation);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (view_controller, orientation);
        false
    }
}

/// Open a link (https://, or `shareddocuments://` for a folder in the Files app). False when it
/// couldn't be asked.
pub fn open_url(url: &str) -> bool {
    #[cfg(target_os = "ios")]
    return ios::open_url(url);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = url;
        false
    }
}

/// Open a folder of the app's Documents in the Files app.
pub fn open_folder(path: &std::path::Path) -> bool {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // The path as a URL: every byte but unreserved ones and slashes percent-encoded.
    let mut url = String::from("shareddocuments://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    open_url(&url)
}

/// Put text on the system pasteboard.
pub fn copy_text(text: &str) {
    #[cfg(target_os = "ios")]
    ios::copy_text(text);
    #[cfg(not(target_os = "ios"))]
    let _ = text;
}

/// The text on the system pasteboard, if any.
pub fn pasted_text() -> Option<String> {
    #[cfg(target_os = "ios")]
    return ios::pasted_text();
    #[cfg(not(target_os = "ios"))]
    None
}

/// A tap of the haptic engine, 0..1 strong.
pub fn haptic(strength: f32) {
    #[cfg(target_os = "ios")]
    ios::haptic(strength);
    #[cfg(not(target_os = "ios"))]
    let _ = strength;
}

/// A message with an OK button over the app, from its window's view controller (winit's
/// `UiKitWindowHandle::ui_view_controller`).
pub fn alert(
    view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>,
    title: &str,
    message: &str,
) {
    #[cfg(target_os = "ios")]
    ios::alert(view_controller, title, message);
    #[cfg(not(target_os = "ios"))]
    let _ = (view_controller, title, message);
}

/// Read the live UIKit safe-area insets in points, ordered as top, left, bottom, right.
/// The launcher converts them to HUD units using the window's native scale and GUI scale.
pub fn safe_area_insets(view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>) -> [f32; 4] {
    #[cfg(target_os = "ios")]
    return ios::safe_area_insets(view_controller);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = view_controller;
        [0.0; 4]
    }
}

/// Present the system Files picker for a single document. The app copies the selected item
/// into its sandbox before returning the URL, so callers do not retain external file access.
pub fn pick_hmod(view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>) -> bool {
    #[cfg(target_os = "ios")]
    return ios::pick_hmod(view_controller);
    #[cfg(not(target_os = "ios"))]
    {
        let _ = view_controller;
        false
    }
}

/// Take a completed system document-picker result, if one is waiting.
pub fn take_document_picker_result() -> Option<DocumentPickerResult> {
    #[cfg(target_os = "ios")]
    return ios::take_document_picker_result();
    #[cfg(not(target_os = "ios"))]
    None
}

/// The game controller last connected (Bluetooth or MFi), as the pad state the game reads, and
/// its button glyphs.
pub fn controller() -> Option<(PadState, GlyphStyle)> {
    #[cfg(target_os = "ios")]
    return ios::controller();
    #[cfg(not(target_os = "ios"))]
    None
}
