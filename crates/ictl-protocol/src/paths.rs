//! Default socket/data paths and privilege helpers.

use std::path::PathBuf;

/// 以 root 运行（系统服务）时的控制接口和数据目录
pub const SYSTEM_SOCKET: &str = "/run/iphone-control/ctl.sock";
pub const SYSTEM_DATA_DIR: &str = "/var/lib/iphone-control";

/// windows：控制端点是 `127.0.0.1:端口` 文本（存进 PathBuf，签名零改动），不是文件
pub const WINDOWS_DEFAULT_ENDPOINT: &str = "127.0.0.1:27042";

#[cfg(unix)]
pub fn running_as_root() -> bool {
    // SAFETY: geteuid 没有前置条件，也不会失败
    unsafe { libc::geteuid() == 0 }
}

/// windows 没有传统意义上的 root 权限语义；以管理员运行时也走同一套用户目录
#[cfg(windows)]
pub fn running_as_root() -> bool {
    false
}

/// 默认数据目录：root 用 [`SYSTEM_DATA_DIR`]；普通用户（从源码运行）用 `$XDG_DATA_HOME/iphone-control`，
/// 即 `~/.local/share/iphone-control`
#[cfg(unix)]
pub fn default_data_dir() -> PathBuf {
    if running_as_root() {
        return SYSTEM_DATA_DIR.into();
    }
    let xdg = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    match xdg
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".local/share")))
    {
        Some(base) => base.join("iphone-control"),
        None => SYSTEM_DATA_DIR.into(),
    }
}

/// windows：`%LOCALAPPDATA%\iphone-control`
#[cfg(windows)]
pub fn default_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("iphone-control")
}

/// 默认控制接口：root 用 [`SYSTEM_SOCKET`]；普通用户用 `$XDG_RUNTIME_DIR/iphone-control/ctl.sock`，
/// 没有这个变量时放进默认数据目录。守护进程、MCP、CLI 用同一个函数算，不用另外配置就能找到彼此
#[cfg(unix)]
pub fn default_socket() -> PathBuf {
    if running_as_root() {
        return SYSTEM_SOCKET.into();
    }
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(run) => PathBuf::from(run).join("iphone-control/ctl.sock"),
        None => default_data_dir().join("ctl.sock"),
    }
}

/// windows：回环 TCP 端点文本（`127.0.0.1:27042`），可用 `ICTL_SOCKET`/`--socket` 覆盖成别的 `host:port`
#[cfg(windows)]
pub fn default_socket() -> PathBuf {
    PathBuf::from(WINDOWS_DEFAULT_ENDPOINT)
}
