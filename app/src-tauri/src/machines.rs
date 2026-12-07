//! `%APPDATA%\Jojo\machines.toml` (spec 4, Machine row; spec 8).
//!
//! The file lists the machines the sidebar shows. This PC (`id = "local"`,
//! `kind = "local"`) is always present and always first: `load` adds it when
//! the file lacks it and moves it to the front, and `remove` refuses it. A
//! missing file means This PC alone. A file that cannot be parsed is renamed
//! to `machines.toml.corrupt-<unix ms>` and replaced by This PC alone, so a
//! hand edit gone wrong never stops the app from starting.

use crate::bridge::LOCAL_MACHINE;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum MachineKind {
    Local,
    Ssh,
}

/// The operating system of a remote machine, which decides the commands
/// the app sends it over SSH (see `ssh::SshTarget::windows`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum RemoteOs {
    /// Linux or macOS: a POSIX shell runs the commands. The default.
    Unix,
    /// Windows: OpenSSH Server runs the commands with `cmd` (or PowerShell
    /// when its DefaultShell is set), and Jojo is installed per user in
    /// `%LOCALAPPDATA%\Jojo`.
    Windows,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
pub struct Machine {
    /// `local` for This PC; a ULID for each remote machine.
    pub id: String,
    pub label: String,
    pub kind: MachineKind,
    /// An alias from `~/.ssh/config` or `user@host`; `None` for This PC.
    #[serde(default)]
    pub ssh_host: Option<String>,
    /// A disabled machine is listed but not connected.
    #[serde(default = "enabled_default")]
    pub enabled: bool,
    /// The SSH port, for a location added with a username and password;
    /// None uses ssh's default (22, or the config's Port for an alias).
    #[serde(default)]
    pub port: Option<u16>,
    /// The key Jojo installed on the server when the location was added
    /// with a username and password (`~/.ssh/jojo_ed25519`).
    #[serde(default)]
    pub identity_file: Option<String>,
    /// The location signs in with a password, kept in the system credential
    /// store (see `credentials`), because the server did not accept a key.
    #[serde(default)]
    pub password: bool,
    /// The remote machine's operating system. Absent means Unix (Linux or
    /// macOS), so files written before this field existed load unchanged;
    /// `os = "windows"` is set by hand in machines.toml for a Windows
    /// computer, which the add-location flow cannot set up yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub os: Option<RemoteOs>,
}

impl Machine {
    /// How ssh reaches this machine, or None for This PC. A password
    /// location's password is read from the credential store here; when it
    /// is missing, ssh's sign-in fails and the window reports it.
    pub fn ssh_target(&self) -> Option<crate::ssh::SshTarget> {
        let host = self.ssh_host.clone()?;
        Some(crate::ssh::SshTarget {
            host,
            port: self.port,
            identity_file: self.identity_file.as_ref().map(std::path::PathBuf::from),
            password: if self.password { Some(crate::credentials::load(&self.id).unwrap_or_default()) } else { None },
            windows: self.os == Some(RemoteOs::Windows),
        })
    }
}

fn enabled_default() -> bool {
    true
}

/// The file's top level: `[[machines]]` tables.
#[derive(Debug, Default, Serialize, Deserialize)]
struct MachinesFile {
    #[serde(default)]
    machines: Vec<Machine>,
}

pub fn this_pc() -> Machine {
    Machine {
        id: LOCAL_MACHINE.into(),
        label: crate::platform::LOCAL_MACHINE_LABEL.into(),
        kind: MachineKind::Local,
        ssh_host: None,
        enabled: true,
        port: None,
        identity_file: None,
        password: false,
        os: None,
    }
}

pub fn default_path() -> PathBuf {
    crate::platform::config_dir().join("machines.toml")
}

/// This PC first, then the file's remote machines in file order.
fn normalized(machines: Vec<Machine>) -> Vec<Machine> {
    let local = machines.iter().find(|m| m.id == LOCAL_MACHINE).cloned().map(|m| Machine { kind: MachineKind::Local, ssh_host: None, enabled: true, port: None, identity_file: None, password: false, os: None, ..m });
    let mut out = vec![local.unwrap_or_else(this_pc)];
    // A usable remote entry has a host that ssh cannot read as an option and
    // an id that is unique, short enough for the bridge envelope and free of
    // the `:` that separates layout keys.
    let mut seen = std::collections::HashSet::new();
    out.extend(machines.into_iter().filter(|m| {
        m.id != LOCAL_MACHINE
            && m.kind == MachineKind::Ssh
            && m.ssh_host.as_deref().is_some_and(|h| !h.is_empty() && !h.starts_with('-'))
            && !m.id.is_empty()
            && m.id.len() <= 64
            && !m.id.contains(':')
            && seen.insert(m.id.clone())
    }));
    out
}

pub fn load(path: &Path) -> Vec<Machine> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(_) => return vec![this_pc()],
    };
    match toml::from_str::<MachinesFile>(&text) {
        Ok(file) => normalized(file.machines),
        Err(_) => {
            let mut aside = path.as_os_str().to_owned();
            aside.push(format!(".corrupt-{}", jojod::store::now_ms()));
            let _ = std::fs::rename(path, PathBuf::from(aside));
            vec![this_pc()]
        }
    }
}

/// Writes `machines.toml.tmp`, then renames it over `machines.toml`.
pub fn save(path: &Path, machines: &[Machine]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(&MachinesFile { machines: normalized(machines.to_vec()) }).map_err(std::io::Error::other)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(id: &str, host: &str) -> Machine {
        Machine { id: id.into(), label: host.into(), kind: MachineKind::Ssh, ssh_host: Some(host.into()), enabled: true, port: None, identity_file: None, password: false, os: None }
    }

    #[test]
    fn a_missing_file_is_this_pc_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("machines.toml")), vec![this_pc()]);
    }

    #[test]
    fn round_trips_with_this_pc_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.toml");
        save(&path, &[remote("01A", "onprem-server"), this_pc()]).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded, vec![this_pc(), remote("01A", "onprem-server")]);
        assert!(!dir.path().join("machines.toml.tmp").exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[machines]]") && text.contains("ssh_host = \"onprem-server\""), "{text}");
    }

    #[test]
    fn os_is_absent_for_unix_and_kept_for_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.toml");
        std::fs::write(
            &path,
            "[[machines]]\nid = \"01U\"\nlabel = \"server\"\nkind = \"ssh\"\nssh_host = \"onprem-server\"\n\n[[machines]]\nid = \"01W\"\nlabel = \"Surface Book (Windows)\"\nkind = \"ssh\"\nssh_host = \"laptop\"\nos = \"windows\"\n",
        )
        .unwrap();
        let loaded = load(&path);
        assert_eq!(loaded[1].os, None, "a file without os loads as before");
        assert!(!loaded[1].ssh_target().unwrap().windows);
        assert_eq!(loaded[2].os, Some(RemoteOs::Windows));
        assert!(loaded[2].ssh_target().unwrap().windows);
        save(&path, &loaded).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("os = ").count(), 1, "only the Windows entry is written with os: {text}");
        assert_eq!(load(&path), loaded);
    }

    #[test]
    fn adds_this_pc_and_drops_entries_that_cannot_connect() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.toml");
        std::fs::write(&path, "[[machines]]\nid = \"01A\"\nlabel = \"box\"\nkind = \"ssh\"\n\n[[machines]]\nid = \"01B\"\nlabel = \"no host\"\nkind = \"ssh\"\n").unwrap();
        let loaded = load(&path);
        assert_eq!(loaded, vec![this_pc()], "an ssh machine without ssh_host is dropped");
    }

    #[test]
    fn a_corrupt_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.toml");
        std::fs::write(&path, "not = [toml").unwrap();
        assert_eq!(load(&path), vec![this_pc()]);
        assert!(!path.exists());
        assert!(std::fs::read_dir(dir.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with("machines.toml.corrupt-")));
    }
}
