//! Files the Finder opens with DeluxePaint (a double click, a drop on its
//! icon, Open With). A Mac sends them as an Apple event, which AppKit hands
//! to the application delegate's `application:openURLs:`; winit's delegate
//! has no such method, so this adds it to the delegate's class before the
//! app starts. The files wait in a list the app takes from as it runs.

use std::path::PathBuf;
use std::sync::Mutex;

use objc2::ffi;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;
use objc2_foundation::{NSArray, NSURL};

static OPENED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

unsafe extern "C-unwind" fn open_urls(_this: *mut AnyObject, _sel: Sel, _app: *mut AnyObject, urls: *mut NSArray<NSURL>) {
    let Some(urls) = (unsafe { urls.as_ref() }) else { return };
    let mut opened = OPENED.lock().unwrap();
    for url in urls.iter() {
        if let Some(path) = url.path() {
            opened.push(PathBuf::from(path.to_string()));
        }
    }
}

/// Adds `application:openURLs:` to winit's application delegate. Call it
/// after making the event loop (which sets the delegate) and before
/// running it.
pub fn listen_for_opened_files() {
    let Some(class) = AnyClass::get(c"WinitApplicationDelegate") else { return };
    let imp: unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>) = open_urls;
    unsafe {
        ffi::class_addMethod(
            class as *const AnyClass as *mut AnyClass,
            sel!(application:openURLs:),
            std::mem::transmute::<unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut NSArray<NSURL>), Imp>(imp),
            c"v@:@@".as_ptr(),
        );
    }
}

/// The files opened since last asked.
pub fn take_opened_files() -> Vec<PathBuf> {
    std::mem::take(&mut *OPENED.lock().unwrap())
}
