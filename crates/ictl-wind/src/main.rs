//! Windows 最小启动器：等价于 Unix 上 `iphone-control daemon`，但只带 daemon 一条路。
//!
//! 配置来源与 CLI 壳层一致：`Config::from_env`（ICTL_* 环境变量），控制接口默认本机回环 TCP
//! `127.0.0.1:27042`（`ICTL_SOCKET` 可覆盖成别的 `host:port`）。Java 侧 hnscrcpy 经这个端点
//! 收发 JSON 行请求与 screen_stream，行为与 macOS/Linux 的 ctl.sock 相同。
//!
//! 用法：`iphone-control-wind.exe`（前台运行；Ctrl-C 退出）。计划任务/服务注册由安装包处理。

use anyhow::Context;
use ictl_daemon::protocol;

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    // 日志：ICTL_LOG 覆盖；默认 info，并把设备隧道栈（idevice/plume/omnisette）抬到 debug 便于排障
    let filter = std::env::var(ictl_daemon::protocol::env::LOG)
        .ok()
        .filter(|v| !v.is_empty())
        .and_then(|v| tracing_subscriber::EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| {
            tracing_subscriber::EnvFilter::new("info,idevice=debug,plume_core=debug,omnisette=debug,ictl_device=debug")
        });
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(filter)
        .init();

    let data_dir = protocol::default_data_dir();
    let mut cfg = ictl_daemon::Config::from_env(&data_dir);
    // apps CLI 用 clap 消费 ICTL_SOCKET；这里直接读环境变量覆盖默认端点
    if let Ok(socket) = std::env::var(protocol::env::SOCKET)
        && !socket.is_empty()
    {
        cfg.socket = std::path::PathBuf::from(socket);
    }
    eprintln!(
        "iphone-control-wind: 控制接口 {}，数据目录 {}",
        cfg.socket.display(),
        data_dir.display()
    );
    ictl_daemon::run(cfg)
        .await
        .context("守护进程退出")
}
