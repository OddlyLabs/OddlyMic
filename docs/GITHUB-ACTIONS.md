# GitHub Actions 分层验收

`.github/workflows/ci.yml` 已配置。在 [Build and test](https://github.com/OddlyLabs/OddlyMic/actions/workflows/ci.yml) 按提交查看验收结果。公开仓库只运行四项托管任务。Windows 托管任务会检查版本表和模拟录音脚本的会话隔离。模拟器任务还会验证合成二维码图像、Android Keystore 迁移和本机发现服务。

## 自动运行

对 push 和 pull request 运行以下 hosted jobs：

- `portable`：Ubuntu Rust workspace 测试。
- `windows`：Windows fmt、严格 Clippy、Rust 软件测试、桌面/驱动/C++ 编译和 WDK 构建。只编译驱动；不安装、加载驱动或启动 Windows 音频应用。
- `android`：构建 ARM64 与 x86_64 debug APK、instrumentation APK、Root 包和模拟器用 Rust/native fixture；运行 lint、签名、16 KiB 对齐、版本和 Root 包内容检查。
- `android-emulator`：Ubuntu 24.04 KVM 上 API 36 x86_64 AVD，运行 JNI/native 合成 Opus fixture、Android instrumentation、Rust/接收测试、四项显式虚拟时钟测试、目录交换 helper 和 mksh/BusyBox Root 脚本测试。

这些任务不会打开物理录音设备、相机、Root shell 或真实 Wi-Fi。Android ARM64 是交叉编译和 APK 内容检查，不代表 ARM64 真机运行通过。Actions 上传的 APK 是 debug 签名测试包，不是生产发布包。

## VMware job

`driver-lab` 只接受 `workflow_dispatch`，并同时要求：

1. 仓库为 private，工作流运行在 default branch。
2. Repository variable `ODDLYMIC_DRIVER_LAB_ENABLED` 设置为 `true`。
3. GitHub Environment `driver-lab` 已创建并设置 required reviewers；建议只允许 default branch 部署。
4. 专用 VMware 来宾已注册为 self-hosted runner，标签为 `Windows`、`X64`、`oddlymic-driver-lab`。

runner 必须在 VMware 来宾里以已登录的交互式管理员桌面进程运行，不能安装为 Session 0 Windows service；安全启动关闭，来宾已在重启后生效的测试签名模式，Windows Audio 和 AudioEndpointBuilder 正常运行。默认 push/PR 绝不会调度该 runner。保留虚拟机快照；测试驱动安装可能要求重启，workflow 不会自行重启来宾。

批准后，该 job 校验 artifact hash，在 VMware 中运行 Windows Rust/C++ 测试、驱动安装/ABI、native/TCP/UDP 音频，再做 Opus 自检。它只上传 commit、run ID、状态和 bundle hash 的最小结果 JSON；详细 transcript 和 WAV 留在实验室 runner 的临时结果目录，避免上传登录身份、系统日志或测试音频。

## 验收记录

- 记录验收提交、运行链接和任务结果，单独注明跳过的硬件项目。
- 确认 workflow 的 actions SHA、Windows 工具链、Android SDK/system image 和 KVM 在目标 runner 可用。
- 首次仅跑 hosted jobs；确认 `INSTRUMENTATION_CODE: -1`、Rust 结果、Root 两种 shell 结果和产物哈希，再单独设置 VMware environment gate。
- 不配置 Android release keystore 或发布 token 到该 CI。debug artifact 不得当作正式发布件。
