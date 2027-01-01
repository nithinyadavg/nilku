//! macOS pieces: in-memory sessions, the menu bar, rounded page corners.

use muda::{
    Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::{Accelerator, Code, Modifiers as M},
};
use objc2::{MainThreadMarker, msg_send, rc::Retained, runtime::AnyObject};
use objc2_foundation::NSUUID;
use objc2_web_kit::{WKWebViewConfiguration, WKWebsiteDataStore};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

use crate::Ev;

pub type Store = Retained<WKWebsiteDataStore>;

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("must run on the main thread")
}

pub fn new_store() -> Store {
    unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm()) }
}

/// The store for a profile that stays signed in. Needs macOS 14.
pub fn kept_store(id: [u8; 16]) -> Store {
    use objc2::{ClassType, sel};
    if WKWebsiteDataStore::class().class_method(sel!(dataStoreForIdentifier:)).is_none() {
        return new_store();
    }
    unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm()) }
}

/// Deletes every saved store that no profile uses any more.
pub fn sweep(used: Vec<[u8; 16]>) {
    use objc2::{ClassType, sel};
    use wry::WebViewExtDarwin;
    if WKWebsiteDataStore::class().class_method(sel!(removeDataStoreForIdentifier:completionHandler:)).is_none() {
        return;
    }
    let _ = WebView::fetch_data_store_identifiers(move |all| {
        for id in all.into_iter().filter(|i| !used.contains(i)) {
            WebView::remove_data_store(&id, |_| {});
        }
    });
}

pub fn config(store: &Store) -> Retained<WKWebViewConfiguration> {
    unsafe {
        let c = WKWebViewConfiguration::new(mtm());
        c.setWebsiteDataStore(store);
        // Lets video players fill the screen.
        c.preferences().setElementFullscreenEnabled(true);
        c
    }
}

pub fn round_corners(view: &WebView, radius: f64) {
    let wk = view.webview();
    unsafe {
        let _: () = msg_send![&*wk, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![&*wk, layer];
        if !layer.is_null() {
            let _: () = msg_send![layer, setCornerRadius: radius];
            let _: () = msg_send![layer, setMasksToBounds: true];
        }
    }
}

/// The returned menu has to stay alive for as long as the app runs.
pub fn menu(proxy: EventLoopProxy<Ev>) -> muda::Result<Menu> {
    let item = |id: &str, label: &str, mods: M, key: Code| {
        MenuItem::with_id(id, label, true, Some(Accelerator::new(mods, key)))
    };
    let cmd = M::META;
    let cmd_shift = M::META | M::SHIFT;

    let app = Submenu::new("Nilku", true);
    app.append_items(&[
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(None),
    ])?;
    let file = Submenu::new("File", true);
    file.append_items(&[
        &item("newtab", "New Tab", cmd, Code::KeyT),
        &item("address", "Edit Address", cmd, Code::KeyL),
        &item("split", "Open in Split View", cmd_shift, Code::KeyD),
        &item("mini", "Move to Mini Player, or Back", cmd_shift, Code::KeyM),
        &item("notes", "Notes", cmd_shift, Code::KeyN),
        &item("reopen", "Reopen Closed Tab", cmd_shift, Code::KeyT),
        &PredefinedMenuItem::separator(),
        &item("close", "Close Tab", cmd, Code::KeyW),
    ])?;
    // Without an Edit menu, copy and paste do not work in web pages on macOS.
    let edit = Submenu::new("Edit", true);
    edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ])?;
    let view = Submenu::new("View", true);
    view.append_items(&[
        &item("sidebar", "Show or Hide Sidebar", cmd, Code::KeyS),
        &item("home", "Space Home", cmd_shift, Code::KeyH),
        &item("reload", "Reload", cmd, Code::KeyR),
        &item("back", "Back", cmd, Code::BracketLeft),
        &item("forward", "Forward", cmd, Code::BracketRight),
        &PredefinedMenuItem::separator(),
        &item("zoomin", "Zoom In", cmd, Code::Equal),
        &item("zoomout", "Zoom Out", cmd, Code::Minus),
        &item("zoomreset", "Actual Size", cmd, Code::Digit0),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::fullscreen(None),
    ])?;
    let go = Submenu::new("Spaces", true);
    go.append_items(&[
        &item("spacenext", "Next Space", cmd | M::ALT, Code::ArrowRight),
        &item("spaceprev", "Previous Space", cmd | M::ALT, Code::ArrowLeft),
        &PredefinedMenuItem::separator(),
    ])?;
    let digits = [
        Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5,
        Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9,
    ];
    for (i, code) in digits.into_iter().enumerate() {
        let n = i + 1;
        go.append(&item(&format!("space{n}"), &format!("Space {n}"), M::CONTROL, code))?;
    }
    let tabs = Submenu::new("Tabs", true);
    tabs.append_items(&[
        &item("next", "Next Tab", M::CONTROL, Code::Tab),
        &item("prev", "Previous Tab", M::CONTROL | M::SHIFT, Code::Tab),
    ])?;
    for (i, code) in digits.into_iter().enumerate() {
        let n = i + 1;
        tabs.append(&item(&format!("tab{n}"), &format!("Tab {n}"), cmd, code))?;
    }

    let menu = Menu::new();
    menu.append_items(&[&app, &file, &edit, &view, &tabs, &go])?;
    menu.init_for_nsapp();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = proxy.send_event(Ev::Key(e.id.0));
    })));
    Ok(menu)
}
