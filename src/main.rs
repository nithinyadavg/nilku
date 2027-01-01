#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
#[cfg(target_os = "macos")]
mod mac;
mod notes;
mod session;
mod stacks;
mod store;

use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{Value, json};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    event_loop::EventLoopWindowTarget,
    window::{Window, WindowBuilder},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebView, WebViewBuilder,
    http::Response,
};

#[cfg(not(target_os = "macos"))]
use {std::path::PathBuf, wry::WebContext};

use notes::{Note, Notes};
use store::{Saved, SavedSpace, Settings, Shortcut};

type Id = u32;
type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Everything the webviews, the menu bar and the clock can tell the app.
#[derive(Debug)]
pub enum Ev {
    /// A command from our own sidebar. Trusted.
    Ui(String),
    /// A message from a web page. Never trusted: see `PAGE_KEYS`.
    Page(Id, String),
    /// A shortcut from the macOS menu bar.
    Key(String),
    Title(Id, String),
    Load(Id, bool, String),
    NewTab(Id, String),
    Sleep(Id),
    /// Move a tab to the mini player, or the mini player back to a tab,
    /// carrying on at this second of its video.
    Mini(Id, u64),
    Download(String),
}

/// The only things a web page's script may trigger.
const PAGE_KEYS: [&str; 21] = [
    "newtab", "address", "close", "reload", "sidebar", "zoomin", "zoomout", "zoomreset",
    "back", "forward", "next", "prev", "reopen", "split", "tab", "space",
    "mini", "home", "notes", "spacenext", "spaceprev",
];

struct Tab {
    id: Id,
    space: Id,
    url: String,
    title: String,
    pinned: bool,
    /// `None` while the tab sleeps: the page is gone from memory until selected again.
    view: Option<WebView>,
    loading: bool,
    zoom: f64,
    seen: Instant,
    /// The shortcut that opened it, so pressing it again returns here.
    from: Option<String>,
}

impl Tab {
    /// Drawn by our own interface, such as notes, instead of a website.
    fn internal(&self) -> bool {
        self.url.starts_with("nilku:")
    }
}

/// The floating window for short videos. It stays above other windows.
struct Mini {
    id: Id,
    view: WebView,
    window: Window,
    url: String,
    title: String,
    space: Id,
}

struct MiniRequest {
    url: String,
    space: Id,
}

struct Space {
    id: Id,
    /// Stays the same between runs, unlike `id`.
    key: String,
    name: String,
    /// Spaces with the same profile share logins.
    profile: String,
    look: Value,
    shortcuts: Vec<Shortcut>,
    /// Up to four tabs in split view. Empty shows the space's home page.
    panes: Vec<Id>,
    focus: usize,
}

const MAX_PANES: usize = 4;

#[derive(Deserialize, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl From<Area> for Rect {
    fn from(a: Area) -> Rect {
        Rect {
            position: LogicalPosition::new(a.x, a.y).into(),
            size: LogicalSize::new(a.w.max(1.0), a.h.max(1.0)).into(),
        }
    }
}

struct App {
    // Webviews are listed before the things they live in, so they are dropped first.
    tabs: Vec<Tab>,
    mini: Option<Mini>,
    ui: WebView,
    sessions: HashMap<String, SpaceSession>,
    #[cfg(target_os = "linux")]
    host: gtk::Fixed,
    #[cfg(target_os = "windows")]
    _context: WebContext,
    window: Window,
    #[cfg(not(target_os = "macos"))]
    scratch: session::scratch::Scratch,
    proxy: EventLoopProxy<Ev>,
    spaces: Vec<Space>,
    space: Id,
    areas: Vec<Area>,
    closed: Vec<(Id, String, String)>,
    wants_mini: Option<MiniRequest>,
    notes: Notes,
    notes_error: String,
    settings: Settings,
    remember: bool,
    /// Held by the first copy of Nilku. Later copies run without it, and then
    /// neither read nor change saved logins, notes or settings.
    saved_data: Option<fs::File>,
    ready: bool,
    next: Id,
}

#[cfg(target_os = "macos")]
type SpaceSession = mac::Store;
#[cfg(not(target_os = "macos"))]
type SpaceSession = (WebContext, PathBuf);

/// Turns a 32-digit key into the 16 bytes macOS names cookie stores with.
#[cfg(target_os = "macos")]
fn store_id(key: &str) -> Option<[u8; 16]> {
    store::is_key(key).then(|| u128::from_str_radix(key, 16).ok())?.map(u128::to_be_bytes)
}

impl App {
    fn id(&mut self) -> Id {
        self.next += 1;
        self.next
    }
    fn tab(&mut self, id: Id) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn cur(&mut self) -> &mut Space {
        let id = self.space;
        let i = self.spaces.iter().position(|s| s.id == id).unwrap_or(0);
        &mut self.spaces[i]
    }
    fn focused(&mut self) -> Option<Id> {
        let s = self.cur();
        s.panes.get(s.focus).copied()
    }
    fn focused_view(&mut self) -> Option<&WebView> {
        let id = self.focused()?;
        self.tab(id)?.view.as_ref()
    }

    // ---- spaces -----------------------------------------------------------

    fn add_space(&mut self, name: &str, look: Value, shortcuts: Vec<Shortcut>) -> Id {
        let id = self.id();
        let key = store::new_key();
        self.spaces.push(Space {
            id, profile: key.clone(), key, name: name.into(), look, shortcuts, panes: vec![], focus: 0,
        });
        id
    }

    fn profile_of(&self, space: Id) -> String {
        self.spaces.iter().find(|s| s.id == space).map(|s| s.profile.clone()).unwrap_or_default()
    }

    fn new_session(&mut self, profile: &str) -> Res<SpaceSession> {
        let kept = self.settings.kept.get(profile).filter(|k| store::is_key(k)).cloned();
        #[cfg(target_os = "macos")]
        return Ok(match kept.and_then(|k| store_id(&k)) {
            Some(id) => mac::kept_store(id),
            None => mac::new_store(),
        });
        #[cfg(not(target_os = "macos"))]
        {
            let dir = match kept {
                Some(k) => store::profiles().ok_or("no place to keep logins")?.join(k),
                None => {
                    let name = self.id().to_string();
                    self.scratch.dir.join(name)
                }
            };
            fs::create_dir_all(&dir)?;
            #[cfg(unix)]
            fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
            Ok((WebContext::new(Some(dir.clone())), dir))
        }
    }

    /// Closes the web pages of one profile, so its cookie store can be swapped.
    fn unload(&mut self, profile: &str) {
        let spaces: Vec<Id> = self.spaces.iter().filter(|s| s.profile == profile).map(|s| s.id).collect();
        for t in self.tabs.iter_mut().filter(|t| spaces.contains(&t.space)) {
            t.view = None;
            t.loading = false;
        }
        if self.mini.as_ref().is_some_and(|m| spaces.contains(&m.space)) {
            self.mini = None;
        }
    }

    /// Signs a profile out of everything: cookies, logins and caches are dropped.
    fn forget(&mut self, profile: &str) {
        self.unload(profile);
        let _old = self.sessions.remove(profile);
        #[cfg(not(target_os = "macos"))]
        if let Some((ctx, dir)) = _old {
            drop(ctx);
            let _ = fs::remove_dir_all(dir);
        }
        // A fresh name, so anything that could not be deleted yet is never used again.
        if let Some(k) = self.settings.kept.get_mut(profile) {
            *k = store::new_key();
        }
        self.sweep();
    }

    /// Deletes saved logins that no profile uses. Runs at start and after signing out.
    fn sweep(&self) {
        if self.saved_data.is_none() {
            return;
        }
        #[cfg(target_os = "macos")]
        mac::sweep(self.settings.kept.values().filter_map(|k| store_id(k)).collect());
        #[cfg(not(target_os = "macos"))]
        for e in store::profiles().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if store::is_key(&name) && !self.settings.kept.values().any(|k| *k == name) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }

    fn keep_logins(&mut self, profile: &str, keep: bool) {
        self.forget(profile);
        if keep {
            if self.saved_data.is_none() {
                return self.toast("Another Nilku is open. Change this there.");
            }
            self.settings.kept.insert(profile.into(), store::new_key());
        } else {
            self.settings.kept.remove(profile);
            self.sweep();
        }
    }

    fn remove_space(&mut self, id: Id) {
        if self.spaces.len() < 2 {
            return;
        }
        let profile = self.profile_of(id);
        self.tabs.retain(|t| t.space != id);
        if self.mini.as_ref().is_some_and(|m| m.space == id) {
            self.mini = None;
        }
        self.closed.retain(|c| c.0 != id);
        self.spaces.retain(|s| s.id != id);
        if !self.spaces.iter().any(|s| s.profile == profile) {
            self.keep_logins(&profile, false);
        }
        if self.space == id {
            self.space = self.spaces[0].id;
        }
    }

    fn step_space(&mut self, by: isize) {
        let n = self.spaces.len() as isize;
        let at = self.spaces.iter().position(|s| s.id == self.space).unwrap_or(0) as isize;
        self.space = self.spaces[(at + by).rem_euclid(n) as usize].id;
    }

    // ---- tabs -------------------------------------------------------------

    fn add_tab(&mut self, space: Id, url: String, title: String, pinned: bool) -> Id {
        let id = self.id();
        self.tabs.push(Tab {
            id, space, url, title, pinned,
            view: None, loading: false, zoom: 1.0, seen: Instant::now(), from: None,
        });
        id
    }

    fn select(&mut self, id: Id) {
        let Some(space) = self.tab(id).map(|t| t.space) else { return };
        self.space = space;
        let s = self.cur();
        if let Some(i) = s.panes.iter().position(|p| *p == id) {
            s.focus = i;
        } else if s.panes.is_empty() {
            s.panes.push(id);
            s.focus = 0;
        } else {
            let f = s.focus;
            s.panes[f] = id;
        }
    }

    fn select_split(&mut self, id: Id) {
        let s = self.cur();
        if s.panes.contains(&id) {
            return;
        }
        s.panes.truncate(MAX_PANES - 1);
        s.panes.push(id);
        s.focus = s.panes.len() - 1;
    }

    fn leave_pane(&mut self, id: Id) {
        for s in &mut self.spaces {
            s.panes.retain(|p| *p != id);
            s.focus = 0;
        }
    }

    /// Closing a pinned tab only puts it to sleep; unpinning it is a separate choice.
    fn close(&mut self, id: Id) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let space = self.tabs[i].space;
        self.leave_pane(id);
        if self.tabs[i].pinned {
            self.tabs[i].view = None;
            self.tabs[i].loading = false;
        } else {
            let t = self.tabs.remove(i);
            self.closed.push((t.space, t.url, t.title));
            if self.closed.len() > 30 {
                self.closed.remove(0);
            }
        }
        let empty = self.spaces.iter().any(|s| s.id == space && s.panes.is_empty());
        let next = self.tabs.iter()
            .filter(|t| t.space == space && t.id != id && t.view.is_some())
            .max_by_key(|t| t.seen)
            .map(|t| t.id);
        if let (true, Some(n), Some(s)) = (empty, next, self.spaces.iter_mut().find(|s| s.id == space)) {
            s.panes = vec![n];
        }
    }

    /// Tabs of the current space in the order the sidebar shows them, with the
    /// stack each belongs to. Two tabs of a kind make a stack.
    fn order(&self) -> Vec<(Id, Option<String>)> {
        let mut out = vec![];
        for pinned in [true, false] {
            let mut groups: Vec<(Option<String>, Vec<Id>)> = vec![];
            for t in self.tabs.iter().filter(|t| t.space == self.space && t.pinned == pinned) {
                let stack = if self.settings.auto_stack { stacks::stack_for(&t.url, &self.settings.stacks) } else { None };
                match groups.iter_mut().find(|g| stack.is_some() && g.0 == stack) {
                    Some(g) => g.1.push(t.id),
                    None => groups.push((stack, vec![t.id])),
                }
            }
            for (stack, ids) in groups {
                let stack = stack.filter(|_| ids.len() > 1);
                out.extend(ids.into_iter().map(|id| (id, stack.clone())));
            }
        }
        out
    }

    fn step(&mut self, by: isize) {
        let order: Vec<Id> = self.order().into_iter().map(|o| o.0).collect();
        if order.is_empty() {
            return;
        }
        let focus = self.focused();
        let at = order.iter().position(|t| Some(*t) == focus).unwrap_or(0) as isize;
        self.select(order[(at + by).rem_euclid(order.len() as isize) as usize]);
    }

    fn open(&mut self, text: &str, place: &str) {
        let url = if text == "nilku:notes" { text.into() } else { address::resolve(text, &self.settings.engine) };
        if url == "nilku:notes" {
            if let Some(id) = self.tabs.iter().find(|t| t.space == self.space && t.url == url).map(|t| t.id) {
                return if place == "split" { self.select_split(id) } else { self.select(id) };
            }
        }
        if place == "mini" || (self.settings.shorts_in_mini && stacks::is_short(&url)) {
            self.wants_mini = Some(MiniRequest { url, space: self.space });
            return;
        }
        if place == "here" {
            if let Some(t) = self.focused().and_then(|id| self.tab(id)).filter(|t| !t.internal()) {
                t.url = url.clone();
                if let Some(v) = &t.view {
                    t.loading = true;
                    let _ = v.load_url(&url);
                }
                return;
            }
        }
        let title = if url == "nilku:notes" { "Notes" } else { "" };
        let id = self.add_tab(self.space, url, title.into(), false);
        if place == "split" { self.select_split(id) } else { self.select(id) }
    }

    fn open_shortcut(&mut self, url: &str) {
        let (space, from) = (self.space, Some(url.to_string()));
        if let Some(id) = self.tabs.iter().find(|t| t.space == space && t.from == from).map(|t| t.id) {
            return self.select(id);
        }
        let before = self.tabs.len();
        self.open(url, "new");
        if self.tabs.len() > before {
            if let Some(t) = self.tabs.last_mut() {
                t.from = from;
            }
        }
    }

    /// Creates the native view of a website, in the main window or in the mini player.
    fn web_view(&mut self, id: Id, space: Id, url: &str, area: Area, mini: Option<&Window>) -> Res<WebView> {
        let profile = self.profile_of(space);
        #[allow(unused_variables)]
        let fresh = !self.sessions.contains_key(&profile);
        if fresh {
            let s = self.new_session(&profile)?;
            self.sessions.insert(profile.clone(), s);
        }
        #[cfg(target_os = "windows")]
        let kept = self.settings.kept.contains_key(&profile);
        let session = self.sessions.get_mut(&profile).ok_or("no session")?;

        #[cfg(target_os = "macos")]
        let b = {
            use wry::WebViewBuilderExtMacos;
            WebViewBuilder::new()
                .with_webview_configuration(mac::config(session))
                // The engine is Safari's; without this name many sites refuse to load.
                .with_user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15")
        };
        #[cfg(target_os = "linux")]
        let b = WebViewBuilder::new_with_web_context(&mut session.0);
        #[cfg(target_os = "windows")]
        let b = WebViewBuilder::new_with_web_context(&mut session.0).with_incognito(!kept);

        let script = include_str!("page.js")
            .replace("SHORTS_IN_MINI", if self.settings.shorts_in_mini && mini.is_none() { "true" } else { "false" });
        let (p1, p2, p3, p4) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let mut b = b
            .with_url(url)
            .with_bounds(area.into())
            .with_initialization_script(script)
            .with_back_forward_navigation_gestures(true)
            .with_navigation_handler(|u| address::allowed(&u))
            .with_ipc_handler(move |r| {
                let _ = p1.send_event(Ev::Page(id, r.into_body()));
            })
            .with_document_title_changed_handler(move |t| {
                let _ = p2.send_event(Ev::Title(id, t));
            })
            .with_on_page_load_handler(move |e, u| {
                let _ = p3.send_event(Ev::Load(id, matches!(e, PageLoadEvent::Started), u));
            })
            .with_new_window_req_handler(move |u, features| {
                // Small sign-in popups need a real window to report back to the page.
                if features.size.is_some() && address::allowed(&u) {
                    return NewWindowResponse::Allow;
                }
                let _ = p4.send_event(Ev::NewTab(id, u));
                NewWindowResponse::Deny
            });
        // On Linux downloads belong to the session, so one handler per session is enough.
        if fresh || !cfg!(target_os = "linux") {
            let p = self.proxy.clone();
            b = b.with_download_started_handler(move |_, path| {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                // Some Linux setups have no Downloads folder configured.
                if dirs::download_dir().is_none() {
                    if let (Some(home), Some(n)) = (dirs::home_dir(), &name) {
                        let _ = fs::create_dir_all(home.join("Downloads"));
                        *path = (0..)
                            .map(|i| home.join("Downloads").join(if i == 0 { n.clone() } else { format!("{i}-{n}") }))
                            .find(|p| !p.exists())
                            .unwrap_or_else(|| path.clone());
                    }
                }
                let _ = p.send_event(Ev::Download(name.unwrap_or_default()));
                true
            });
        }
        #[cfg(target_os = "linux")]
        let view = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            let b = b.with_permission_handler(|_| wry::PermissionResponse::Deny);
            match mini {
                Some(w) => b.build_gtk(w.default_vbox().ok_or("window has no container")?)?,
                None => b.build_gtk(&self.host)?,
            }
        };
        #[cfg(not(target_os = "linux"))]
        let view = match mini {
            Some(w) => b.build(w)?,
            None => b.build_as_child(&self.window)?,
        };
        Ok(view)
    }

    fn build_view(&mut self, id: Id, area: Area) -> Res<()> {
        let t = self.tab(id).ok_or("no such tab")?;
        let (space, url, zoom) = (t.space, t.url.clone(), t.zoom);
        let view = self.web_view(id, space, &url, area, None)?;
        #[cfg(target_os = "macos")]
        mac::round_corners(&view, self.corner());
        if zoom != 1.0 {
            let _ = view.zoom(zoom);
        }
        if let Some(t) = self.tab(id) {
            t.view = Some(view);
            t.loading = true;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn corner(&self) -> f64 {
        self.settings.chrome["radius"].as_f64().unwrap_or(10.0).clamp(0.0, 24.0)
    }

    // ---- mini player ------------------------------------------------------

    /// Opens the mini player if something asked for it. Needs the event loop,
    /// because only that can create windows.
    fn serve_mini(&mut self, target: &EventLoopWindowTarget<Ev>) {
        let Some(req) = self.wants_mini.take() else { return };
        let size = if stacks::is_short(&req.url) { LogicalSize::new(360.0, 640.0) } else { LogicalSize::new(512.0, 288.0) };
        // Reuse the old place on screen, so the window does not jump around.
        let old = self.mini.take().and_then(|m| m.window.outer_position().ok());
        let build = |app: &mut Self| -> Res<Mini> {
            let mut b = WindowBuilder::new()
                .with_title("Nilku mini")
                .with_inner_size(size)
                .with_min_inner_size(LogicalSize::new(240.0, 160.0))
                .with_always_on_top(true);
            if let Some(p) = old {
                b = b.with_position(p);
            } else if let Some(m) = app.window.current_monitor() {
                let screen = m.size().to_logical::<f64>(m.scale_factor());
                let at = m.position().to_logical::<f64>(m.scale_factor());
                b = b.with_position(LogicalPosition::new(
                    at.x + screen.width - size.width - 32.0,
                    at.y + screen.height - size.height - 96.0,
                ));
            }
            let window = b.build(target)?;
            let id = app.id();
            let area = Area { x: 0.0, y: 0.0, w: size.width, h: size.height };
            let view = app.web_view(id, req.space, &req.url, area, Some(&window))?;
            Ok(Mini { id, view, window, url: req.url.clone(), title: String::new(), space: req.space })
        };
        match build(self) {
            Ok(m) => self.mini = Some(m),
            Err(e) => {
                eprintln!("could not open the mini player: {e}");
                self.toast("The mini player could not open");
            }
        }
        self.refresh();
    }

    /// Asks the page how far its video is, then `Ev::Mini` does the move.
    fn ask_time(&self, id: Id, view: &WebView) {
        let proxy = self.proxy.clone();
        let _ = view.evaluate_script_with_callback(
            "Math.floor((document.querySelector('video') || {}).currentTime || 0)",
            move |r| {
                let _ = proxy.send_event(Ev::Mini(id, r.trim().parse::<f64>().unwrap_or(0.0) as u64));
            },
        );
    }

    fn swap_mini(&mut self, id: Id, seconds: u64) {
        if self.mini.as_ref().is_some_and(|m| m.id == id) {
            if let Some(m) = self.mini.take() {
                let url = m.view.url().ok().filter(|u| address::allowed(u)).unwrap_or(m.url);
                let tab = self.add_tab(m.space, stacks::at_time(&url, seconds), m.title, false);
                self.select(tab);
                self.window.set_focus();
            }
        } else {
            self.sync_url(id);
            let Some((url, space)) = self.tab(id).filter(|t| !t.internal()).map(|t| (t.url.clone(), t.space)) else { return };
            self.close(id);
            // It moved rather than closed, so "reopen" should not bring back a copy.
            if self.closed.last().is_some_and(|c| c.1 == url) {
                self.closed.pop();
            }
            self.wants_mini = Some(MiniRequest { url: stacks::at_time(&url, seconds), space });
        }
        self.refresh();
    }

    // ---- showing things ---------------------------------------------------

    /// Puts the visible pages where the sidebar's layout says, and hides the rest.
    fn arrange(&mut self) {
        let panes = self.cur().panes.clone();
        let areas = if self.areas.len() == panes.len() { self.areas.clone() } else { vec![] };
        for t in &mut self.tabs {
            let area = panes.iter().position(|p| *p == t.id).and_then(|i| areas.get(i));
            if area.is_some() {
                t.seen = Instant::now();
            }
            if let Some(v) = &t.view {
                if let Some(a) = area {
                    let _ = v.set_bounds((*a).into());
                }
                let _ = v.set_visible(area.is_some());
            }
        }
        for (id, area) in panes.into_iter().zip(areas) {
            if self.tab(id).is_some_and(|t| t.view.is_none() && !t.internal()) {
                if let Err(e) = self.build_view(id, area) {
                    eprintln!("could not open tab: {e}");
                    self.toast("This page could not be opened");
                }
            }
        }
    }

    fn refresh(&mut self) {
        self.arrange();
        if !self.ready {
            return;
        }
        let focused = self.focused();
        let title = focused.and_then(|id| self.tab(id)).map(|t| t.title.clone());
        self.window.set_title(&match title {
            Some(t) if !t.is_empty() => format!("{t} · Nilku"),
            _ => "Nilku".into(),
        });
        let cur = self.cur();
        let (panes, focus, key, profile) = (cur.panes.clone(), cur.focus, cur.key.clone(), cur.profile.clone());
        let shortcuts = cur.shortcuts.clone();
        let tabs: Vec<Value> = self.order().into_iter().filter_map(|(id, stack)| {
            let t = self.tabs.iter().find(|t| t.id == id)?;
            Some(json!({
                "id": t.id, "url": t.url, "title": t.title, "pinned": t.pinned, "stack": stack,
                "asleep": t.view.is_none() && !t.internal(), "loading": t.loading,
            }))
        }).collect();
        let orphan = |n: &&Note| n.space == key || !self.spaces.iter().any(|s| s.key == n.space);
        let state = json!({
            "os": std::env::consts::OS,
            "space": self.space,
            "spaces": self.spaces.iter().map(|s| json!({
                "id": s.id, "name": s.name, "look": s.look, "profile": s.profile,
            })).collect::<Vec<_>>(),
            "tabs": tabs, "panes": panes, "focus": focus, "maxPanes": MAX_PANES,
            "mini": self.mini.as_ref().map(|m| &m.title),
            "shortcuts": shortcuts,
            "notes": {
                "state": self.notes.state(), "error": self.notes_error,
                "list": self.notes.list.iter().filter(orphan).collect::<Vec<_>>(),
            },
            "remember": self.remember,
            "keepLogins": self.settings.kept.contains_key(&profile),
            "chrome": self.settings.chrome,
            "engine": self.settings.engine,
            "engines": address::ENGINES.map(|e| e.0),
            "sleep": self.settings.sleep_minutes,
            "autoStack": self.settings.auto_stack,
            "shortsInMini": self.settings.shorts_in_mini,
            "stackNames": stacks::names(),
        });
        self.call("update", &state);
    }

    fn call(&self, function: &str, arg: &Value) {
        let _ = self.ui.evaluate_script(&format!("nilku.{function}({arg})"));
    }
    fn toast(&self, text: &str) {
        self.call("toast", &json!(text));
    }

    /// Gives the keyboard to the current page, or to the sidebar if there is none.
    fn focus(&mut self) {
        let _ = match self.focused_view() {
            Some(v) => v.focus(),
            None => self.ui.focus(),
        };
    }

    // ---- input ------------------------------------------------------------

    fn key(&mut self, key: &str) {
        // While the mini player has the keyboard, these act on it.
        if let Some(m) = self.mini.as_ref().filter(|m| m.window.is_focused()) {
            match key {
                "close" => {
                    self.mini = None;
                    return self.refresh();
                }
                "mini" => return self.ask_time(m.id, &m.view),
                "reload" => {
                    let _ = m.view.reload();
                    return;
                }
                _ => self.window.set_focus(),
            }
        }
        match key {
            "mini" => {
                let tab = self.focused().and_then(|id| self.tabs.iter().find(|t| t.id == id));
                match (tab.and_then(|t| Some((t.id, t.view.as_ref()?))), &self.mini) {
                    (Some((id, v)), _) => self.ask_time(id, v),
                    (None, Some(m)) => self.ask_time(m.id, &m.view),
                    _ => {}
                }
                return;
            }
            "home" => {
                let s = self.cur();
                s.panes.clear();
                s.focus = 0;
            }
            "notes" => {
                let place = if self.cur().panes.is_empty() { "new" } else { "split" };
                self.open("nilku:notes", place);
            }
            "spacenext" => self.step_space(1),
            "spaceprev" => self.step_space(-1),
            "newtab" | "address" | "split" | "sidebar" => {
                if key != "sidebar" {
                    let _ = self.ui.focus();
                }
                if let Some(id) = self.focused() {
                    self.sync_url(id);
                    self.refresh();
                }
                self.call("key", &json!(key));
                return;
            }
            "close" => {
                if let Some(id) = self.focused() {
                    self.close(id);
                }
            }
            "reopen" => {
                if let Some((space, url, title)) = self.closed.pop() {
                    let id = self.add_tab(space, url, title, false);
                    self.select(id);
                }
            }
            "reload" => {
                if let Some(v) = self.focused_view() {
                    let _ = v.reload();
                }
            }
            "back" | "forward" => {
                if let Some(v) = self.focused_view() {
                    let _ = v.evaluate_script(&format!("history.{key}()"));
                }
            }
            "zoomin" | "zoomout" | "zoomreset" => {
                if let Some(t) = self.focused().and_then(|id| self.tab(id)) {
                    t.zoom = match key {
                        "zoomin" => (t.zoom + 0.1).min(3.0),
                        "zoomout" => (t.zoom - 0.1).max(0.3),
                        _ => 1.0,
                    };
                    if let Some(v) = &t.view {
                        let _ = v.zoom(t.zoom);
                    }
                }
            }
            "next" => self.step(1),
            "prev" => self.step(-1),
            _ => {
                let n = |p: &str| key.strip_prefix(p)?.parse::<usize>().ok()?.checked_sub(1);
                if let Some(i) = n("space") {
                    if let Some(s) = self.spaces.get(i) {
                        self.space = s.id;
                    }
                } else if let Some(t) = n("tab").and_then(|i| self.order().get(i).map(|o| o.0)) {
                    self.select(t);
                }
            }
        }
        self.refresh();
        self.focus();
    }

    fn page_message(&mut self, id: Id, msg: &str) {
        if let Some(m) = self.mini.as_ref().filter(|m| m.id == id) {
            if matches!(msg, "close" | "mini" | "reload") && m.window.is_focused() {
                self.key(msg);
            }
            return;
        }
        let visible = self.cur().panes.iter().position(|p| *p == id);
        let Some(pane) = visible else { return };
        if msg == "focus" {
            if self.cur().focus != pane {
                self.cur().focus = pane;
                self.refresh();
            }
            return;
        }
        if let Some(url) = msg.strip_prefix("short ") {
            // Only for a video on the same site, so a page cannot pop up anything else.
            let same = self.tab(id).is_some_and(|t| stacks::host(&t.url) == stacks::host(url));
            if self.settings.shorts_in_mini && same && stacks::is_short(url) {
                self.wants_mini = Some(MiniRequest { url: url.into(), space: self.space });
            }
            return;
        }
        let name = msg.trim_end_matches(|c: char| c.is_ascii_digit());
        if msg.len() < 16 && PAGE_KEYS.contains(&name) {
            self.cur().focus = pane;
            self.key(msg);
        }
    }

    /// Single-page sites change their address without loading anything.
    fn sync_url(&mut self, id: Id) {
        if let Some(t) = self.tab(id).filter(|t| !t.internal()) {
            if let Some(u) = t.view.as_ref().and_then(|v| v.url().ok()) {
                if !u.is_empty() && u != "about:blank" {
                    t.url = u;
                }
            }
        }
    }

    fn command(&mut self, raw: &str) {
        let Ok(c) = serde_json::from_str::<Value>(raw) else { return };
        let text = |k: &str| c[k].as_str().unwrap_or_default().to_string();
        let id = c["id"].as_u64().unwrap_or(0) as Id;
        match c["cmd"].as_str().unwrap_or_default() {
            "ready" => self.ready = true,
            "layout" => {
                self.areas = serde_json::from_value(c["areas"].clone()).unwrap_or_default();
                self.arrange();
                return;
            }
            "drag" => {
                let _ = self.window.drag_window();
                return;
            }
            "zoomwindow" => {
                self.window.set_maximized(!self.window.is_maximized());
                return;
            }
            "focuspage" => return self.focus(),
            "key" => return self.key(&text("key")),
            "open" => self.open(&text("text"), &text("place")),
            "select" => self.select(id),
            "splitwith" => self.select_split(id),
            "unsplit" => {
                let keep = self.focused();
                let s = self.cur();
                s.panes = keep.into_iter().collect();
                s.focus = 0;
            }
            "close" => self.close(id),
            "pin" => {
                if let Some(t) = self.tab(id) {
                    t.pinned = !t.pinned;
                }
            }
            "clear" => {
                let (space, panes) = (self.space, self.cur().panes.clone());
                let old: Vec<Id> = self.tabs.iter()
                    .filter(|t| t.space == space && !t.pinned && !panes.contains(&t.id))
                    .map(|t| t.id).collect();
                old.into_iter().for_each(|t| self.close(t));
            }
            "space" => {
                if self.spaces.iter().any(|s| s.id == id) {
                    self.space = id;
                }
            }
            "addspace" => {
                let n = self.spaces.len() + 1;
                self.space = self.add_space(&format!("Space {n}"), c["look"].clone(), store::starter_shortcuts(false));
            }
            "editspace" => {
                let name = text("name");
                let s = self.cur();
                if !name.trim().is_empty() {
                    s.name = name.trim().chars().take(24).collect();
                }
                if c["look"].is_object() {
                    s.look = c["look"].clone();
                }
            }
            "removespace" => self.remove_space(self.space),
            "profile" => {
                // Share another space's logins, or go back to having its own.
                let to = self.spaces.iter().find(|s| s.id == id).map(|s| s.profile.clone());
                let (old, own) = (self.cur().profile.clone(), self.cur().key.clone());
                // Its own key may still be in use by a space that joined it.
                let taken = self.spaces.iter().any(|s| s.id != self.space && s.profile == own);
                let new = to.unwrap_or(if taken { store::new_key() } else { own });
                if new != old {
                    self.unload(&old);
                    self.cur().profile = new;
                    if !self.spaces.iter().any(|s| s.profile == old) {
                        self.keep_logins(&old, false);
                    }
                }
            }
            "keeplogins" => {
                let (profile, keep) = (self.cur().profile.clone(), c["value"].as_bool().unwrap_or(false));
                if keep {
                    self.remember = true;
                }
                self.keep_logins(&profile, keep);
            }
            "forget" => {
                let profile = self.cur().profile.clone();
                self.forget(&profile);
                self.toast("Signed out of every site");
            }
            "shortcut" => self.open_shortcut(&text("url")),
            "shortcuts" => {
                let list: Vec<Shortcut> = serde_json::from_value(c["list"].clone()).unwrap_or_default();
                let engine = self.settings.engine.clone();
                self.cur().shortcuts = list.into_iter().take(15).map(|s| Shortcut {
                    name: s.name.trim().chars().take(24).collect(),
                    url: if s.url == "nilku:notes" { s.url } else { address::resolve(&s.url, &engine) },
                }).collect();
            }
            "stack" => {
                // Applies to every tab of that site, now and later.
                if let Some(h) = self.tab(id).and_then(|t| stacks::host(&t.url)) {
                    self.settings.stacks.insert(h, text("name").trim().chars().take(24).collect());
                }
            }
            "keepstack" | "closestack" => {
                let (name, pinned) = (Some(text("name")), c["pinned"].as_bool().unwrap_or(false));
                let ids: Vec<Id> = self.order().into_iter().filter(|o| o.1 == name).map(|o| o.0).collect();
                for i in ids {
                    match self.tab(i) {
                        Some(t) if t.pinned != pinned => {}
                        Some(t) if c["cmd"] == "keepstack" => t.pinned = !pinned,
                        _ => self.close(i),
                    }
                }
            }
            "chrome" => {
                self.settings.chrome = c["value"].clone();
                #[cfg(target_os = "macos")]
                for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                    mac::round_corners(v, self.corner());
                }
            }
            "autostack" => self.settings.auto_stack = c["value"].as_bool().unwrap_or(true),
            "shortsinmini" => self.settings.shorts_in_mini = c["value"].as_bool().unwrap_or(true),
            "note" => {
                // Saving happens as you type, so nothing is redrawn here.
                let space = self.cur().key.clone();
                let body = text("text");
                match self.notes.list.iter_mut().find(|n| n.id == id) {
                    Some(n) => n.text = body,
                    None => self.notes.list.push(Note { id, space, text: body }),
                }
                self.save_notes();
                return;
            }
            "deletenote" => {
                self.notes.list.retain(|n| n.id != id);
                self.save_notes();
            }
            "exportnote" => {
                let note = self.notes.list.iter().find(|n| n.id == id).map(|n| n.text.clone());
                let dir = dirs::download_dir().or_else(|| Some(dirs::home_dir()?.join("Downloads")));
                if let (Some(body), Some(dir)) = (note, dir) {
                    let title: String = body.lines().next().unwrap_or_default().chars()
                        .filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(50).collect();
                    let title = if title.trim().is_empty() { "Note" } else { title.trim() };
                    let file = (1..).map(|i| dir.join(if i == 1 { format!("{title}.md") } else { format!("{title} {i}.md") }))
                        .find(|f| !f.exists());
                    let saved = file.and_then(|f| store::write(&f, body.as_bytes()).ok());
                    self.toast(if saved.is_some() { "Saved to Downloads, without encryption" } else { "The note could not be saved" });
                }
                return;
            }
            "unlocknotes" => self.notes_error = self.notes.unlock(&text("pass")).err().unwrap_or_default(),
            "locknotes" => self.notes.lock(),
            "erasenotes" => {
                self.notes.erase();
                self.notes_error.clear();
            }
            "engine" => self.settings.engine = text("value"),
            "sleep" => self.settings.sleep_minutes = c["value"].as_u64().unwrap_or(15),
            "remember" => {
                self.remember = c["value"].as_bool().unwrap_or(false);
                if !self.remember {
                    // Saved logins make no sense without the list of spaces they belong to.
                    for p in self.settings.kept.keys().cloned().collect::<Vec<_>>() {
                        self.keep_logins(&p, false);
                    }
                }
            }
            _ => return,
        }
        self.save();
        self.refresh();
        if matches!(c["cmd"].as_str(), Some("ready" | "select" | "space" | "close" | "splitwith" | "shortcut")) {
            self.focus();
        }
    }

    // ---- housekeeping -----------------------------------------------------

    /// Asks idle pages whether they can sleep. Pages playing media or holding
    /// half-written text say no.
    fn sleep_idle(&self) {
        let limit = match std::env::var("NILKU_SLEEP_SECONDS").ok().and_then(|s| s.parse().ok()) {
            Some(s) => s,
            None if self.settings.sleep_minutes == 0 => return,
            None => self.settings.sleep_minutes * 60,
        };
        let shown: Vec<Id> = self.spaces.iter().filter(|s| s.id == self.space).flat_map(|s| s.panes.clone()).collect();
        for t in &self.tabs {
            let (Some(v), false) = (&t.view, shown.contains(&t.id)) else { continue };
            if t.seen.elapsed() < Duration::from_secs(limit) {
                continue;
            }
            let (proxy, id) = (self.proxy.clone(), t.id);
            let _ = v.evaluate_script_with_callback(include_str!("busy.js"), move |r| {
                if r.trim_matches('"') == "idle" {
                    let _ = proxy.send_event(Ev::Sleep(id));
                }
            });
        }
    }

    fn save_notes(&mut self) {
        if let Err(e) = self.notes.save() {
            self.toast(&format!("Notes could not be saved: {e}"));
        }
    }

    fn save(&self) {
        let (Some(file), Some(_)) = (store::settings_file(), &self.saved_data) else { return };
        if !self.remember {
            // An empty list is how the next start knows not to remember.
            let off = json!({ "remember": false });
            let _ = store::write(&file, off.to_string().as_bytes());
            return;
        }
        let saved = Saved {
            settings: self.settings.clone(),
            spaces: self.spaces.iter().map(|s| SavedSpace {
                key: s.key.clone(),
                name: s.name.clone(),
                profile: s.profile.clone(),
                look: s.look.clone(),
                shortcuts: Some(s.shortcuts.clone()),
                pins: self.tabs.iter().filter(|t| t.space == s.id && t.pinned)
                    .map(|t| (t.url.clone(), t.title.clone())).collect(),
                color: None,
            }).collect(),
        };
        let result = serde_json::to_vec_pretty(&saved).map_err(std::io::Error::from).and_then(|b| store::write(&file, &b));
        if let Err(e) = result {
            eprintln!("could not save settings: {e}");
        }
    }

    fn load(&mut self) {
        let raw = store::settings_file().and_then(|f| fs::read(f).ok())
            // Version 0.1 was called Saral.
            .or_else(|| fs::read(dirs::config_dir()?.join("Saral/saral.json")).ok());
        let json: Option<Value> = raw.as_deref().and_then(|b| serde_json::from_slice(b).ok());
        self.remember = json.as_ref().is_none_or(|j| j["remember"] != false);
        let saved = json.and_then(|j| serde_json::from_value::<Saved>(j).ok());
        if let Some(s) = saved.filter(|s| !s.spaces.is_empty()) {
            self.settings = s.settings;
            if self.saved_data.is_none() {
                self.settings.kept.clear();
            }
            for (i, sp) in s.spaces.into_iter().enumerate() {
                let look = match sp.color {
                    Some(c) if sp.look.is_null() => json!({ "preset": c }),
                    _ => sp.look,
                };
                let shortcuts = sp.shortcuts.unwrap_or_else(|| store::starter_shortcuts(i == 1));
                let id = self.add_space(&sp.name, look, shortcuts);
                if let Some(s) = self.spaces.last_mut().filter(|_| store::is_key(&sp.key)) {
                    s.key = sp.key.clone();
                    s.profile = if store::is_key(&sp.profile) { sp.profile } else { sp.key };
                }
                for (url, title) in sp.pins.into_iter().filter(|p| address::allowed(&p.0) || p.0 == "nilku:notes") {
                    self.add_tab(id, url, title, true);
                }
            }
        } else {
            self.add_space("Home", json!({ "preset": "indigo" }), store::starter_shortcuts(false));
            self.add_space("Work", json!({ "preset": "tulsi" }), store::starter_shortcuts(true));
        }
        self.space = self.spaces[0].id;
        self.sweep();
    }

    fn handle(&mut self, e: Ev) {
        match e {
            Ev::Ui(m) => self.command(&m),
            Ev::Page(id, m) => self.page_message(id, &m),
            Ev::Key(k) => self.key(&k),
            Ev::Title(id, title) => {
                if let Some(m) = self.mini.as_mut().filter(|m| m.id == id) {
                    m.title = title.chars().take(300).collect();
                    m.window.set_title(&m.title);
                    return self.refresh();
                }
                self.sync_url(id);
                if let Some(t) = self.tab(id) {
                    t.title = title.chars().take(300).collect();
                }
                self.refresh();
            }
            Ev::Load(id, started, url) => {
                if let Some(t) = self.tab(id) {
                    t.loading = started;
                    if !url.is_empty() && url != "about:blank" {
                        t.url = url;
                    }
                }
                self.refresh();
            }
            Ev::NewTab(from, url) => {
                let space = self.tab(from).map(|t| t.space)
                    .or(self.mini.as_ref().filter(|m| m.id == from).map(|m| m.space));
                if let (true, Some(space)) = (address::allowed(&url), space) {
                    if self.settings.shorts_in_mini && stacks::is_short(&url) {
                        self.wants_mini = Some(MiniRequest { url, space });
                        return;
                    }
                    let id = self.add_tab(space, url, String::new(), false);
                    if space == self.space {
                        self.select(id);
                    }
                    self.refresh();
                }
            }
            Ev::Mini(id, seconds) => self.swap_mini(id, seconds),
            Ev::Sleep(id) => {
                if !self.cur().panes.contains(&id) {
                    self.sync_url(id);
                    if let Some(t) = self.tab(id) {
                        t.view = None;
                        t.loading = false;
                    }
                    self.refresh();
                }
            }
            Ev::Download(name) => self.toast(&if name.is_empty() {
                "Downloading to your Downloads folder".into()
            } else {
                format!("Downloading {name}")
            }),
        }
    }

    /// Runs on quit. Web pages go first so nothing is writing while we delete.
    fn shutdown(&mut self) {
        self.mini = None;
        self.tabs.clear();
        self.sessions.clear();
        #[cfg(not(target_os = "macos"))]
        {
            self.sweep();
            self.scratch.wipe();
        }
    }
}

/// Serves the sidebar's own files. Nothing from the web can load in there.
fn asset(path: &str) -> Response<Cow<'static, [u8]>> {
    let (kind, body): (_, &'static [u8]) = match path {
        "/" | "/index.html" => ("text/html", include_bytes!("../ui/index.html")),
        "/style.css" => ("text/css", include_bytes!("../ui/style.css")),
        "/look.js" => ("text/javascript", include_bytes!("../ui/look.js")),
        "/home.js" => ("text/javascript", include_bytes!("../ui/home.js")),
        "/grain.png" => ("image/png", include_bytes!("../ui/grain.png")),
        "/app.js" => ("text/javascript", include_bytes!("../ui/app.js")),
        _ => ("text/plain", b""),
    };
    Response::builder()
        .header("Content-Type", kind)
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'")
        .body(Cow::Borrowed(body))
        .expect("valid response")
}

fn main() -> Res<()> {
    #[cfg(not(target_os = "macos"))]
    if let (Some("--wipe"), Some(name)) = (std::env::args().nth(1).as_deref(), std::env::args().nth(2)) {
        session::scratch::finish_wipe(&name);
        return Ok(());
    }
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    #[allow(unused_mut)]
    let mut builder = WindowBuilder::new()
        .with_title("Nilku")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(640.0, 420.0));
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::WindowBuilderExtMacOS;
        builder = builder
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_automatic_window_tabbing(false)
            .with_traffic_light_inset(LogicalPosition::new(16.0, 20.0));
    }
    let window = builder.build(&event_loop)?;
    #[cfg(target_os = "macos")]
    let _menu = mac::menu(proxy.clone())?;

    #[cfg(not(target_os = "macos"))]
    let scratch = session::scratch::Scratch::new()?;
    #[cfg(target_os = "windows")]
    let mut context = WebContext::new(Some(scratch.dir.join("ui")));

    #[cfg(target_os = "windows")]
    let ui = WebViewBuilder::new_with_web_context(&mut context);
    #[cfg(not(target_os = "windows"))]
    let ui = WebViewBuilder::new();
    let p = proxy.clone();
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let ui = ui
        .with_incognito(true)
        .with_custom_protocol("nilku".into(), |_, req| asset(req.uri().path()))
        .with_url("nilku://localhost/")
        .with_navigation_handler(|u| {
            u.starts_with("nilku://localhost/") || u.starts_with("http://nilku.localhost/")
        })
        .with_ipc_handler(move |r| {
            let _ = p.send_event(Ev::Ui(r.into_body()));
        })
        .with_accept_first_mouse(true)
        .with_bounds(Area { x: 0.0, y: 0.0, w: size.width, h: size.height }.into());

    #[cfg(target_os = "linux")]
    let (ui, host) = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        // The scroller lets the window shrink below the size of the pages inside it.
        let scroller = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroller.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
        let host = gtk::Fixed::new();
        scroller.add(&host);
        let vbox = window.default_vbox().ok_or("window has no container")?;
        vbox.pack_start(&scroller, true, true, 0);
        scroller.show_all();
        (ui.build_gtk(&host)?, host)
    };
    #[cfg(not(target_os = "linux"))]
    let ui = ui.build_as_child(&window)?;

    let saved_data = store::claim();
    let notes = store::folder().filter(|_| saved_data.is_some()).map(|f| f.join("notes.nilku"));
    let mut app = App {
        tabs: vec![],
        mini: None,
        ui,
        sessions: HashMap::new(),
        #[cfg(target_os = "linux")]
        host,
        #[cfg(target_os = "windows")]
        _context: context,
        window,
        #[cfg(not(target_os = "macos"))]
        scratch,
        proxy,
        spaces: vec![],
        space: 0,
        areas: vec![],
        closed: vec![],
        wants_mini: None,
        notes: Notes::new(notes),
        notes_error: String::new(),
        settings: Settings::default(),
        remember: false,
        saved_data,
        ready: false,
        next: 0,
    };
    app.load();
    // `nilku https://example.com` opens that page straight away.
    for url in std::env::args().skip(1).filter(|a| a.starts_with("http")) {
        app.open(&url, "new");
    }

    let tick = Duration::from_secs(if std::env::var_os("NILKU_SLEEP_SECONDS").is_some() { 1 } else { 30 });
    event_loop.run(move |event, target, flow| {
        match event {
            Event::NewEvents(StartCause::Init) => *flow = ControlFlow::WaitUntil(Instant::now() + tick),
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                app.sleep_idle();
                *flow = ControlFlow::WaitUntil(Instant::now() + tick);
            }
            Event::UserEvent(e) => {
                app.handle(e);
                app.serve_mini(target);
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if window_id == app.window.id() {
                    *flow = ControlFlow::Exit;
                } else {
                    app.mini = None;
                    app.refresh();
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Resized(size), .. } => {
                let fit = |scale: f64| {
                    let s = size.to_logical::<f64>(scale);
                    Rect::from(Area { x: 0.0, y: 0.0, w: s.width, h: s.height })
                };
                if window_id == app.window.id() {
                    let _ = app.ui.set_bounds(fit(app.window.scale_factor()));
                } else if let Some(m) = &app.mini {
                    let _ = m.view.set_bounds(fit(m.window.scale_factor()));
                }
            }
            Event::LoopDestroyed => app.shutdown(),
            _ => {}
        }
    })
}
