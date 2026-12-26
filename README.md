# OddlyMic

用 Android 手机作为 Windows 10/11 麦克风。Rust 实现共享音频协议、配对加密、重连、缓冲、Windows 接收与桌面界面；Android 使用小型 Java 平台层接入 AudioRecord、通知、运行时权限和 su。

## 版本与下载

<!-- versions:start -->
| 组件 | 源码版本 | 已有内测包或说明 |
| --- | --- | --- |
| Windows | 0.7.9 | [接收端](dist/OddlyMic-0.7.9.exe) |
| Android | 0.7.9 | [ARM64](dist/OddlyMic-0.7.9-android-arm64-debug.apk) · [含模拟器 ABI](dist/OddlyMic-0.7.9-android-arm64-x86_64-debug.apk) |
| Root | 0.5.0 | [可选守护模块](dist/OddlyMic-root-module-0.5.0.zip) |
| Driver | 0.3.3.0 | [开发测试说明](drivers/windows/README.md) |
<!-- versions:end -->

以上均为内测版本。全新源码检出需要先构建。历史通用名组合为 Windows / Android 0.5.0 和 Root 0.1.0，新构建也可能更新通用名。请按上表使用版本化文件，两端保持相同传输模式。使用测试签名驱动前请阅读测试环境要求。

**升级提示**　0.7.9 能读取旧版配对设置。Windows 在下次保存设置时使用当前账户的 DPAPI，Android 在下次点击开始连接时使用 Android Keystore。旧版程序无法读取新格式，降级前请保留配对码并准备重新配对。使用 Windows 配对页修改密钥后，请先保存密钥或撤销修改。CLI 录制 WAV 时若磁盘写入或收尾失败，程序会报告错误并返回非零退出码，同时启用的实时播放可继续。

历史验收附件放在独立的 evidence/history 目录中。仅克隆源码时，请另外挂载或复制本地归档的 target 子目录。

## 历史验证记录

**Android 0.7.8 测试包**可下载 [ARM64 APK](dist/OddlyMic-0.7.8-android-arm64-debug.apk) 或 [ARM64/x86_64 APK](dist/OddlyMic-0.7.8-android-arm64-x86_64-debug.apk)。现存记录显示 API 36 模拟器两种 ABI 的 instrumentation 均以 `-1` 结束，合成 Opus JNI 接收夹具通过；这两份 APK 是调试签名包，当前目录尚无对应的完整候选说明。详见[验证记录](docs/VERIFICATION.md)。

**Android 0.7.6 候选**修复了发送线程暂停后继续发送旧音频的问题。TCP、UDP PCM 和 UDP Opus 在本地发送前检查帧龄，提交满 100 ms 的帧直接丢弃。Opus 两个半包共享同一期限。该期限不包含硬件采集、网络和播放耗时。模拟器通过 108 项常规 Rust 回归和 4 项时钟模型，原生 x86_64 与 ARM64 兼容层各通过 55 项 APK 检查。下载 [ARM64 手机调试包](dist/OddlyMic-0.7.6-android-arm64-debug.apk) 或 [完整候选包](evidence/history/android-v076/OddlyMic-Android-0.7.6-candidate.zip)，详见[发送期限](docs/SENDER-FRAME-EXPIRY.md)和[验证记录](docs/VERIFICATION.md)。

**Windows 0.7.3 候选**修复了接收线程暂停后回放过期 UDP 音频的问题。PCM 和 Opus 包在本地重排队列等待满 100 ms 后会被丢弃，恢复时从新包重新预缓冲。Android 模拟器通过 102 项常规回归和 4 项时钟模型。Windows 专用 TCP 取消逻辑和实际录音仍待指定 VMware 验收。见[候选包](evidence/history/windows-v073/OddlyMic-Windows-0.7.3-candidate.zip)、[恢复机制](docs/UDP-RECEIVE-EXPIRY.md)和[验证记录](docs/VERIFICATION.md)。

Windows 接收端与 Android 的通用交付保持 **0.5.0 开发版**。电脑端已有 USB/ADB 自动转发恢复、0–300% 增益与静音、电平/削波提示和输出设备重试；Android 已有采集异常重建、快速启停保护和失败时取消恢复的状态保存。12 月 5 日已在指定 VMware 通过 41 项默认 Rust 测试，1 项 VB-CABLE 硬件测试忽略；Android 0.5.0 已在已授权的实体手机安装并验证采集、停止和冷启动尊重停止意图。原生 TCP 间歇性断续、真实 USB 拔插、手机发现/通知交互、Root 常驻及长期测试仍未完成，完整证据见[验证记录](docs/VERIFICATION.md)。自有驱动仍为 0.3.0.0 开发测试签名，Android 为 ARM64 调试 APK。

2026-12-06 候选进度：Windows **0.5.1** 已修正供音余量并通过 43 项 VMware 默认 Rust 测试，但新驱动 0.3.1.0 尚待重启后验收。Android **0.5.4 / Root 0.4.0** 保留只读状态检查与界面结果恢复，新增完整目录原子交换、模块启动事务恢复和中断后保留禁用选择。两种 shell 各 17 项安装、11 项中断恢复回归，以及 11 项原生目录操作和 18 项 Android 回归通过。候选与通用交付分开保存，真实 Root 管理器、ARM64 原生辅助程序和整机重启仍待验收，见 [Root 安装恢复](docs/ROOT-INSTALLATION.md) 和 [验证记录](docs/VERIFICATION.md)。

Android **0.5.5** 候选新增“检查局域网连接（不录音）”：通过既有认证发现服务报告电脑的模式和端口，说明不匹配或无回应的排查方向。检查不建立音频会话、不保存设置；编辑设置使旧结果失效，界面重建保留输入草稿与结果。发现回应不能证明音频链路正常，见 [连接诊断](docs/DISCOVERY.md)。

2026-12-07 候选继续推进为 Android **0.5.6** / Windows **0.5.2**：停止时主动关闭正在等待的 TCP 连接，完整握手与单帧传输使用固定期限，防止慢速分片不断延长等待。保留 0.5.5 的连接诊断，协议格式兼容既有版本。当前尚未返回 socket 的连接建立仍受原有两秒超时约束；这些改动不代表原生音频断续已解决。

Android / Windows **0.6.0** 候选新增可选 UDP Opus：语音压缩、排序后解码、PLC 与下一包 FEC，并在静音和采集断档时重置编解码状态。配对码、认证发现和连接诊断区分 TCP PCM、UDP PCM、UDP Opus；两端必须选择相同模式。默认继续使用 TCP，见 [协议 v3 与限制](docs/PROTOCOL-V3.md)。

二维码双端候选 **0.7.0** 位于 `target/pairing-v070/`。电脑可显示配对二维码，Android 在本机识别并确认地址、端口及传输模式后，只填入未保存草稿；点击「开始连接」才保存并请求录音权限。保留 Windows 0.6.1 的 UDP 恢复起点修复。内置 Root 仍为 **0.4.0**，驱动候选仍为 **0.3.3.0**。详见 [配对说明](docs/DISCOVERY.md) 和 [验证记录](docs/VERIFICATION.md)。

Android **0.7.1 / versionCode 13** 修复授权等待期间重建页面丢失开始请求，并加强停止、迟到回调、前台启动与失败清理。ARM64 和 x86_64 包各通过 **43 项** Android 回归；旧候选保留在 `target/android-v071/`。

Android 候选 **0.7.2 / versionCode 14** 补充麦克风和相机拒绝后的恢复说明：再次请求前可查看用途、取消或主动重试；系统不再弹窗时提供手动查看权限的路径，配对和不录音的连接检查仍可用。ARM64 兼容层和原生 x86_64 各通过 **48 项** Android 回归，最终 ARM64 包的真实系统授权重建、拒绝探针通过；没有授予麦克风或相机权限。旧包保留在 `target/android-v072/`，说明见 [采集与授权生命周期](docs/ANDROID-LIFECYCLE.md)。

2026-12-08 补充验证：在未改动的 Android 0.7.2 主 APK 上新增系统实际创建 MicService 的无权限退出、通知同形式 Stop PendingIntent 检查；x86_64 共 **50 项**回归通过，恢复意图已清除，服务退出。未授予麦克风或相机权限，实际录音中的前台服务和资源释放仍待验收，见 [验证记录](docs/VERIFICATION.md)。

Android **0.7.5 / versionCode 17** 已为 Java 采集层增加独立的 100 ms 组装期限。读取停顿后丢弃未完成的旧 PCM 片段，只用新返回的样本继续。[旧候选和验证证据](evidence/history/android-v075/OddlyMic-Android-0.7.5-candidate.zip)保留，机制与限制见[采集半帧期限](docs/CAPTURE-FRAME-EXPIRY.md)。

0.7.4 的 [TCP 静音代次检查](docs/TCP-MUTE-GENERATION.md) 继续保留，防止在发送前检查处接受静音切换前的旧帧；不能撤回已进入下游的声音。Rust/JNI 本轮未改，0.7.4 的 **94 项**共享回归作为已有证据保留，本轮没有重复执行。[0.7.4 候选与原始证据](evidence/history/android-v074/OddlyMic-Android-0.7.4-candidate.zip) 保留。

0.7.3 的 [Opus 停顿恢复](docs/OPUS-CAPTURE-PAUSE.md) 继续保留：编码输入间隔达到 100 ms 时清理旧半包、重置历史并建立新 epoch。[旧候选与原始证据](evidence/history/android-v073/OddlyMic-Android-0.7.3-candidate.zip) 保留。

Windows **0.7.2** 候选保留本地播放缓冲的 100 ms 过期清理，并增加原生捕获停滞恢复：设备仍报告使用中、但消费/欠载/丢弃计数持续不变时，清除排队音频后重新预缓冲。高级状态区显示恢复次数；正常等待录音软件、静音消费及驱动追赶不会误触发。共享接收/播放/模拟供音共 **35 项**回归在 Android 模拟器通过；Windows 运行和实际音频仍待指定 VMware。下载 [Windows 候选包](evidence/history/windows-v072/OddlyMic-Windows-0.7.2-candidate.zip)，机制与限制见 [播放暂停恢复](docs/PLAYBACK-STALL-RECOVERY.md)。100 ms 为观察期限，不是端到端延迟承诺。

0.7.0 已通过 **68 项**共享 Rust 回归，ARM64 与 x86_64 JNI 各 **39 项** Android 检查，包含 96 次二维码图像解码及确认/取消/重建流程。Windows 完成 release、Clippy 和 9 个测试 EXE 编译；运行验收仍限指定 VMware。下载 [双端候选包](evidence/history/pairing-v070/OddlyMic-0.7.0-candidate.zip)，使用和复测见 [候选说明](evidence/history/pairing-v070/CANDIDATE.md)。真实手机光学扫描、Windows 二维码窗口、音质、弱网和端到端延迟仍待验收。通用交付与旧候选保留。

驱动 **0.3.3.0** 候选分离采样与系统读取缓冲，防止已返回的完整包被后续写入改写，并使重置/暂停恢复前尚未发布的旧包和跨边界半包失效。新 5 万次生命周期交错与原有 20 万次包稳定性检查在 Android 模拟器通过；Windows 驱动加载和实际录音仍待 VMware 验收，旧录音断续尚未关闭。实现与边界见 [原生音频稳定性](docs/NATIVE-AUDIO-STABILITY.md)。

前期研究取舍见 [WO Mic 新增研究评审](docs/WOMIC-REVIEW-2026-12-05.md)，UDP PCM 规格见 [协议 v2](docs/PROTOCOL-V2.md)。尚未测得 UDP 或 Opus 的端到端延迟收益。

驱动构建、安装与测试见 [Windows 驱动说明](drivers/windows/README.md)，本地 PCM 接口见 [DRIVER-ABI.md](docs/DRIVER-ABI.md)。

历史版本化交付仍保存在 `dist/`。通用文件名 `OddlyMic.exe` 与 `OddlyMic-android-arm64-debug.apk` 目前对应 0.5.0，不能代表最新版本；当前可用的 Android 调试包见上方 0.7.8 下载链接。Windows 版本化 EXE 最新为 0.7.3，Root 模块最新为 0.5.0。测试签名驱动包也保留在 `dist/`。操作说明见 [USB 与电脑音频控制](docs/DESKTOP-CONTROLS.md)、[Android 采集恢复](docs/ANDROID-LIFECYCLE.md) 和 [配对和自动连接](docs/DISCOVERY.md)。

## WO Mic 如何工作

[WO Mic 官方说明](https://wolicheng.com/womic/)列出三个部分：手机 App 采集声音，电脑客户端接收，内核虚拟音频设备向录音/会议软件提供麦克风。官方公开的音频规格为 48 kHz、16 bit、单声道，支持 Wi-Fi、USB、蓝牙等连接。

OddlyMic 独立实现类似的音频流程，不兼容 WO Mic 的私有协议，也不复用其驱动。

```text
Android 麦克风
  → AudioRecord（48 kHz / mono / PCM16，每帧 10 ms）
  → Rust JNI → Noise 加密会话 → TCP（局域网或 ADB reverse）/ 认证 UDP（局域网）
  → Rust Windows 接收端 → 有界缓冲与时钟补偿
  → VB-CABLE 后端，或自有驱动后端（VM 合成音完整链路已验证）
  → 腾讯会议 / Zoom / Discord / OBS 等
```

## 快速使用

1. 普通系统可使用已安装的 VB-CABLE；没有时从 [VB-Audio 官网](https://vb-audio.com/Cable/)安装，该第三方驱动不包含在本项目中。已配置并安装自有驱动的测试系统，可直接使用 **OddlyMic Microphone**，不依赖 VB-CABLE；开发测试签名安装见驱动说明。
2. 打开上表的 Windows 接收端。按后端选择 **CABLE Input** 或 **OddlyMic Microphone**，保存设置后开始接收。
3. 安装上表的 Android ARM64 调试包。保持电脑端局域网发现开启，显示配对二维码并在手机扫码确认，也可以复制完整配对码，在手机上选择“导入电脑配对码”。
4. 在 Android 上点击“开始连接”，允许麦克风权限，建议也允许通知。手机界面与通知显示连接状态。
5. 会议软件选择对应的 **CABLE Output** 或 **OddlyMic Microphone** 为输入设备。使用虚拟线缆时，把两端设为 48 kHz。
6. 使用完毕，在 Android 或通知栏点击停止。停止会同时取消守护自动恢复。

配对码包含完整密钥，不要公开分享。导入只填入设置，点击“开始连接”后才保存并启动录音。自动发现限同一 IPv4 局域网，电脑 IP 或监听端口变化后会在断线重连时重新查找；若路由器过滤广播，可手动填写 IP。传输模式变化需在两端同步修改。

手机界面和通知栏都可静音。静音时保留连接并发送全零音频，设置在重连后保持；此时仍占用麦克风，要结束采集请点击停止。

电脑端可用 **Mute on this PC** 和 **Gain %** 调整接收音频，输入/输出电平分别显示处理前后峰值。增益超出 PCM16 范围时会显示累计削波数。输出设备暂时不可用时保持接收，每两秒重试；显式 CLI WAV 也受电脑增益/静音影响，并在输出失败期间继续记录。

Windows 防火墙若阻止局域网连接，在管理员 PowerShell 中运行：

```powershell
./scripts/enable-firewall.ps1 -Discovery
```

此规则只允许专用网络的本地子网访问指定 EXE、TCP 音频端口和 UDP 48764 发现端口。不使用自动发现时可省略 `-Discovery`；移除用 `-Remove`。网络中访客隔离、AP 隔离会使手机无法访问电脑。

### 实验性 UDP Wi-Fi

两端使用 0.5.0，在停止状态下勾选 UDP，再启动电脑接收和手机录音。协议仍兼容 0.4.0。电脑使用同一个端口接收 TCP 控制与 UDP 媒体；没有自动降级，模式不一致无法连接。防火墙规则需加 `-Udp`：

```powershell
./scripts/enable-firewall.ps1 -Udp -Discovery
# 使用版本号 EXE 时，规则必须匹配实际运行文件：
./scripts/enable-firewall.ps1 -Udp -Discovery -Executable ./dist/OddlyMic-0.5.0.exe
```

CLI 在 `receive` 和 `test-tone` 两端增加 `--udp` 使用 PCM。GUI 显示乱序、迟到、缺失、拒绝和重同步计数。UDP 帧经过认证和防重放检查；缺失 PCM 补静音，长间断丢弃积压并重同步。

0.6.0 候选可在两端同时勾选 UDP 和 Opus，或在 CLI 使用 `--opus`（不能同时传 `--udp`）。`pairing-code`、`discover`、`driver-self-test --encrypted` 也支持 `--opus`。该语音配置使用 20 ms、32 kbit/s 约束 VBR；FEC/PLC 计数按 20 ms 包计数，音质与端到端延迟仍需实测。旧配对码和设置继续使用原模式。许可证位于候选包 `licenses/opus/` 与 APK assets。

### USB

开启手机 USB 调试、亲自接受电脑授权。电脑安装 platform-tools 后勾选 **USB / ADB automatic forwarding**，选择手机并启动接收，再复制配对码导入 Android。程序会为选定连接建立转发，并在拔插后重试；端口冲突会报错，停止时仅清理本次创建且仍匹配的映射。ADB 完整路径可在界面填写并点击 **Apply ADB path**；详见 [USB 操作说明](docs/DESKTOP-CONTROLS.md)。

也可继续使用一次性脚本：

```powershell
./scripts/usb-connect.ps1
```

手动设置时 Android 地址填 `127.0.0.1`，两端关闭 UDP，手机关闭自动查找。该方式通过 ADB reverse 转发 TCP，不需要手机与电脑处于同一 Wi-Fi。只使用脚本而未启用自动管理时，拔插线、重启或 ADB 服务重启后需重新运行脚本。

## Root 常驻与自动连接

在 Android 中点击“授权并安装 Root 守护”，在 Magisk / KernelSU / APatch 中允许 su。应用将模块写入 `/data/adb/modules/oddlymic`，立即启动后台守护。也可从 Root 管理器安装上表的版本化 Root 模块后重启。

Android 0.5.4 候选在完整暂存并探测内核支持后，用原子交换切换整个模块目录，启动失败恢复旧目录与启用状态；新模块启动及显式安装/禁用均可处理未完成事务。只有核对守护进程持续运行才报告安装成功。该候选目前通过临时目录中的生产脚本和真实安装子进程中断回归，实际 Root 安装和整机重启仍待验收；不支持交换的设备会保留旧版并报错。

- 前台录音服务显示持续通知，并在录音期间持有 CPU / Wi-Fi 锁。
- 采集临时失败或连续两秒没有样本时，以 250 ms 至 5 s 的退避重建 AudioRecord 和发送会话；保留静音，丢弃故障前半帧。权限撤回或用户停止会取消重试；普通模式也具备此恢复能力。
- Rust 在电脑断线后按 250 ms 至 5 s 的退避间隔重连，带少量随机延迟，使用原配对密钥。
- 守护每 5 秒检查录音心跳。心跳超过 25 秒未更新会重启本应用并打开界面恢复录音，恢复操作最多每 60 秒一次。Root 0.2.0 候选用 `/proc/uptime` 计算间隔，并为重新启用或解锁提供观察窗口；兼容现有 APK 心跳格式。
- 守护降低自身和本应用进程的 OOM 被杀优先级；Android 或 ROM 仍可能覆盖该设置。
- 开机模块等到 Android 启动完成、首次解锁后，才读取上次录音意图并恢复。未启动过录音或已点击停止，不会自动录音。
- “禁用 Root 守护”停止恢复机制，当前录音仍由“停止录音和自动连接”按钮控制。完整卸载可在 Root 管理器中移除模块。
- 当前仅支持 Android 主用户（user 0），支持程度依赖 Root 管理器、SELinux 和 ROM。没有关闭 SELinux，也没有隐藏通知。

Android 14+ 对后台/开机启动 microphone 前台服务有明确限制，因此普通模式在开机后展示“点击恢复”通知；Root 模式通过打开可见 Activity 恢复。锁屏、厂商后台策略或授权撤销可能要求解锁/手动恢复。不能保证“永远不被杀”，也未承诺在所有 ROM 上无界面恢复。

Windows 登录自动启动可在保存好接收设置后运行 `./scripts/windows-startup.ps1`，移除用 `-Remove`。它创建当前用户启动目录快捷方式，不安装 Windows 系统服务。

## 构建

需要 Rust stable + MSVC 构建工具、JDK 17、Android SDK 36、NDK 28.2.13676358。仓库带 Gradle 8.13 wrapper，AGP 8.13.2。使用 Android CLI 时：

```powershell
android sdk install platforms/android-36 'ndk;28.2.13676358'
rustup target add aarch64-linux-android
./scripts/build-windows.ps1
./scripts/build-android.ps1
./scripts/package-root.ps1
```

设置 `ANDROID_HOME` 指向 SDK；Android 脚本也支持 `-Sdk D:/Android/Sdk`。构建脚本通过 JNI 检查防止打包缺少 Rust 库的空壳 APK。NDK r28 提供 16 KiB ELF 页对齐支持。

默认 Android 构建只打包 ARM64。模拟器开发可安装 Rust 的 `x86_64-linux-android` target，并使用 `./scripts/build-android.ps1 -Sdk D:/Android/Sdk -IncludeEmulatorAbi -VersionedOnly`；这会生成单独命名的 `android-arm64-x86_64-debug.apk`，在 x86_64 模拟器直接运行 JNI。直接调用 Gradle 时对应属性为 `-Poddlymic.includeEmulatorAbi=true`。Root 模块仍只支持 ARM64，此选项不扩展 Root 安装范围。

### 命令行与验证

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
./scripts/verify-versions.ps1
./scripts/smoke-test.ps1
cargo test -p oddlymic-desktop encrypted_audio_reaches_virtual_microphone -- --ignored --nocapture
./dist/OddlyMic.exe devices
./dist/OddlyMic.exe keygen --out ./pairing.key
./dist/OddlyMic.exe receive --key-file ./pairing.key --device 'CABLE Input (VB-Audio Virtual Cable)'
```

输出设备名称以 `devices` 命令列出为准。无需音频设备也可用 `receive --key-file ... --wav received.wav --seconds 10` 验证网络。WAV 录音是显式选项；桌面界面默认不保存声音。

常规检查由 [GitHub Actions](https://github.com/OddlyLabs/OddlyMic/actions/workflows/ci.yml) 执行，详见 [验收范围](docs/GITHUB-ACTIONS.md)：托管 runner 负责 Rust、桌面编译、Android 构建、API 36 x86_64 模拟器和隔离 Root 脚本测试；真实 Windows 驱动、系统音频和虚拟线缆测试仍由受保护的指定 VMware 自托管 runner 运行，流程见 [VMware 流程](docs/VMWARE-DRIVER-TEST.md)。公开仓库不调度 VMware 任务。不把 Windows 音频程序或驱动安装到 GitHub 托管 runner。

虚拟声卡测试默认忽略，只有显式运行上面的命令才执行；需要已安装 VB-CABLE。它向虚拟线缆发送合成测试音，并只采集 CABLE Output，不访问电脑的物理麦克风。

## 项目结构

| 目录 | 内容 |
| --- | --- |
| `crates/oddlymic-core` | Noise TCP/UDP 协议、PCM/Opus、排序解码与 PLC/FEC、有界队列、自动重连与测试 |
| `crates/oddlymic-desktop` | egui 桌面界面、CLI、Windows WASAPI 输出、WAV |
| `drivers/windows` | PortCls/WaveRT 原型、PCM 注入接口、安装工具与原生测试（MS-PL） |
| `crates/oddlymic-android` | JNI 句柄、平台独立 Rust 发送器 |
| `android` | Android 原生界面、权限、录音前台服务、Root 授权 |
| `root-module` | Magisk / KernelSU / APatch 通用脚本 |
| `scripts` | 构建、USB、防火墙、开机启动、自动链路测试 |
| `docs` | 协议、Windows 驱动路径、验证范围和隐私说明 |

## 当前边界

- 支持默认 TCP 局域网 / ADB USB、可选 UDP PCM/Opus 局域网媒体、文本配对码和同一 IPv4 子网内的已配对电脑发现。暂未实现蓝牙、Wi-Fi Direct 协商、回声消除或降噪。
- TCP 丢包重传可能增加延迟；10 ms 分帧、30 ms 播放预缓冲不是端到端延迟承诺。UDP 首包还有 20 ms 乱序等待。Android/Windows 音频缓冲和无线网络还会增加延迟。
- 声卡必须支持 48 kHz。接收缓冲加入缓慢、限幅的时钟补偿重采样；它用于两端采样时钟的微小偏差，不是任意采样率转换。严重积压仍丢弃旧音频，欠载时补零并重新预缓冲。
- 一个接收端仅接入一台手机。未配对连接受到记录长度及读取超时限制，但不是面向公网的抗拒绝服务服务器。
- 发布到公众前仍需要正式 APK 签名、设备兼容测试、安装包及驱动分发方案。测试结果见 `docs/VERIFICATION.md`。

## 官方资料

- [WO Mic 架构](https://wolicheng.com/womic/)
- [Android 前台服务后台启动限制](https://developer.android.com/develop/background-work/services/fgs/restrictions-bg-start)
- [Android 麦克风服务类型](https://developer.android.com/develop/background-work/services/fgs/service-types#microphone)
- [Magisk 模块指南](https://topjohnwu.github.io/Magisk/guides.html)
- [KernelSU 模块指南](https://kernelsu.org/guide/module.html)
- [APatch 模块指南](https://apatch.dev/apm-guide.html)
- [VB-CABLE](https://vb-audio.com/Cable/)

