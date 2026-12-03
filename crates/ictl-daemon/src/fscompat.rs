//! 文件锁与文件权限的平台适配：unix 保持原 flock/0600 语义，windows 用 kernel32 的
//! LockFileEx / 目录 ACL 继承（本机声明 extern，不给依赖树添 windows-sys/winapi）。
//!
//! 锁语义对照：
//! - `flock(LOCK_EX|LOCK_NB)` ↔ `LockFileEx(EXCLUSIVE|FAIL_IMMEDIATELY)`：拿不到即 `WouldBlock`
//! - `flock(LOCK_SH|LOCK_NB)`（只为探测占用）↔ 独占探测锁（Windows 无共享区域锁；本机所有持有者都走本模块，结果一致）
//! - 锁随句柄关闭自动释放（CloseHandle），与 flock 随 fd 关闭一致；std `File` drop 即释放

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

/// kernel32 声明（windows）：LockFileEx/UnlockFileEx + OVERLAPPED
#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct Overlapped {
        pub internal: usize,
        pub internal_high: usize,
        pub offset_low: u32,
        pub offset_high: u32,
        pub event: *mut core::ffi::c_void,
    }
    pub const LOCKFILE_EXCLUSIVE_LOCK: u32 = 0x0000_0002;
    pub const LOCKFILE_FAIL_IMMEDIATELY: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn LockFileEx(
            file: *mut core::ffi::c_void,
            flags: u32,
            reserved: u32,
            bytes_to_lock_low: u32,
            bytes_to_lock_high: u32,
            overlapped: *mut Overlapped,
        ) -> i32;
    }
}

/// 锁冲突统一映射成 WouldBlock，其余错误原样返回（供轮询方按 kind 判断）
#[cfg(windows)]
fn would_block(e: io::Error) -> io::Error {
    if matches!(e.raw_os_error(), Some(33) | Some(5)) {
        // ERROR_LOCK_FAILED = 33, ERROR_ACCESS_DENIED = 5
        io::Error::from(io::ErrorKind::WouldBlock)
    } else {
        e
    }
}

/// 非阻塞独占锁：`Ok(())` 拿到；被占 `Err(WouldBlock)`
pub fn lock_exclusive_nb(f: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid descriptor, owned by `f`
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        let mut ov = win::Overlapped { internal: 0, internal_high: 0, offset_low: 0, offset_high: 0, event: std::ptr::null_mut() };
        // SAFETY: a valid handle, owned by `f`; OVERLAPPED zeroed with null event
        let ok = unsafe {
            win::LockFileEx(
                f.as_raw_handle(),
                win::LOCKFILE_EXCLUSIVE_LOCK | win::LOCKFILE_FAIL_IMMEDIATELY,
                0,
                u32::MAX,
                u32::MAX,
                &mut ov,
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(would_block(io::Error::last_os_error()))
        }
    }
}

/// 阻塞独占锁（短临界区用）
pub fn lock_exclusive(f: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid descriptor, owned by `f`
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }
    #[cfg(windows)]
    {
        // 不带 FAIL_IMMEDIATELY 即阻塞等待；用轮询等价（避免不可中断的长阻塞）
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            match lock_exclusive_nb(f) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            if std::time::Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "waiting for file lock"));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

/// 非阻塞共享锁（unix 原语义）。windows 无共享区域锁：用独占探测替代——本机所有持有者都走本模块的
/// 独占锁，探到独占即"被共享占着"的判定结果一致
pub fn lock_shared_nb(f: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid descriptor, owned by `f`
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } == 0 {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }
    #[cfg(windows)]
    {
        lock_exclusive_nb(f)
    }
}

/// `path` 私有化（unix 0700/0600 由调用方给 mode；windows ACL 继承，跳过）
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// 只给自己用的目录（unix 0700）
pub fn mkdir_private(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
    #[cfg(windows)]
    std::fs::create_dir_all(dir)
}

/// 读写/执行都不泄露给别人的普通文件选项（unix 0600 + O_NOFOLLOW；windows 省略）
pub fn open_rw_create_private(path: &Path) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    o.open(path)
}

/// 只在 `off` 处整写 `buf`（不改变后续追加位置语义：写完即回，调用方都在锁内串行）
pub fn write_at(f: &File, buf: &[u8], off: u64) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        f.write_all_at(buf, off)
    }
    #[cfg(windows)]
    {
        let mut c = f.try_clone()?;
        c.seek(SeekFrom::Start(off))?;
        c.write_all(buf)
    }
}

/// 从 `off` 整读 `buf`（不足则返回实际读到的长度，语义同 read_at）
pub fn read_at(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        f.read_at(buf, off)
    }
    #[cfg(windows)]
    {
        use std::io::Read;
        let mut c = f.try_clone()?;
        c.seek(SeekFrom::Start(off))?;
        c.read(buf)
    }
}

/// maintenance 维护租约（长期持有，unix 语义：共享租约可多把并存，与更新器的独占互斥）。
/// windows 上 LockFileEx 没有共享模式——用 CreateFileW 的共享模式做等价实现：
/// 共享 = share(READ|WRITE) 打开（只被 share=0 的独占者挡）；独占 = share(0) 打开（被任何人挡）。
/// 返回的 `File` 只作持有句柄用（Drop 即 CloseHandle 释放），与 flock 随 fd 关闭一致
pub fn maintenance_lease(path: &Path, exclusive: bool) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let f = open_rw_create_private(path)?;
        // SAFETY: a valid descriptor, owned by `f`
        let operation = if exclusive { libc::LOCK_EX } else { libc::LOCK_SH };
        if unsafe { libc::flock(f.as_raw_fd(), operation | libc::LOCK_NB) } == 0 {
            Ok(f)
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::FromRawHandle;
        #[repr(C)]
        struct SecurityAttributes {
            length: u32,
            descriptor: *mut core::ffi::c_void,
            inherit: i32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateFileW(
                name: *const u16,
                access: u32,
                share: u32,
                security: *mut SecurityAttributes,
                disposition: u32,
                flags: u32,
                template: *mut core::ffi::c_void,
            ) -> *mut core::ffi::c_void;
        }
        const GENERIC_READ: u32 = 0x8000_0000;
        const FILE_SHARE_READ_WRITE: u32 = 0x0000_0003;
        const OPEN_EXISTING: u32 = 3;
        const OPEN_ALWAYS: u32 = 4;
        const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;

        // 先试打开已有文件，没有就创建（共享打开对已存在文件不要求写权限）
        let mut wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).collect();
        wide.push(0);
        let share = if exclusive { 0 } else { FILE_SHARE_READ_WRITE };
        let disposition = if exclusive { OPEN_ALWAYS } else { OPEN_EXISTING };
        // SAFETY: null-terminated wide path outlives the call; default security; handle checked below
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                share,
                std::ptr::null_mut(),
                disposition,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle as isize == -1 {
            // 先打开不存在时（共享路径）改用 OPEN_ALWAYS 重试一次
            if !exclusive {
                // SAFETY: 同上
                let again = unsafe {
                    CreateFileW(
                        wide.as_ptr(),
                        GENERIC_READ,
                        share,
                        std::ptr::null_mut(),
                        OPEN_ALWAYS,
                        FILE_ATTRIBUTE_NORMAL,
                        std::ptr::null_mut(),
                    )
                };
                if again as isize != -1 {
                    // SAFETY: a valid fresh handle taken ownership of
                    return Ok(unsafe { File::from_raw_handle(again as *mut core::ffi::c_void) });
                }
            }
            let e = io::Error::last_os_error();
            // ERROR_SHARING_VIOLATION = 32, ERROR_ACCESS_DENIED = 5：都有人占着
            if matches!(e.raw_os_error(), Some(32) | Some(5)) {
                return Err(io::Error::from(io::ErrorKind::WouldBlock));
            }
            return Err(e);
        }
        // SAFETY: a valid fresh handle taken ownership of
        Ok(unsafe { File::from_raw_handle(handle as *mut core::ffi::c_void) })
    }
}

/// 当前用户是不是文件属主（maintenance 的安全检查）：windows 的等价是访问权限，MVP 恒真
pub fn owned_by_me(_path: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(std::fs::metadata(_path)?.uid() == unsafe { libc::geteuid() })
    }
    #[cfg(windows)]
    {
        Ok(true)
    }
}
