//! 控制通道的跨平台传输：unix 用 UDS（保持原行为），windows 用本机回环 TCP。
//!
//! 端点描述统一走 `&Path`：unix 是 ctl.sock 路径；windows 是 `127.0.0.1:端口` 文本
//! （存进 PathBuf，签名零改动）。windows 默认端口 [`WINDOWS_DEFAULT_PORT`]，
//! 可用 `--socket 127.0.0.1:12345` / `ICTL_SOCKET` 覆盖。

/// 本机回环上监听/连接的默认端口（windows）
pub const WINDOWS_DEFAULT_PORT: u16 = 27042;

#[cfg(unix)]
pub type IpcStream = tokio::net::UnixStream;

#[cfg(windows)]
pub type IpcStream = tokio::net::TcpStream;

/// 连到控制端点：unix 连 UDS；windows 连 `host:port` 文本描述的回环 TCP。
pub async fn connect_endpoint(socket: &std::path::Path) -> std::io::Result<IpcStream> {
    #[cfg(unix)]
    {
        tokio::net::UnixStream::connect(socket).await
    }
    #[cfg(windows)]
    {
        let addr = parse_endpoint(socket)?;
        tokio::net::TcpStream::connect(addr).await
    }
}

/// 监听控制端点：unix 监 UDS；windows 监 `127.0.0.1:端口`（只绑回环）。
pub async fn bind_endpoint(socket: &std::path::Path) -> std::io::Result<EndpointListener> {
    #[cfg(unix)]
    {
        tokio::net::UnixListener::bind(socket)
    }
    #[cfg(windows)]
    {
        let addr = parse_endpoint(socket)?;
        Ok(tokio::net::TcpListener::bind(addr).await?)
    }
}

#[cfg(unix)]
pub type EndpointListener = tokio::net::UnixListener;

#[cfg(windows)]
pub type EndpointListener = tokio::net::TcpListener;

/// 从端点接受一个连接（unix/windows 泛型收口）。
pub async fn accept(listener: &mut EndpointListener) -> std::io::Result<IpcStream> {
    #[cfg(unix)]
    {
        let (stream, _) = listener.accept().await?;
        Ok(stream)
    }
    #[cfg(windows)]
    {
        let (stream, _) = listener.accept().await?;
        Ok(stream)
    }
}

/// windows：把 `host:port` 文本端点解析成 SocketAddr（PathBuf 承载）。
#[cfg(windows)]
fn parse_endpoint(socket: &std::path::Path) -> std::io::Result<std::net::SocketAddr> {
    socket
        .to_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("windows 控制端点须是 host:port（如 127.0.0.1:{WINDOWS_DEFAULT_PORT}），得到：{}", socket.display()),
            )
        })
}

/// 「socket 是不是本目录下的一个文件」在 windows 上不成立（端点是 host:port）：
/// 文件类操作（marker、权限、umask）全部只在 unix 有意义。
#[cfg(windows)]
pub fn is_file_endpoint() -> bool {
    false
}

#[cfg(unix)]
pub fn is_file_endpoint() -> bool {
    true
}

/// 流拆分后的读/写半边（unix 与 tcp 各自的类型，签名收口用）
#[cfg(unix)]
pub type IpcReadHalf = tokio::net::unix::OwnedReadHalf;
#[cfg(unix)]
pub type IpcWriteHalf = tokio::net::unix::OwnedWriteHalf;
#[cfg(windows)]
pub type IpcReadHalf = tokio::net::tcp::OwnedReadHalf;
#[cfg(windows)]
pub type IpcWriteHalf = tokio::net::tcp::OwnedWriteHalf;
