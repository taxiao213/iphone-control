# iphone-control v1.0.0 — Windows 增强版首发

> 标签说明的完整版（annotated tag `v1.0.0` 指向此文档）。
> 基线：[Derrors/iphone-control](https://github.com/Derrors/iphone-control) v0.3.4（MIT）。本版本在完整保留上游 macOS/Linux 能力的基础上，新增 **Windows 平台支持**，并通过三平台 CI 验证。

## Windows 支持（本版本核心）

- **`iphone-control-wind.exe`**：Windows 守护进程，控制接口为本机回环 TCP `127.0.0.1:27042`（`ICTL_SOCKET` 可覆盖），协议与 macOS/Linux 的 ctl.sock **逐字节一致**——每行一个 JSON 请求/响应，`screen_stream` 后接裸 HEVC 帧并携带旋转元数据。
- **iOS 27+ 原生路线全功能**（免签名）：status（分辨率/锁屏/前台 App）、截图（点坐标 1:1）、HID 触摸（down/move/up，连击与长按真实生效）、视频流（含 rotation 元数据）、同 daemon 多客户端并发。
- **前置要求**：Windows 10 x64 起；Apple Mobile Device Service（`winget install Apple.AppleMobileDeviceSupport` 或随 iTunes/Apple Devices）；iPhone 开发者模式 + 数据线信任配对。
- **边界（如实）**：CLI 壳层（setup/service/viewer/update 等）暂为 macOS/Linux 专属，Windows 经 IPC 客户端驱动——[hnscrcpy](https://github.com/taxiao213/hnscrcpy) 为参考实现；daemon 前台运行；文件权限的 unix 语义在 Windows 以 ACL 等价处理。

## 移植要点（详见各补丁文件的 cfg(windows) 分支）

- 传输抽象：Unix socket ↔ 回环 TCP 双端点，读写 API 统一（`transport.rs`）
- 文件锁：`flock` ↔ `LockFileEx`；**共享维护租约在 Windows 用 `CreateFileW` 共享模式实现真共享语义**（独占探测降级会导致多组件互斥死锁——真机定位并修复的坑）
- usbmuxd：idevice 在非 unix 平台原生走 TCP `127.0.0.1:27015`（Apple AMDS 约定），零改动
- 开发者镜像：下载 → Apple TSS 个性化签票 → cryptexd 挂载，全程 daemon 自治，挂载结果跟手机走（换电脑免重挂）

## CI/CD

`.github/workflows/ci.yml` 三平台矩阵：macOS / Ubuntu 构建全 workspace 并跑测试套件；Windows 以 rustup GNU 目标 + MinGW-w64 构建 `ictl-wind` 并产出 exe artifact。tag 构建产物见 Actions。

## 验证记录

iPhone 12,1（iPhone 11 Pro）/ iOS 27.2.1 / USB，Windows 11 x64：配对（信任）→ 开发者镜像自动挂载 → 「原生控制就绪（无障碍服务、HID，不用 WDA）」→ status / screenshot / touch / screen_stream / 双客户端并发逐项实测通过。参考客户端 [hnscrcpy](https://github.com/taxiao213/hnscrcpy) 的 Windows 版同协议接入。

## 许可

MIT。原始 macOS/Linux 工作与全部上游文档版权归 [Derrors/iphone-control](https://github.com/Derrors/iphone-control) 作者所有；Windows 支持与本仓库改动 © 2026 taxiao。
