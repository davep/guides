//! macOS Finder / LaunchServices open-document handler (`application:openURLs:`).
//!
//! Unlike Linux and Windows, macOS does not pass double-clicked file paths in `argv`.
//! Instead, LaunchServices sends a `kAEOpenDocuments` Apple Event which AppKit delivers
//! to `NSApplicationDelegate`'s `application:openURLs:` method. Because `winit`'s
//! `WinitApplicationDelegate` does not implement `application:openURLs:`, AppKit would
//! otherwise reject the event and Finder would display an error claiming the app cannot
//! open files in that format.
//!
//! We observe `NSApplicationWillFinishLaunchingNotification` (which fires after `winit`
//! creates `WinitApplicationDelegate` and before AppKit processes launch Apple Events),
//! dynamically add `application:openURLs:` onto `WinitApplicationDelegate` without
//! replacing `winit`'s delegate object, and refresh AppKit's delegate selector cache.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSObject, NSURL};

struct OpenFileQueue {
    pending: Vec<PathBuf>,
    repaint_ctx: Option<egui::Context>,
}

static OPEN_FILE_QUEUE: Mutex<OpenFileQueue> = Mutex::new(OpenFileQueue {
    pending: Vec::new(),
    repaint_ctx: None,
});

static OBSERVER_REGISTERED: Once = Once::new();
static DELEGATE_HOOKED: AtomicBool = AtomicBool::new(false);

define_class!(
    // SAFETY:
    // - `NSObject` has no subclassing restrictions.
    // - `GuidesLaunchObserver` holds no ivars and implements no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GuidesLaunchObserver"]
    struct GuidesLaunchObserver;

    impl GuidesLaunchObserver {
        #[unsafe(method(handleWillFinishLaunching:))]
        fn handle_will_finish_launching(&self, _notification: &NSNotification) {
            attach_open_urls_to_app_delegate();
        }
    }
);

impl GuidesLaunchObserver {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: `NSObject`'s `init` is safe on a freshly allocated subclass instance.
        unsafe { msg_send![super(this), init] }
    }
}

/// Register the launch observer before `eframe::run_native` starts `[NSApp run]` so that
/// `application:openURLs:` is installed on `WinitApplicationDelegate` before AppKit
/// dispatches cold-launch `kAEOpenDocuments` events from Finder.
pub fn install_open_file_handler() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    OBSERVER_REGISTERED.call_once(|| {
        let observer = GuidesLaunchObserver::new(mtm);
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY:
        // - `observer` implements `handleWillFinishLaunching:` matching the selector.
        // - `observer` is intentionally leaked via `std::mem::forget` so it remains valid
        //   for the lifetime of the process while registered with `NSNotificationCenter`.
        unsafe {
            center.addObserver_selector_name_object(
                observer.as_ref(),
                sel!(handleWillFinishLaunching:),
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
            );
        }
        std::mem::forget(observer);
    });
}

/// Store the `egui::Context` so future open-file events from Finder wake the UI loop
/// immediately, and ensure the delegate hook is attached even if launch already finished.
pub fn attach_repaint_context(ctx: &egui::Context) {
    attach_open_urls_to_app_delegate();
    let has_pending = {
        let mut queue = OPEN_FILE_QUEUE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        queue.repaint_ctx = Some(ctx.clone());
        !queue.pending.is_empty()
    };
    if has_pending {
        ctx.request_repaint();
    }
}

/// Drain all file paths delivered by macOS Finder / LaunchServices since the last call.
pub fn take_pending_open_files() -> Vec<PathBuf> {
    let mut queue = OPEN_FILE_QUEUE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    std::mem::take(&mut queue.pending)
}

fn enqueue_paths(paths: impl IntoIterator<Item = PathBuf>) {
    let repaint_ctx = {
        let mut queue = OPEN_FILE_QUEUE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        queue.pending.extend(paths);
        queue.repaint_ctx.clone()
    };
    if let Some(ctx) = repaint_ctx {
        ctx.request_repaint();
    }
}

/// Attach `application:openURLs:` directly onto `NSApp.delegate`'s class (preserving
/// `winit`'s `WinitApplicationDelegate` instance) and refresh AppKit's cached delegate flags.
fn attach_open_urls_to_app_delegate() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = app.delegate() else {
        return;
    };

    if DELEGATE_HOOKED.swap(true, Ordering::AcqRel) {
        return;
    }

    let delegate_obj: &AnyObject = delegate.as_ref();
    let cls = delegate_obj.class() as *const AnyClass as *mut AnyClass;
    let added = unsafe { add_open_urls_method(cls) };

    if added {
        // AppKit caches which optional `NSApplicationDelegate` selectors the delegate
        // responds to when `setDelegate:` is called. Re-setting the exact same delegate
        // forces AppKit to refresh that cache so it dispatches `application:openURLs:`.
        app.setDelegate(None);
        app.setDelegate(Some(&delegate));
    }
}

/// Add `-(void)application:(NSApplication *)application openURLs:(NSArray<NSURL *> *)urls`
/// to `cls`. Returns `true` if the method was newly added.
unsafe fn add_open_urls_method(cls: *mut AnyClass) -> bool {
    // SAFETY: `application_open_urls` uses the `C-unwind` ABI and matches the Objective-C
    // method signature `v@:@@` (`void (id, SEL, NSApplication *, NSArray<NSURL *> *)`).
    let imp: Imp = unsafe {
        std::mem::transmute::<
            unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>),
            Imp,
        >(application_open_urls)
    };
    unsafe { class_addMethod(cls, sel!(application:openURLs:), imp, c"v@:@@".as_ptr()).as_bool() }
}

unsafe extern "C-unwind" fn application_open_urls(
    _this: *mut AnyObject,
    _cmd: Sel,
    _app: *mut AnyObject,
    urls: *mut NSArray<NSURL>,
) {
    if urls.is_null() {
        return;
    }
    // SAFETY: AppKit passes a valid `NSArray<NSURL *>` to `application:openURLs:`.
    let urls = unsafe { &*urls };
    let mut paths = Vec::with_capacity(urls.len());
    for url in urls.iter() {
        if let Some(path) = url.to_file_path() {
            paths.push(path);
        }
    }
    if !paths.is_empty() {
        enqueue_paths(paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::{AnyThread, ClassType};

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "GuidesTestOpenUrlsDelegate"]
        struct TestOpenUrlsDelegate;
    );

    #[test]
    fn open_urls_method_enqueues_file_paths() {
        let cls = TestOpenUrlsDelegate::class() as *const AnyClass as *mut AnyClass;
        let _ = unsafe { add_open_urls_method(cls) };

        let delegate: Retained<TestOpenUrlsDelegate> =
            unsafe { msg_send![TestOpenUrlsDelegate::alloc(), init] };

        let url1 = NSURL::from_file_path("/tmp/clipper.ng").expect("valid file URL");
        let url2 = NSURL::from_file_path("/tmp/My Guides/dos ref.NG").expect("valid file URL");
        let urls = NSArray::from_retained_slice(&[url1, url2]);

        // Clear any leftover state from other tests, then invoke via Objective-C dispatch.
        let _ = take_pending_open_files();
        let _: () = unsafe {
            msg_send![
                &*delegate,
                application: std::ptr::null::<AnyObject>(),
                openURLs: &*urls
            ]
        };

        let received = take_pending_open_files();
        assert_eq!(
            received,
            vec![
                PathBuf::from("/tmp/clipper.ng"),
                PathBuf::from("/tmp/My Guides/dos ref.NG"),
            ]
        );
        assert!(take_pending_open_files().is_empty());
    }
}
