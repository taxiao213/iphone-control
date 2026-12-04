# iphone-control（Windows 增强版）

> 让 AI 代理或桌面客户端操控插在 **Windows / macOS / Linux** 电脑上的真实 iPhone——一个 Rust 二进制，无需 Xcode、无需付费开发者账号、无需越狱，iOS 27 起连 Apple ID 也不需要。
>
> 本仓库是 [Derrors/iphone-control](https://github.com/Derrors/iphone-control)（v0.3.4，MIT）的增强 fork，由 [taxiao](https://github.com/taxiao213) 维护：**协议与工具完全兼容，新增 Windows 平台支持**（真机端到端验证：iPhone 11 Pro / iOS 27.2.1）。

[English](README.md)

## 平台支持

| | macOS / Linux | **Windows 10/11** |
| --- | --- | --- |
| 守护进程 | `iphone-control daemon`（ctl.sock，launchd/systemd 托管） | `iphone-control-wind.exe`（本机回环 TCP `127.0.0.1:27042`） |
| CLI 壳层（setup/service/viewer/update…） | ✅ | —（经 IPC 客户端驱动，见下） |
| iOS 27+ 原生控制（**零签名**：HID 触摸/按键、无障碍读屏、CoreDevice 取流） | ✅ | ✅ |
| iOS 17–26 WDA 路线 | ✅（需免费 Apple ID 签名） | ✅（签名仍在设备侧） |
| 前置要求 | usbmuxd 系统自带 / apt 安装 | [Apple Mobile Device Service](https://support.apple.com/en-us/HT104152)（`winget install Apple.AppleMobileDeviceSupport` 或随 iTunes/Apple Devices） |

**Windows 构建**（rustup GNU 目标 + MinGW-w64 gcc）：

```powershell
rustup default stable-x86_64-pc-windows-gnu
cargo build -p ictl-wind --release
.\target\release\iphone-control-wind.exe   # 监听 127.0.0.1:27042，ICTL_SOCKET 可覆盖
```

每个 push 都有 [CI](.github/workflows/ci.yml) 三平台构建，Windows 产物（exe）附在 Actions artifacts 里。

**桌面客户端**：[hnscrcpy](https://github.com/taxiao213/hnscrcpy) 是参考实现——设备列表、投屏窗口、触摸远控、同设备多开，三个桌面平台共用同一 daemon 协议。

## 能力一览（继承上游）

- **iOS 27+ 原生控制**：屏幕经系统无障碍服务读取，触摸/滑动/按键经 HID 注入，App 经 CoreDevice 启动——手机上什么都不装，零签名秒级就绪
- **iOS 17–26 WDA 路线**：免费 Apple ID 签名WebDriverAgent，7 天到期前自动重签，路线持续维护
- **MCP 工具 18 个**：状态/截屏/元素树/点击/滑动/文本输入/硬件按键/App 管理/等待条件/批量执行等（完整清单见[英文 README](README.md#mcp-tools)）
- **无人值守**：插拔/重启/断连自动恢复；密码自动解锁；Telegram/Bark 通知；`doctor` 分层诊断

## 上游文档

完整的部署指南、MCP 工具参数、CLI 参考、安全与隐私说明均在上游文档站：[derrors.github.io/iphone-control](https://derrors.github.io/iphone-control/en/)。

## 许可

[MIT](LICENSE)。第三方组件清单：[THIRD_PARTY.md](THIRD_PARTY.md)。
原始 macOS/Linux 工作版权归上游作者所有；Windows 支持与本仓库的改动 © 2026 taxiao。

## 社区与支持

| 渠道 | 信息 |
|------|------|
| **作者** | taxiao |
| **微信公众号** | 他晓 |
| **GitHub** | <https://github.com/taxiao213> |

> 💬 **交流群**：扫码直接进群，问题反馈 / 使用交流 / 更新通知；如二维码已过期，可添加个人微信回复「**他晓**」拉你进群。

| 微信公众号「他晓」 | 交流群（扫码进群） | 打赏支持 |
|:---:|:---:|:---:|
| <img src="images/qrcode_gzh.jpg" width="200"> | <img src="images/qrcode_group.jpg" width="200"> | <img src="images/qrcode_ds.jpg" width="200"> |
