//! The calls themselves. UIKit's are main-thread only: each takes the main thread's marker and does
//! nothing without it (the game calls them from its event loop, on the main thread).
use horizon_client_input::gamepad::{Button, GlyphStyle, PadState};
use objc2::mutability::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id};
use objc2_foundation::{MainThreadMarker, NSArray, NSDictionary, NSString, NSURL};
use objc2_game_controller::{
    GCController, GCControllerButtonInput, GCControllerDirectionPad, GCDevice,
};
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication,
    UIDocumentPickerDelegate, UIDocumentPickerMode, UIDocumentPickerViewController,
    UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIInterfaceOrientationMask, UIPasteboard,
    UIView, UIViewController, UIWindow, UIWindowScene, UIWindowSceneGeometryPreferencesIOS,
};
use std::cell::RefCell;

/// UIKit's UIEdgeInsets uses CGFloat, which is f64 on the 64-bit iOS targets
/// supported by Horizon. This local C representation avoids depending on the
/// unavailable objc2-core-foundation feature in objc2-ui-kit 0.2.2.
#[repr(C)]
struct UiEdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

unsafe impl objc2::encode::Encode for UiEdgeInsets {
    const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct(
        "UIEdgeInsets",
        &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING],
    );
}

/// Ask the active UIWindowScene to rotate the app's window.
///
/// This is intentionally a scene-geometry request rather than a UIDevice KVC
/// orientation write. iOS 15 has no public scene-geometry request API; on that
/// version we leave rotation to the device's normal orientation changes.
pub fn set_interface_orientation(
    view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>,
    orientation: super::InterfaceOrientation,
) -> bool {
    let (Some(mtm), Some(view_controller)) = (MainThreadMarker::new(), view_controller) else {
        return false;
    };
    // SAFETY: winit supplies the live root controller, and UIKit calls run on its main thread.
    let view_controller: &UIViewController = unsafe { view_controller.cast().as_ref() };
    if !view_controller.respondsToSelector(objc2::sel!(
        setNeedsUpdateOfSupportedInterfaceOrientations
    )) {
        return false;
    }
    let Some(view) = view_controller.view() else {
        return false;
    };
    let Some(window) = view.window() else {
        return false;
    };
    let Some(scene) = window.windowScene() else {
        return false;
    };
    if !scene.respondsToSelector(objc2::sel!(
        requestGeometryUpdateWithPreferences:errorHandler:
    )) {
        return false;
    }

    view_controller.setNeedsUpdateOfSupportedInterfaceOrientations();
    let mask = match orientation {
        super::InterfaceOrientation::Portrait => UIInterfaceOrientationMask::Portrait,
        super::InterfaceOrientation::Landscape => UIInterfaceOrientationMask::Landscape,
    };
    // SAFETY: this initializer is available on iOS 16+, checked above via the
    // scene's geometry-request selector; the mask contains a valid orientation.
    let preferences = unsafe {
        UIWindowSceneGeometryPreferencesIOS::initWithInterfaceOrientations(mtm.alloc(), mask)
    };
    scene.requestGeometryUpdateWithPreferences_errorHandler(&preferences, None);
    true
}

/// Read the root view's unobscured region. UIKit reports these values in points;
/// the HUD layer converts them to its own logical coordinate space.
pub fn safe_area_insets(view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>) -> [f32; 4] {
    let (Some(_mtm), Some(view_controller)) = (MainThreadMarker::new(), view_controller) else {
        return [0.0; 4];
    };
    // SAFETY: winit supplies the live root controller, and this function has
    // verified that it is running on UIKit's main thread.
    let view_controller: &UIViewController = unsafe { view_controller.cast().as_ref() };
    let Some(view) = view_controller.view() else {
        return [0.0; 4];
    };
    // SAFETY: UIKit returns UIEdgeInsets, a four-CGFloat C struct. On the
    // arm64 iOS target its layout and Objective-C encoding match UiEdgeInsets.
    let insets: UiEdgeInsets = unsafe { objc2::msg_send![&*view, safeAreaInsets] };
    [
        insets.top as f32,
        insets.left as f32,
        insets.bottom as f32,
        insets.right as f32,
    ]
}

pub fn open_url(url: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    // Safety: a valid NSString; URLWithString returns nil for a malformed URL.
    let Some(url) = (unsafe { NSURL::URLWithString(&NSString::from_str(url)) }) else {
        return false;
    };
    let app = UIApplication::sharedApplication(mtm);
    let options = NSDictionary::<NSString, AnyObject>::new();
    // Safety: the main thread, a valid URL and an empty options dictionary; no completion block.
    unsafe { app.openURL_options_completionHandler(&url, &options, None) };
    true
}

pub fn copy_text(text: &str) {
    // Safety: the general pasteboard is thread-safe; setString copies the string.
    unsafe { UIPasteboard::generalPasteboard().setString(Some(&NSString::from_str(text))) };
}

pub fn pasted_text() -> Option<String> {
    // Safety: as above; string returns nil when the pasteboard holds no text.
    unsafe { UIPasteboard::generalPasteboard().string() }.map(|s| s.to_string())
}

thread_local! {
    /// The picker keeps its delegate weakly; retain it until its result is consumed.
    static DOCUMENT_PICKER_DELEGATE: RefCell<Option<Retained<HmodPickerDelegate>>> = const { RefCell::new(None) };
    static DOCUMENT_PICKER_RESULT: RefCell<Option<super::DocumentPickerResult>> = const { RefCell::new(None) };
}

declare_class!(
    struct HmodPickerDelegate;

    unsafe impl ClassType for HmodPickerDelegate {
        type Super = NSObject;
        type Mutability = MainThreadOnly;
        const NAME: &'static str = "HorizonHmodPickerDelegate";
    }

    impl DeclaredClass for HmodPickerDelegate {
        type Ivars = ();
    }

    unsafe impl NSObjectProtocol for HmodPickerDelegate {}

    unsafe impl UIDocumentPickerDelegate for HmodPickerDelegate {
        #[method(documentPicker:didPickDocumentsAtURLs:)]
        fn documentPicker_didPickDocumentsAtURLs(
            &self,
            _controller: &UIDocumentPickerViewController,
            urls: &NSArray<NSURL>,
        ) {
            // SAFETY: UIKit invokes this delegate on the main thread; the picker supplies
            // an NSArray of valid NSURL objects for the selected document.
            let path = unsafe {
                urls.firstObject()
                    .and_then(|url| url.path())
                    .map(|path| std::path::PathBuf::from(path.to_string()))
            };
            DOCUMENT_PICKER_RESULT.with_borrow_mut(|result| {
                *result = Some(match path {
                    Some(path) => super::DocumentPickerResult::Selected(path),
                    None => super::DocumentPickerResult::Failed(
                        "The selected document did not provide a local file path.".into(),
                    ),
                });
            });
        }

        #[method(documentPickerWasCancelled:)]
        fn documentPickerWasCancelled(&self, _controller: &UIDocumentPickerViewController) {
            DOCUMENT_PICKER_RESULT.with_borrow_mut(|result| {
                *result = Some(super::DocumentPickerResult::Cancelled);
            });
        }
    }
);

impl HmodPickerDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(());
        // SAFETY: NSObject's init is the designated initializer for this delegate.
        unsafe { msg_send_id![super(this), init] }
    }
}

#[allow(deprecated)]
pub fn pick_hmod(view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>) -> bool {
    let (Some(mtm), Some(view_controller)) = (MainThreadMarker::new(), view_controller) else {
        return false;
    };
    // SAFETY: winit supplies the live root view controller for the active iOS window.
    let view_controller: &UIViewController = unsafe { view_controller.cast().as_ref() };
    let allowed_types = NSArray::from_id_slice(&[NSString::from_str("public.data")]);
    // Import mode gives the app a sandboxed copy, avoiding long-lived security-scoped URLs.
    let picker = unsafe {
        UIDocumentPickerViewController::initWithDocumentTypes_inMode(
            mtm.alloc(),
            &allowed_types,
            UIDocumentPickerMode::Import,
        )
    };
    let delegate = HmodPickerDelegate::new(mtm);
    // SAFETY: the picker and delegate are alive, and all UIKit calls run on the main thread.
    unsafe {
        picker.setAllowsMultipleSelection(false);
        picker.setShouldShowFileExtensions(true);
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    }
    DOCUMENT_PICKER_RESULT.with_borrow_mut(|result| *result = None);
    DOCUMENT_PICKER_DELEGATE.with_borrow_mut(|slot| *slot = Some(delegate));
    // SAFETY: called on the main thread with a live presenter and picker.
    unsafe { view_controller.presentViewController_animated_completion(&picker, true, None) };
    true
}

pub fn take_document_picker_result() -> Option<super::DocumentPickerResult> {
    let result = DOCUMENT_PICKER_RESULT.with_borrow_mut(Option::take);
    if result.is_some() {
        DOCUMENT_PICKER_DELEGATE.with_borrow_mut(|slot| *slot = None);
    }
    result
}

thread_local! {
    /// One generator, kept so the engine stays prepared between taps.
    static HAPTICS: RefCell<Option<Retained<UIImpactFeedbackGenerator>>> = const { RefCell::new(None) };
}

#[allow(deprecated)]
pub fn haptic(strength: f32) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    HAPTICS.with_borrow_mut(|generator| {
        let generator = generator.get_or_insert_with(|| {
            // Safety: the main thread; initWithStyle is deprecated in name only (iOS 17 adds a
            // view-bound initializer), and the generator works unattached.
            unsafe {
                UIImpactFeedbackGenerator::initWithStyle(mtm.alloc(), UIImpactFeedbackStyle::Medium)
            }
        });
        // Safety: the main thread and a live generator.
        unsafe {
            generator.impactOccurredWithIntensity(f64::from(strength.clamp(0.0, 1.0)) as _);
            generator.prepare();
        }
    });
}

pub fn alert(
    view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>,
    title: &str,
    message: &str,
) {
    let (Some(mtm), Some(view_controller)) = (MainThreadMarker::new(), view_controller) else {
        return;
    };
    // Safety: winit's handle points at the window's live root UIViewController.
    let view_controller: &UIViewController = unsafe { view_controller.cast().as_ref() };
    // Safety: the main thread; the strings are copied; no handler block.
    unsafe {
        let alert = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str(title)),
            Some(&NSString::from_str(message)),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        let ok = UIAlertAction::actionWithTitle_style_handler(
            Some(&NSString::from_str("OK")),
            UIAlertActionStyle::Default,
            None,
            mtm,
        );
        alert.addAction(&ok);
        view_controller.presentViewController_animated_completion(&alert, true, None);
    }
}

pub fn controller() -> Option<(PadState, GlyphStyle)> {
    // Safety: GameController's polling getters are safe to call from the main thread, which
    // the game's loop is; every object returned is retained.
    unsafe {
        let controller =
            GCController::current().or_else(|| GCController::controllers().firstObject())?;
        let pad = controller.extendedGamepad()?;
        let mut state = PadState::default();
        let mut button = |b: Button, input: &GCControllerButtonInput| {
            state.set(b, input.isPressed());
        };
        button(Button::South, &pad.buttonA());
        button(Button::East, &pad.buttonB());
        button(Button::West, &pad.buttonX());
        button(Button::North, &pad.buttonY());
        button(Button::LeftBumper, &pad.leftShoulder());
        button(Button::RightBumper, &pad.rightShoulder());
        button(Button::Start, &pad.buttonMenu());
        if let Some(options) = pad.buttonOptions() {
            button(Button::Select, &options);
        }
        if let Some(stick) = pad.leftThumbstickButton() {
            button(Button::LeftStick, &stick);
        }
        if let Some(stick) = pad.rightThumbstickButton() {
            button(Button::RightStick, &stick);
        }
        let dpad = pad.dpad();
        button(Button::DPadUp, &dpad.up());
        button(Button::DPadDown, &dpad.down());
        button(Button::DPadLeft, &dpad.left());
        button(Button::DPadRight, &dpad.right());
        let stick = |s: &GCControllerDirectionPad| [s.xAxis().value(), s.yAxis().value()];
        state.left = stick(&pad.leftThumbstick());
        state.right = stick(&pad.rightThumbstick());
        state.triggers = [pad.leftTrigger().value(), pad.rightTrigger().value()];
        let category = controller.productCategory().to_string();
        let style = if category.contains("DualSense") || category.contains("DualShock") {
            GlyphStyle::PlayStation
        } else if category.contains("Switch") || category.contains("Joy-Con") {
            GlyphStyle::Nintendo
        } else {
            GlyphStyle::Xbox
        };
        Some((state, style))
    }
}
