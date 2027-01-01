//! Where websites keep their cookies and caches while the browser is open.
//!
//! Each space gets its own session, and no session outlives the app:
//! - macOS: WebKit's in-memory store, nothing touches the disk.
//! - Linux: a private folder in the runtime directory (RAM-backed), deleted on quit.
//! - Windows: InPrivate profiles in a temporary folder, deleted on quit.

#[cfg(not(target_os = "macos"))]
pub mod scratch {
    use std::{
        fs, io,
        path::{Path, PathBuf},
        process::Command,
        thread::sleep,
        time::{Duration, Instant},
    };

    const PREFIX: &str = "nilku-session-";

    /// A folder for one run of the browser. Its lock file sits beside it, is
    /// created first, and stays locked until the browser has exited.
    pub struct Scratch {
        pub dir: PathBuf,
        _lock: fs::File,
    }

    fn base() -> PathBuf {
        #[cfg(target_os = "linux")]
        if let Some(d) = dirs::runtime_dir().filter(|d| d.is_dir()) {
            return d;
        }
        std::env::temp_dir()
    }

    fn lock_path(dir: &Path) -> PathBuf {
        dir.with_extension("lock")
    }

    /// True if the browser that made this folder is no longer running.
    fn abandoned(dir: &Path) -> bool {
        match fs::File::open(lock_path(dir)) {
            Ok(f) => f.try_lock().is_ok(),
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        }
    }

    impl Scratch {
        pub fn new() -> io::Result<Self> {
            let base = base();
            // Clean up after a crash.
            for e in fs::read_dir(&base)?.flatten() {
                if e.file_name().to_string_lossy().starts_with(PREFIX)
                    && e.file_type().is_ok_and(|t| t.is_dir())
                    && abandoned(&e.path())
                {
                    let _ = fs::remove_dir_all(e.path());
                    let _ = fs::remove_file(lock_path(&e.path()));
                }
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = base.join(format!("{PREFIX}{}-{stamp}", std::process::id()));
            let lock = fs::File::create_new(lock_path(&dir))?;
            lock.try_lock().map_err(io::Error::other)?;
            #[allow(unused_mut)]
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
            b.create(&dir)?;
            Ok(Self { dir, _lock: lock })
        }

        /// Deletes the folder now, and again from a short-lived copy of ourselves:
        /// the web engine's helpers can still write for a moment after we exit.
        pub fn wipe(&self) {
            let _ = fs::remove_dir_all(&self.dir);
            if let (Ok(me), Some(name)) = (std::env::current_exe(), self.dir.file_name()) {
                let _ = Command::new(me).arg("--wipe").arg(name).spawn();
            }
        }
    }

    /// The `--wipe` helper. Takes a folder name, never a path, so it cannot be
    /// pointed at anything else. Stops once the folder has stayed gone for 3 seconds.
    pub fn finish_wipe(name: &str) {
        if !name.starts_with(PREFIX) || name.contains(['/', '\\', '.']) {
            return;
        }
        let dir = base().join(name);
        let start = Instant::now();
        let mut gone = Instant::now();
        while start.elapsed() < Duration::from_secs(20) && gone.elapsed() < Duration::from_secs(3) {
            if !abandoned(&dir) || dir.exists() {
                gone = Instant::now();
            }
            if abandoned(&dir) {
                let _ = fs::remove_dir_all(&dir);
            }
            sleep(Duration::from_millis(200));
        }
        if !dir.exists() {
            let _ = fs::remove_file(lock_path(&dir));
        }
    }
}
