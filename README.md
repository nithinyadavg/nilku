<img src="assets/icon.svg" width="96" alt="">

# Nilku

A small, private web browser with its tabs down the side. Say "NEEL-koo", from *neeli kannu*, "blue eye" in Telugu and Kannada.

**[Website](https://nithinyadavg.github.io/nilku/)** · **[Download](https://github.com/nithinyadavg/nilku/releases)** · macOS, Windows and Linux

![A web page and notes side by side in Nilku](docs/split.png)

> **Early and made for fun (0.2).** It runs and it is usable, but expect bugs. Keep another browser for banking.

## What it does

- **Spaces.** Separate sets of tabs, each with its own look and home page. Swipe sideways on the sidebar to change space.
- **Profiles.** Each space has its own logins, or shares them with another space.
- **Home pages.** Up to 15 shortcuts per space, five across and three down.
- **Stacks.** Two or more shopping tabs become a Shopping stack by themselves. The same goes for travel, food, jobs, code, documents and research. Type `stack Recipes` in the command bar to make your own.
- **Mini player.** YouTube Shorts and Instagram reels open in a small window that stays on top. Any page can move there and back.
- **Notes** beside the page you are reading, encrypted if you choose to keep them.
- **Split view** with up to four pages, each with its own close button in the corner.
- **Your colours.** Hue, strength, blends, textures, fonts, sizes and corners.
- **Sleeping tabs.** Tabs unused for 15 minutes leave memory and reload when you return. Tabs playing media or holding typed text stay awake.

## Privacy

- No accounts, telemetry or servers.
- **Cookies and logins are gone when you quit**, unless you tick "Stay signed in after quitting" for a profile.
- **History is never saved.** Spaces, looks, shortcuts and pinned tabs are, in a readable file on your computer. You can turn that off.
- **Notes vanish when you quit**, unless you set a passphrase. Then they are saved encrypted (XChaCha20-Poly1305, with an Argon2id key). A forgotten passphrase cannot be recovered. Exported notes are plain text.
- Sites are sorted into stacks by a list inside the app. No address is looked up online.
- Nothing you type is sent until you press Enter. Websites still see your IP address, as with any browser.

On Linux and Windows, temporary cookies sit in a private folder that is deleted within seconds of quitting. On macOS they stay in memory.

## Engine

Nilku uses the web engine your system already has, which keeps the app to a few megabytes.

| System | Engine |
| --- | --- |
| macOS 13+ | WebKit, the engine in Safari |
| Linux | WebKitGTK |
| Windows | WebView2, which **is** Chromium-based |

Windows has no built-in WebKit, so avoiding Chromium there would mean bundling a whole engine.

Video quality, 4K, HDR and protected streaming (Netflix, Prime Video) depend on that engine and your hardware. Protected streaming does not work on Linux.

## Build it

Install [Rust](https://rustup.rs), then:

| System | Also needed | Command |
| --- | --- | --- |
| macOS | Nothing: the script sets up what is missing | `bash scripts/mac.sh` |
| Linux | `libwebkit2gtk-4.1-dev` | `cargo run --release` |
| Windows | Visual Studio C++ build tools | `cargo run --release` |

Downloads are not signed by Apple or Microsoft, so your system will warn you the first time. On macOS, allow it in System Settings → Privacy & Security.

## Shortcuts

| | macOS | Windows, Linux |
| --- | --- | --- |
| New tab / edit address | ⌘T / ⌘L | Ctrl+T / Ctrl+L |
| Close / reopen tab | ⌘W / ⇧⌘T | Ctrl+W / Ctrl+Shift+T |
| Mini player, and back | ⇧⌘M | Ctrl+Shift+M |
| Notes | ⇧⌘N | Ctrl+Shift+N |
| Split view | ⇧⌘D | Ctrl+Shift+D |
| Space home page | ⇧⌘H | Ctrl+Shift+H |
| Next / previous space | ⌥⌘→ / ⌥⌘← | Ctrl+Alt+→ / Ctrl+Alt+← |
| Go to space / tab 1–9 | ⌃1–9 / ⌘1–9 | Alt+1–9 / Ctrl+1–9 |
| Show or hide sidebar | ⌘S | Ctrl+S |

## Folders

```
src/        The browser, in Rust
  main.rs     windows, tabs, spaces, mini player
  stacks.rs   which sites belong in which stack
  notes.rs    encrypted notes
  store.rs    what is remembered between runs
  address.rs  addresses and search engines
  session.rs  temporary cookies, deleted on quit
  mac.rs      macOS menu and cookies
  page.js     shortcuts inside web pages
ui/         The sidebar, home page and notes: plain HTML, CSS and JavaScript
  look.js     colours, textures, fonts
docs/       The website
scripts/    macOS packaging
assets/     Icon
```

The sidebar is an ordinary web page. Each website is a separate native view placed in the space the sidebar leaves for it. Rust keeps all the state and sends it to the sidebar to draw.

## Not there yet

Ad blocking, find in page, a downloads list, extensions, password managers, drawing in notes, sharing notes, clear error pages, and camera or location access on Linux.

## Credits

Made by [Nithin Yadav Gopinath](https://github.com/nithinyadavg) together with Claude, Anthropic's AI model. Built on [wry and tao](https://github.com/tauri-apps/wry). Inspired by how Arc worked; not affiliated, and no shared code.

[MIT licensed](LICENSE): use it, change it, ship your own.
