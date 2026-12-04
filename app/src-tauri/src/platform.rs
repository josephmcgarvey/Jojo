//! Per-platform locations and user facts the rest of the app uses.

use std::path::PathBuf;

/// The user's home folder: `%USERPROFILE%` on Windows, `$HOME` elsewhere.
pub fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where settings.json, machines.toml, layout.json and snippets.json live:
/// the folder below, with `profiles/<name>` added when `JOJO_PROFILE`
/// selects a profile (see `jojod::paths::profile`).
pub fn config_dir() -> PathBuf {
    let base = base_config_dir();
    match jojod::paths::profile() {
        Some(name) => base.join("profiles").join(name),
        None => base,
    }
}

/// The default profile's folder: `%APPDATA%\Jojo` on Windows,
/// `~/Library/Application Support/Jojo` on macOS, and
/// `$XDG_CONFIG_HOME/jojo` (default `~/.config/jojo`) on Linux. Falls back
/// to the temporary folder when the base variable is missing.
fn base_config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Jojo")
    }
    #[cfg(target_os = "macos")]
    {
        home_dir().unwrap_or_else(std::env::temp_dir).join("Library").join("Application Support").join("Jojo")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|h| h.join(".config")))
            .unwrap_or_else(std::env::temp_dir)
            .join("jojo")
    }
}

/// The user's login shell from the user database (`pw_shell`, which
/// `chsh` changes). An app started from the Finder or the Dock does not
/// always have `$SHELL`, so the database is read instead.
#[cfg(unix)]
pub fn login_shell() -> Option<String> {
    // SAFETY: getpwuid returns a pointer to static storage or null; the
    // shell string is copied before any other call could overwrite it.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        let shell = std::ffi::CStr::from_ptr((*entry).pw_shell).to_string_lossy().into_owned();
        (!shell.is_empty()).then_some(shell)
    }
}

/// The local machine's name in the sidebar and messages.
pub const LOCAL_MACHINE_LABEL: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This PC" };

/// True when the session runs a tiling Wayland compositor or X11 window
/// manager: Hyprland, Sway, i3, niri, river, Qtile, bspwm or dwm, read from
/// the variable each one sets for its clients (HYPRLAND_INSTANCE_SIGNATURE,
/// SWAYSOCK, I3SOCK, NIRI_SOCKET) or from XDG_CURRENT_DESKTOP. Such a
/// window manager places and sizes every window itself and ignores the
/// minimize and maximize requests the title bar's buttons send (GitHub
/// issue #2). Always false on Windows and macOS.
pub fn tiling_window_manager(var: impl Fn(&str) -> Option<String>) -> bool {
    if !cfg!(all(unix, not(target_os = "macos"))) {
        return false;
    }
    let set = |name: &str| var(name).is_some_and(|v| !v.is_empty());
    if ["HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "I3SOCK", "NIRI_SOCKET"].into_iter().any(set) {
        return true;
    }
    const TILING: &[&str] = &["hyprland", "sway", "i3", "niri", "river", "qtile", "bspwm", "dwm"];
    var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|desktop| TILING.contains(&desktop.trim().to_ascii_lowercase().as_str()))
}

/// Variables the AppImage sets to fixed values, which `host_env_changes`
/// removes because their values do not point into the AppImage. AppImage's
/// AppRun sets APPDIR, APPIMAGE, ARGV0, OWD and PYTHONDONTWRITEBYTECODE=1;
/// linuxdeploy-plugin-gtk's hook (apprun-hooks/linuxdeploy-plugin-gtk.sh)
/// sets GTK_THEME to Adwaita:light or Adwaita:dark.
const APPIMAGE_FIXED_VARS: &[&str] = &["APPDIR", "APPIMAGE", "ARGV0", "OWD", "PYTHONDONTWRITEBYTECODE", "GTK_THEME"];

/// The changes that give a program started by the app the environment the
/// user's session had before the AppImage started (GitHub issue #1). Each
/// entry is a variable and its new value, or None to remove it.
///
/// The AppImage's AppRun and linuxdeploy-plugin-gtk's hook export
/// variables that point into the AppImage's mount (`$APPDIR`, for example
/// /tmp/.mount_jojoXXXX): LD_LIBRARY_PATH, PYTHONHOME, PYTHONPATH, PATH,
/// XDG_DATA_DIRS, GTK_PATH, GIO_MODULE_DIR, GDK_PIXBUF_MODULE_FILE and
/// others. The app's own process needs them (WebKitGTK's web process
/// inherits them), but jojod passes its environment to every shell it
/// starts, and there the bundled libraries break system programs: pacman
/// loads the bundled libcurl and fails with "undefined symbol", and python3
/// fails with "No module named 'encodings'".
///
/// The rules, applied only when APPDIR is set to an absolute path:
/// 1. A variable in `APPIMAGE_FIXED_VARS` is removed.
/// 2. A colon-separated list (PATH, LD_LIBRARY_PATH, XDG_DATA_DIRS,
///    PYTHONPATH and so on) loses every entry inside `$APPDIR`, and empty
///    entries; a list left with no entries is removed.
/// 3. Any other variable whose value is inside `$APPDIR` is removed.
///
/// Outside an AppImage (the .deb and .rpm packages, macOS and Windows)
/// APPDIR is not set and the list is empty.
pub fn host_env_changes(vars: impl IntoIterator<Item = (String, String)>) -> Vec<(String, Option<String>)> {
    let vars: Vec<(String, String)> = vars.into_iter().collect();
    let Some(appdir) = vars.iter().find(|(k, _)| k == "APPDIR").map(|(_, v)| v.trim_end_matches('/').to_owned()) else {
        return Vec::new();
    };
    if !appdir.starts_with('/') || appdir.len() < 2 {
        return Vec::new();
    }
    let inside = |value: &str| value == appdir || value.starts_with(&format!("{appdir}/"));
    let mut changes = Vec::new();
    for (key, value) in vars {
        if APPIMAGE_FIXED_VARS.contains(&key.as_str()) {
            changes.push((key, None));
        } else if value.contains(':') {
            let entries: Vec<&str> = value.split(':').collect();
            if !entries.iter().any(|e| inside(e)) {
                continue;
            }
            let kept: Vec<&str> = entries.into_iter().filter(|e| !e.is_empty() && !inside(e)).collect();
            changes.push((key, (!kept.is_empty()).then(|| kept.join(":"))));
        } else if inside(&value) {
            changes.push((key, None));
        }
    }
    changes
}

/// `host_env_changes` for this process, computed once. Empty except in the
/// Linux AppImage.
fn host_env() -> &'static [(String, Option<String>)] {
    static CHANGES: std::sync::OnceLock<Vec<(String, Option<String>)>> = std::sync::OnceLock::new();
    CHANGES.get_or_init(|| {
        if cfg!(target_os = "linux") {
            host_env_changes(std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))))
        } else {
            Vec::new()
        }
    })
}

/// Applies `host_env_changes` to a command the app starts: jojod, ssh,
/// ssh-keygen and xdg-open.
pub fn use_host_env(cmd: &mut std::process::Command) {
    for (key, value) in host_env() {
        match value {
            Some(value) => cmd.env(key, value),
            None => cmd.env_remove(key),
        };
    }
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tiling_tests {
    use super::tiling_window_manager;

    fn env<'a>(list: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| list.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    }

    #[test]
    fn detects_tiling_window_managers() {
        assert!(tiling_window_manager(env(&[("HYPRLAND_INSTANCE_SIGNATURE", "abc")])));
        assert!(tiling_window_manager(env(&[("XDG_CURRENT_DESKTOP", "sway")])));
        assert!(tiling_window_manager(env(&[("XDG_CURRENT_DESKTOP", "Hyprland")])));
        assert!(!tiling_window_manager(env(&[("XDG_CURRENT_DESKTOP", "ubuntu:GNOME")])));
        assert!(!tiling_window_manager(env(&[("XDG_CURRENT_DESKTOP", "KDE"), ("SWAYSOCK", "")])));
    }
}

#[cfg(test)]
mod host_env_tests {
    use super::host_env_changes;

    fn vars(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn changes_nothing_outside_an_appimage() {
        assert!(host_env_changes(vars(&[("PATH", "/usr/bin:/bin"), ("GTK_THEME", "Adwaita:dark")])).is_empty());
    }

    #[test]
    fn removes_the_appimage_variables_and_strips_its_paths() {
        let m = "/tmp/.mount_jojoAb12";
        let mut changes = host_env_changes(vars(&[
            ("APPDIR", m),
            ("APPIMAGE", "/home/u/.local/bin/jojo"),
            ("PATH", &format!("/home/u/.local/bin:{m}/usr/bin/:{m}/usr/sbin/:/usr/bin")),
            ("LD_LIBRARY_PATH", &format!("{m}/usr/lib/:{m}/usr/lib/x86_64-linux-gnu/")),
            ("PYTHONPATH", &format!("{m}/usr/share/pyshared/:")),
            ("PYTHONHOME", &format!("{m}/usr/")),
            ("PYTHONDONTWRITEBYTECODE", "1"),
            ("XDG_DATA_DIRS", &format!("{m}/usr/share/:/usr/share:/usr/local/share")),
            ("GTK_THEME", "Adwaita:light"),
            ("GDK_PIXBUF_MODULE_FILE", &format!("{m}//usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache")),
            ("HOME", "/home/u"),
            ("EDITOR", "nvim"),
            ("MANPATH", "/usr/share/man:/usr/local/share/man"),
            ("NOT_INSIDE", "/tmp/.mount_jojoAb12-other/x"),
        ]));
        changes.sort();
        let expected: Vec<(String, Option<String>)> = vec![
            ("APPDIR", None),
            ("APPIMAGE", None),
            ("GDK_PIXBUF_MODULE_FILE", None),
            ("GTK_THEME", None),
            ("LD_LIBRARY_PATH", None),
            ("PATH", Some("/home/u/.local/bin:/usr/bin")),
            ("PYTHONDONTWRITEBYTECODE", None),
            ("PYTHONHOME", None),
            ("PYTHONPATH", None),
            ("XDG_DATA_DIRS", Some("/usr/share:/usr/local/share")),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.map(str::to_string)))
        .collect();
        assert_eq!(changes, expected);
    }
}
