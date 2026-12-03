//! A shared lease covers every host client and device operation. The updater alone takes the
//! exclusive lease, across daemon restarts. The kernel cancels either lease on process death.
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::fscompat;

/// The host's own directory for what isn't any one installation's: the maintenance lock, the instance registry's
/// anchor ([`crate::instance`]). Doesn't depend on `XDG_*`
pub fn host_dir() -> io::Result<PathBuf> {
    directory()
}

fn directory() -> io::Result<PathBuf> {
    // Independent of the socket, XDG runtime directory and executable: a second Viewer, even
    // one talking to a different socket, or a direct WDA client must still count as active.
    // unix：非 root 时 default_data_dir 就是 HOME/.local/share/iphone-control，root 时是 SYSTEM_DATA_DIR，等价原逻辑；
    // windows：%LOCALAPPDATA%\iphone-control
    Ok(crate::protocol::default_data_dir())
}

/// 维护租约：`exclusive` = 更新器独占，共享 = 设备操作/客户端
fn lock(dir: &Path, exclusive: bool) -> io::Result<File> {
    fscompat::mkdir_private(dir)?;
    // windows：目录属主/权限位检查无对应语义（%LOCALAPPDATA% 本身私有），跳过（MVP）
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let owner = dir.metadata()?;
        if owner.uid() != unsafe { libc::geteuid() } || owner.mode() & 0o022 != 0 {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "unsafe host maintenance directory"));
        }
    }
    // Separate open file descriptions, including within the same process, conflict（共享租约可多把并存）
    let f = fscompat::maintenance_lease(&dir.join("maintenance.lock"), exclusive).map_err(|e| {
        if e.kind() == io::ErrorKind::WouldBlock {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                "Busy: host update or device client is active; retry when idle",
            )
        } else {
            e
        }
    })?;
    Ok(f)
}

/// Busy is not always a client: the daemon itself holds the shared lease while it works on the phone (every
/// status tick, starting WDA, re-signing, the Apple ID check), from milliseconds to a couple of minutes
pub fn exclusive() -> io::Result<File> {
    lock(&directory()?, true).map_err(|e| {
        if e.kind() == io::ErrorKind::WouldBlock {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                "the phone is in use by a client (control page, MCP) or by the daemon's own work \
                 (status check, starting WDA, re-signing)",
            )
        } else {
            e
        }
    })
}

/// journal 路径的落盘编解码：unix 无损 os_bytes，windows UTF-8
#[cfg(unix)]
fn encode_journal(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(windows)]
fn encode_journal(p: &Path) -> Vec<u8> {
    p.to_string_lossy().into_owned().into_bytes()
}

#[cfg(unix)]
fn decode_journal(data: Vec<u8>) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(data))
}

#[cfg(windows)]
fn decode_journal(data: Vec<u8>) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(&data).into_owned())
}

fn pending(dir: &Path) -> io::Result<Option<PathBuf>> {
    let data = match std::fs::read(dir.join("maintenance.pending")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let path = decode_journal(data);
    if !path.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid maintenance journal path"));
    }
    Ok(path.try_exists()?.then_some(path))
}

/// Called under the exclusive lease, before the durable transaction journal is created.
/// Removing the journal at commit makes this pointer inert, even if the updater then dies.
pub fn mark_pending(journal: &Path) -> io::Result<()> {
    remember(&directory()?, journal)
}

fn remember(dir: &Path, journal: &Path) -> io::Result<()> {
    if let Some(path) = pending(dir)? {
        if path == journal {
            return Ok(());
        }
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("recover the pending transaction at {}", path.display()),
        ));
    }
    let temp = dir.join("maintenance.pending.tmp");
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = opts.open(&temp)?;
    file.write_all(&encode_journal(journal))?;
    file.sync_all()?;
    std::fs::rename(temp, dir.join("maintenance.pending"))?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn shared_in(dir: &Path) -> io::Result<File> {
    let lease = lock(dir, false)?;
    if let Some(journal) = pending(dir)? {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            format!("Host update recovery pending ({}); run iphone-control update recover", journal.display()),
        ));
    }
    Ok(lease)
}

pub fn shared() -> io::Result<File> {
    shared_in(&directory()?)
}

pub(crate) fn active() -> Option<bool> {
    match shared() {
        Ok(_) => Some(false),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Some(true),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_journal_blocks_other_installs_after_lock_owner_dies() {
        let dir = std::env::temp_dir().join(format!("ictl-pending-{}", std::process::id()));
        let install = dir.join("prefix").join("journal.json");
        let other = dir.join("another-prefix").join("journal.json");
        let lease = lock(&dir, true).unwrap();
        remember(&dir, &install).unwrap();
        std::fs::create_dir_all(install.parent().unwrap()).unwrap();
        std::fs::write(&install, "prepared").unwrap();
        drop(lease);
        // refused for the journal left behind, not because the lock is still held
        assert!(is_pending(&shared_once_free(&dir).unwrap_err()));
        assert_eq!(remember(&dir, &other).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        std::fs::remove_file(install).unwrap();
        shared_once_free(&dir).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The refusal for a pending transaction ([`shared_in`]), not for a lock held by someone
    fn is_pending(e: &io::Error) -> bool {
        e.kind() == io::ErrorKind::WouldBlock && e.to_string().contains("recovery pending")
    }

    /// [`shared_in`] once the lock is free again (see [`once_free`]): a refusal for a pending transaction is returned
    /// at once
    fn shared_once_free(dir: &Path) -> io::Result<File> {
        for _ in 0..100 {
            match shared_in(dir) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && !is_pending(&e) => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                r => return r,
            }
        }
        shared_in(dir)
    }
    /// A lock that is free again: another test spawning a process meanwhile (procs.rs) briefly holds a copy of the
    /// dropped descriptor in the child until it execs, and the lock with it
    fn once_free(dir: &Path, exclusive: bool) -> File {
        for _ in 0..100 {
            match lock(dir, exclusive) {
                Ok(f) => return f,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                Err(e) => panic!("{e}"),
            }
        }
        panic!("still locked after 2 s");
    }

    #[test]
    fn readers_exclude_maintenance_and_resume_after_it() {
        let dir = std::env::temp_dir().join(format!("ictl-lease-{}", std::process::id()));
        let client = lock(&dir, false).unwrap();
        let signing = lock(&dir, false).unwrap();
        assert_eq!(lock(&dir, true).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        drop(client);
        assert!(lock(&dir, true).is_err());
        drop(signing);
        let update = once_free(&dir, true);
        assert!(lock(&dir, false).is_err());
        drop(update);
        once_free(&dir, false);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
