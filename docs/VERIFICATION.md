# 验证记录

最近更新于 2026-12-22（Asia/Shanghai）。验证环境包括 Windows x64、Rust 1.99.1、JDK 17、Android SDK 36、NDK 28.2.13676358。以下各阶段分别记录，旧结果不自动覆盖新构建。

## Android 0.7.7 静音同步与恢复生命周期候选

2026-12-22，Android 0.7.7 / versionCode 19。本轮仅修改 Android Java 采集、配置、界面、服务、广播入口及测试（共 11 个文件），Rust、JNI、驱动、Root 模块和协议格式均未改动。改进覆盖原子静音快照与失败回滚隔离、取消静音前排空 `AudioRecord` 环形缓冲、静音即时唤醒空读等待与通知刷新、通知静音目标值防反转、`BootReceiver` 与主界面无权限恢复撤回、前台 `startService` 防早退 FGS 超时、工作线程同步撤回意图及 `START_NOT_STICKY` / 系统空 Intent 后台重启限制保护，详见 [ANDROID-LIFECYCLE.md](ANDROID-LIFECYCLE.md)。

| 检查 | 结果 | 证据 |
| --- | --- | --- |
| 初版审查与修复 | 2026-12-15 的未完成 0.7.7 初版（62 项测试、未跑模拟器）保留于 `attempt1-20261215/`。代码审查发现静音 `commit()` 窗口撕裂读与失败回滚漏音、取消静音未排空 `AudioRecord` 缓冲、`MicService.cancelIntent` 未停采集、`START_STICKY` 后台重启抹除恢复意图、`onDestroy` 丢弃工作线程撤回、`startForegroundService` 早退风险、点击恢复按钮未立即刷新 UI 等缺陷，修复后扩展至 68 项测试 | [初版记录](../evidence/history/android-v077/attempt1-20261215/) |
| APK 回归与升级 | API 36 隔离只读模拟器（无音频、无相机）。先验证由 0.7.6 双 ABI 覆盖升级至 0.7.7。原生 x86_64 与 ARM64 兼容层各通过 **68 项**回归，结果码均为 -1，覆盖原子静音失败回滚、取消静音排空顺序及排空期间重静音、空读静音即时唤醒、开机/升级/前台/恢复按钮无权限撤回、后台 FGS 限制分类器、真实 `MicService` 无权限退出与通知 Stop，以及既有采集、二维码、权限与 Root 状态测试。安装前后包哈希一致 | [升级日志](../evidence/history/android-v077/upgrade-install-old.log)、[x86_64](../evidence/history/android-v077/instrumentation-x86_64.log)、[ARM64](../evidence/history/android-v077/instrumentation-arm64.log)、[包身份](../evidence/history/android-v077/apk-identities.json) |
| JNI 与旧接收夹具 | 复用 0.7.6 冻结接收夹具（SHA-256 `FAC9C401C24C3D942DBED43765D9F16F737D912ABA91ADF534B23F8A00B3922E`）。x86_64 与 ARM64 分别收到 100、104 个 10 ms 块；初始静音、合成语音、末段精确静音播放块分别为 40/60/20 和 20/60/22，重同步 3/4 次，解码错误均为 0。播放块可含补偿样本，不代表实时性或全量送达 | [x86_64](../evidence/history/android-v077/opus-fixture-x86_64.log)、[ARM64](../evidence/history/android-v077/opus-fixture-arm64.log)、[夹具来源](../evidence/history/android-v077/fixture-origin.json) |
| APK 核验 | 两个主包和测试包通过签名与 16 KiB ZIP 对齐检查。JNI 与 Rust 输出经 strip 后逐字节一致，ELF LOAD 至少 16 KiB 对齐。两个主包共 42 项 assets 与 0.7.6 逐字节一致。lint 0 错误、4 条既有警告（无新增） | [包检查](../evidence/history/android-v077/package-checks-final.json)、[lint](../evidence/history/android-v077/lint-arm64.txt) |
| 原生源码与静态检查 | 相对 0.7.6，97 份 Rust/驱动/Root/Cargo 源码哈希全部未变，0.7.6 的 108 项常规 Rust 回归和 4 项时钟模型作为既有证据保留。本轮执行工作区 `cargo fmt --check` 与 `clippy --all-targets -D warnings` 均通过；未在宿主运行 Windows 测试或更新 Windows EXE | [未变源码清单](../evidence/history/android-v077/unchanged-native-sources.json)、[fmt](../evidence/history/android-v077/fmt.log)、[clippy](../evidence/history/android-v077/clippy.log) |
| 退出状态 | 最终麦克风与相机均未授权，`desired=off`，无 `MicService` 或 `heartbeat`。模拟器父/子进程与专用 ADB 5048 已退出且端口无监听 | [状态](../evidence/history/android-v077/final-state.json)、[退出核对](../evidence/history/android-v077/shutdown-confirmed.json) |

中间环境现象保留：模拟器冷启动后出现 `com.android.systemui` 无响应窗口，点击 Wait 确认焦点返回桌面后执行双 ABI 回归（UI 快照见 [boot-anr-ui.xml](../evidence/history/android-v077/boot-anr-ui.xml)）。首次构建测试 APK 时因匿名类字段可见性编译报错，改用 `AtomicReference` 后一次构建通过。

ARM64 APK SHA-256：`3F9F77621AE39C9A0B9D432E3C874F19754DCA4C8267CA7A9DB6D4CA1463AE77`；双 ABI APK：`F9E6C9E3A2945DD34EAD929A4C58397D0784884F41849330B38625AE4D9C65F5`。下载 [Android 0.7.7 候选包](../evidence/history/android-v077/OddlyMic-Android-0.7.7-candidate.zip)，另见 [候选说明](../evidence/history/android-v077/CANDIDATE.md) 与 [构建清单](../evidence/history/vm-results/Build-Android-0.7.7-Mute-Recovery-20261222.json)。本轮未授予麦克风或相机权限，真实录音中的通知静音交互、排空实际 `AudioRecord` 硬件缓冲、运行中撤权、跨 JNI 静音修订号原子检查、Root 守护锁屏/前台保护及指定 VMware 的 Windows/驱动运行仍待后续开发与验收。

## Android 0.7.6 发送期限候选

2026-12-15，Android 0.7.6 / versionCode 18。TCP、UDP PCM 和 Opus 按 Rust 提交时间丢弃等待满 100 ms 的帧。Opus 组包保留第一块的提交时间，加密后过期则丢弃整个包并使编码历史失效。协议格式和三帧队列容量不变。详见[发送期限](SENDER-FRAME-EXPIRY.md)。

| 检查 | 结果 | 证据 |
| --- | --- | --- |
| 旧发送器 | 保留已有的主动停止计数修复，在改动发送期限前新增受控停顿测试。停顿 160 ms 后，TCP 先收到 1111 而非 2222，UDP PCM 与 Opus 首包位置为 0，预期为 480。三项新测试失败，三项原有静音测试通过 | [基线](../evidence/history/android-v076/baseline/sender.rs)、[失败日志](../evidence/history/android-v076/baseline/run.log) |
| 模拟器 Rust 回归 | API 36 原生 x86_64。核心 45、Android Rust 2、时间轴 11、接收与播放 36、Opus 10、取消 2、重连 1、UDP 1，共 108 项常规测试通过。另用 release 显式执行四项长时钟模型，约 222 分钟虚拟音频。三项停顿测试额外连续通过 12 轮，未重复计入总数 | [分组日志](../evidence/history/android-v076/android-rust/)、[时钟](../evidence/history/android-v076/clock/run.log)、[重复运行](../evidence/history/android-v076/repeat.log) |
| APK 回归 | API 36 原生 x86_64 和 ARM64 兼容层各 55 项通过，结果码均为 -1。覆盖采集、停止、权限拒绝、二维码和合成 JNI。安装前后包哈希一致 | [x86_64](../evidence/history/android-v076/instrumentation-x86_64-final.log)、[ARM64](../evidence/history/android-v076/instrumentation-arm64.log)、[包身份](../evidence/history/android-v076/apk-identities.json) |
| JNI 与旧接收夹具 | x86_64 与 ARM64 分别收到 102、118 个 10 ms 块。初始静音、合成语音、末段全零的播放块分别为 20/60/22 和 20/62/21。两次各重置两次，解码错误为零。播放块可包含补偿样本，不能据此推断实时性或全量送达 | [x86_64](../evidence/history/android-v076/opus-fixture-x86_64-final.log)、[ARM64](../evidence/history/android-v076/opus-fixture-arm64.log)、[夹具来源](../evidence/history/android-v076/fixture-origin.json) |
| APK 核验 | 两个主包和测试包通过签名与 16 KiB ZIP 对齐检查。JNI 与本次 Rust 输出经 strip 后一致，ELF LOAD 至少 16 KiB 对齐。两个主包共 42 项 assets 与 0.7.5 相同。lint 0 错误、4 条既有警告 | [包检查](../evidence/history/android-v076/package-checks-final.json)、[lint](../evidence/history/android-v076/lint-arm64.txt) |
| Windows | 格式与工作区 all-targets Clippy 严格检查通过，编译并保留 10 个测试程序。本轮未在宿主执行 Windows 测试，也未更新 Windows 产品 EXE | [构建结果](../evidence/history/android-v076/windows-result.json)、[测试清单](../evidence/history/android-v076/windows-tests/manifest.json) |
| 退出 | 未授予相机或麦克风权限，desired=off，无 MicService 或心跳。模拟器和专用 ADB 5048 已关闭 | [状态](../evidence/history/android-v076/final-state.json)、[退出核对](../evidence/history/android-v076/shutdown-confirmed.json) |

本轮沿用上次未归档的两处改动。主动停止先取得状态锁时，取消引起的传输错误不计为重连。接收端增益测试按三帧队列容量分批提交，继续断言没有发送丢帧或播放过期。上次中间版本曾在宿主误跑 Windows 测试，未计入本次结果或 VMware 验收。

首次安装后权限核对未通过，未保存当时的完整输出，原因未确定。[复查](../evidence/history/android-v076/first-install-permissions.log)显示两项均未授权。核对脚本只在权限字段缺失时短暂重试，发现授权立即失败。首次 x86_64 运行在[权限说明页等待焦点超时](../evidence/history/android-v076/instrumentation-x86_64.log)，当时[桌面无响应窗口](../evidence/history/android-v076/failure-ui.json)持有焦点。模拟器重启桌面后，同一包[复跑](../evidence/history/android-v076/instrumentation-x86_64-retry.log)报告 55 项通过，默认输出未打印结果码，最终以原始输出模式重跑确认。关闭时进程先退出，ADB 首次脱离核对未通过，复查设备列表后再关闭专用服务。

下载 [Android 0.7.6 候选包](../evidence/history/android-v076/OddlyMic-Android-0.7.6-candidate.zip)，另见[构建清单](../evidence/history/vm-results/Build-Android-0.7.6-Sender-Expiry-20261215.json)。本轮只使用合成音频。100 ms 限制本地提交后的等待，真实手机、弱网、实际音质和端到端延迟仍待测量，Windows 专用逻辑和驱动仍待指定 VMware 验收。

## Windows 0.7.3 接收暂停恢复候选

2026-12-14，PCM 与 Opus 共用有界重排队列，按首次入队的本地时间执行 100 ms 期限。恢复时跳过过期位置，清除播放缓存，Opus 同时重置解码器。该期限不包括网络与内核排队时间。详见[机制和局限](UDP-RECEIVE-EXPIRY.md)。

| 检查 | 实际结果 | 证据 |
| --- | --- | --- |
| 旧版复现 | 保持 0.7.2 生产代码，增加合成的 160 ms 取包暂停。PCM 与 Opus 均输出旧音频，4 项通过、2 项失败 | [基线](../evidence/history/windows-v073/baseline-production-check.json)、[原始日志](../evidence/history/windows-v073/baseline-run.log) |
| 编码代次交错 | 中间实现先切换到重叠的 epoch 再检查过期，10 项通过、1 项失败。先处理旧代次过期后，最终 11 项时间轴检查全部通过 | [失败复现](../evidence/history/windows-v073/epoch-before/run.log)、[最终结果](../evidence/history/windows-v073/final-portable/portable-tests/timeline_recovery.log) |
| 最终模拟器回归 | API 36 x86_64，按文件校验 SHA-256。核心 39、Android Rust 2、时间轴 11、接收/播放/供音 36、Opus 10、取消 2、重连 1、UDP 1，共 102 项常规测试通过。另显式执行 4 项长时模型，约 222 分钟虚拟音频，合计 106 项通过。未启用麦克风和宿主音频 | [环境](../evidence/history/windows-v073/verification-guest.json)、[分组结果](../evidence/history/windows-v073/final-portable/portable-results.json)、[接收器](../evidence/history/windows-v073/final-portable/portable-tests/portable_receiver.log)、[时钟](../evidence/history/windows-v073/final-portable/portable-tests/playback_clock.log)、[退出确认](../evidence/history/windows-v073/shutdown-confirmed.json) |
| 构建 | 格式检查、工作区全目标 Clippy 严格检查、Android ARM64 核心与 JNI 测试目标交叉检查通过。Windows release 和 10 个测试程序已编译并保存 | [构建](../evidence/history/windows-v073/verified-windows/result.json)、[ARM64](../evidence/history/windows-v073/android-arm64-check.log)、[Windows 测试清单](../evidence/history/windows-v073/verified-windows/tests/tests.json) |
| Windows 运行 | 指定虚拟机启动时要求密码。最终 Windows 程序和测试未在宿主机执行，尚无 VMware 结果。Windows TCP 取消、驱动实际加载、录音和高负载恢复仍待验收 | [启动记录](../evidence/history/windows-v073/vmware-resume.log)、[来宾流程](../evidence/history/windows-v073/WINDOWS-TESTS.md) |

本轮曾违反仅限指定 VMware 运行 Windows 测试的项目约定，在宿主机误跑中间版本的测试。工作区在核心库的 34 项通过、5 项失败处停止。三项 TCP 静音测试遇到 WouldBlock，另两项读写取消超过 750 ms 门槛。保留[当时终端输出的摘要](../evidence/history/windows-v073/intermediate/host-observation.json)，没有原始完整日志。随后显式将测试对端设为阻塞模式，并在 Windows 生产路径用非阻塞读写和每次最多 50 ms 的 WSAPoll 复查取消与原始期限。未放宽测试门槛。模拟器同名测试通过，但未执行 Windows 专用分支。

Windows EXE 的 SHA-256 为 `533E75A61710DF8858013BB133D96D07E57BD1FC4AFA3D709B9C34CEA6D2CCB8`。下载 [0.7.3 候选包](../evidence/history/windows-v073/OddlyMic-Windows-0.7.3-candidate.zip)，另见[源码差异](../evidence/history/windows-v073/source-review.diff)、[构建清单](../evidence/history/vm-results/Build-Windows-0.7.3-Receive-20261214.json)及[归档校验](../evidence/history/windows-v073/final-integrity.json)。保留通用交付和旧候选，本轮没有重打 Android APK、Root 模块或驱动。

## Android 0.7.5 采集半帧期限候选

2026-12-08 修复 Java 采集层短暂停顿后混入旧 PCM 片段的问题。CaptureFrame 从第一段返回的样本开始计时，未完成的 480 样本帧在至少 100 ms 后失效；读取期间跨过期限时只保留该次新返回的后缀。零返回和零星样本都不能延长期限，真实的全零样本仍可正常组帧。该路径由所有传输模式共用，详见 [CAPTURE-FRAME-EXPIRY.md](CAPTURE-FRAME-EXPIRY.md)。

| 检查 | 实际结果 | 证据 |
| --- | --- | --- |
| 旧实现复现 | 主 APK 为冻结 0.7.4，CaptureLoop 源码与基线一致，仅新增测试。读取中及读取间各停顿 180 ms，两项均收到旧样本 111，预期仅有新样本 222；结果码 0。输入/发送替身调用生产循环，没有打开麦克风 | [基线身份](../evidence/history/android-v075/baseline-identities.json)、[结果](../evidence/history/android-v075/baseline-result.json)、[读取中](../evidence/history/android-v075/baseline-read.log)、[读取间](../evidence/history/android-v075/baseline-between.log) |
| 最终 Android 回归 | 原生 x86_64 与 ARM64 兼容层各 55 项、结果码 -1。新增 4 项包含上述真实生产循环场景、99/100 ms 前后边界、零返回不续期、零星样本不续期、全零输入及消费后新期限；原有二维码、权限/生命周期、实际服务停止和 JNI 检查通过 | [x86_64](../evidence/history/android-v075/instrumentation-x86_64.log)、[ARM64](../evidence/history/android-v075/instrumentation-arm64.log)、[编译源码身份](../evidence/history/android-v075/compiled-java-identities.json) |
| 合成 JNI 互通 | 冻结接收夹具与未改变的 JNI；x86_64/ARM64 分别收到 102/108 个 10 ms 块，初始静音 20/23、合成声音 60/61、末段精确静音 22/22 个播放块，重同步 2/5 次，解码错误为 0。播放块可能含 PLC，不是无丢包或实时保证 | [x86_64](../evidence/history/android-v075/opus-fixture-x86_64.log)、[ARM64](../evidence/history/android-v075/opus-fixture-arm64.log)、[夹具来源](../evidence/history/android-v075/fixture-origin.json) |
| 包和构建 | 0.7.5 / code 17；两种主 APK 和测试 APK 的签名、16 KiB ZIP 对齐通过；JNI 与 0.7.4 相同且匹配 strip 后 Rust 输出，ELF LOAD 至少 16 KiB 对齐；42 个 assets 不变。安装前后哈希一致，lint 0 错误 / 4 条既有警告 | [包检查](../evidence/history/android-v075/package-checks-final.json)、[JNI 来源](../evidence/history/android-v075/native-origin.json)、[ARM64 身份](../evidence/history/android-v075/identity-arm64-after.json)、[x86_64 身份](../evidence/history/android-v075/identity-x86_64-after.json)、[lint](../evidence/history/android-v075/lint-arm64.txt) |
| 既有原生证据 | Rust/桌面/驱动 86 份相关源文件哈希未变，0.7.4 的 94 项共享 Rust 测试保留为历史证据，本轮未重跑；没有重编 Windows EXE 或执行 Windows 测试。Windows 仍为 0.7.2、Root 0.4.0、驱动 0.3.3.0 | [身份核对](../evidence/history/android-v075/unchanged-native-sources.json)、[0.7.4 清单](../evidence/history/vm-results/Build-Android-0.7.4-TCP-Mute-20261208.json) |
| 最终状态 | 录音/相机权限未授予，desired=off，无 MicService/心跳；本轮模拟器退出、设备脱离，专用 ADB 5048 已关闭 | [状态](../evidence/history/android-v075/final-state.json)、[关闭确认](../evidence/history/android-v075/shutdown-confirmed.json) |

ARM64 APK SHA-256：`077245D2DEB21B92DD2E855198CF54D6C3D72B490EEFFD0CA0931150DB3D6663`；双 ABI APK：`C89EE5E1A9CA7FC2D0992A964E95D6B544CF99A2ED3B048360D28B350B64EDF1`。下载 [Android 0.7.5 候选](../evidence/history/android-v075/OddlyMic-Android-0.7.5-candidate.zip)，见 [说明](../evidence/history/android-v075/CANDIDATE.md) 和 [清单](../evidence/history/vm-results/Build-Android-0.7.5-Capture-Frame-20261208.json)。旧候选和通用 dist 文件保留。

中间问题保留：新增测试第一次编译错误引用了检查接口，改为已有 RootChecks.Check 后通过；启动阶段的布局查询保持挂起，设备完成启动且基线运行后取消该查询，新的非等待空闲查询发现 System UI ANR，点击 Wait 后确认桌面恢复，之后才执行完整 APK 回归。原始错误、取消记录和 UI 布局均保存在候选目录，未计作产品通过。

这轮没有改变静音传播、网络格式、采集两秒重建或权限策略。100 ms 仅限制本地半帧组装，无法识别硬件中已积压的数据，无法撤回已提交的帧；短暂停顿丢弃不足一帧的样本不进入 Rust 的 dropped 计数。真实手机听感、端到端延迟、弱网、长期运行、Root 与指定 VMware 的 Windows/驱动验收仍未完成，持续目标保持 active。

## Android 0.7.4 TCP 静音代次候选

2026-12-08 为共享 TCP 发送分支补上取帧后的修订号核对，在加密之前丢弃静音代次不符的帧。这样可以处理线程持有旧声音时发生静音再取消、以及取消静音后仍持有旧零帧的交错；不消耗 Noise nonce 或应用序号。修复与限制见 [TCP-MUTE-GENERATION.md](TCP-MUTE-GENERATION.md)。

| 检查 | 实际结果 | 证据 |
| --- | --- | --- |
| 旧实现复现 | 冻结生产发送逻辑，仅增加相同测试；真实 submit/set_muted 生成的旧帧在认证后受控送回生产 TCP 分支。两项失败，分别收到旧 1111/0 而非新 2222；相同静音值对照通过。模拟取出到发送的交错，不测实际调度频率 | [基线源码核对](../evidence/history/android-v074/baseline-source-check.json)、[结果](../evidence/history/android-v074/baseline-result.json)、[原日志](../evidence/history/android-v074/baseline-run.log) |
| 共享 Rust 回归 | 94 项通过、0 失败/忽略：核心 39、JNI 模块 2、取消 2、TCP/UDP 重连各 1、Opus 10、时间轴恢复 4、生产接收/播放/模拟供音 35。8 个运行二进制在 Android x86_64 执行；playback_clock 仅编译，未计入 | [汇总](../evidence/history/android-v074/portable-results.json)、[日志与二进制](../evidence/history/android-v074/portable-tests/)、[编译源码身份](../evidence/history/android-v074/compiled-source-identities.json)、[未执行记录](../evidence/history/android-v074/playback-clock-not-run.json) |
| Android 完整回归 | 原生 x86_64 与 ARM64 兼容层各 51 项通过，结果码 -1；含二维码、权限/生命周期、实际服务拒绝与停止、合成 JNI。API 36 独立只读模拟器，无麦克风/相机输入 | [x86_64](../evidence/history/android-v074/instrumentation-x86_64.log)、[ARM64](../evidence/history/android-v074/instrumentation-arm64.log) |
| 新 JNI → 冻结接收器 | 沿用 0.7.3 的生产接收夹具检查兼容性。x86_64/ARM64 分别收到 104/108 个 10 ms 块，初始静音播放块 22/20，合成声音 62/62，末段精确静音 22/20，重同步 2/5，解码错误均为 0。播放块可能包含 PLC，不是媒体全量送达或实时保证 | [x86_64](../evidence/history/android-v074/opus-fixture-x86_64.log)、[ARM64](../evidence/history/android-v074/opus-fixture-arm64.log)、[夹具来源](../evidence/history/android-v074/fixture-origin.json) |
| Android 包检查 | 0.7.4 / code 16；两种主 APK 和测试 APK 签名、16 KiB ZIP 对齐通过，JNI 匹配 strip 后的 Rust 输出，ELF LOAD 至少 16 KiB 对齐；42 个 assets 与 0.7.3 相同，安装前后哈希一致。lint 0 错误 / 4 条既有警告 | [包检查](../evidence/history/android-v074/package-checks-final.json)、[ARM64 身份](../evidence/history/android-v074/identity-arm64-after.json)、[x86_64 身份](../evidence/history/android-v074/identity-x86_64-after.json)、[lint](../evidence/history/android-v074/lint-arm64.txt) |
| Windows 静态与编译 | fmt、workspace/all-target Clippy `-D warnings` 通过；10 个 Windows 测试 EXE 编译并冻结，宿主未运行。产品 Windows EXE 仍沿用 0.7.2 | [fmt](../evidence/history/android-v074/fmt.log)、[Clippy](../evidence/history/android-v074/clippy.log)、[编译结果](../evidence/history/android-v074/windows-result.json)、[EXE 清单](../evidence/history/android-v074/windows-tests/manifest.json) |
| 退出状态 | 最终录音/相机权限未授予，desired=off，无 MicService/心跳；本轮模拟器进程退出、设备脱离，专用 ADB 5048 关闭 | [最终状态](../evidence/history/android-v074/final-state.json)、[关闭确认](../evidence/history/android-v074/shutdown-confirmed.json) |

ARM64 APK SHA-256：`65AB2B7127AFF597977DA07A72B528E45EADFA7FA3640E81BBF2BFE8CA3F7625`；双 ABI APK：`B835F0D5543ED1634D9C97C4EE452AF013A654DC3B33945E05953AFA1AD381C0`。下载 [Android 0.7.4 候选](../evidence/history/android-v074/OddlyMic-Android-0.7.4-candidate.zip)，见 [候选说明](../evidence/history/android-v074/CANDIDATE.md) 与 [清单](../evidence/history/vm-results/Build-Android-0.7.4-TCP-Mute-20261208.json)。已审查的可选 x86_64 构建支持保留，旧候选和通用 dist 文件保留。

中间环境问题保留：启动时 System UI ANR 经 Wait 后恢复；首次安装后的权限核对报错，但未保存该次完整 dump，原因未证实，随后同一 APK 显示两项均未授权并通过核对，期间未改变权限。关闭专用 ADB 后 Get-NetTCPConnection 仍报告 PID 0 的条目，初次连接探针又在 2 秒超时；均未作为成功证据。后续 .NET/netstat 无监听条目且专用进程不存在，才记录关闭确认，详见 [关闭观察](../evidence/history/android-v074/shutdown-verification-observation.json)。

本轮仅修改共享 TCP 发送检查、测试、Android 版本和说明；UDP/编解码/Java 采集、网络格式、Root 0.4.0、驱动 0.3.3.0 未改。该检查只观察一次代次，不是静音与 socket 写入的原子屏障；之后的状态变化、已加密/发送或进入下游缓冲的声音不能撤回，UI 到采集线程的静音传播也未改变。真实手机静音延迟、音质、弱网、长期运行、实际 Root 与指定 VMware 的 Windows/驱动验收仍开放，持续目标保持 active。

## Android 0.7.3 Opus 短暂停顿恢复候选

2026-12-08：在 205 个源码与上一轮服务审计一致的基线上，复现 Opus 编码输入短暂停顿后仍拼入旧半包的问题。采样序号由提交次数分配，160 ms 停顿后仍连续，旧编码器返回 `epoch=0, capture_sample=960` 的跨停顿包。新候选在相邻合法编码输入调用间隔达到 100 ms 时，丢弃旧半包、重置 libopus 历史并以恢复输入建立新 epoch。完整包后的停顿也重置历史，但不虚增丢弃数。详见 [Opus 停顿恢复](OPUS-CAPTURE-PAUSE.md)。

| 检查 | 实际结果与边界 | 证据 |
| --- | --- | --- |
| 旧版复现 | 未改产品编码器，新增 160 ms 等待后断言失败；旧半包被拼入恢复首包 | [日志](../evidence/history/android-v073/baseline-run.log)、[身份](../evidence/history/android-v073/baseline-result.json) |
| 共享 Rust 回归 | 核心 36、Opus 10、生产接收/播放/模拟供音 35，共 81 项通过。含 99/100 ms 边界、完整包后停顿、重复停顿/静音、无效输入不续期及真实 AudioSender 新 epoch；参考码流逐字节比对 | [核心/Opus](../evidence/history/android-v073/final-codec-results.json)、[核心日志](../evidence/history/android-v073/final-oddlymic_core-run.log)、[Opus 日志](../evidence/history/android-v073/final-opus_transport-run.log)、[接收器](../evidence/history/android-v073/receiver/result.json) |
| 最终 APK 两种 ABI | API 36，原生 x86_64 / ARM64 兼容层各 51 项、结果码 -1；包括原有 50 项及可选 JNI Opus 互通 | [x86_64](../evidence/history/android-v073/instrumentation-x86_64-final.log)、[ARM64](../evidence/history/android-v073/instrumentation-arm64.log) |
| APK JNI → 生产接收器 | x86_64 收到 114 个 10 ms 块，ARM64 收到 106 个；均验证初始静音、非零合成信号、末段精确静音，解码错误为 0。重同步各 3 / 6 次，不是实时或全量送达保证 | [x86_64](../evidence/history/android-v073/opus-fixture-x86_64-final.log)、[ARM64](../evidence/history/android-v073/opus-fixture-arm64.log)、[夹具身份](../evidence/history/android-v073/fixture-identity.json) |
| Android 包检查 | 0.7.3 / code 15，两种主 APK 和测试 APK 签名、16 KiB ZIP 对齐通过；JNI 匹配 Rust 输出经 strip 的结果，ELF LOAD 至少 16 KiB 对齐。42 个 APK assets 与旧包逐字节一致；两种 ABI 安装前后哈希一致，lint 0 错误 / 4 条既有警告 | [最终包检查](../evidence/history/android-v073/package-checks-final.json)、[ARM64 身份](../evidence/history/android-v073/identity-arm64-after.json)、[x86_64 身份](../evidence/history/android-v073/identity-x86_64-after.json)、[lint](../evidence/history/android-v073/lint-arm64.txt) |
| Windows 与最终状态 | fmt、全工作区 all-targets Clippy `-D warnings`、10 个测试 EXE 编译通过，未运行 Windows EXE。麦克风/相机未授权，desired=off，无 MicService/心跳；专用只读模拟器及 ADB 已关闭 | [Windows](../evidence/history/android-v073/windows-result.json)、[状态](../evidence/history/android-v073/final-state.json)、[关闭](../evidence/history/android-v073/shutdown-confirmed.json) |

首轮修复的测试错误地要求 reset 后的 libopus 与全新实例生成完全相同的码流，实际带宽选择不同，造成核心 1 项、Opus 2 项失败。参考改为相同前史和配置、显式 libopus reset 后编码，保留半包丢弃、新 epoch、计数和精确码流断言；首次二进制/源码/日志保留。首轮 x86_64 APK 回归被 System UI ANR 窗口挡住焦点，尚未到 JNI 阶段，夹具超时；布局确认后点击 Wait 返回桌面，同一 APK 重跑 51 项通过。见 [系统窗口](../evidence/history/android-v073/failure-ui.json)、[失败运行](../evidence/history/android-v073/instrumentation-x86_64.log)、[首轮夹具](../evidence/history/android-v073/opus-fixture-x86_64.log)。包检查脚本最初把 APK 标签写成最后一个 asset 名，数值检查正确；纠正标签后独立核对 3 个 JNI 哈希，原记录保留为 `package-checks-first.json`。

ARM64 APK SHA-256：`0CD0BDE79D4A27FA5E9A397A17B0504A21730A8398644230C3D5A239F8D7859C`；双 ABI APK：`CE395F36E64D71C1A72228E6F4A2A4B2B07280F3FC31627BBC2C59750948793A`。下载 [Android 0.7.3 候选](../evidence/history/android-v073/OddlyMic-Android-0.7.3-candidate.zip)，内含源码、证据和仅限指定 VMware 执行的编译测试包；见 [候选说明](../evidence/history/android-v073/CANDIDATE.md) 与 [清单](../evidence/history/vm-results/Build-Android-0.7.3-Opus-Pause-20261208.json)。旧候选和通用 dist 保留。

这轮仅修改 Android 使用的共享编码器和 Android 版本；Windows EXE 仍为冻结 0.7.2，Root 0.4.0、驱动 0.3.3.0、网络格式、默认 TCP、发送队列及 Java 采集重建阈值未改。100 ms 是编码调用间隔，不是硬件音频年龄或端到端上限；真实手机/AP 音质、弱网、CPU/耗电、长时运行与 Windows/驱动验收仍开放，持续目标保持 active。

## Android 0.7.2 实际服务停止补充验证（产品版本未改）

2026-12-08：在 204 个源码与 Windows 0.7.2 冻结清单一致的基线上补齐服务入口验证。新增两项 `ServiceChecks`，让 Android 系统创建实际 MicService：前台 Activity 通过普通 `startService` 进入无录音权限分支；构造与通知相同形式的不可变 Stop `PendingIntent` 并发送，进入用户停止分支。产品源码、主 APK、JNI、Root、驱动与版本未改。

| 检查 | 实际结果与边界 | 证据 |
| --- | --- | --- |
| 实际服务入口 | 两项通过：偏好 enabled=false、私有 desired=off、旧待授权请求失效、无采集会话且服务注销；Stop 清除心跳 | [新增测试](../android/app/src/androidTest/java/dev/oddlymic/ServiceChecks.java)、[最终日志](../evidence/history/android-service-audit/instrumentation-final.log) |
| 完整 Android 回归 | API 36 原生 x86_64，包含合成 QR 夹具的 50 项通过，结果码 -1；未执行可选 Opus 端到端夹具、相机预览专项或授权探针 | [完整日志](../evidence/history/android-service-audit/instrumentation-final.log)、[测试 APK 安装身份](../evidence/history/android-service-audit/test-installed-identity.json) |
| 构建与身份 | 测试 APK 构建成功；lint 0 错误、4 条既有警告。主 APK 测试前后均匹配冻结的 0.7.2 / code 14 双 ABI 包，实际使用 x86_64 | [构建](../evidence/history/android-service-audit/test-build-final.log)、[lint](../evidence/history/android-service-audit/lint-final.txt)、[测试前](../evidence/history/android-service-audit/identity-before.json)、[测试后](../evidence/history/android-service-audit/identity-after.json) |
| 最终状态 | 麦克风和相机仍未授权，desired=off，系统无 MicService，心跳不存在；专用只读模拟器和 ADB 已关闭 | [状态](../evidence/history/android-service-audit/final-state.json)、[服务](../evidence/history/android-service-audit/final-services.log)、[关闭](../evidence/history/android-service-audit/shutdown-confirmed.json) |

首次命令因 PowerShell 未引用 Gradle 属性导致任务解析失败。首轮运行通过原有 48 项后，新断言在主线程完成文件保存前读取 stopped 标记而失败；测试现通过主线程同步观察退出，不修改生产保存顺序。首次构建、失败 APK、源码与运行日志均保留：[命令失败](../evidence/history/android-service-audit/test-build.log)、[首轮运行](../evidence/history/android-service-audit/instrumentation.log)、[首轮源码](../evidence/history/android-service-audit/first-attempt-source/ServiceChecks.java)。最终测试 APK SHA-256：`E2E4ED427AB298C60E5E303AC3F1EA8250D24E41B22AB894A9A06621190106C9`；主 APK：`8170A3F291154ABAAAD39F6510F7C598181B510390945FF20BE5644BBEB3B53F`。

该检查未点击实际通知，也未完成麦克风前台服务提升、获取 AudioRecord 或 wake/Wi-Fi 锁，因此不证明实际录音中的通知停止、撤权和资源释放已通过。无会话的权限拒绝路径可能保留旧心跳，但停止意图阻止恢复；本轮没有改变该行为。ARM64 的既有 48 项结果保持原范围，这轮新增两项只在 x86_64 运行。源码、证据和清单见 [补充验证包](../evidence/history/android-service-audit/OddlyMic-Android-0.7.2-service-audit.zip) 与 [审计清单](../evidence/history/vm-results/Android-Service-Audit-20261208.json)。Windows 运行、真实音频、Root 与长期验收仍开放，持续目标保持 active。

## Windows 0.7.2 原生捕获停滞恢复候选

2026-12-08：核对 204 个源码均与 0.7.1 清单一致后继续检查恢复路径。新增模拟复现中，用户态播放队列已经为空，原生队列仍存有 960 个旧样本；设备保持捕获标志和代次，供音器持续轮询，但读取和欠载计数不变。旧生产 Feeder 在累计 100 ms 模拟观察后没有清理，断言失败。这是可控模拟的遗漏边界，不是 Windows 故障实测，也未证明旧录音波形断续的原因。

0.7.2 仅在前后同一设备代次且均为捕获中时累计无计数进展的观察时间。成功读取、静音欠载和驱动跳样丢弃任一计数变化都会重新计时；合法空闲/代次切换不累计。达到 100 ms 时清理用户态/原生排队音频，重新预缓冲。若本地过期或溢出已触发重置，则保留已选的新音频，避免重复清理；RESET 失败返回错误且不再补写。高级状态区新增本供音器生命周期内的“捕获停滞恢复”计数。

| 检查 | 实际结果与边界 | 证据 |
| --- | --- | --- |
| 旧版复现 | 0.7.1 生产 Feeder + 新用例，1 项断言失败；模拟设备始终保留旧队列 | [失败日志](../evidence/history/windows-v072/baseline-run.log)、[冻结复现源码](../evidence/history/windows-v072/baseline-reproduction.rs) |
| 最终共享生产回归 | Android x86_64 共 35 项通过、0 忽略；新增 5 项覆盖停滞恢复/新音频、99 ms 与进度重计时、空闲重启、静音消费、RESET 失败及驱动跳样。原有 30 项同步通过 | [最终日志](../evidence/history/windows-v072/final-portable/run.log)、[身份和结果](../evidence/history/windows-v072/final-portable/result.json) |
| 构建 | Windows fmt、全 targets Clippy `-D warnings`、release 及 10 个测试 EXE 编译通过；未执行 Windows EXE | [结果](../evidence/history/windows-v072/verified-windows/result.json)、[测试清单](../evidence/history/windows-v072/verified-windows/tests-manifest.json) |
| 范围 | Windows 0.7.2；Android 仍为 0.7.2、Root 0.4.0、驱动 0.3.3.0。共享核心算法、网络协议、驱动 ABI 与源码未改 | [差异](../evidence/history/windows-v072/source-review.diff)、[候选说明](../evidence/history/windows-v072/CANDIDATE.md) |

测试使用合成样本、loopback 和模拟 Sink，无真实音频设备输入。首次 34 项通过后，核对驱动 `OddlyMicSkip` 会计入 DroppedSamples 而非 ReadSamples，补入对应进展判断和第五项，最终重新编译验证 35 项；首轮源码、二进制和日志独立保留。最终测试 SHA-256：`A72B5D51820F6645C85A6E39B624F6CA524E002D78D25CB1719B245E7630C83B`；Windows release：`70AF85E17D7B04EE014AE858D42F7852813A35B933F89D2D1C8B1B09CC75C1FD`。

详细语义与限制见 [播放暂停恢复](PLAYBACK-STALL-RECOVERY.md)。观察前提是状态查询仍能返回，不能解决阻塞驱动调用或持续少量消费的慢时钟；100 ms 不是硬实时或端到端上限。用户态错误传播已测，真实输出重新打开、Windows 界面、IOCTL、音质、多应用、电源及长时验收仍待指定 VMware。本轮未重跑未改动的 Android 48 项和核心长时模型，整体持续目标保持 active。

下载 [Windows 0.7.2 候选](../evidence/history/windows-v072/OddlyMic-Windows-0.7.2-candidate.zip)，包含冻结源码、证据和仅限指定 VMware 执行的测试包。旧候选与通用 dist 保留，本轮只读 Android 模拟器和专用 ADB 已关闭。

## Windows 0.7.1 播放暂停恢复候选

2026-12-08：在 Windows 0.7.0 / Android 0.7.2 基线上复现两个用户态问题：播放停顿 160 ms 后仍输出未溢出的旧音频；入口溢出清空私有缓冲却没有改变对外代次，原生设备队列得不到清空信号。冻结旧生产代码的两项检查均失败。新候选按本地到达时间跟踪未播放源样本，下一次刷新时清理停留至少 100 ms 的音频；持续轮询不续期，部分消费与时钟补偿按实际移除的源样本更新。输出代次独立于网络会话，过期、入口及私有缓冲溢出都能通知 Feeder 重置设备队列。行为及统计边界见 [播放暂停恢复](PLAYBACK-STALL-RECOVERY.md)。

| 检查 | 实际结果与边界 | 证据 |
| --- | --- | --- |
| 旧版复现 | 160 ms 暂停后输出 1111 而非新值 2222；入口溢出后原生输出代次不变，两项断言失败 | [停顿](../evidence/history/windows-v071/baseline-stall.log)、[溢出](../evidence/history/windows-v071/baseline-epoch.log) |
| 生产接收/播放/供音 | 30 项全通过，0 忽略；Android x86_64、合成输入、loopback 套接字、模拟设备 Sink。涵盖 99/100 ms、连续刷新、部分消费、两类溢出、160 ms 等待、重连、WAV 精确值和 Opus；±1000 ppm 两组共 6 分钟虚拟回调无额外丢弃，时间记录容量不增长 | [最终运行](../evidence/history/windows-v071/verified-portable/run.log)、[测试身份](../evidence/history/windows-v071/verified-portable/result.json) |
| Windows 构建 | fmt、workspace/all-targets Clippy `-D warnings`、release 构建通过；冻结 10 个测试 EXE，仅编译，未执行 | [结果](../evidence/history/windows-v071/verified-windows/result.json)、[Clippy](../evidence/history/windows-v071/verified-windows/clippy.log)、[测试清单](../evidence/history/windows-v071/verified-windows/tests-manifest.json) |
| 范围与兼容 | Windows 版本 0.7.1；共享核心音频算法/网络协议、Android 0.7.2、Root 0.4.0、驱动 0.3.3.0 及 ABI 不变。状态结构原样提取供模拟与生产共用，未添加系统依赖 | [源码差异](../evidence/history/windows-v071/source-review.diff)、[候选说明](../evidence/history/windows-v071/CANDIDATE.md) |

最终 Android 测试二进制 SHA-256：`8CF1B76001713B7DF5D3FE0C509A5DDD05D1AE27A5431F90B7FDC9229E9892F7`；Windows release：`CE21A701B802C46AB6623D1D00B36CBB5703E345634CB3CA733CAAFB46E60C01`。脚本核对上传身份和测试前后源码；独立只读模拟器关闭音频/相机输入，未请求或授予采集权限。本轮没有重跑未修改的 Android 48 项或先前 222 分钟核心模型，旧结果保留其原适用范围。

首版修复为 22/23 通过：原 UDP 测试积累六帧才消费，过期策略丢弃了前半段。最终改为三帧及时读取，仍逐样本核对全部 PCM、WAV 和传输统计；没有放宽过期规则或比对断言。首轮通过的 30 项以后只将私有会话字段改名，解决 Clippy 命名提示，再通过最终脚本重新编译运行 30 项；此前二进制、日志、源码均保留。

下载 [Windows 0.7.1 候选](../evidence/history/windows-v071/OddlyMic-Windows-0.7.1-candidate.zip)，包含源码、证据和仅限 VMware 的测试包。100 ms 从本地入口起算，不是端到端延迟上限；模型不证明 Windows 调度、驱动实际 RESET、音质或旧波形问题已解决。按用户选择继续暂缓指定 VMware 运行，实际 IOCTL、VB-CABLE/原生捕获、高负载、电源和长期使用仍待验收，整体目标保持 active。

## Android 0.7.2 权限拒绝恢复候选

2026-12-08：冻结 0.7.1 APK 连续拒绝两次相机权限后，系统标记 USER_SET/USER_FIXED；第三次点击“允许使用相机”不弹窗，也没有新的解释。0.7.2 在完成拒绝后保留简短页面说明，再次操作时解释用途、允许取消或主动重试。无 rationale 时说明可能受系统或管理策略限制，提供手动查看权限路径；不把历史标记当作永久拒绝，也不自动打开系统设置。相机请求抛异常时保留恢复提示。录音拒绝状态文案不再把首次拒绝误写为撤回。

| 检查 | 实际结果与边界 | 证据 |
| --- | --- | --- |
| 旧版复现与升级 | 0.7.1 两次真实拒绝后第三次无弹窗；升级 0.7.2 首次自动拒绝回调建立说明历史，随后进入说明并主动重试、返回。未打开相机 | [系统权限](../evidence/history/android-v072/old-camera-permissions.log)、[旧版界面](../evidence/history/android-v072/old-camera-fixed-denial.png)、[新说明](../evidence/history/android-v072/camera-explanation.png) |
| 最终两种 ABI | ARM64 兼容层 / 原生 x86_64 各 48 项、结果码 -1。包含 5 项新增拒绝说明、取消、重建、草稿保护和历史隔离，以及既有回归和 96 次合成 QR 解码 | [ARM64](../evidence/history/android-v072/instrumentation-arm64.log)、[x86_64](../evidence/history/android-v072/instrumentation-x86_64.log)、[新增检查](../android/app/src/androidTest/java/dev/oddlymic/PermissionChecks.java) |
| 实际系统权限 | 首轮与最终 ARM64 包均在真实系统授权窗口重建后拒绝麦克风、通知并回到开始，最终结果码 -1；重复拒绝后重试与冷启动保留停止状态和说明 | [最终探针](../evidence/history/android-v072/permission-recreation-final-arm64-completed.log)、[结果](../evidence/history/android-v072/permission-probe-result.json)、[最终 UI](../evidence/history/android-v072/final-ui-result.log)、[截图](../evidence/history/android-v072/final-microphone-denied.png) |
| 安装与构建 | 两种 ABI 测试前后安装哈希一致，版本 0.7.2 / code 14；lint 0 错误、4 条原有警告。3 个 APK 签名和 16 KiB ZIP 对齐通过，45 项 JNI/Root/许可证资源与 0.7.1 一致 | [ARM64 身份](../evidence/history/android-v072/identity-arm64-after.json)、[x86_64 身份](../evidence/history/android-v072/identity-x86_64-after.json)、[包检查](../evidence/history/android-v072/package-checks.json)、[lint](../evidence/history/android-v072/lint-arm64.txt) |

独立只读 API 36 模拟器，关闭音频及相机输入，专用 ADB 5048。全部测试保持 RECORD_AUDIO 和 CAMERA 未授权；最终 desired=off，无 MicService。新增历史仅含两种权限的拒绝布尔值，详见 [数据与权限](PRIVACY.md)。相机已授权的预览/确认、实际录音恢复、设备管理策略、厂商系统设置页和端到端音频未在本轮验收；Windows 仍为 0.7.0，按用户决定暂缓指定 VMware 运行测试。

保留失败和中间证据：启动时 System UI ANR；旧版复现脚本先误认权限控制器包名，随后遗漏第二次拒绝按钮的 dont_ask_again 后缀；冷启动首次读取只有系统状态栏，等待应用就绪后通过。首轮 46 项未包含 QR 图像，最终显式加入夹具后两种 ABI 各 48 项。首次最终包权限探针在处理弹窗前超过两分钟；后续辅助脚本遇空日志空引用，修正等待条件后通过。旧截图 `old-camera-dead-end.png` 实际仍显示第二次系统请求，真实无弹窗证据为 `old-camera-fixed-denial.png`。这些中间结果未计作最终通过，产物保存在 `target/android-v072/first-pass/`。

下载 [Android 0.7.2 候选](../evidence/history/android-v072/OddlyMic-Android-0.7.2-candidate.zip)，见 [使用与限制](../evidence/history/android-v072/CANDIDATE.md)。源码、基线、运行日志与校验清单随候选目录保留，旧候选和通用 dist 不覆盖。整体持续目标保持 active。

## 播放时钟与发现迁移补充验证（产品版本未改）

2026-12-08：在 Android 0.7.1 / Windows 0.7.0 基线上补充 4 项显式长时模型，实际运行生产 PlaybackBuffer，覆盖约 222 分钟虚拟音频。6 组 10/20 ms、-1000/0/+1000 ppm 各 30 分钟，以及偏差换向、1 kHz 波形和断流后预缓冲检查通过。稳态没有硬丢弃或欠载，波形最大相邻 PCM16 差为 1305–1307。执行位置为独立只读 API 36 x86_64 Android 模拟器，release 运行约 9 秒，不是数小时设备运行或实际音质验收。

新增配置明确旧地址时的认证发现迁移检查，覆盖 TCP/UDP PCM/UDP Opus：重连新端口保持静音，取消静音产生非零合成输出，停止后清空播放历史。连同原有接收链路共 19 项通过。与原有仅自动发现的 TCP/UDP 用例不同，新检查从手动地址开始并验证真实播放缓冲。没有修改产品音频逻辑、协议、JNI、Root 或版本。

长时测试默认 ignored，专用脚本使用 release 和 --ignored，且要求 4 项实际执行；只统计显式运行结果。Windows 全 targets Clippy `-D warnings` 与测试 `--no-run` 验证编译，本轮未运行 Windows EXE。详见 [测试范围、数值与复测命令](PLAYBACK-CLOCK-AUDIT.md)、[时钟日志](../evidence/history/playback-clock-audit/final-clock/run.log)、[19 项接收检查](../evidence/history/playback-clock-audit/receiver-run.log)。真实手机/AP/Windows 音频、电源和长期稳定性要求不由这些模型替代，整体目标保持 active。

## Android 0.7.1 录音授权生命周期候选

2026-12-08：0.7.0 的录音授权等待状态只属于原 Activity，在系统权限窗口打开时调用真实 Activity.recreate()，重建页面丢失待开始请求。保留原 APK、基线源码、复现测试 APK 和失败日志后，改为仅内存保留的 RecordingStart。请求编号区分先后操作，Config 保存停止或写入失败使全进程待启动请求失效；页面恢复前台且再次确认权限后才启用开始意图。服务尚未激活时仍可停止；恢复 Intent 消费一次；服务请求/初始化失败撤销恢复意图。Android versionCode 13，Rust/JNI、Windows、Root 和驱动源码未改。

| 检查 | 实际结果与范围 | 证据 |
| --- | --- | --- |
| 旧版复现 | 0.7.0 双架构 APK 在真实系统授权窗口期间重建后失败：`Recreation discarded the pending recording permission request`；未授予录音权限 | [失败日志](../evidence/history/android-v071/baseline-permission-probe.log)、[基线](../evidence/history/android-v071/baseline-source.json) |
| 授权窗口 | 修复版重建保留等待/停止状态；系统窗口依次拒绝麦克风和通知后回到开始按钮，结果码 -1；先前仅检查保留状态的探针也通过 | [最终实测](../evidence/history/android-v071/permission-denial-x86_64-retry.log)、[实际拒绝操作](../evidence/history/android-v071/permission-denial-actions.json)、[截图](../evidence/history/android-v071/recreated-permission.png) |
| Android 回归 | ARM64 兼容层和原生 x86_64 各 43 项、结果码 -1，包括 9 项启动/停止新检查、96 次二维码图像解码，以及原有采集、Root 状态、诊断和传输检查。授权成功、后台返回、失败分支使用假服务 Target | [ARM64](../evidence/history/android-v071/instrumentation-arm64.log)、[x86_64](../evidence/history/android-v071/instrumentation-x86_64-final.log)、[测试源码](../android/app/src/androidTest/java/dev/oddlymic/RecordingChecks.java) |
| 安装身份 | 两个 APK 完整 streamed install，测试前后 SHA-256 与冻结候选相同；ARM64 切换前卸载专用模拟器的双架构测试包，核对 primaryCpuAbi；所有录音/相机权限未授予 | [ARM64 前](../evidence/history/android-v071/identity-arm64-before.json)、[后](../evidence/history/android-v071/identity-arm64-after.json)、[x86_64 前](../evidence/history/android-v071/identity-x86_64-before.json)、[后](../evidence/history/android-v071/identity-x86_64-after.json) |
| 构建与 lint | ARM64 默认包、可选双架构包及测试 APK 构建通过，lint 0 错误 / 4 项已有警告；APK 签名、16 KiB 对齐与原 JNI/Root/许可证内容做归档校验 | [手机包构建](../evidence/history/android-v071/android-arm64-build.log)、[双架构构建](../evidence/history/android-v071/android-dual-final-build.log)、[lint](../evidence/history/android-v071/lint-arm64.txt) |

首次修复版探针受旧权限窗口遗留和模拟器 System UI ANR 阻碍，结束挂起测试后保留 `permission-probe-x86_64.log` 的结果码 0，重新测试成功。第一次等待系统拒绝的两分钟探针因人工截图检查耗时，在通知拒绝之前超时；保留 `permission-denial-x86_64.log`，后按实际布局控件拒绝，两次操作和通过日志单独保存。早期 40 项回归属于第一次修复构建，不能代替最终 43 项结果。

候选位于 [target/android-v071](../evidence/history/android-v071/)，包括源码、基线、失败与成功日志、测试 APK、ARM64 手机 APK 和可选 x86_64 JNI APK。Windows 仍沿用 0.7.0，本轮没有执行 Windows 产品/测试程序，也没有重跑未修改的 Rust 全套或 Opus 接收夹具。相机扫码 UI、真实授权后录音启动、厂商 ROM、Root、电源生命周期和端到端音频仍待验收。本轮使用独立只读 API 36 模拟器，音频与相机输入关闭。

## Android / Windows 0.7.0 离线二维码配对候选

2026-12-08：Windows 使用 qrcodegen 1.8.0 显示原有邀请格式的二维码，保留完整 quiet zone 和整数像素模块；配对内容变化后关闭旧码。Android 使用 ZXing Embedded 4.3.0 / core 3.5.3 本地识别，只允许 QR，通过既有 Rust 解析器校验。成功识别后暂停相机并确认地址、端口和模式；确认仅填入草稿，开始连接才保存并请求录音权限。相机为可选硬件，拒绝权限可继续文本导入。协议格式不变，Android versionCode 12。

| 检查 | 结果与实际范围 | 证据 |
| --- | --- | --- |
| 共享 Rust | 68 项通过，8 个 Android 测试二进制归档；新增 2 项二维码生成测试，原有恢复/认证/播放/WAV 回归通过 | [日志](../evidence/history/pairing-v070/rust-test-run.log)、[二进制清单](../evidence/history/pairing-v070/android-test-artifacts/tests.json) |
| 跨端二维码 | Rust 生成 12 种邀请图像，Android 生产解码器在 4 个旋转、2 个对比度下全部解码，共 96 次；各邀请经 JNI 再校验。含 TCP/UDP/Opus、auto、IPv4、IPv6、回环地址 | [测试源码](../android/app/src/androidTest/java/dev/oddlymic/PairingChecks.java)、[图像夹具](../crates/oddlymic-core/examples/pairing_qr_fixture.rs) |
| ARM64 APK | 39 项通过、结果码 -1；强制完整安装后 primaryCpuAbi=arm64-v8a，测试前后安装哈希与候选一致。在 x86_64 模拟器兼容层运行，非 ARM64 真机验收 | [运行](../evidence/history/pairing-v070/instrumentation-arm64-verified.log)、[测试前](../evidence/history/pairing-v070/arm64-identity-before.json)、[测试后](../evidence/history/pairing-v070/arm64-identity-after.json) |
| x86_64 JNI | 双架构开发 APK 的 39 项通过，primaryCpuAbi=x86_64，候选与安装包哈希一致。按用户指示审查并合并并行的构建改动，修正为可选 IncludeEmulatorAbi 和独立命名 | [运行](../evidence/history/pairing-v070/instrumentation-x86_64.log)、[ABI](../evidence/history/pairing-v070/emulator-apk-abi.log)、[身份](../evidence/history/pairing-v070/installed-x86_64.json)、[合并记录](../evidence/history/pairing-v070/abi-merge-review.json) |
| 合成 Opus 接收 | ARM64 / x86_64 两次分别收到 106 / 102 个 10 ms 帧；初始静音、实际非零播放及末段精确零均通过，解码错误 0。阶段由接收端确认，播放块可能含 PLC，不能当成媒体帧数或延迟指标 | [ARM64 夹具](../evidence/history/pairing-v070/opus-fixture-arm64-verified.log)、[x86_64 夹具](../evidence/history/pairing-v070/opus-fixture-x86_64.log) |
| 界面与权限 | 竖屏、横屏虚拟相机预览及拒绝权限提示目视通过；测试验证确认/重建/重复回调/取消不保存设置或录音。无 RECORD_AUDIO 授权、无 MicService。240 秒发现夹具无音频连接 | [界面记录](../evidence/history/pairing-v070/UI-REVIEW.md)、[权限](../evidence/history/pairing-v070/final-package-state.log)、[服务](../evidence/history/pairing-v070/final-services.log)、[发现夹具](../evidence/history/pairing-v070/discovery-fixture-arm64-verified.log) |
| 构建与 APK | ARM64 和可选双架构构建通过；v2 调试签名、16 KiB zipalign、JNI/许可证/Root 内容检查通过。完整主目录 lint 为 0 errors / 4 warnings（Gradle 版本、既有 Root 可执行资源、未使用 live_status、既有折叠标题拼接）；快照离线报告少一项版本提示 | [ARM64 构建](../evidence/history/pairing-v070/android-integrated-arm64-build-retry.log)、[双架构构建](../evidence/history/pairing-v070/android-emulator-build.log)、[lint](../evidence/history/pairing-v070/lint-main.txt)、[内容](../evidence/history/pairing-v070/native-package.json)、[Root](../evidence/history/pairing-v070/root-packages.json) |
| Windows | fmt、全部 targets Clippy -D warnings、release、9 个测试 EXE 编译通过。本轮未执行产品或测试 EXE，VMware 暂缓 | [构建结果](../evidence/history/pairing-v070/windows-build-result.json)、[Clippy](../evidence/history/pairing-v070/clippy.log)、[测试编译](../evidence/history/pairing-v070/windows-test-build.log) |
| 隔离和关闭 | 默认 ADB 测试遭另一 instrumentation/卸载中断后，迁移至专用 ADB 5048 的只读模拟器；结束后只关闭本轮实例与专用服务，默认 5037 未被重启 | [干扰日志](../evidence/history/pairing-v070/emulator-test-system.log)、[关闭确认](../evidence/history/pairing-v070/shutdown-confirmed.json) |

中间失败全部保留：固定提交数量的 Opus 测试没等接收端完成初始静音就切换；增加阶段反馈后，夹具又因仅按播放块判断而不足 100 个收到的媒体帧，最终同时约束播放和接收。一次扫码 UI 测试在异步返回尚未完成时检查字段，增加获得焦点等待后通过。System UI ANR 选择 Wait 后恢复。并行构建切换了 JNI 架构，因此最终 ARM64 使用完整安装并记录测试前后哈希，早期增量安装不作为 ABI 身份证据。另有构建命令引用和夹具执行权限失败，均未计作通过。详见候选目录所有原日志。

下载 [双端候选](../evidence/history/pairing-v070/OddlyMic-0.7.0-candidate.zip)、[Windows 来宾测试包](../evidence/history/pairing-v070/OddlyMic-0.7.0-vmware-tests.zip)，用法和限制见 [CANDIDATE.md](../evidence/history/pairing-v070/CANDIDATE.md)。源码与产物哈希见 [Build-Pairing-0.7.0-20261208.json](../evidence/history/vm-results/Build-Pairing-0.7.0-20261208.json)；旧交付保持不变。

这些图像解码和回调测试不等于光学扫码成功：模拟器相机看到了合成房间，但未成功把二维码注入相机画面。真实手机扫码、Windows 二维码窗口/DPI、手机/AP 音质和延迟、实际 Root、驱动加载、长时稳定和正式发行仍开放。Root 0.4.0、驱动候选 0.3.3.0 保持原范围，整体目标继续 active。

## Windows 0.6.1 UDP 恢复起点修复候选

2026-12-08，复现两种 UDP 模式在长断流重同步后的恢复问题：预缓冲状态允许迟到包把 `next` 向前移，后续正常包因此再次超过窗口并触发额外重同步。原本应连续输出 3 包的序列只输出 2 包。现为重同步设置固定的最早接收位置，之前的包计为迟到；起点之后仍排序，Opus 切换新 epoch 时重新允许新代次内的启动乱序。修复未修改网络格式或发送器，Android APK 沿用 0.6.0。

| 检查 | 结果与范围 | 证据 |
| --- | --- | --- |
| 旧行为复现 | 未改生产代码、仅加入两项回归，交叉编译并在 Android 模拟器执行；两项均失败，退出 101。Opus 输出 1920 / 预期 2880 样本，PCM 输出 2 / 预期 3 个 10 ms 块 | [失败日志](../evidence/history/weak-network-v061/baseline-failure.log)、[旧测试二进制身份](../evidence/history/weak-network-v061/baseline-binary.json)、[原回归源码](../evidence/history/weak-network-v061/baseline-regression-source.rs) |
| 恢复边界 | 4 项新增回归通过：窗口临界与长缺口、重同步前迟到、重同步后的正常乱序、连续重同步、旧音频丢弃、新静音 epoch 启动乱序与旧代次拒绝。Opus 输出逐样本等于从正确起点重新初始化的参考解码器 | [回归源码](../crates/oddlymic-core/tests/timeline_recovery.rs)、[完整运行日志](../evidence/history/weak-network-v061/rust-test-run-final.log) |
| 生产接收与播放/WAV | 2 项新增回归通过：真实认证 UDP 套接字注入缺口与乱序，读者私有缓冲中保留部分旧音频后触发恢复，验证旧缓冲失效、当前输出逐样本一致、WAV 无迟到旧包，丢弃/重同步计数正确。PCM 与 Opus 分别检查 | [共享生产接收源码](../crates/oddlymic-desktop/src/receiver.rs)、[18 项接收/播放/控制日志](../evidence/history/weak-network-v061/rust-android-final/portable_receiver-8492b881ea6aacd6.log) |
| 全部共享运行回归 | 66 项通过：core 30、JNI 模块 2、取消 2、TCP/UDP 重连各 1、Opus 8、恢复边界 4、桌面共享接收/播放/控制 18。8 个已执行 Android 二进制已独立归档；合成数据，无麦克风操作 | [结果汇总](../evidence/history/weak-network-v061/test-results.json)、[运行日志](../evidence/history/weak-network-v061/rust-test-run-final.log)、[二进制清单](../evidence/history/weak-network-v061/android-test-artifacts/tests.json) |
| Windows 编译与静态检查 | fmt、全工作区全部 targets Clippy `-D warnings`、测试 `--no-run -j 1`、0.6.1 release 全部通过；9 个测试 EXE 已准备归档，本轮未执行 Windows 产品/测试 EXE | [构建结果](../evidence/history/weak-network-v061/windows-build-result.json)、[Clippy](../evidence/history/weak-network-v061/clippy.log)、[测试编译](../evidence/history/weak-network-v061/windows-test-build.log)、[release](../evidence/history/weak-network-v061/windows-build.log) |
| 环境关闭 | 独立只读 Android API 36 x86_64 模拟器，`-no-audio`；测试后仅关闭本轮实例，启动进程与 ADB 连接均已消失 | [启动参数](../evidence/history/weak-network-v061/emulator-launch.json)、[关闭确认](../evidence/history/weak-network-v061/shutdown-confirmed.json) |

新增接收器测试首次构建时，PCM 固定数组与 Opus `Vec` 分支类型不一致导致编译失败；测试夹具统一为 `Vec` 后重新构建并运行上述 66 项。原编译失败诊断保留在 [rust-test-build.jsonl](../evidence/history/weak-network-v061/rust-android/rust-test-build.jsonl)，没有删除或计为通过。旧版复现日志中的断言提示写作“replayed discarded positions”；该次实际观测是额外重同步造成少输出一包，以记录数值为准。

Windows EXE SHA-256：`734F6F92AD39190A3D219A22369216D2478C11DF89EDDD74517F31F155FA4AAB`。下载 [Windows 0.6.1 + Android 0.6.0 候选](../evidence/history/weak-network-v061/OddlyMic-Windows-0.6.1-Android-0.6.0-candidate.zip)、[来宾测试包](../evidence/history/weak-network-v061/OddlyMic-0.6.1-vmware-tests.zip)；见 [候选说明](../evidence/history/weak-network-v061/CANDIDATE.md)。源码、日志与产物清单见 [Build-Windows-0.6.1-Recovery-20261208.json](../evidence/history/vm-results/Build-Windows-0.6.1-Recovery-20261208.json)，归档及旧交付核对见 [final-integrity.json](../evidence/history/weak-network-v061/final-integrity.json)。通用交付和旧候选保留，Android 0.6.0、Root 0.4.0、驱动候选 0.3.3.0 未改。

用户明确暂缓启动 VMware，本轮不重复请求。真实 Windows 音频/驱动、手机/AP 弱网音质和延迟、长期稳定、CPU/耗电、Root 与设备电源生命周期仍未验收。固定恢复起点是已复现逻辑问题的修复，不证明旧驱动断续已解决，持续目标保持 active。

## Windows 宿主测试执行偏差（补记）

2026-12-07 后续调查中，误在 Windows 宿主运行了 `opus_transport` 的 8 项测试和桌面接收器的 1 项 Opus 过滤测试，违反了本项目 Windows 产品/测试只在指定 VMware 运行的约束。原日志完整保留：[opus-transport-host.log](../evidence/history/windows-v060-runtime/opus-transport-host.log)、[desktop-opus-host.log](../evidence/history/windows-v060-runtime/desktop-opus-host.log)。这些是合成套接字、内存缓冲和 WAV 测试；不得标为 VMware 结果，也不作为 Windows 音频设备、驱动或真实链路验收。

此偏差发生于下述 0.6.0 候选归档之后；候选原有构建记录描述的是其对应阶段。2026-12-08 用户明确暂缓 VMware 启动，继续其他开发。后续共享代码运行回归使用独立只读 Android 模拟器，Windows 宿主限于编译与静态检查。

## Android / Windows 0.6.0 可选 Opus 候选

2026-12-07 接续中断的候选构建，完成 Android 运行回归和产物归档。两端新增显式 UDP Opus 模式：48 kHz 单声道、20 ms、32 kbit/s 约束 VBR；认证后先排序再解码，缺包按下一包实际 LBRR 使用 FEC，否则使用 PLC。静音或采集断档丢弃未完成包并重置编解码状态，接收端静音输出精确零。TCP / UDP PCM 格式及默认 TCP 保留，Opus 使用独立认证 prologue，模式不符不自动降级。规格见 [PROTOCOL-V3.md](PROTOCOL-V3.md)。

| 检查 | 结果与范围 | 证据 |
| --- | --- | --- |
| 共享 Rust 运行回归 | 60 项通过：core 30、JNI 模块 2、TCP/UDP 重连各 1、取消 2、Opus 8、桌面接收/播放/控制共享源码 16。Android API 36 x86_64 模拟器运行；含认证/防重放、模式隔离、排序与顺序解码一致性、真实 LBRR/PLC、迟到/长缺口、静音及断档 | [完整日志](../evidence/history/opus-v060/rust-test-run-final.log)、[测试文件身份](../evidence/history/opus-v060/rust-android/rust-test-artifacts.json) |
| 最终 APK instrumentation | 34 项通过，结果码 -1。含原有采集恢复、Root 状态解析、发现/取消回归，以及 Opus 选择重建、JNI 配对/模式校验和合成 Opus 发送 | [instrumentation.log](../evidence/history/opus-v060/instrumentation.log) |
| ARM64 JNI 到生产接收器 | ARM64 库在 x86_64 模拟器兼容层运行，发送合成信号，接收器使用桌面共享源码。记录 204 个 10 ms 块、5 次状态重同步、0 个解码错误；验证初始静音、非零合成音和末段精确零。提交过 240 块，本项不证明全量送达或实时稳定性 | [opus-fixture.log](../evidence/history/opus-v060/opus-fixture.log)、[测试服务源码](../crates/oddlymic-core/examples/opus_fixture.rs) |
| 界面与发现隔离 | Android CLI 检查 UDP/Opus 可选择，切回 TCP 清除 Opus；instrumentation 验证重建保留草稿且不保存设置。240 秒发现测试服务正常结束，未观察到音频端口连接。最终 RECORD_AUDIO 未授予，无 MicService | [界面截图](../evidence/history/opus-v060/ui-opus.png)、[界面记录](../evidence/history/opus-v060/UI-REVIEW.md)、[发现日志](../evidence/history/opus-v060/discovery-fixture.log)、[权限](../evidence/history/opus-v060/final-package-state.log)、[服务](../evidence/history/opus-v060/final-services.log) |
| Android 构建与包检查 | ARM64 release 和最终主/测试 APK 构建通过；lint 0 errors / 2 个既有 warnings。修正 UDP/Opus 标签的资源化。版本 0.6.0 / code 11，v2 调试签名、16 KiB zipalign 通过；ELF LOAD 对齐 0x4000，仅依赖 libc/libm/libdl | [原生构建](../evidence/history/opus-v060/android-build.log)、[最终 APK 构建](../evidence/history/opus-v060/android-final-build.log)、[lint](../evidence/history/opus-v060/lint.log)、[签名](../evidence/history/opus-v060/signature.log)、[ELF](../evidence/history/opus-v060/jni-elf.log) |
| 内容与安装身份 | APK 的 JNI 等于 AGP strip 产物，Rust 输出等于 jniLibs 输入；五份 Opus 许可证/说明逐字节匹配源码。安装后的 base.apk 与候选哈希一致。Root 0.4.0 的 APK 11 个和模块 ZIP 9 个文件均匹配源码 | [JNI/许可证](../evidence/history/opus-v060/native-package.json)、[安装身份](../evidence/history/opus-v060/installed-artifact.json)、[Root 内容](../evidence/history/opus-v060/root-packages.json) |
| Windows 编译与静态检查 | 工作区全部 targets Clippy `-D warnings`、fmt、release 和测试 `--no-run -j 1` 通过，8 个测试 EXE 已归档。原生音频来宾脚本新增可选 `-Modes opus`，PowerShell 解析通过；未执行 Windows 产品或测试 EXE | [Clippy](../evidence/history/opus-v060/clippy.log)、[release](../evidence/history/opus-v060/windows-build.log)、[测试编译](../evidence/history/opus-v060/windows-test-build.log)、[脚本解析](../evidence/history/opus-v060/powershell-parse.json) |

早期失败记录仍保留：依赖镜像返回 HTTP 429 导致首次构建失败，后续锁定依赖的离线构建通过；第一轮共享回归仍把新增合法模式 3 当作非法值，断言失败后将非法值改为 4，并保留单独的 Opus 模式识别回归，最终 60 项通过。见 [首次构建](../evidence/history/opus-v060/first-core-build.log)、[早期回归](../evidence/history/opus-v060/rust-test-run.log)。界面检查首次遇到模拟器 System UI ANR；点击 Wait 后应用界面可操作，记录保留在 [ui-initial.json](../evidence/history/opus-v060/ui-initial.json)，未把该环境故障归为产品通过项。

Android APK SHA-256：`A93F2BC868BB7CCA8AF15F9AB4511616CC27619EB90C238EF39AE786FA9D117A`。Windows EXE SHA-256：`A2D0F906CA97FA21A2AB42DF945A3ADE33D4105BB85A2F65797D29E20177E067`。下载 [双端候选](../evidence/history/opus-v060/OddlyMic-0.6.0-candidate.zip)、[Windows 来宾测试包](../evidence/history/opus-v060/OddlyMic-0.6.0-vmware-tests.zip)；用法见 [CANDIDATE.md](../evidence/history/opus-v060/CANDIDATE.md)。源码、证据和产物哈希见 [Build-Opus-0.6.0-20261207.json](../evidence/history/vm-results/Build-Opus-0.6.0-20261207.json)。

此前 45 个交付文件/候选的哈希继续匹配 [基线](../evidence/history/opus-v060/preserved-deliveries.json)。本轮只读模拟器已退出，见 [关闭确认](../evidence/history/opus-v060/shutdown-confirmed.json)。Windows 运行、驱动 0.3.3.0 加载与实际录音仍待指定 VMware；未启动来宾、安装驱动、操作实体手机或调用 su。Opus 的实际音质、端到端延迟、弱网、CPU/耗电、长时间与多应用测试仍开放，原生断续和 Root 真机边界也未关闭。

## 驱动 0.3.3.0 捕获历史代次与恢复边界候选

继续检查上一候选的停止/暂停恢复：PCM 输入队列重置没有使私有采样历史失效，未发布的旧完整包或跨重置半包仍可能交给系统。新增捕获游标，在采样前后和包复制前后核对 PCM 源代次；发现变更便跳过旧历史与跨边界包。STOP 同时重置游标和流位置，PAUSE/RUN 保留序号。已交付系统的包保持稳定，最后一次代次核对之后的重置在下次调用处理，不能撤回系统已有音频。详见 [NATIVE-AUDIO-STABILITY.md](NATIVE-AUDIO-STABILITY.md)。

| 检查 | 本轮结果与范围 | 证据 |
| --- | --- | --- |
| 旧行为复现 | 使用保存的 0.3.2.0 helper 编译复现分支；一/两包通知分别经过 1/2/5 次源重置后仍返回旧包，六种组合断言失败，退出 134 | [epoch-baseline.log](../evidence/history/driver-v033/epoch-baseline.log)、[基线源码](../evidence/history/driver-v033/baseline/drivers/windows/Shared/capture_buffer.h) |
| 新代次回归 | 四组通过：未发布旧包、跨重置半包、读源/复制期间重置、相同内存的 STOP 重用；包含 5 万次重置/采样交错，验证包号递增和每个样本属于当前代次 | [capture_epoch.log](../evidence/history/driver-v033/capture_epoch.log)、[用例](../drivers/windows/tests/capture_epoch_test.cpp) |
| 原有回归 | 四组包稳定性与 20 万次交错，以及时钟/包选择和 10 万次环形缓冲随机操作通过，ABI status/request 仍为 72/8 字节 | [capture_buffer.log](../evidence/history/driver-v033/capture_buffer.log)、[pcm_ring.log](../evidence/history/driver-v033/pcm_ring.log) |
| 环境与关闭 | 共享 C++ 以 NDK 交叉编译，在独立 Android API 36 x86_64 只读模拟器运行；无 Windows 驱动、真实 KS/IOCTL 调用、APK、Root 或麦克风操作。测试后模拟器进程和 ADB 列表确认退出 | [portable-results.json](../evidence/history/driver-v033/portable-results.json)、[关闭确认](../evidence/history/driver-v033/shutdown-confirmed.json) |
| Windows 构建与签名 | 驱动、安装工具及三个算法 EXE `/W4 /WX` 通过；设备契约 EXE 只编译。Inf2Cat 无错误/警告，SYS/CAT/安装工具开发签名完成，CAT CMS 密码学签名检查通过；宿主未安装信任 | [构建](../evidence/history/driver-v033/driver-build.log)、[算法构建](../evidence/history/driver-v033/windows-test-build.log)、[签名](../evidence/history/driver-v033/sign.log)、[CAT](../evidence/history/driver-v033/catalog-signature.log) |

候选 SYS SHA-256：`83781BE4724811EC4CA3971DBF5A6465B56BC29EFD8D14C5475B84EF2E25A1F7`。候选包：[OddlyMic-driver-0.3.3.0-candidate.zip](../evidence/history/driver-v033/OddlyMic-driver-0.3.3.0-candidate.zip)，验收说明见 [CANDIDATE.md](../evidence/history/driver-v033/package/CANDIDATE.md)。源码、构建产物、旧交付核对与日志清单见 [Build-Driver-0.3.3.0-Capture-Epoch-20261207.json](../evidence/history/vm-results/Build-Driver-0.3.3.0-Capture-Epoch-20261207.json)。Android 0.5.6、Windows 客户端 0.5.2、Root 0.4.0 和通用交付未变，0.3.2.0 候选完整保留。

Windows 实际驱动加载、KS 暂停恢复、真实源 IOCTL 并发、状态锁开销、实际停止音频行为与合成录音仍待指定 VMware 验收。`vmrun list` 为零台运行中虚拟机；本轮未启动来宾、安装驱动或在 Windows 宿主运行产品/测试 EXE。可移植回归不代替这些验收，也未关闭旧波形断续、长期高负载和电源生命周期问题，持续目标保持 active。

## 驱动 0.3.2.0 捕获包稳定性候选

本轮从已有 15 秒 UDP 波形突变和 60 秒 TCP 长停顿记录继续检查。定位到通知模式在返回完整捕获包后，后续定时器/位置更新仍会改写系统正在读取的映射槽。新驱动以私有采样历史接收 PCM，只在 `GetReadPacket` 发布完整包；后续调用再确认和复用映射槽。实现、内存边界和延迟限制见 [NATIVE-AUDIO-STABILITY.md](NATIVE-AUDIO-STABILITY.md)。**已复现的代码交错不证明它是旧波形突变的原因，更不代表原生断续已解决。**

| 检查 | 本轮结果与范围 | 证据 |
| --- | --- | --- |
| 旧行为复现 | 保留 0.3.1.0 直接写映射环的可移植复现分支；一/两包通知均在返回包后推进 1 ms 时改变已交出的样本，进程断言失败，退出 134。这不是加载旧 Windows 驱动的运行记录 | [capture-baseline.log](../evidence/history/driver-v032/capture-baseline.log)、[回归源码](../drivers/windows/tests/capture_buffer_test.cpp) |
| 新生产 helper | 四组回归通过：一/两包通知保持已返回包稳定，非整包查询、逐样本一致、长停顿有界工作、重建、包号回绕及 20 万次确定性交错。生产驱动和测试共用 capture_buffer.h | [capture-fixed.log](../evidence/history/driver-v032/capture-fixed.log)、[共享源码](../drivers/windows/Shared/capture_buffer.h) |
| 原有算法回归 | 时钟/完整包选择和 10 万次环形缓冲随机操作通过，ABI 仍为 status 72 字节 / request 8 字节 | [pcm-ring.log](../evidence/history/driver-v032/pcm-ring.log) |
| 运行环境与关闭 | 可移植 C++ 交叉编译为 Android x86_64，在独立 API 36 只读模拟器运行；未操作 APK、Root 或麦克风。测试结束后模拟器进程和 ADB 列表确认退出 | [portable-results.json](../evidence/history/driver-v032/portable-results.json)、[关闭确认](../evidence/history/driver-v032/shutdown-confirmed.json) |
| Windows 构建 | 驱动与安装工具 `/W4 /WX` 构建通过；两个算法 EXE、设备契约 EXE 只编译。Inf2Cat 无错误/警告 | [driver-build.log](../evidence/history/driver-v032/driver-build.log)、[算法构建](../evidence/history/driver-v032/windows-test-build.log)、[契约构建](../evidence/history/driver-v032/contract-test-build.log) |
| 开发签名 | SYS、CAT、安装工具完成原有开发证书签名，CAT 的 CMS 密码学签名验证通过；不是微软生产签名，宿主未安装信任。签名检查未用 UnknownError 冒充信任链通过 | [签名日志](../evidence/history/driver-v032/sign.log)、[身份检查](../evidence/history/driver-v032/signature-inspection.json)、[CAT 签名](../evidence/history/driver-v032/catalog-signature.log) |

候选 SYS SHA-256：`27C4581012F7A2DB90484EAFD3CE35471A6BC00FBFBDD1C807705CCB55A841DF`。候选包：[OddlyMic-driver-0.3.2.0-candidate.zip](../evidence/history/driver-v032/OddlyMic-driver-0.3.2.0-candidate.zip)，含相同的 Windows 0.5.2 EXE、只在来宾运行的算法/设备检查和实际录音验收脚本，见 [CANDIDATE.md](../evidence/history/driver-v032/package/CANDIDATE.md)。Android 0.5.6、Root 0.4.0、客户端 0.5.2 未变；旧 0.3.1.0 候选和通用交付继续保留。源码快照、产物、官方接口资料及旧包哈希见 [Build-Driver-0.3.2.0-Capture-Publication-20261207.json](../evidence/history/vm-results/Build-Driver-0.3.2.0-Capture-Publication-20261207.json)。

`vmrun list` 仍返回零台运行中虚拟机，见 [vmware-state.log](../evidence/history/driver-v032/vmware-state.log)。本轮没有启动/重启来宾、安装驱动或执行 Windows 宿主测试。Windows 实际加载、内存分配失败注入、真实一/两包采集、native/TCP/UDP 合成录音、暂停恢复、长时间/高负载和 Driver Verifier 仍待指定 VMware 验收，持续目标保持 active。

## Android 0.5.6 / Windows 0.5.2 连接取消与期限候选

本轮修复阻塞网络读写对停止和重连的影响。旧逻辑给每次 socket 读写各两秒超时，持续短读会反复获得新的等待时间；已开始等待握手时，停止仍等待原 socket 超时。现由共享 Rust `tcp.rs` 在完整握手/完整音频记录范围使用单调时钟期限，停止时通过已注册的 socket clone 执行 shutdown，唤醒阻塞读写。注册与取消共用锁，离开操作范围后移除注册，互不影响其他发送器。UDP 的 Noise 和 ready 交换共用握手期限，后续控制连接保持原非阻塞处理。加密格式、密钥和重连后新 Noise 会话规则未改动。

| 检查 | 结果与边界 | 证据 |
| --- | --- | --- |
| 旧实现复现 | 同一新增回归在修改前的 Android x86_64 测试二进制上失败，停止 TCP 握手耗时 2.0289 秒；测试预期小于 750 ms | [baseline-failure.log](../evidence/history/transport-v056/baseline-failure.log)、[旧测试二进制](../evidence/history/transport-v056/cancellation-before) |
| 最终 Rust 回归 | 35 项通过：core 29、JNI 模块 2、TCP/UDP 重连各 1、取消/慢速握手集成 2。在本轮只读 Android 模拟器运行；包括背压写取消、阻塞读取消、有效分片、过期期限、重新注册、认证/发现/缓冲旧回归 | [日志与二进制](../evidence/history/transport-v056/rust-tests-final/) |
| 停止与慢速数据 | 最终 TCP/UDP 集成中，停止握手约 0.65/0.86 ms；每 75 ms 一个字节的不完整握手在约 2.035/2.017 秒被终止并进入重试。这里是该模拟器样本，不能推广为 Windows、真机或所有负载的响应保证 | [cancellation 日志](../evidence/history/transport-v056/rust-tests-final/cancellation-e332bbee65eadc1a.log) |
| 最终 ARM64 APK | 31 项 instrumentation 全部通过，结果码 -1；原有 28 项加真实 JNI 的 TCP/UDP 等待中停止、多发送句柄隔离、缓慢握手期限。ARM64 库在 x86_64 模拟器兼容层执行，没有实际 ARM64 设备运行 | [instrumentation.log](../evidence/history/android-v056/instrumentation.log)、[JNI 回归代码](../android/app/src/androidTest/java/dev/oddlymic/TransportChecks.java) |
| Android 构建与检查 | ARM64 release、主包/测试包和 lint 通过，0 errors、3 个原有 warnings；Android Rust 全 targets Clippy `-D warnings` 通过 | [构建](../evidence/history/android-v056/build.log)、[lint](../evidence/history/android-v056/lint.log)、[Clippy](../evidence/history/transport-v056/android-clippy.log) |
| 包身份与权限 | Android 0.5.6 / code 10，v2 调试签名与 16 KiB zipalign 通过；安装后的 base.apk 哈希等于候选，JNI 包内容等于 AGP strip 产物；内置 Root 0.4.0 与源码相符。RECORD_AUDIO 未授予、无 MicService | [安装包身份](../evidence/history/android-v056/installed-artifact.json)、[JNI 内容](../evidence/history/android-v056/native-package.json)、[Root 内容](../evidence/history/android-v056/root-packages.json)、[权限状态](../evidence/history/android-v056/final-package-state.log) |
| Windows 编译与静态检查 | `cargo fmt --all -- --check`、全工作区全部 targets Clippy `-j 1 -- -D warnings`、测试 `--no-run -j 1`、0.5.2 release 均通过；6 个测试 EXE 连同逐文件 SHA-256 清单及来宾脚本归档。这里只编译，没有运行测试 EXE | [Clippy](../evidence/history/windows-v052/clippy.log)、[测试编译](../evidence/history/windows-v052/test-build.log)、[release](../evidence/history/windows-v052/release-build.log)、[来宾测试包说明](../evidence/history/windows-v052/tests/README.md) |

Windows 接收端已采用同一机制，并增加认证后只收到半个音频长度字段时的停止回归。**此项 Windows 专用运行回归仍待在指定 VMware 执行**，不能用 Android 共享模块测试替代。2026-12-07 `vmrun list` 返回零台运行中虚拟机，见 [vmware-running-state.log](../evidence/history/transport-v056/vmware-running-state.log)。本轮未启动/重启来宾、未安装驱动、未执行 Windows 宿主运行测试。

Android 候选：[OddlyMic-0.5.6-android-arm64-debug.apk](../evidence/history/android-v056/OddlyMic-0.5.6-android-arm64-debug.apk)，SHA-256 `CC68A86321C4459F282FA10F0BB5AD414F5214B9C120F0EA2541005A1A58DBA9`。Root 仍为 0.4.0，无权限或模块内容变更。此前候选和通用 0.5.0 交付保留。

Windows 候选：[OddlyMic-0.5.2.exe](../evidence/history/windows-v052/OddlyMic-0.5.2.exe)，SHA-256 `216EAD8321FD8053EB3A015B6A20055072C0B47CEA16B3C8EA738EB898B92F76`。来宾测试包：[OddlyMic-0.5.2-vmware-tests.zip](../evidence/history/windows-v052/OddlyMic-0.5.2-vmware-tests.zip)，只用于指定 VMware 的后续验收，不包含驱动安装操作。

本轮发现服务测试替身正常结束，240 秒内没有音频端口连接；本轮模拟器已关闭，进程与 ADB 列表确认退出。见 [发现服务日志](../evidence/history/android-v056/discovery-fixture.log)、[关闭确认](../evidence/history/transport-v056/shutdown-confirmed.json)。此前 21 个 dist 文件及 Android 0.5.1–0.5.5 候选包已重新核对哈希，见 [保留交付核对](../evidence/history/transport-v056/preserved-deliveries.json)。最终源码、产物与证据清单见 [Build-Android-0.5.6-Windows-0.5.2-Transport-20261207.json](../evidence/history/vm-results/Build-Android-0.5.6-Windows-0.5.2-Transport-20261207.json)。

尚未返回 socket 的初始 connect 仍受原有两秒连接超时约束；这次取消不能中断该 OS 调用。固定期限不是任意调度压力下的实时承诺。此次改进也未解决原生驱动断续、真实 Wi-Fi 音频稳定性、锁屏、Root、设备/电源生命周期和正式发行的未验收项，持续目标保持 active。

## 0.5.5 Android 连接诊断候选

Android **0.5.5 / versionCode 9**，内置 Root **0.4.0** 不变。新增约 2 秒的只读认证发现检查，区分已观察到的 TCP/UDP 和手动端口不匹配；无回应保留原因不确定性。复用原有发现报文，不打开音频或 TCP 控制连接，不申请录音权限、不保存设置。结果去重并限制为 16 项；修改设置立即使结果失效，界面重建保留未保存草稿与当前请求。见 [DISCOVERY.md](DISCOVERY.md)。

| 检查 | 结果与范围 | 证据 |
| --- | --- | --- |
| Rust 运行回归 | 27 项通过：core 23 项单元、TCP/UDP 各 1 项集成、JNI 模块 2 项。交叉编译为 x86_64 Android，在独立只读模拟器执行，未在 Windows 宿主运行测试 | [日志目录](../evidence/history/android-v055/rust-tests/)、[复现脚本](../scripts/test-rust-android.ps1) |
| 认证发现 | 实际 UDP 套接字验证错误密钥、旧挑战、篡改、反射、非法模式/保留字段、零端口、超长包、错误源 IP/端口拒绝；重试去重、16 项上限、取消、模式不符报告通过。原有发送器仍只选择同模式回复 | [core 日志](../evidence/history/android-v055/rust-tests/oddlymic_core-3d86b81f6a145394.log) |
| 最终 APK instrumentation | 28 项通过，结果码 -1：原有 18 项采集故障模拟/Root 状态回归，加 10 项诊断解析、错误保密、并发、JNI 往返与界面状态检查 | [instrumentation.log](../evidence/history/android-v055/instrumentation.log) |
| 实际 JNI 与界面重建 | ARM64 APK 在 x86_64 模拟器兼容层执行。使用固定合成密钥向模拟器自身 IPv4 地址查询生产 DiscoveryServer，读取 UDP/48763；不同密钥被拒绝。实际 Activity 重建保留未保存密钥/地址/模式和原结果，没有重复发起请求；编辑设置标为过期，权限/录音意图/已保存设置不变 | [测试代码](../android/app/src/androidTest/java/dev/oddlymic/DiagnosticChecks.java)、[运行日志](../evidence/history/android-v055/instrumentation.log) |
| 实际界面查看 | Android CLI 布局和截图检查：导入合成 TCP/49000 配对码，针对 UDP/48763 测试服务显示两项不匹配及音频未验证说明；更改模式后提示重新检查，横屏重建保留草稿与旧检查时间，冷进程返回未检查/未保存输入。最终麦克风权限为未授予，无 MicService | [截图](../evidence/history/android-v055/ui-diagnostic-result.png)、[界面记录](../evidence/history/android-v055/UI-REVIEW.md)、[权限](../evidence/history/android-v055/final-package-state.log)、[服务](../evidence/history/android-v055/final-services.log) |
| 不占用音频会话 | 240 秒生产发现服务测试替身监测广告中的 TCP 音频/控制端口，期间没有任何连接，正常退出；核心测试也检查未触碰音频监听端口 | [discovery-fixture.log](../evidence/history/android-v055/discovery-fixture.log) |
| 构建与静态检查 | ARM64 Rust release、主包/测试包、Android lint 通过，0 errors / 3 个原有 warnings；Windows 工作区全部 targets 和 Android Rust 全 targets 的 Clippy `-D warnings` 通过。Windows 仅编译/静态检查 | [构建](../evidence/history/android-v055/build.log)、[lint](../evidence/history/android-v055/lint.log)、[Windows Clippy](../evidence/history/android-v055/windows-clippy.log)、[Android Clippy](../evidence/history/android-v055/android-clippy.log) |
| 包身份与模块内容 | v2 调试签名、16 KiB zipalign、版本 0.5.5/9 通过；APK 中 JNI 等于 AGP strip 后产物，Rust 输出等于 jniLibs 输入。APK 11 个 Root assets 与原 0.4.0 ZIP 的 9 个文件继续匹配源码 | [签名](../evidence/history/android-v055/signature.log)、[对齐](../evidence/history/android-v055/alignment.log)、[JNI 链](../evidence/history/android-v055/native-package.json)、[Root 内容](../evidence/history/android-v055/root-packages.json) |

验证中出现过两次未通过的尝试，均保留：并行 Windows Clippy 遇到宿主内存不足，同期 ADB 测试通道中断，没有最终 instrumentation 结果码；关闭本轮模拟器后，以 `-j 1` 串行 Clippy 通过，再重新启动只读模拟器。第二次 instrumentation 启动早于测试服务上传完成，实际 JNI 检查因无服务回应而失败；确认服务 READY 后重跑完整 28 项通过。见 [内存不足编译日志](../evidence/history/android-v055/windows-clippy-oom.log)、[中断日志](../evidence/history/android-v055/instrumentation-interrupted.log)、[测试服务未就绪日志](../evidence/history/android-v055/instrumentation-fixture-not-ready.log)。没有通过修改产品断言或授予权限使检查通过。

候选 APK：[OddlyMic-0.5.5-android-arm64-debug.apk](../evidence/history/android-v055/OddlyMic-0.5.5-android-arm64-debug.apk)，SHA-256 `2A533944BF2876F33CC812E0A4D0E532EE23F993BC61B98026222D28890E212B`。从模拟器拉取安装后的 base.apk 与候选哈希一致，见 [installed-artifact.json](../evidence/history/android-v055/installed-artifact.json)。通用交付保持 0.5.0，先前候选和 Root ZIP 保留。源码与证据清单见 [Build-Android-0.5.5-Connection-Diagnostics-20261206.json](../evidence/history/vm-results/Build-Android-0.5.5-Connection-Diagnostics-20261206.json)。本轮创建的模拟器在测试进程退出后关闭，见 [shutdown.log](../evidence/history/android-v055/shutdown.log)。

这些结果不代替真实 ARM64 手机、跨设备广播、AP/访客隔离、VPN/防火墙环境、Windows 接收端忙于现有音频时的实测，也不证明音频端口、音频握手、实际采集或驱动输出稳定。没有执行 su、实体设备操作、Windows 运行测试或云 CI；Windows 新驱动和原生音频断续仍保持待验收。

## 0.5.4 Android / Root 0.4.0 原子升级与启动恢复候选

Android **0.5.4 / versionCode 8**、Root **0.4.0 / versionCode 4**。APK 升级由两次目录移动改为 `renameat2(RENAME_EXCHANGE)`，首次安装使用不覆盖移动；不支持原子操作时无复制回退。完整暂存并探测支持后才停止旧守护。新模块启动入口在操作锁内处理未提交回滚或已提交清理，禁用请求写入事务，已处理事务先移出恢复入口再删除。兼容旧格式事务；详见 [ROOT-INSTALLATION.md](ROOT-INSTALLATION.md)。

| 检查 | 本轮结果 | 证据 |
| --- | --- | --- |
| 原生目录辅助程序 | Android API 36 / x86_64，11 项通过；包含 100 次真实交换及路径存在观察、首次安装不覆盖、无效操作拒绝 | [helper.log](../evidence/history/root-v04/helper.log) |
| 生产安装/失败恢复 | Android shell、官方 Magisk v31.1 BusyBox ash standalone 各 17 项通过；原有失败与旧格式恢复回归，新增不支持交换时旧进程/文件不变 | [Android](../evidence/history/root-v04/install-android.log)、[BusyBox](../evidence/history/root-v04/install-busybox.log) |
| 实际安装子进程中断后恢复 | 两种 shell 各 11 项通过；在交换前/后、提交后和回滚中 KILL 本测试的安装子进程，再调用生产 `om_module_boot`，保留实际生成的事务 | [Android](../evidence/history/root-v04/boot-android.log)、[BusyBox](../evidence/history/root-v04/boot-busybox.log) |
| Android 回归 | 最终候选主包+测试包，18 项通过：9 项采集故障模拟、9 项状态解析/协调；结果码 -1 | [instrumentation.log](../evidence/history/android-v054/instrumentation.log) |
| 构建与 lint | assembleDebug / assembleDebugAndroidTest / lintDebug 通过，0 errors、3 warnings | [build.log](../evidence/history/android-v054/build.log)、[lint.log](../evidence/history/android-v054/lint.log) |
| 原生构建与 ELF | NDK clang 19.0.1，API 26，`-Wall -Wextra -Werror`，ARM64 交付与 x86_64 测试辅助程序均构建通过；ELF LOAD 16 KiB 对齐、不可执行栈 | [ARM64 ELF](../evidence/history/root-v04/helper-arm64-elf.log)、[x86_64 ELF](../evidence/history/root-v04/helper-x64-elf.log) |
| 包身份 | v2 调试签名、16 KiB zipalign、APK 11 个模块 assets / ZIP 9 个文件逐项与源码一致，拉取已安装 base.apk 哈希一致 | [包清单](../evidence/history/android-v054/root-packages.json)、[安装身份](../evidence/history/android-v054/installed-artifact.json) |

中断恢复用例还验证了外部禁用/移除标记、原来禁用的模块、首次安装撤回、启动与安装锁冲突、清理残留不重放、未知事务格式保留。日志中的 `Killed` 是对本测试安装子进程的预期故障注入。守护替身只写 PID 并 sleep；没有 su、真实 Root 模块安装、应用录音或设备重启。chown 被测试替身替换，实际文件移动、native syscall 和进程中断均执行。首轮 9 项恢复结果保存在 `boot-android-initial.log`；最终为上述 11 项。

本轮在自建只读 `emulator-5580 / medium_phone` 执行，未修改实体设备。测试程序已退出，模拟器关闭并从 adb 列表消失，见 `target/root-v04/shutdown-confirmed.json`。麦克风权限未授予，未运行 MicService。Java 状态协议、Rust/JNI、录音核心、Windows 客户端与驱动未改；仅更新 Android Root assets 提取列表、版本和构建检查，故本轮默认 Android 回归为 18 项，不将上一候选的可选 shell 报告集成用例计入重跑。

lint 新增 `UnsafeNativeCodeLocation`：APK assets 中包含独立原生可执行文件。该辅助程序用于 su 授权后的安装进程，普通应用 JNI 不能替代此特权进程；警告未抑制。脚本将文件放入受限的 Root 事务目录后执行。**真实 ARM64 执行、文件所有权与 SELinux 策略仍未验收**，模拟器使用同源码构建的 x86_64 辅助程序，不把它当成 ARM64 运行证据。

候选 APK：`target/android-v054/OddlyMic-0.5.4-android-arm64-debug.apk`，SHA-256 `51EDFD4AADF8A632CD4113111A7BF9228D68E74347D8C381A582D38FA2925F73`。候选 ZIP：`dist/OddlyMic-root-module-0.4.0.zip`，SHA-256 `62409662C3906C79FB375DAFD0A2153F94543EBB092EEB6283FC9772804E2B2F`。旧候选与通用交付哈希保留，汇总清单见 [Build-Android-0.5.4-Root-0.4.0-20261206.json](../evidence/history/vm-results/Build-Android-0.5.4-Root-0.4.0-20261206.json)。

**仍待验证**：三种 Root 管理器实际授权/安装/服务入口、ARM64/SELinux 兼容、整机重启/首次解锁/锁屏、外部管理器任意并发修改、长时间音频。子进程 KILL 不等于物理断电；当前没有对所有事务文件和目录显式 fsync，不声称断电持久化已保证。旧版已产生的目录空档仍需显式安装/禁用恢复。Windows 0.3.1.0 的加载身份与录音验收仍待 VMware 继续，整体目标保持 active。

## 0.5.3 Android Root 状态检查候选

完成上一轮中断的状态检查改动，Android **0.5.3 / versionCode 7**，Root 模块仍为 **0.3.0**。新增“检查守护状态”按钮，区分未安装、禁用、移除待处理、安装事务待处理、守护运行/未运行和操作忙；安装/禁用后也返回一次观察。结果标注时间，界面重建保留当前进程内的请求和结果，新进程恢复为未检查。实现与读写边界见 [ROOT-STATUS.md](ROOT-STATUS.md)。

- 在本轮临时只读 `emulator-5580`（`medium_phone`，Android API 36）上，生产 `status.sh` 在 Android shell 和官方 Magisk v31.1 BusyBox ash standalone 下各 **17 项通过**。包括未安装时不建目录、实际临时进程匹配、禁用/移除/事务只读、文件内容/权限/所有者/mtime 保持、无关 PID、版本净化、独占操作锁返回 busy、检查后写锁可重新获取、首次安装竞争。见 [Android 日志](../evidence/history/root-status-v053/status-android.log)、[BusyBox 日志](../evidence/history/root-status-v053/status-busybox.log)。仅测试临时目录和 sleep 进程，无实际模块安装或恢复。
- 最终候选主 APK 和测试 APK 安装在同一模拟器，**19 项 Android 回归通过**：原有 9 项采集生命周期故障模拟、9 项状态解析/请求协调回归，以及两种 shell 的 14 份真实报告与 Java 解析器的一致性检查。见 [instrumentation.log](../evidence/history/android-v053/instrumentation.log)，最终 `INSTRUMENTATION_CODE: -1`。首次命令省略 `-r`，虽报告 19 项通过，但输出未包含原始结果码，宿主包装检查报失败；保留 `instrumentation-pretty.log`，改用原始输出模式后复测确认。未打开麦克风或调用 Root。
- 真实界面流程确认：进入界面不请求 su；点击检查后无 su 提示明确、三个 Root 按钮恢复可用；同一进程旋转屏幕后保留原结果；强制结束并重新打开后为“尚未检查”、麦克风停止且不新增 Root 请求暂存目录。界面测试仅尝试只读 su 请求，模拟器无 su，未执行特权脚本。见 [界面记录](../evidence/history/android-v053/ui-verification.md) 与 [截图](../evidence/history/android-v053/root-status-ui.png)。模拟器启动时出现 System UI ANR，选择等待后恢复；冷启动首次布局采样早于 Activity 出现，保留早期采样并以 `ui-cold-ready.json` 记录完成状态。
- `assembleDebug`、`assembleDebugAndroidTest`、`lintDebug` 通过，lint **0 errors、2 个原有 warnings**。APK v2 签名、16 KiB zipalign 及 APK 10 个模块 assets / Root ZIP 7 个文件与源码逐项一致性通过；安装后拉取的 `base.apk` 与候选哈希一致。证据位于 `target/android-v053/`。本次只改 Java、资源和状态查询入口，Rust/JNI、采集核心、Windows 和驱动未改动。

候选 APK：`target/android-v053/OddlyMic-0.5.3-android-arm64-debug.apk`，SHA-256 `97F19B88905D1DB8124D6E296AFF0F11813CC24E4E7A6210DB1784B537468E46`。Root ZIP 和通用交付哈希保持原记录。测试脚本进程已退出；本轮创建的模拟器关闭结果见 `target/root-status-v053/shutdown.log`。原先运行的模拟器和实体设备未修改。汇总清单见 [Build-Android-0.5.3-Root-Status-20261206.json](../evidence/history/vm-results/Build-Android-0.5.3-Root-Status-20261206.json)。

这些结果**不证明**真实 su 授权等待/拒绝/超时、特权状态读取、实际安装/禁用后的报告、Root 管理器并发、开机/锁屏/长期音频通过。按钮忙状态由请求协调回归和界面代码覆盖，未在真实 su 长时间等待期间观察。Windows 新驱动身份与音频验收仍待 VMware 恢复后继续。

## 0.5.2 Android / Root 0.3.0 安装恢复候选

Android 0.5.2 / versionCode 6 内置 Root 0.3.0 / versionCode 3。APK 内安装改为完整暂存、停止旧守护、切换目录、确认新进程后提交；复制失败保留旧版，切换/启动失败恢复旧目录和启用状态。安装与禁用共享文件锁，应用内 Root 请求互斥；超时结果标为未知，重试先处理未完成事务。守护启动与单实例也增加文件锁。实现及边界见 [ROOT-INSTALLATION.md](ROOT-INSTALLATION.md)。

- `scripts/test-root-install.sh` 在 Android API 36 shell 和官方 Magisk v31.1 BusyBox ash standalone 下各 **16 项通过**，覆盖首次/重复安装、复制/语法/所有权故障、切换/启动失败、旧文件 SHA-256 完整性、禁用状态、并发拒绝、中断检查点恢复和已提交事务清理。见 [Android 日志](../evidence/history/root-v03/install-android.log)、[BusyBox 日志](../evidence/history/root-v03/install-busybox.log)。测试实际调用生产事务/启动/停止函数，文件操作在专用临时目录，守护替身仅写 PID 并 sleep；所有权函数替换为可控检查，复制/移动注入指定失败。未调用 su 或录音 API。
- 修改后的进程控制在两种 shell 下各 **30 项回归通过**，见 [Android](../evidence/history/root-v03/control-android.log)、[BusyBox](../evidence/history/root-v03/control-busybox.log)。时序 helper 未改动，保留上一候选的 31 项结果，不计作新增运行。
- 首次尝试暴露 Android mksh 额外文件描述符未传给 flock，原始失败保存在 `target/root-v03/install-android-attempt1.log`；修复为显式描述符重定向后回归通过。较早的 15 项安装结果也保留，最终验收对应上述 16 项。
- 所有生产 shell 脚本在两种解释器语法检查通过。测试期间没有 Root 模块、真实应用或麦克风操作；既有模拟器消失后使用自行启动的只读 `emulator-5580`，测试进程确认退出后已关闭。记录见 `target/root-v03/emulator.json`、`shell-syntax.log`、`device-hashes.log` 和 `device-processes.log`。
- `assembleDebug` / `lintDebug` 通过，0 errors、2 个原有 warnings；APK v2 调试签名及 16 KiB zipalign 通过。APK 9 个模块 assets 与 ZIP 7 个文件逐项匹配源码。证据位于 `target/android-v052/`。

候选 APK：`target/android-v052/OddlyMic-0.5.2-android-arm64-debug.apk`，SHA-256 `DF76882FF6FC1C8A8EC098F3C2319853DE9EC3005A3CE7E6EDD1780E7514E238`。候选 ZIP：`dist/OddlyMic-root-module-0.3.0.zip`，SHA-256 `6F04C84D51490D13156E730C99ED9A2ED736739912CB9DDF2960F74445F8466F`。汇总清单见 [Build-Android-0.5.2-Root-0.3.0-20261206.json](../evidence/history/vm-results/Build-Android-0.5.2-Root-0.3.0-20261206.json)。旧候选和通用交付保留，新 APK 没有安装到实体手机。

这些结果验证临时目录中的事务和进程流程，**不证明实际 root 所有权、SELinux 标签、管理器识别、ROM 常驻或开机恢复通过**。中断测试重建实际事务检查点，不是物理断电；未实现跨重启自动恢复安装事务，需要下次应用内 Root 操作。Java 请求互斥/超时提示完成构建检查，su 授权流程仍待真机验证。Windows 代码与待验收状态本轮未改变，继续按用户选择优先代码开发。

## 0.5.1 Android / Root 0.2.0 候选（历史）

本轮按用户“先继续代码开发”推进，未再次操作 VMware 重启或安装驱动。Android 0.5.1 / versionCode 5 内置 Root 0.2.0 / versionCode 2，改用运行时钟判断心跳变化，并在 APK 内更新模块前核对、终止旧守护。安装输入先检查完整性；旧守护拒绝退出则停止替换。详细行为与仍待完善的复制失败恢复见 [ROOT-WATCHDOG.md](ROOT-WATCHDOG.md)。

| 检查 | 环境与结果 | 证据 |
| --- | --- | --- |
| 生产时序逻辑 | Android API 36 shell，31 项通过 | [timing-test.log](../evidence/history/root-v02-timing-test.log) |
| 生产进程识别/停止 | Android API 36 shell，30 项通过 | [control-test.log](../evidence/history/root-v02-control-test.log) |
| BusyBox 时序与进程 | 官方 Magisk v31.1 的 x86_64 BusyBox，standalone 模式，分别 31 / 30 项通过 | [时序](../evidence/history/root-v02-timing-busybox-test.log)、[进程](../evidence/history/root-v02-control-busybox-test.log) |
| shell 语法 | Android shell 与 BusyBox ash 均通过 | [syntax.log](../evidence/history/root-v02-shell-syntax-final.log) |
| APK 构建与 lint | assembleDebug / lintDebug 通过，0 errors、2 个原有 warnings | [构建日志](../evidence/history/android-v051-build-final.log) |
| APK 签名与对齐 | v2 调试签名、zipalign -c -P 16 4 均通过 | [签名](../evidence/history/android-v051/signature.log)、[对齐](../evidence/history/android-v051/alignment.log) |
| 候选包一致性 | APK 8 个 assets、ZIP 7 个文件逐项与源码 SHA-256 相同 | [root-packages.json](../evidence/history/android-v051/root-packages.json) |

时序测试使用生产 helper 的可控输入，覆盖日期跳变对应的心跳、冻结/无效心跳、冷却、重新激活和异常时钟。30 项进程测试包含 12 项命令参数解析与 18 项真实临时进程/缺失状态检查，覆盖无关进程保留、正常停止和拒绝 TERM。**这些不是 61 项完整 Root 生命周期测试。** 没有安装 Magisk APK 或 Root 模块，没有 su、录音、修改设备时钟或启动应用；BusyBox 仅从官方包提取并在普通 shell 下执行，来源/哈希保留在 `target/root-v02-tools/provenance.json`。

时序初测使用的临时 `emulator-5580` 已关闭。后续使用已运行的 `emulator-5554`，仅向专用 `/data/local/tmp/oddlymic-root-control-20261206` 写入测试材料，未关停该既有模拟器；测试创建的进程已退出。最终设备文件哈希见 [device-final.log](../evidence/history/root-v02-device-final.log)。

候选 APK：`target/android-v051/OddlyMic-0.5.1-android-arm64-debug.apk`，SHA-256 `BD97ABC967C4427845FA9FA91F258C29B4BD6A0AF4901159CBF2406208757D4B`。候选 ZIP：`dist/OddlyMic-root-module-0.2.0.zip`，SHA-256 `D830CEC98F2C32AD6A7D519AE499A5C2E7DB452D4528F8FEE7DF2028A3D9B48A`。通用 APK / EXE / 驱动 / Root ZIP 均保留旧交付；新版 APK 未安装到实体手机。中间包移入 `target/android-v051/20261206-pre-control`，不代替最终候选。汇总与源码/日志哈希见 [Build-Android-0.5.1-Root-0.2.0-20261206.json](../evidence/history/vm-results/Build-Android-0.5.1-Root-0.2.0-20261206.json)。

实际 su 授权、APK 内首次安装/重复安装、Root 管理器安装、开机首次解锁、锁屏、权限撤回和用户停止与恢复竞争仍待验收。Rust/JNI、AudioRecord 采集逻辑和传输协议本轮未改；先前实体手机 0.5.0 的结果不自动覆盖此候选。

## 2026-12-06 VMware 验收工具完善

`scripts/test-native-audio-guest.ps1` 新增 EXE/SYS 身份核对、安装后的启动时间检查、实际服务路径规范化、逐模式日志/超时、仅结束本次启动进程、WAV 哈希和 running/failed/passed 结果状态。语法检查通过，复制到 `target/vm-lab/test-native-audio-guest-v2.ps1`；因 VMware Tools 未响应且用户选择先继续代码开发，本次没有运行新版工具。SYS 文件哈希不能单独证明内存已加载该镜像，需要完成重启检查后再做接口和音频验收。

## 0.5.1 Windows 稳定性候选（尚未替换通用交付）

实现见 [NATIVE-AUDIO-STABILITY.md](NATIVE-AUDIO-STABILITY.md)。修复整块补音导致的队列余量不足，增加供音间隔诊断、逐秒波形和突变检查。此阶段 Android 沿用 0.5.0；后续 Android 候选单独记录于上节。`dist` 的通用 EXE/驱动 ZIP 保留上一轮交付，候选在 `target/vm-lab/`。

- 未修改 0.5.0 的三次四秒 TCP 基线均通过，但原始驱动欠载为 48 / 288 / 0 样本，见 `results-tcp-baseline-v05/Baseline.log`。
- 固定 15 ms 延迟回归在旧供音逻辑下产生 192 个欠载样本，新逻辑为 0、输出连续且队列不超过 20 ms。旧失败见 [Feeder.log](../evidence/history/vm-lab/results-feeder-before/Feeder.log)。最终候选在 VMware **43 项默认 Rust 测试通过，1 项 VB-CABLE 测试忽略**，见 [RustTests.log](../evidence/history/vm-lab/results-v051-final-rust/RustTests.log)。宿主仅编译；fmt、clippy（警告为错误）、release 构建通过。
- 最终 EXE 为 `client-v051-final/OddlyMic.exe`，SHA-256 `9A7115D3DCCB572E9101A80AAF51781C46A9CE6062743BB235E3150F6A4CA663`。在既有驱动 0.3.0.0 上三种 15 秒检查如下，网络均发送/接收 1500 帧且发送队列无丢帧，见 [NativeAudio.log](../evidence/history/vm-lab/results-v051-final-audio/NativeAudio.log)。

| 路径 | 捕获样本 | 稳态过零/秒 | 最大样本突变 | 驱动欠载/丢弃 | 结果 |
| --- | ---: | --- | ---: | --- | --- |
| 直接 PCM | 733248 | 440–451 | 0.288055 | 528 / 384 | FAIL |
| TCP | 745440 | 439–440 | 0.014130 | 144 / 0 | PASS：13 个稳态秒及停止/重开 |
| UDP | 744480 | 440–440 | 0.464386 | 96 / 0 | FAIL |

TCP 最大供音观察间隔 9.359 ms，UDP 16.136 ms，两者稳定代次的观察欠载/丢弃增量为 0；原始累计计数仍包含边界欠载，不能说全程零欠载。UDP 第 3.61 秒波形有单个突变，相邻拟合相位差约 0.399 周期，原因待进一步确认。独立 WAV 分析分别发现直接 PCM / TCP / UDP 的 5 / 0 / 1 个超过门槛的突变。

同一候选 **60 秒 TCP 失败**：6000 帧中发送/收到 5961 帧，发送队列丢 39 帧；最长供音间隔 185.641 ms，驱动欠载/丢弃 43152 / 15120 样本，播放缓冲欠载 4 次、丢弃 22367 样本。58 个稳态秒发现 67 个超过门槛的突变。见 [60 秒日志](../evidence/history/vm-lab/results-v051-tcp60/NativeAudio.log)。不能据 15 秒通过宣称长期稳定。中间构建 `28201BD1...` 的首轮结果保留在 `results-v051-audio`，不代替最终构建。

新驱动 **0.3.1.0 候选** 修正 GetReadPacket 依据过期定时包号读取 DMA 的问题，改按实际位置选择完整未读包并支持 MoreData。共用算法及 100000 次随机环形缓冲回归在 VMware 通过，见 [clock-v031.log](../evidence/history/vm-lab/clock-v031.log)。`/W4 /WX`、Inf2Cat 零错误/警告和开发签名通过，SYS SHA-256 为 `C28A22F63094938B938C3E0E705061F6BF1C5D4233E25F2BB724F2D8410765CB`。

安装器报告新包安装完成、要求重启；误用了测试目录旧辅助脚本而记录一般失败，原始证据保留在 `results-driver-v031-install/Install.log`。已同步主项目支持 3010 的脚本，发起指定来宾软重启。后续宿主 D: 盘满，VMware 日志明确报告 VMDK 写入失败并要求 Retry；不是新驱动已完成验收或已证实导致崩溃。**新驱动加载身份与实际音频验证仍待完成**。

宿主 D: 盘满同时导致一次文档写入中断；已恢复本文及稳定性文档。删除增量缓存被自动审批拦截，改为迁移本项目约 810 MiB 的 `target/debug/incremental` 到 `%TEMP%/OddlyMic-incremental-v051-20261205`，保留缓存内容。原交付包、源码、日志与 WAV 均保留。用户已处理空间并重试，随后恢复了服务与虚拟机；2026-12-06 可见来宾桌面但 Tools 命令超时，用户决定先继续代码开发。新驱动加载身份与实际音频仍未验收，目标保持 active。

## 0.5.0 Android 采集恢复与生命周期

Android 升级为 **0.5.0 / versionCode 4**，ARM64 调试包。新增非阻塞采集、失效/空读超时后的退避重建、单工作线程的会话交接，以及保存失败时撤销恢复意图。采集恢复保留静音并丢弃故障前的半帧；用户停止或权限丢失后终止重试。具体实现见 [ANDROID-LIFECYCLE.md](ANDROID-LIFECYCLE.md)。Windows 接收端及驱动沿用下节已验证的 0.5.0 / 0.3.0.0，本次未修改或重测。

- `assembleDebug`、`assembleDebugAndroidTest`、`lintDebug` 通过；lint 为 0 errors、2 warnings（工具升级与已有硬编码文本）。v2 调试签名及 `zipalign -c -P 16 4` 检查通过。构建、签名和对齐记录位于 `target/android-v05/`。
- 在已授权实体手机 2211133C / fuxi（设备报告 Android 17 / API 37）安装主应用，从 0.1.0 升级并保留原设置。拉取已安装 `base.apk` 的哈希与交付 APK 一致，见 [installed-artifact.json](../evidence/history/android-v05/installed-artifact.json)。
- 最终测试 APK 在同一手机运行 **9 项故障回归全部通过**：失效录音丢弃半帧并保留静音、临时初始化失败、空读与真实零样本区分、停止打断退避、权限丢失、无效参数/JNI 失败、快速替换与过期清理、双持久化信号、状态写入失败。测试直接调用生产 CaptureLoop / CaptureCoordinator 和隔离目录的 Config，使用模拟输入，不打开麦克风。完整结果见 [capture-tests-final-phone.log](../evidence/history/android-v05/capture-tests-final-phone.log)。早期 8 项结果保留，不作为最终 9 项结果的替代。
- 同一最终主应用已通过真实 AudioRecord 的三轮 UI 开始/停止，每轮观察到 196 / 194 / 196 帧、采集重建 0 次；停止后无前台录音服务、恢复意图为 off。冷启动携带 `root_resume=true` 仍保持停止，静音设置跨进程保留。见 [phone-lifecycle.log](../evidence/history/android-v05/phone-lifecycle.log) 和可重现脚本 `scripts/test-android-lifecycle.ps1`。这些采集检查启用了手机静音，未保存声音；电脑接收器不在线，发送数为 0、状态为 Connection refused，**不是手机到 Windows 端点的端到端验证**。
- 测试包安装曾被系统返回 `INSTALL_FAILED_USER_RESTRICTED: Install canceled by user`。用户明确允许重试并处理手机授权提示后，重试成功；没有绕过安装提示。验证后卸载 `dev.oddlymic.test`，保留主应用 0.5.0，恢复原静音偏好 false 并保持停止。仅为后备测试启动的 `emulator-5580` 已关闭。最终状态见 [phone-final-state.json](../evidence/history/android-v05/phone-final-state.json)。

最终交付 APK SHA-256：`D963289FECA202146084299B2D022E9EC4DC1CA88AFCBFC3CDD08B545B53E59F`。Rust/JNI 未改动，沿用 0.4.0 原生库；本次没有重新编译或声称重新验证 Rust 网络核心。中间构建的约 62 秒采集观察不计入最终 APK 的运行时长。

故障回归中的录音失效、权限丢失和写入失败来自可控模拟，不等于真实音频服务崩溃或系统权限撤回全流程已通过。Root 模块安装、开机/首次解锁、锁屏、厂商杀进程、真实 USB、手机发现与通知交互、长期及端到端验收仍待完成。原生 TCP 间歇性断续仍开放。汇总清单见 [Build-Android-0.5.0-20261205.json](../evidence/history/vm-results/Build-Android-0.5.0-20261205.json)。

## 0.5.0 USB 管理与电脑音频控制

本节记录此前的 Windows 0.5.0 开发阶段，当时 Android 为 0.4.0 / versionCode 3，驱动为 0.3.0.0；后续 Android 更新见上节。新增选定 ADB 连接的 reverse 自动恢复、端口冲突保护、电脑增益/静音、输入输出电平/削波计数，以及 GUI/CLI 共用的输出重试逻辑。配置改为先写入同步后的临时文件，再替换旧文件。功能说明见 [DESKTOP-CONTROLS.md](DESKTOP-CONTROLS.md)。

- 宿主 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 通过；宿主只编译测试和 release，不执行 Windows 客户端。构建脚本也改为读取 Cargo metadata 获取版本。
- 指定 VMware 中 **41 项默认 Rust 测试通过，1 项 VB-CABLE 测试忽略**：core 18、TCP 重连 1、UDP 重连 1、desktop 21；Android Rust 测试二进制包含 0 项。新增真实 TCP/UDP AudioSender → Receiver → playback/WAV 验证初始静音、取消静音渐变、增益、饱和截断、清除静音前待播放数据、零增益和 WAV 逐样本一致。USB 状态机覆盖未授权/断开、端口冲突、拔插后的新 transport ID、保留既有或已替换映射；真实 Windows 子进程超时测试通过。文件被占用时设置替换失败保留旧内容，释放后替换成功，临时文件清理通过。见 [RustTests.log](../evidence/history/vm-lab/results-v05-rust/RustTests.log)。
- 同一 release EXE 在来宾运行五项发布版场景：TCP/UDP × 50% 增益/静音，故意指定不存在的输出设备；每项发送和记录 200 帧 / 96000 PCM 样本。增益测试 RMS=2828.41975、峰值=4000；静音测试 RMS/峰值均为 0。第五项占用真实原生驱动的唯一写入槽，第二接收器报告错误但仍收到完整 PCM/WAV；释放测试占用进程后自动打开输出。见 [Features.log](../evidence/history/vm-lab/results-v05-features/Features.log)。未消费的播放缓冲发生有界丢弃是该故障场景的预期行为，不能说输出失败期间仍可听到完整声音；WAV 完整性单独验证。
- 修改的 PowerShell 构建、打包和功能验收脚本解析通过。ADB 配置只在点击 Apply 后生效；本轮未连接实体 USB 手机，USB 证据是状态机和子进程测试，未声称真实拔插通过。GUI 新控件没有完成交互验收；此前安全提示覆盖窗口的限制仍记录在 0.4.0 节。

0.5.0 release 在原生 0.3.0.0 驱动上执行短时合成音回归，见 [ClientTest.log](../evidence/history/vm-lab/results-v05-client/ClientTest.log)：

| 路径 | 捕获样本 | 稳态 RMS / 每秒正向零交叉 | 驱动欠载 / 丢弃样本 | 本次结果 |
| --- | ---: | --- | --- | --- |
| 直接 PCM | 216000 | 0.1726 / 440 | 0 / 0 | PASS |
| TCP | 216480 | 0.1726 / 440 | 96 / 0 | PASS |
| UDP | 216480 | 0.1726 / 440 | 0 / 0 | PASS |

两条网络链路均发送/接收 400 帧，播放缓冲无欠载/丢样；UDP 的乱序/丢失/迟到/拒绝/重同步均为 0。三条路径均通过停止静音及写入者重开。本轮没有针对此前 TCP 间歇性断续做根因修复，单次短测通过不能关闭该问题，也不是端到端延迟或长期稳定性结论。

受测 EXE SHA-256：`09D68A3D07B9616C2588AF2743A2E799D6E89253B32EB776F24E3AEF3396A46E`；SYS 保持 `B77117F4D0BADF627501EE26C8369AE6C6FAE39DE90E12AE878AA9F195B9DA1E`。本轮没有重新构建/安装 Android、安装 Root、修改宿主防火墙或使用云端测试。

## 0.4.0 配对、发现与静音

2026-12-05 新增文本配对码、已配对电脑的认证 IPv4 发现、断线重新查找和手机静音设置。规格见 [DISCOVERY.md](DISCOVERY.md)。Windows 运行验证继续限定在指定 VMware，宿主只编译、静态检查与分析合成音。

- workspace check、`cargo fmt` 和 `cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；锁定依赖后宿主只编译测试 EXE。
- VMware **31 项默认测试通过，1 项 VB-CABLE 硬件测试忽略**（core 18、TCP 重连 1、UDP 重连 1、desktop 11）。新增回归校验邀请格式及地址边界、错误发现密钥、逐字节篡改、旧挑战、反射报文和模式不匹配；实际 TCP/UDP AudioSender → Receiver 验证初始静音、取消静音、接收端端口变化后的重新发现，以及重连保持静音。见 [RustTests.log](../evidence/history/vm-lab/results-v04-rust/RustTests.log)。发现网络回归使用来宾 loopback，不等于手机 Wi-Fi 广播已验收。
- Windows x64 release 0.4.0 构建通过。Android ARM64 Rust、Java `assembleDebug`、`lintDebug` 通过（0 errors，工具升级和文本资源共 2 个 warning），APK versionName=0.4.0 / versionCode=3；v2 调试签名、16 KiB zipalign 检查通过。本轮未安装到实体手机，配对码导入界面、通知静音和静音跨进程恢复尚未做 Android 运行验收。
- 修改的防火墙和驱动打包 PowerShell 脚本解析通过；发现端口使用显式 `-Discovery` 开放，没有修改宿主防火墙。
- release CLI 在 VMware 两个独立进程间通过真实 IPv4 广播发现，TCP、UDP 模式均找到来宾网卡地址与动态分配的音频端口，接收器正常返回 0；配对码导出通过且未在日志打印密钥，临时测试密钥在结束时删除。见 [Features.log](../evidence/history/vm-lab/results-v04-features-final/Features.log)。首次脚本已通过 TCP 发现，但 Windows PowerShell 的 Process.ExitCode 未取到值而误报退出失败；保留进程句柄后确认两种模式退出正常，原始日志保留在 `results-v04-features`。这仍不是手机跨设备广播验收。
- GUI 在来宾 Session 1 启动并创建 OddlyMic 窗口，截图可见新增发现/配对入口，但系统防火墙提示覆盖界面，未完成点击交互验收，也未通过该提示授权公网/专用网络访问。启动和截图记录在 `target/vm-lab/gui-v04-state.txt`、`gui-v04-final.png`；不能据此称 UI 全面验收通过。

同一个 release EXE 在已安装 0.3.0.0 驱动的 VMware 运行原生录音回归，结果见 [ClientTest.log](../evidence/history/vm-lab/results-v04-client/ClientTest.log)：

| 路径 | 捕获样本 | 稳态 RMS / 每秒正向零交叉 | 驱动欠载 / 丢弃样本 | 结果 |
| --- | ---: | --- | --- | --- |
| 直接 PCM | 212448 | 0.1726 / 440 | 48 / 0 | PASS |
| TCP | 214176 | 0.17147 / 494 | 2688 / 672 | FAIL |
| UDP | 215712 | 0.1726 / 440 | 96 / 0 | PASS |

TCP/UDP 均为 400 帧发送和接收、发送队列无丢帧，播放缓冲无欠载/丢样；UDP 的乱序/丢失/迟到/拒绝/重同步计数均为 0。直接 PCM 和 UDP 的停止静音与写入者重开通过。两条通过路径也存在少量驱动欠载，不能描述为全程无瑕疵。TCP 再次复现原有的断续问题，原因尚未完全定位，未降低验收阈值或将软件测试通过替代音频验收。

## 0.3.0 UDP 与接收端验证

本轮重新阅读 `D:/DevVault/womic` 16:17 更新的 APK/客户端分析，采用采集时间轴、独立媒体通道和控制心跳，具体取舍见 [研究评审](WOMIC-REVIEW-2026-12-05.md)。已实现实验性认证 UDP PCM，默认仍为 TCP；Opus 未实现。以下运行测试均在指定 VMware 内执行，宿主仅编译、静态检查和分析合成 WAV，没有使用云端 CI。

- Rust workspace 编译、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 通过。宿主用 `cargo test --workspace --locked --offline --no-run` 编译测试 EXE。
- 来宾默认 **26 项测试通过，1 项 VB-CABLE 硬件测试忽略**：core 15、TCP 重连集成 1、UDP 重连集成 1、desktop 9。覆盖认证、防篡改、防重放、跨会话拒绝、控制记录碎片化、超时、采集时间轴与乱序/缺失恢复；真实 AudioSender 到桌面 Receiver 的 TCP / UDP、播放缓冲及 WAV 逐样本一致；无效 UDP 在音频入队前被拒绝。最终多媒体调度构建结果见 [RustTests.log](../evidence/history/vm-lab/results-v03-mmcss-rust/RustTests.log)，清单见 `target/vm-results/test-artifacts-v03-mmcss.jsonl`。之前的 26 项结果仍保存在 `results-v03-final-rust`。
- Windows release `dist/OddlyMic-0.3.0.exe` 构建通过；Android ARM64 Rust、`assembleDebug` 与 `lintDebug` 通过。APK 为 `versionName=0.3.0 / versionCode=2`，包含 `lib/arm64-v8a/liboddlymic_android.so`；v2 调试签名与 `zipalign -c -P 16 4` 检查通过。本轮没有将新版装到实体手机，旧版真机结果见后文。
- 防火墙、来宾测试、驱动测试与打包 PowerShell 脚本解析通过。UDP 需两端选择相同模式，并给实际运行的 EXE 同时开放选定 TCP/UDP 端口；USB 保持 TCP。

## 0.3.0 原生录音复测与驱动修正

用户恢复宿主 `VMAuthdService` 和测试虚拟机后，三种录音路径均实际运行。初测使用原 0.2.0.0 SYS 和新 0.3.0 客户端，ABI 通过，但波形检查均失败，结果见 [SelfTest.log](../evidence/history/vm-lab/results-v03-audio/SelfTest.log)：

| 路径 | 合成捕获样本 | 稳态 RMS | 每秒正向零交叉 | 结果 |
| --- | ---: | ---: | ---: | --- |
| 直接 PCM | 224064 | 0.1671 | 715 | 失败 |
| 加密 TCP | 216672 | 0.1693 | 623 | 失败 |
| 认证 UDP | 220608 | 0.1400 | 1923 | 失败 |

TCP、UDP 各发送/认证接收 400 帧且发送队列无丢帧，但其后的缓冲/原生输出有丢样与欠载。合成 WAV 的 FFT 主峰仍约 440 Hz，存在静音间隔与突变；零交叉指标对静音中的微小噪声也敏感，不能单凭该指标把表中数值解释成实际音调频率。验收阈值未放宽，也没有将这些失败记录成音频通过。

独立定位到 WaveRT `GetReadPacket` 将时间戳标记为包尾。微软接口要求返回包内**第一个样本的采样时刻**。已将位置相关改为 `(completedPackets - 1) * packetBytes`，保持 64 位计数并拒绝尚无完整包的读取；新增首包、迟到回调、32 位包号回绕的回归。实际共用的 C++ 时钟/环形缓冲测试在 VMware 通过（含 100000 次随机操作），见 [clock-v03.log](../evidence/history/vm-lab/clock-v03.log)。此问题存在不代表它是断续的唯一原因。

驱动版本更新为 0.3.0.0，经 `/W4 /WX` 构建、Inf2Cat 零错误/警告、重新开发测试签名。安装器增加 3010“需重启”返回码，来宾脚本遇到该状态终止验收并返回 3010，防止使用旧加载模块。原签名包保存在 `target/vm-lab/driver-v02-rollback`。本轮首次更新明确要求重启，已软重启指定测试副本并自动登录；核对服务运行及 SYS 版本/哈希，见 [driver-v03-confirmed.txt](../evidence/history/vm-lab/driver-v03-confirmed.txt)。

重启后，直接 PCM 首次通过，但 TCP / UDP 的发送队列分别丢 1/15 帧，记录在 `results-v03-driver-fix/SelfTest.log`。随后在 Windows 发送、接收、原生供音与合成音生成线程接入 `AvSetMmThreadCharacteristicsW("Audio")`，退出恢复原调度，不修改进程全局优先级。Android 仍使用已有 AudioRecord 线程优先级。自测若发送丢帧也保留合成 WAV，验收标准不变。

最终 release EXE 的 [组合录音测试](../evidence/history/vm-lab/results-v03-mmcss-audio/SelfTest.log) 中原生和 UDP 通过，TCP 波形失败；构建结束后仅重跑 TCP，[独立结果](../evidence/history/vm-lab/results-v03-tcp-isolated/SelfTest.log) 通过：

| 路径与记录 | 捕获样本 | 稳态 RMS / 正向零交叉每秒 | 驱动 underrun / dropped 样本 | 结果 |
| --- | ---: | --- | --- | --- |
| 原生（组合） | 211104 | 0.1726 / 440 | 1872 / 624 | PASS |
| TCP（组合） | 213216 | 0.1710 / 525 | 1200 / 432 | FAIL |
| UDP（组合） | 216480 | 0.1726 / 440 | 0 / 0 | PASS |
| TCP（独立复测） | 217536 | 0.1724 / 450 | 96 / 0 | PASS |

两次最终 TCP 和一次 UDP 均为 400 帧发送/接收，发送队列无丢帧；播放缓冲无欠载/丢样，启动有 1920 个静音样本。UDP 乱序、缺失、迟到、拒绝和重同步均为 0。UDP 合成 WAV 第 1–3 秒 FFT 主峰与正向零交叉均为 440 Hz，无诊断阈值以上跳变。通过的三条路径均检查停止静音和写入者重开；原生/TCP 仍有启动或其他时段欠载，不能描述为全程零丢样。

独立 TCP WAV 第 1–3 秒 FFT 主峰均为 440 Hz；第 1 秒仍有两个诊断阈值以上的跳变及少量静音，因此过零计数为 450。第 2–3 秒为 440 次且没有该类跳变。它符合现有自测阈值，仍不是无瑕疵或长期音质验收。

**三条路径各有通过记录，不等于组合测试全部通过或长期稳定。** TCP 先失败后通过，资源压力与其同时存在，原因尚未完全定位；不能仅凭重试确定是 VMware 调度导致，也不能据此承诺真实 Wi-Fi 延迟。交付保留实际受测的 SYS/CAT/INF，SYS SHA-256 为 `B77117F4D0BADF627501EE26C8369AE6C6FAE39DE90E12AE878AA9F195B9DA1E`；安装工具使用另行测试签名的新构建。

最终安装工具的篡改 INF 拒绝回归在 VMware 通过，见 [SignatureTest.log](../evidence/history/vm-lab/results-v03-delivery/SignatureTest.log)。测试在副本修改 INF，安装器在设备注册/更新前拒绝；没有再次改变已加载驱动。交付驱动归档 SHA-256：`75EA854688A3110683FD217F288A7DA4CAC8A7581BD5CF54277F4B01B766786E`。其 SYS 是上述实际录音受测构建，包清单逐文件校验；release EXE、APK 和其他交付哈希见 `dist/SHA256SUMS.txt`。

官方接口定义：`https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/portcls/nf-portcls-iminiportwavertinputstream-getreadpacket`。

实验环境存在显著限制：来宾 C: 曾为 0 可用，后续一次查询约 9.7 MiB；宿主空闲物理内存约 0.5–0.8 GiB，同时有其他项目构建，来宾有 Windows Update 活动。使用仅指向 `target/vm-lab` 的共享目录保存测试材料。曾尝试停止 Windows Update 以迁出一个已识别缓存文件，但停止失败，未复制或删除缓存；随后查询服务为 Running。未强杀系统服务或其他项目进程。这些是环境观测，尚不能据此确认录音断续根因。

收尾时来宾空闲空间为 992243712 字节（约 946 MiB），OddlyMic 服务运行，测试进程已退出。重启后观察到 Windows Update 服务停止，已将它恢复到本轮开始前的 Running 状态，未修改启动类型。临时共享 OddlyMicLab 已移除，运行配置 `sharedFolder.maxNum=0`，来宾 `Test-Path` 返回 False；宿主证据保留。记录见 `target/vm-lab/lab-final-state.txt`、`update-restored.txt`、`share-state-final.txt`。完整产物与验收汇总见 [Build-0.3.0-20261205.json](../evidence/history/vm-results/Build-0.3.0-20261205.json)。

已完成的原生合成音链路验收仅限以上运行范围。尚未完成高负载/长期稳定、手机到自有端点、Driver Verifier、多应用及电源生命周期验收；不能宣称 UDP 更低延迟、Root 真机可常驻或正式发行就绪。

## 0.2 Windows 与驱动原型验证

2026-12-04，在本机完成以下检查：

- Rust workspace 的 11 个默认测试通过（9 个 core、1 个重连集成、1 个驱动 ABI 检查）；clippy 将警告作为错误执行并通过。
- 时钟补偿模拟分别覆盖 ±1000 ppm、0–3 ms 包抖动，各运行三分钟虚拟时间，无欠载、无强制丢样；这是确定性模拟，不是手机长时间实测。
- C++ 实际共用的环形缓冲通过 100000 次随机写入、读取、回绕、满/空与重置操作；时钟计算通过 100000 个不等间隔和两天时间跳跃检查。
- MSVC /kernel /W4 /WX 构建 x64 OddlyMic.sys 和安装工具；WDK Inf2Cat 的签名适用性/包检查无错误、无警告。
- SYS、CAT、安装工具生成开发测试签名；CAT 的 CMS 密码学签名检查通过。开发证书位于 CurrentUser/My，公钥随包分发。这不是微软生产签名，主机没有导入该证书为信任根。
- 新版 Rust 到 VB-CABLE 的合成音测试通过：录音 139680 样本，稳定段 440 Hz，RMS 0.1726。没有打开物理麦克风。
- Windows release 0.2.0 构建通过；发布 EXE 的加密发送→接收→WAV 测试通过：300 帧、3 秒、48 kHz mono PCM16、440 Hz、RMS 5656.41。
- 新版 GUI 已检查，显示两个后端选项、时钟与队列统计，并实际接收既有手机会话的加密音频（观察时累计 25654 帧）。同一观察中累计 98 次欠载、2880 个回调争用静音样本；现场链路仍需进一步测量和调优，不能据此宣称长时间无卡顿。没有保存这段手机音频。

后续已在 VMware 完成自有驱动加载、直接 PCM 端点录音与 ABI 验收，见下节。Driver Verifier、电源/移除/多应用兼容验收仍未执行。不能把编译、包检查或缓冲单测视作完整链路通过。

自动发现、扫码配对、Opus/媒体协议 v2 及 Root 真机验收仍是后续工作；本次 Android 网络协议和 APK 不需要变更。

## VMware 验收准备

2026-12-04，用户指定本机 VMware 的 Windows 11 x64 为测试系统。

- 找到 Workstation 17.6.4 和 D:\MiniProxyVM\Windows 11 x64.vmx；配置为 2 vCPU、4 GB RAM、NAT、EFI/vTPM。
- 已创建关机快照 OddlyMic-before-driver-20261204。首次启动失败，VMware 日志报告父磁盘 Windows 11 x64.vmdk 需要修复。随后完整复制 7 个磁盘/配置/快照文件至 D:\MiniProxyVM-OddlyMic-backup-20261204，robocopy 报告零失败；小文件哈希一致。大磁盘完整哈希因读速过慢未完成，因此改为只在复制出的测试副本上执行 vmware-vdiskmanager -R，保留原目录磁盘作为回退来源。
- VMware 报告测试副本的父磁盘修复成功、快照链一致。测试副本名称为 Windows 11 x64 - OddlyMic Test，已成功启动，VMware Tools 运行，当时来宾地址为 192.168.122.132。该副本目录现用于测试，不能再当作未修改的备份。后续安装和录音结果见下节。
- 新增仅允许在 VMware 来宾运行的测试脚本，以及驱动接口实际验收工具。工具已通过 /W4 /WX 编译；脚本语法检查和拒绝在宿主执行的保护检查通过，后续接口运行已通过。
- 修正延迟定时器后的捕获包序号：按实际 DMA 位置计算已完成包数，避免暂停后只加一导致序号落后；STOP 同时清零时间余数。边界、65 ms 和数分钟延迟、两天累计样本位置检查通过；驱动重新编译、Inf2Cat 无错误/警告、重新测试签名及包哈希校验通过。

执行流程见 [VMware 驱动测试](VMWARE-DRIVER-TEST.md)。准备和离线测试与下面实际来宾结果分别记录。

## VMware 已通过的运行验收

2026-12-04，在上述测试副本中实际完成，来宾为 Windows 11 Enterprise Evaluation build 26300、2 vCPU、4 GB RAM。来宾日志使用不同于宿主的时区；下列日期按项目本地记录。凭据不保存在工程或日志中。

- [Install.log](../evidence/history/vm-results/Install.log)：开发证书只导入来宾，驱动安装并启动，未要求重启；控制接口报告 48 kHz、mono、PCM16，容量 4800 样本，设备 online。
- [SelfTest.log](../evidence/history/vm-results/SelfTest.log)：普通用户 Session 1 通过只读限制、唯一写入者、错误请求、idle discard、STOP 和句柄清理。直接 PCM → WASAPI 捕获 216480 样本，稳定段 440 Hz、RMS 0.1726，停止后静音，写入者可重新打开。
- 同次驱动计数为 read=191280、underrun=768、dropped=0、remaining=0。保存的合成音在第 1–3 秒稳定区间未发现阈值以上的跳变；启动段存在欠载，不能宣称全程零欠载或已测得端到端延迟。
- [SignatureTest.log](../evidence/history/vm-results/SignatureTest.log)：修改 INF 发布者文本的副本被安装器在设备注册/更新前拒绝。有效开发包的可信发布者返回码处理与篡改拒绝分别验证。

这些结果来自较早的 0.2.1 诊断构建，只覆盖直接 PCM 路径，未覆盖后来新增的 `--encrypted` 自测。合成 WAV 是测试信号，不是手机录音。

## 2026-12-05 较早的编译复核与阻塞记录（历史）

- 最新源码通过 `cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --locked -- -D warnings`。
- `cargo test --workspace --locked --no-run` 成功生成四个测试可执行文件；本次只编译，未运行它们，不能记为新增测试通过。产物列表保存在 `target/vm-results/test-artifacts.jsonl`。
- `scripts/build-windows.ps1 -VersionedOnly` 成功生成 `dist/OddlyMic-0.2.1.exe`。新版包含实际发送器/接收器的加密 loopback → 自适应缓冲 → 原生捕获自测，以及按驱动水位供音的直接自测。
- 当前 `vmrun list` 返回 0 台运行中的虚拟机。恢复测试副本失败，VIX 日志明确报告 `VMware Authorization Service` 未运行；当前非提权进程调用 `Start-Service VMAuthdService` 被系统权限拒绝。因此新版加密自测和默认 Rust 测试尚未在来宾执行，没有覆盖旧的成功日志。
- 继续运行前需在宿主启动 VMware 授权服务并恢复测试副本；不需要重设来宾密码或重装现有驱动。运行验收继续限定在用户指定的 VMware，未创建 GitHub 仓库或触发云端任务。
- 新版已重新装入 `dist/OddlyMic-driver-x64-test.zip`，包清单的 11 个文件 SHA-256 校验通过。归档 SHA-256 为 `9FB0DD323C2DA58B498DE1D13A6329CD945CD6BFDD580BA29B5CCEEB448796E1`；构建记录见 [Build-20261205.json](../evidence/history/vm-results/Build-20261205.json)，启动失败证据见 [Resume-20261205.log](../evidence/history/vm-results/Resume-20261205.log)。包尚未传入来宾，本轮未修改 SYS 或重新签名。

上述服务阻塞后来已由用户解除；本轮最新结果见本文开头。手机到原生端点、长期稳定性、Driver Verifier、设备/电源生命周期与多应用兼容性仍未完成。

## 0.1 基线验证

- Rust workspace 编译，Windows release EXE 构建，Android ARM64 Rust 动态库构建。
- cargo clippy --workspace --all-targets --locked -- -D warnings 和 cargo fmt --all -- --check 通过。
- 7 个核心单元测试：加密 PCM 往返、错误密钥拒绝、密文篡改拒绝、重放拒绝、非法/截断帧、密钥格式、缓冲欠载和积压恢复。
- 1 个 TCP 集成测试：接收端断开后，发送端重新握手、恢复音频，并在有限时间内退出。
- Windows EXE 端到端测试：生成密钥，发送 3 秒合成声音，加密接收并写 WAV。实测 300 帧、48 kHz、单声道、440 Hz、RMS 5656.41（PCM16 幅度）。
- 实际 VB-CABLE 测试：加密会话接收 → 有界缓冲 → WASAPI → CABLE Input → CABLE Output。采集 145920 个样本，中间稳定段为 440 Hz、RMS 0.1726；测试没有打开物理麦克风。
- Android assembleDebug 和 lintDebug 通过；开发工具版本提醒不影响 APK 构建。
- APK 的 v2 调试签名校验及 zipalign -c -P 16 4 校验通过。
- ARM64 ELF LOAD 段对齐为 0x4000（16 KiB）。
- PowerShell 脚本解析和 Root shell 脚本语法检查通过。

## Android 模拟器运行验证

在 Android 16 / API 36 的 x86_64 Google Play 模拟器上，通过其 ARM64 兼容层安装并运行交付 APK。模拟器以只读临时模式、无真实音频输入启动。

- 中文界面正常呈现，麦克风/通知运行时授权流程通过。
- microphone 前台服务实际运行，类型为 0x80，通知保留停止入口。
- ARM64 JNI 库被实际加载；AudioRecord → Rust → ADB reverse → Windows 接收器累计送达超过 10000 帧。无真实输入，因此这些音频帧为静音，不用于评价音质。
- 退回桌面后发送持续；更新/重启应用后，使用恢复入口重新连接成功。
- 点击停止后，`files/desired` 为 off；再次触发恢复入口没有创建录音服务。
- 在已开启自动恢复意图时撤回 RECORD_AUDIO，再调用恢复入口：自动恢复意图变为 off，录音服务未启动。

模拟器的 `10.0.2.2` 到本机接收器路径出现连接超时，模拟器联调改用 ADB reverse。测试中使用调试应用的 run-as 更新了模拟器连接地址。

## 实体手机无线调试验证

2026-12-04，通过已授权的无线 ADB，在型号 2211133C（fuxi）的 ARM64 手机上安装交付 APK 0.1.0。设备报告 Android 17 / API 37；此版本信息来自设备属性。

- APK 安装成功，中文 Activity 冷启动成功，录音时 ARM64 JNI 库实际运行。
- 两端配对参数已保存。自动输入长密钥在此 ROM 上被截断，因此通过调试应用的 run-as 写入私有配置后重新打开应用；临时明文配置已删除。
- 麦克风和通知授权完成，microphone 前台服务运行，类型为 0x80。
- 手机通过局域网 TCP 直接连接 Windows 接收端，未使用 ADB reverse。接收音频输出到现有的 CABLE Input (VB-Audio Virtual Cable)。
- 第二段接收会话累计收到 16210 帧（约 162 秒的 48 kHz 单声道 PCM）；两段日志中峰值最高为 0.07，证实收到非静音的真实麦克风数据。未保存手机原始音频，也未做听感或会议软件测试。
- 接收进程退出后，手机显示重试；重新启动接收端后自动恢复传输。
- 退回手机桌面约一分钟，发送计数持续增长，连接保持。
- 点击“停止录音和自动连接”后，`files/desired` 为 off，系统服务列表中已无 MicService。

本次未安装 Root 守护模块，未重启手机，未验证锁屏、杀进程恢复或长时间运行。

## 需要真机验证

- 扬声器回声环境、主观音质和会议软件内的真实通话；实体麦克风非静音采音已通过上述测试。
- Magisk / KernelSU / APatch 的 su 授权、模块安装、重启、首次解锁、锁屏恢复、OOM 调整和厂商省电策略。
- 实际 Root 守护循环、用户停止/权限撤销与厂商 ROM 的交互；应用恢复入口已在模拟器验证。
- USB 调试授权、ADB reverse 及拔插后的重新配置。
- 不同 Windows 10/11 设备、默认通信设备设置、会议软件接入、数小时录音时钟偏差与资源占用。
- Wi-Fi 丢包、路由隔离、网络切换、电脑休眠/唤醒及长期断线重连。

“测试音到虚拟麦克风通过”只证明本机已测试链路，不等于已在所有手机、ROM、Root 管理器或会议软件上验证。第一版未包含独立签名的 Windows 音频驱动。
