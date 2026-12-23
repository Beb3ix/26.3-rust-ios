//! The calls themselves. UIKit's are main-thread only: each takes the main thread's marker and does
//! nothing without it (the game calls them from its event loop, on the main thread).
use horizon_client_input::gamepad::{Button, GlyphStyle, PadState};
use objc2::mutability::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id};
use objc2_foundation::{MainThreadMarker, NSArray, NSDictionary, NSString, NSURL};
use objc2_game_controller::{
    GCController, GCControllerButtonInput, GCControllerDirectionPad, GCDevice,
};
use objc2_ui_kit::{
    UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication,
    UIDocumentPickerDelegate, UIDocumentPickerMode, UIDocumentPickerViewController,
    UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIPasteboard, UIViewController,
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

/// Configure AVAudioSession for full-duplex game audio and voice chat.
/// The microphone permission prompt is triggered by the first CoreAudio input stream
/// after this category is active; NSMicrophoneUsageDescription is in Info.plist.
pub fn prepare_voice_audio_session() -> Result<(), String> {
    let Some(_mtm) = MainThreadMarker::new() else {
        return Err("voice audio session must be configured on the iOS main thread".into());
    };
    let class = AnyClass::get("AVAudioSession")
        .ok_or_else(|| "AVAudioSession is unavailable on this iOS device".to_string())?;

    // SAFETY: AVAudioSession is a process-wide singleton. The retained object is
    // used only for public AVFAudio methods on the main thread.
    let session: Retained<AnyObject> = unsafe { msg_send_id![class, sharedInstance] };
    let category = NSString::from_str("AVAudioSessionCategoryPlayAndRecord");
    let mode = NSString::from_str("AVAudioSessionModeVoiceChat");
    // AVAudioSessionCategoryOptionAllowBluetooth (1 << 2) and
    // AVAudioSessionCategoryOptionDefaultToSpeaker (1 << 3).
    let options = (1usize << 2) | (1usize << 3);

    // SAFETY: These are public AVAudioSession selectors. The NSString values are
    // retained for the duration of the call; a null NSError** intentionally
    // declines the optional diagnostic object.
    let category_set: bool = unsafe {
        objc2::msg_send![
            &*session,
            setCategory: &*category,
            mode: &*mode,
            options: options,
            error: std::ptr::null_mut::<*mut AnyObject>()
        ]
    };
    if !category_set {
        return Err("iOS rejected the PlayAndRecord / VoiceChat audio category".into());
    }

    // SAFETY: setActive:error: is a public AVAudioSession API. Activation happens
    // on the main thread before CPAL creates its RemoteIO input stream.
    let activated: bool = unsafe {
        objc2::msg_send![
            &*session,
            setActive: true,
            error: std::ptr::null_mut::<*mut AnyObject>()
        ]
    };
    if !activated {
        return Err("iOS could not activate the voice audio session".into());
    }
    Ok(())
}

/// Ask the active iOS window scene to rotate the game to landscape.
/// This uses UIWindowScene's public geometry API (iOS 16+), not UIDevice KVC.
pub fn force_game_landscape(view_controller: Option<std::ptr::NonNull<std::ffi::c_void>>) {
    let (Some(_mtm), Some(view_controller)) = (MainThreadMarker::new(), view_controller) else {
        eprintln!(
            "Horizon: cannot request landscape orientation without the active UIKit view controller"
        );
        return;
    };

    // SAFETY: winit supplies the live root controller; all UIKit access is on the main thread.
    let view_controller: &UIViewController = unsafe { view_controller.cast().as_ref() };
    let Some(view) = view_controller.view() else {
        eprintln!("Horizon: UIKit view controller has no view; landscape request skipped");
        return;
    };
    // UIWindow and UIWindowScene are obtained from the active view, not guessed via a global scene.
    let window: Option<Retained<AnyObject>> = unsafe { objc2::msg_send_id![&*view, window] };
    let Some(window) = window else {
        eprintln!("Horizon: active UIKit view is not attached to a window");
        return;
    };
    let scene: Option<Retained<AnyObject>> = unsafe { objc2::msg_send_id![&*window, windowScene] };
    let Some(scene) = scene else {
        eprintln!("Horizon: active window has no UIWindowScene");
        return;
    };

    // The geometry preferences API was introduced in iOS 16. Keep iOS 15 launchable.
    let Some(preferences_class) = AnyClass::get("UIWindowSceneGeometryPreferencesIOS") else {
        eprintln!("Horizon: landscape scene requests require iOS 16 or later");
        return;
    };
    // UIInterfaceOrientationMaskLandscape = LandscapeLeft (1 << 3) | LandscapeRight (1 << 4).
    let allocated: objc2::rc::Allocated<AnyObject> =
        unsafe { objc2::msg_send_id![preferences_class, alloc] };
    let preferences: Retained<AnyObject> =
        unsafe { objc2::msg_send_id![allocated, initWithInterfaceOrientations: 24usize] };

    // SAFETY: the active scene and a valid iOS geometry-preferences object are retained;
    // nil errorHandler is explicitly supported by UIKit.
    unsafe {
        let _: () = objc2::msg_send![
            &*scene,
            requestGeometryUpdateWithPreferences: &*preferences,
            errorHandler: None::<&block2::Block<dyn Fn(std::ptr::NonNull<AnyObject>)>>
        ];
    }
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
