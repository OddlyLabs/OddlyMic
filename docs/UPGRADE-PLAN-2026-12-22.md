# OddlyMic 优化与升级计划（2026-12-22）

本文汇总 12 月 22 日对整个项目的一次静态审查，列出值得优化的问题，并给出分阶段的升级路线。基线版本：Windows 接收端 0.7.3 候选、Android 0.7.8（versionCode 20）、Root 模块 0.5.0、驱动 0.3.3.0。审查结论仍是计划性质；本次已把 GitHub Actions 分层工作流和配套 CI 辅助脚本写入工作区，但没有在本机执行测试或触发远程工作流。

## 1. 摘要

- **先处理工程资产**：目录没有 Git 历史，约 2.6 GB 验证证据放在会被 `cargo clean` 删除的 `target/`，并且多个会话并行修改同一目录。先建仓库、迁移证据、清理 `.bak`，再做依赖或界面升级。
- **发布安全和版本一致性是 P1**：对外 APK 仍是可调试、Android Debug 签名，配对密钥以明文保存；`dist/` 通用文件名和旧 Root 包会让用户拿到 0.5.0/0.1.0 组合。先正式签名、加密迁移和生成完整哈希清单。
- **测试迁移已落到工作流**：`.github/workflows/ci.yml` 现在把托管检查、API 36 x86_64 模拟器和受保护 VMware 自托管 runner 分开。GitHub 托管 runner 不安装 Windows 驱动，也不运行真实音频。工作流尚未在远程仓库触发，结果不能视为通过。
- **值得排队的技术升级**：先固定 Rust 工具链并完成 `serde_json`、`snow` 的安全下限，再分别升级 Noise、egui/cpal 和 Gradle。Android targetSdk 36 先做边到边/返回回归，targetSdk 37 必须等本地网络权限流程和实机验证完成。
- **当前静态质量基线**：`cargo fmt --all -- --check` 与严格 Clippy 已通过。Root 守护已在锁屏或无法判断锁屏时跳过恢复，前台过期时先 single-top 恢复，仍可能在下一次过期后 `force-stop` 并重新打开界面。真实设备、Windows VMware 和 GitHub Actions 结果仍待执行。

## 2. 范围与方法

**已做：**

- 通读 `crates/` 下三个 crate、`android/app`、`root-module`、`drivers/windows`、`scripts/` 和 `.github/workflows/ci.yml`。按核心库、Windows 接收端、Android 与 Root、驱动与脚本分四块独立审查，本文引用的关键结论都回到源码逐条核对过。
- 在当前源码上运行 `cargo fmt --all -- --check` 和 `cargo clippy --workspace --all-targets --locked --offline -j 1 -- -D warnings`，两项都通过（Rust 1.99.1）。
- 用本机 RustSec 数据库（最后提交 2026-12-21）逐项匹配 `Cargo.lock` 中的 418 个注册表包；查询 crates.io、Maven Central 和 Gradle 的当前最新版本。
- 用 `aapt2 dump badging` 检查 `dist/` 中的 APK，比对 `dist/SHA256SUMS.txt` 和各候选包的内容。
- 读取已有的 Android lint 报告 `android/app/build/reports/lint-results-debug.txt`（0 个错误，4 个警告）。

**未做：**

- 没有运行 Windows 产品、测试 EXE 或驱动。按 [ROADMAP](ROADMAP.md)，Windows 运行测试只在指定 VMware 中进行。
- 没有在真机或模拟器上运行 Android 测试，也没有做性能剖析或抓包。涉及运行时行为的结论都标注了“需实测确认”。
- 没有在本机重新运行测试，也没有触发 GitHub Actions。工作区已有的锁文件更新和本次 CI 配置没有经过远程结果验证。文中的工作量是按调用点数量和上游变更说明估算的。

## 3. 优先级与编号

| 级别 | 含义 | 建议时间 |
| --- | --- | --- |
| P0 | 一条命令或一次误操作就可能丢失源码或证据 | 本周，先于其他改动 |
| P1 | 影响安全、正确性，或用户实际拿到的版本 | 下一个候选版本 |
| P2 | 维护成本、合规，或即将到来的平台变更 | 后续两三个版本内 |
| P3 | 可选的清理和改进 | 有空时 |

编号前缀：E 工程与发布，S 安全与隐私，D 依赖与工具链，A Android 平台，C 核心库，W Windows 接收端，N Android 应用与 JNI，R Root 模块，K 驱动与构建脚本，M 可维护性，T 测试。

## 4. 工程基础与发布

**E1（P0）项目目录不在版本控制下。**
`git status` 报 `not a git repository`，上级目录也没有仓库。源码里留着手工备份 `crates/oddlymic-desktop/src/gui.rs.bak`（534 行，现文件 2,103 行）和 `android/app/src/main/java/dev/oddlymic/MainActivity.java.bak`（353 行，现文件 1,457 行）。本机同时有多个会话在这个目录里工作。没有历史，就无法比较、回滚或审查改动，并行修改互相覆盖也不会留下记录；`.github/workflows/ci.yml` 同样无从触发。
建议：先完成 E2 的证据迁移，然后 `git init`，把当前状态提交为基线，按现有版本打标签（`windows-v0.7.3`、`android-v0.7.8`、`root-v0.5.0`、`driver-v0.3.3.0`）。之后每个并行任务用独立分支或 `git worktree`。两个 `.bak` 在基线提交之后删除。如果项目另有不在本目录的版本库，这一条只需确认两边同步。

**E2（P0）验证证据和候选包放在 cargo 的 `target/` 目录里。**
`docs/` 中有 446 个、README 中有 9 个链接指向 `../target/…`。按 `du` 统计，`target/` 共约 10 GB，其中不属于编译产物的证据目录约 2.6 GB，Windows 0.7.3 的候选包 `target/windows-v073/OddlyMic-Windows-0.7.3-candidate.zip` 也在其中。`cargo clean` 会把它们一次删光；`target/` 带有 `CACHEDIR.TAG`，很多备份工具默认跳过；`.gitignore` 也排除了它。证据是本项目验收流程的依据，丢了无法重建。
建议：先完整备份一次，再建立与构建目录分开的 `evidence/<候选名>/`（也可以放到仓库外，例如 `D:\DevVault\OddlyMic-evidence\`），把候选目录整体移过去，用脚本批量改写文档链接，并把 `scripts/` 中的证据输出路径改到新目录。大文件不进 Git，按候选打包并记录 SHA-256。

**E3（P1）`dist/` 里的通用文件名还停在 0.5.0。**
`dist/SHA256SUMS.txt` 显示 `OddlyMic.exe` 与 `OddlyMic-0.5.0.exe` 哈希相同，`OddlyMic-android-arm64-debug.apk` 与 0.5.0 的 APK 相同。这个 APK 内置的 Root 模块是 0.1.0，`dist/OddlyMic-root-module.zip` 也是 0.1.0。README 的快速开始（README.md:65-66）却让用户直接使用这两个通用文件。按说明操作，用户拿到的是 Windows 0.5.0、Android 0.5.0 和 Root 模块 0.1.0，而当前候选分别是 0.7.3、0.7.8 和 0.5.0。原因是三个打包脚本只在没有 `-VersionedOnly` 时才更新通用名（`scripts/build-windows.ps1:21`、`build-android.ps1:46`、`package-root.ps1:31`），0.5.0 之后的构建都带了这个开关。
建议：二选一。要么发布时同时更新通用名；要么取消通用名，README 只写带版本号的文件名，另放一个 `dist/LATEST.txt`。无论哪种，`SHA256SUMS.txt` 都要覆盖 `dist/` 的全部文件，现在只列了 0.4.0 和 0.5.0 时期的 8 行。

**E4（P1）候选源码包带着 `.bak` 文件。**
Windows 0.7.3 候选包里的 `oddlymic-windows-0.7.3-source.zip` 包含上面两个 `.bak`。建议删除它们，打包脚本改为白名单，或至少排除 `*.bak`、`*.orig`，`.gitignore` 同样加上这些模式。

**E5（P2）README 兼作发布说明，部分内容已经过时。**
README 有 22 KB，大部分是逐版本说明，顺序是 0.7.7、0.7.6、Windows 0.7.3、0.5.0、0.5.1……，不按时间排列。README.md:180 仍写“暂未实现……扫码配对”，扫码配对其实 0.7.0 就上线了；README.md:45 还写接收端是 0.5.0。`docs/PROTOCOL-V3.md` 的标题写着“当前 Android 0.7.5 / Windows 0.7.3 候选”。`docs/VERIFICATION.md` 有 132 KB、663 行，最新条目停在 Android 0.7.7；`target/android-v078/` 已有 0.7.8 的测试日志，但没有 `CANDIDATE.md`，Root 0.5.0 也没有验证条目。
建议：README 只保留简介、快速开始和版本兼容表；发布说明移到 `CHANGELOG.md`，新版本在前。协议文档标题不写“当前版本”，改写“自 Android x / Windows y 起”。VERIFICATION.md 可以按版本拆到 `docs/verification/`，这一步是可选的。

**E6（P2）版本号分散在各处，没有兼容关系表。**
桌面 0.7.3 写在 `crates/oddlymic-desktop/Cargo.toml`，Android 0.7.8 写在 `android/app/build.gradle:15-16`，core 和 android 两个 crate 都是 0.1.0，Root 模块 0.5.0 写在 `root-module/module.prop`，驱动 0.3.3.0 写在 `drivers/windows/OddlyMic.inf:7`。哪个 Android 版本能和哪个 Windows 版本互通，只能从各版本说明里推断。
建议：增加 `VERSIONS.md`，或机器可读的 `versions.toml`，列出各组件的当前版本，以及协议 v1/v2/v3、驱动 ABI 各自的最低互通版本；T1 的总验证脚本检查各处版本号与这张表一致。

**E7（P2）第三方许可声明不完整。**
`licenses/` 只覆盖 libopus 和二维码相关的库。Windows 候选包里只有 EXE，没有任何第三方声明，而 EXE 静态链接了约 400 个 crate，许可包括 MIT、Apache-2.0、BSD-3-Clause、Zlib、Unicode-3.0 等，egui 自带的字体还用到 OFL-1.1 和 Ubuntu Font License。APK 把 `licenses/` 打进了 assets，但界面上没有入口，`liboddlymic_android.so` 里的 Rust 依赖（snow、curve25519-dalek、jni、serde_json 等）也没有列出。两端源码中都没有许可页。
建议：用 `cargo about generate` 按目标平台生成 `THIRD-PARTY-NOTICES.html`，随 EXE、APK 和 Root 包分发，并在两端的“关于”区域放一个入口。生成步骤写进打包脚本。

**E8（P3）根目录和 `.tools/` 里有与构建无关的文件。**
根目录的 `android-cli-install.cmd` 是 Google Android CLI 的安装脚本，会修改 HKCU 的 PATH，项目里没有任何地方引用它。`.tools/` 中的 WiX 4.0.6 也没有被任何脚本使用。建议移走，或在文档中写明用途。

**E9（P3）构建并行度写死为 1。**
`scripts/build-windows.ps1:10` 和 `build-android.ps1:28` 固定 `-j 1`，Gradle 固定 `--max-workers=1`，`scripts/codec-build-environment.ps1:26` 固定 `CMAKE_BUILD_PARALLEL_LEVEL=1`。这是因为宿主机曾在并行 Clippy 时内存不足（VERIFICATION.md:347），默认值本身合理。建议改成 `-Jobs` 参数，默认仍为 1，内存充足的机器可以调高。

## 5. 安全与隐私

**S1（P1）对外分发的 APK 是可调试的 debug 签名包。**
`aapt2 dump badging` 显示 `dist/OddlyMic-0.7.8-android-arm64-debug.apk` 带 `application-debuggable`，签名证书是 `CN=Android Debug`。`scripts/build-android.ps1:38` 只构建 `assembleDebug`，`android/app/build.gradle:24` 的 release 构建类型没有签名配置。这带来两个问题：
- 可调试的包允许 `run-as dev.oddlymic` 和附加调试器。任何获得 ADB 授权的电脑都能直接读出 SharedPreferences 里的明文配对密钥（`Config.java:19`，写入见 `MainActivity.java:938`）。USB 模式本身要求打开 USB 调试，所以使用 USB 模式的手机都满足这个条件。
- debug 密钥库是每台构建机本地生成的（`~/.android/debug.keystore`）。换一台机器或重建密钥库后，新 APK 签名不同，不能覆盖安装，用户只能卸载重装，设置和配对密钥随之丢失。

建议：生成正式发布密钥，放在仓库外（`.gitignore` 已排除 `*.jks` 和 `*.keystore`），密码由环境变量传入；release 构建类型配置 `signingConfig`，打包改用 `assembleRelease`；`apksigner verify --print-certs` 的输出写入候选证据；README 公布证书的 SHA-256 指纹，方便侧载用户核对。debug 包可以继续留给测试。从 debug 签名换到正式签名，用户需要卸载一次，应提前在版本说明里告知；重装后在电脑端重新复制配对码导入即可恢复配对，Root 模块是否需要重新授权要实测。

**S2（P2）配对密钥在两端都以明文保存。**
Windows 存在 `%LOCALAPPDATA%\OddlyMic\settings.json`，Android 存在 SharedPreferences，[隐私说明](PRIVACY.md) 已如实写明。Android 已设置 `allowBackup="false"`，备份通道不会带走它，但 root 和上面 S1 的 `run-as` 都能直接读到。
建议：Android 用 Android Keystore 中不可导出的 AES-GCM 密钥加密后再存（minSdk 26 支持）；Windows 用当前用户范围的 DPAPI（`CryptProtectData`）加密 `key` 字段。两端都要保留读取旧明文格式并自动迁移的路径。握手时仍要用到明文密钥，所以这一步防的是离线读取文件和误拷贝，不防同一用户下运行的恶意程序。估计 1 到 2 天。


## 6. 依赖与工具链

RustSec 在 `Cargo.lock` 中命中 6 条：serde_json 3 条，curve25519-dalek、paste、ttf-parser 各 1 条。逐条分析后，没有一条在当前用法下可被利用，但其中两项升级成本很低，应当先做。

**D1（P1）补丁级升级：serde_json 和 snow 的版本下限。**
`Cargo.lock` 当前已经是 `serde_json` 1.0.157，覆盖 RUSTSEC-2026-0649、-0650、-0659 的修复版本；`Cargo.toml` 使用宽版本约束，仍应在发布检查中锁定并审计下限。项目只解析本机设置文件（`crates/oddlymic-desktop/src/gui.rs:110`）和自己用 `json!` 生成的内容，不使用 `RawValue`，影响很小。另外，`Cargo.toml:12` 当前写的是 `snow = "0.9.7"`，避免 0.9.6 的 RUSTSEC-2026-0626（握手出错回滚不完整，可导致未认证 DoS）。
做法：在 CI 中固定 `Cargo.lock`、执行依赖公告审计，并在依赖变更时重新生成锁文件。不需要为这项改动修改协议代码，按常规 fmt、clippy、测试流程验证即可。

**D2（P2）Noise 加密栈整体升级：snow 0.10.3、curve25519-dalek 5、blake2 0.11，移除 rand。**
RUSTSEC-2026-0620（curve25519-dalek 4.1.3）只影响 AVX-512 后端，这个后端在 4.x 需要 nightly 编译器并显式启用，本项目用稳定版构建，不受影响；修复版本 5.1.0 只能随 snow 0.10.3 一起引入。snow 0.10 的破坏性变更是部分 builder 方法改为返回 `Result`、`Error` 增加了变体、最低 Rust 1.87，并且不再依赖 `rand`。按 Noise 规范，同样的握手参数产生同样的线上格式；snow 在 0.9 补丁版本中已经修正 nonce 边界，因此预计不会破坏与旧版本的互通，但必须实测。
涉及的调用点：snow 在 `crates/oddlymic-core/src/protocol.rs` 和 `datagram.rs`；blake2 在 `discovery.rs:5`（snow 0.10.3 依赖 blake2 0.11，一起升可以避免两份 blake2）；rand 只有 3 处（`protocol.rs:14`、`discovery.rs:243`、`sender.rs:288`），可以直接改用 `getrandom`。
验收：现有协议与发现测试全部通过；新 Windows 对 Android 0.7.8、Windows 0.7.3 对新 Android，两个方向都跑 v1、v2、v3 和已配对发现。估计代码 1 天，加一轮互通测试。

**D3（P2）eframe/egui 0.31.1 升到 0.38.x。**
`ttf-parser`（RUSTSEC-2026-0192，已停止维护）经 `epaint 0.31.1 → ab_glyph` 实际编译进 EXE；epaint 0.38 改用 skrifa，不再依赖它。`paste`（RUSTSEC-2024-0436）只经 wgpu 进入锁文件，项目关闭了 wgpu，并不编译它。egui 0.38 要求 Rust 1.95，本机 1.99.1 满足。GUI 代码中有 189 处 `egui::` 引用，`gui/dock.rs`、`gui/widgets.rs`、`gui/theme.rs` 大量直接绘制，跨 7 个小版本的接口变化需要逐个修。`windows-sys 0.59` 目前同时被 eframe 0.31 和本项目使用，桌面端的 windows-sys 升级应当和这一步放在一起。
验收：4 个主题家族 × 浅色/深色共 8 种组合，在 VMware 中截图与升级前对比；Dock 的折叠、拆分、宽度拖动和自动隐藏行为不变。估计 2 到 4 天。

**D4（P2）cpal 0.15.3 升到 0.18.x。**
cpal 只用于 Windows 接收端输出。新版本跟随 windows 0.62，需要重新跑 VMware 中的原生音频回归（[原生音频稳定性](NATIVE-AUDIO-STABILITY.md)、[播放卡顿恢复](PLAYBACK-STALL-RECOVERY.md) 两组）。这一步收益主要是跟上维护线，可以排在 D3 之后。

**D5（P3）`oddlymic-android` 的 jni 0.21 升到 0.22。**
`crates/oddlymic-android/src/lib.rs` 中约有 56 处 jni 调用，0.22 重新设计了 `JNIEnv` 和引用生命周期，改动集中但不少。0.21 仍可正常工作，不急；建议在 N 类问题修完、Android instrumentation 稳定通过后再做，验收是全部 instrumentation 运行的结果码为 -1（RESULT_OK）。

**D6（P2）固定 Rust 工具链，加入依赖审计。**
本机装了 1.88.0、1.96.1、1.99.1、1.100.1 四个工具链，项目没有 `rust-toolchain.toml`，构建用的是当时的 `stable`，候选版本之间编译器可能悄悄变化，而本项目的验收又很看重可复现的构建身份。建议：
- 新增 `rust-toolchain.toml`：`channel = "1.99.1"`，`components = ["rustfmt", "clippy"]`，`targets = ["aarch64-linux-android", "x86_64-linux-android"]`。升级编译器作为一次单独的、有记录的改动。
- 新增 `deny.toml`，在总验证脚本中运行 `cargo deny check advisories bans licenses sources`：许可白名单按 E7 的清单定，`bans` 先只报告重复版本，不阻断。本机已装 cargo-deny 0.20.2，需要联网更新公告数据库。

**D7（P2）Android 构建工具和二维码库。**
- Gradle 8.13 升到 8.14.x，lint 已经提示，风险低。
- AGP 保持 8.13.x。AGP 9（当前 9.5.3）是大版本，DSL 和插件行为都有变化，放到 A1 完成之后单独评估。
- `com.google.zxing:core` 3.5.3 升到 3.6.0，同步更新 `licenses/qr/README.md`。
- `zxing-android-embedded` 4.3.0 已是最新版，但 2021 年之后没有更新，基于旧的 Camera1 接口。目前可用，长期建议换成 CameraX 加 zxing core 自行解码（不引入 Google Play 服务，Root 用户和无 GMS 的手机也能用）。这一项是 P3。

## 7. Android 平台适配

**A1（P2）targetSdk 35 升到 36。**
项目不在 Google Play 上架，不受 Play 自 2026-08-31 起要求 targetSdk 36 的约束，但长期停在旧 target，新系统上的行为会和测试时不一致。升到 36 需要处理：
- Android 16 去掉了退出边到边显示的开关（`windowOptOutEdgeToEdgeEnforcement`）。项目没有用这个开关，`MainActivity.java:219` 和 `PairingScanActivity.java:66` 已经自己处理 insets，主要工作是在 API 36 上逐页检查。
- `QoderTheme.java:483-484` 调用的 `Window.setStatusBarColor` 和 `setNavigationBarColor` 自 Android 15 起已弃用，在强制边到边的设备上不起作用（目前用 `@SuppressWarnings("deprecation")` 压住了警告）。图标深浅已经通过 `WindowInsetsController.setSystemBarsAppearance` 设置，不用改；建议把这两行限定在 API 35 以下执行，API 35 及以上在 insets 区域自己画背景色。
- target 36 默认启用预测性返回，系统不再调用 `onBackPressed`。项目没有覆盖 `onBackPressed`，也没有处理 `KEYCODE_BACK`，影响小，但扫码页和各对话框的返回行为要实测。
- 最小宽度 ≥ 600dp 的大屏设备会忽略方向和尺寸限制。项目没有锁方向，需要在平板或折叠屏模拟器上看一遍布局。

来源：[Android 16 行为变更](https://developer.android.com/about/versions/16/behavior-changes-16)、[Google Play 目标 API 要求](https://support.google.com/googleplay/android-developer/answer/11926878)。

**A2（P1，前置条件）本地网络权限流程做好之前，不要把 targetSdk 升到 37。**
Android 17 对 target 37 及以上的应用强制本地网络保护：向局域网地址发起或接受 TCP 连接、收发 UDP 单播、组播和广播，都需要运行时权限 `ACCESS_LOCAL_NETWORK`（属于 NEARBY_DEVICES 权限组）。缺少权限时，TCP 通常表现为超时，UDP 返回 `EPERM`。这一限制在网络栈底层实现，JNI 库里由 Rust 创建的套接字同样受限。OddlyMic 的局域网 TCP、UDP 媒体和 48764 端口的发现广播都在范围内，一旦升级而没有权限流程，局域网模式会整体失效。target 36 及以下的应用会被隐式授予，官方要求这些版本不要声明、也不要请求该权限。
升到 37 时需要：在清单中声明权限；连接或发现之前检查并请求，用户拒绝或撤销时给出说明和重试入口；`ConnectionDiagnostics` 把 UDP `EPERM` 和 TCP 超时识别为“本地网络权限未授予”，NDK 的 `android_getnetworkblockedreason()` 可以给出确定原因。USB 模式经 `adb reverse` 连接手机上的 127.0.0.1，预计不受影响，需要在 Android 17 设备上实测。

来源：[本地网络权限](https://developer.android.com/privacy-and-security/local-network-permission)。

## 8. Windows 接收端、Android/Root 与驱动

**W1（P2）损坏的 Windows 设置文件会静默换成一把新配对密钥。**
`crates/oddlymic-desktop/src/gui.rs:108-110` 在任意 JSON 读取或反序列化错误时 `unwrap_or_default()`；`Settings::default()` 会生成新的随机 key（`gui.rs:83-88`）。磁盘空间故障、被截断或手工编辑失败都可能让用户下次启动时收到一份新设置，旧手机配对立即失效，而且旧文件没有留作恢复。
建议让加载返回 `Result`，显示可恢复的诊断，保留/隔离损坏文件，并禁止下一次保存覆盖原文件，直到用户明确重置或导入备份。加入截断 JSON、缺必需字段和有效 legacy 文件的回归测试。

**R1（P2）Root watchdog 有界退避后仍会强制结束前台 Activity。**
`root-module/watchdog.sh:67-86` 已经处理了直接强制重启的问题：锁屏或无法判断锁屏时跳过恢复；MainActivity 在前台且心跳过期时，先用 `SINGLE_TOP` 发一次 `root_resume`，并受 60 秒 cooldown 限制。但是心跳始终没有恢复时，下一轮仍会 `am force-stop` 后重新打开 Activity。现有 `test-root-watchdog.sh` 测试的是时间状态和动作计划（`scripts/test-root-watchdog.sh:118-144`），没有在实体 Android 上验证前台恢复期间用户界面、单次启动与后续升级动作。
建议把“前台 first soft / 持续失败 hard restart”列入真机矩阵，检查长时间前台操作、锁屏/解锁、麦克风服务死亡和停止意图变更；若重启是预期策略，让 UI 清楚显示恢复动作，避免在用户正在操作时丢失未保存草稿。

**K1（P1）Windows 客户端的驱动打包版本门槛落后于当前桌面版本。**
桌面 crate 当前是 0.7.3（`crates/oddlymic-desktop/Cargo.toml`），但 `scripts/package-driver.ps1:20` 原来只接受 0.2.x 到 0.5.x，照发布流程无法把 0.7.3 客户端放进驱动包。CI 也曾在 `windows-2022` 上无参数调用 `scripts/test-driver.ps1`，而该脚本会检测 VMware、在托管 runner 直接失败。本文所列工作流已改为托管机只用 `-BuildOnly`；新版本正则已扩展到桌面 0.x 发布线。
验收：Windows hosted job 能构建 0.7.3 并完成打包门槛检查；实际驱动安装、ABI、原生/TCP/UDP/Opus 合成录音仍仅由受保护 VMware job 执行。不要因为托管构建通过而发布测试签名驱动。

**K2（P2）测试已经分层，但执行边界必须保持明确。**
Rust 核心协议有 100 ms 发送期限，TCP、UDP PCM 与 Opus 都检查过期和静音代次；桌面播放队列也会在恢复后丢弃过期 PCM/Opus。Android 采集失败重试期间每秒发心跳， Root 只应在心跳停滞时干预。它们需要跨三种传输和跨版本互通的持续回归，不能用“编译成功”代替。
Actions 的 Windows/Linux 软件测试不接触物理麦克风；Android API 36 测试只使用合成输入、JNI 和 loopback，不申请真实录音/相机或 `su`；Windows VMware 测试检查驱动和系统音频。Android 真机上的锁屏、USB、Root 管理器和厂商权限仍由实验室人员单独执行并记录。

## 9. 可维护性

**M1（P2）核心库的测试和示例用 `#[path]` 编入桌面端源码。**
`crates/oddlymic-core/tests/portable_receiver.rs:5-13` 和 `examples/opus_fixture.rs:3-7` 直接包含桌面端的 `controls.rs`、`driver/feeder.rs`、`playback.rs`、`receiver.rs`、`driver/status.rs`，并加了 `#![allow(dead_code)]`，目的是让接收逻辑能在 Android 模拟器上测试。代价是同一份源码在两个 crate、两套依赖下编译；桌面端的改动可能只在交叉编译到 Android 时才暴露问题；死代码警告被整体关掉。
建议：抽出平台无关的 `crates/oddlymic-receiver`（接收、播放缓冲、控制状态、驱动送数状态），桌面端依赖它，模拟器上的测试也直接依赖它，去掉 `#[path]` 和 `allow(dead_code)`。主要是移动文件和调整可见性，估计 1 天。

**M2（P2，对外发布前必须完成）界面和类名使用“Qoder”。**
`crates/oddlymic-desktop/src/gui.rs:1565` 的界面文字是“复刻 Qoder 0.6.11 四大主题家族（森林 / 薄荷 / 蜜蜂 / 羊皮纸）× 浅色与深色模式”，`gui/dock.rs:59` 是“Qoder 多主题与悬浮 Dock”；Android 有 `QoderTheme`、`QoderIcons`、`QoderFloatingDock` 三个类，`MainActivity.java` 中引用 69 处。Qoder 是第三方产品的名称，界面声明“复刻”它的主题，对外发布时有商标和外观近似方面的风险，也容易让用户误以为两者有关。
建议：界面文字改成自有名称，类名去掉 Qoder 前缀，并确认没有直接复制对方的图标、图片或字体资源。设置文件里保存的主题标识保持原值或增加迁移；`gui/theme.rs:1049-1051` 已有未知值回退的测试，可以沿用。

**M3（P3）几个文件过大。**
`gui.rs` 2,103 行，`MainActivity.java` 1,457 行，`receiver.rs` 1,147 行，`gui/theme.rs` 1,056 行。建议 `gui.rs` 按 Dock 的五个页面（总览、连接、配对、诊断、外观）拆分，`MainActivity` 按卡片拆成独立的控制类。`gui.rs` 的拆分放在 D3 升级 egui 之后，避免同一批代码改两遍。

**M4（P3）界面文案硬编码。**
Java 代码中有 174 处中文字符串字面量（`MainActivity` 71、`ConnectionDiagnostics` 21、`MicService` 18 等），`strings.xml` 只有 37 条；lint 报了 `SetTextI18n`（`MainActivity.java:136`）和未使用的 `R.string.live_status`。桌面端是英文按钮（“Start receiving”“Copy pairing code for Android”）和中文说明混排。建议 Android 文案移入 `strings.xml`；桌面端统一一种语言，或把文案集中到一个模块。

## 10. 测试与验证流程

**T1（P1）把 GitHub Actions 作为默认验收入口，但按硬件边界分层。**
当前目录没有 Git 仓库或可触发的 GitHub remote；原 `.github/workflows/ci.yml` 还会在 `windows-2022` 直接调用要求 VMware 的 `test-driver.ps1`，Android 也没有实际执行 instrumentation 或 Root 行为测试。不能把测试直接“搬上去”就算完成：先把源码放入私有 GitHub 仓库，保护默认分支，再由首次 Actions 结果证明工作流可用。为本次迁移写入的工作流和辅助脚本还未推送、未触发，也未经过 actionlint 或远程执行验证。

新的 `.github/workflows/ci.yml` 拆成四个 hosted 阶段和一个显式 VMware gate：

1. **portable（GitHub-hosted Ubuntu）**：运行 Linux Rust workspace 软件测试；上传测试日志。不启动桌面 UI 或音频设备。
2. **windows（GitHub-hosted Windows 2022）**：格式检查、严格 Clippy、Windows Rust 单元/集成软件测试、桌面与驱动/C++ 测试程序编译、WDK 驱动构建；不安装驱动、不运行产品音频。只有默认分支、私有仓库、开启 repository variable 且手动勾选时才额外制作短期保留、测试签名的 VMware 输入包。
3. **android（GitHub-hosted Windows 2022）+ android-emulator（GitHub-hosted Ubuntu 24.04）**：Windows job 交叉编译 ARM64/x86_64 JNI、构建 Android debug APK 与 instrumentation APK、lint、签名/16 KiB 对齐及 Root 包校验；Linux job 用 KVM 启动 API 36 x86_64 emulator，运行所有 staged Rust 测试（含 4 项显式长时 clock tests）、Java instrumentation、合成 Opus/JNI→生产接收器夹具，以及 Root 事务/守护脚本在 emulator mksh 和 BusyBox 下的测试。Root 的 ARM64 辅助程序只做包校验，Android x86_64 的本机辅助程序只用于隔离目录测试；不安装 Root 模块。
4. **driver-lab（指定 VMware 自托管 runner）**：只有 `workflow_dispatch`、受保护 environment 审批、默认分支、私有仓库及 enabled variable 同时满足才运行。先核对 VMware、管理员桌面 session、测试签名生效和音频服务，再运行 Windows Rust/C++ 软件测试、驱动 ABI 以及 native/TCP/UDP/Opus 合成音频。不能把来宾测试迁到 GitHub-hosted runner。

这些层的证据含义不同：x86_64 emulator 通过不表示 ARM64 Root 安装、相机、物理麦克风、Wi-Fi/AP 或系统权限通过；VMware 合成测试不代表实体声卡长时体验；GitHub artifacts 里的 debug APK 仍不是正式签名发布包。普通 hosted job 上传测试日志、manifest、当前版本包和 SHA-256；VMware job 只上传最小结果记录，来宾系统 transcript/WAV 留在专用实验室，避免公开系统或用户身份信息。详细 runner 设置见 [GitHub Actions 测试说明](GITHUB-ACTIONS.md)。

**T2（P2）Android Java 代码没有 JVM 单元测试。**
`android/app/src/` 下只有 `main` 和 `androidTest`，所有 Java 测试都要启动模拟器。`ConnectionDiagnostics.java`（175 行）不引用任何 `android.*` 类，可以直接用 JUnit 在宿主上测，几秒就能跑完。`Config` 的静音状态快照和 `PermissionGuidance` 的拒绝记录依赖 `SharedPreferences`，把读写逻辑和存储分开后也能在宿主上测。配对码解析在 Rust 里（`NativeBridge.parsePairing`），已由 Rust 测试覆盖。建议增加 `src/test`，先覆盖 `ConnectionDiagnostics`。

**T3（P2）把跨版本互通做成每个候选都跑的固定矩阵。**
现在已经有“新 JNI 对冻结接收器”的检查（VERIFICATION.md:86），但只覆盖一个方向，也不是每个候选都跑。D2 的加密栈升级会动到双方的握手代码，建议在 D2 之前固定一张矩阵：当前发送端对上一个发布的接收端、当前接收端对上一个发布的发送端，各跑 v1、v2、v3 和已配对发现，结果写进 `CANDIDATE.md`。

## 11. 分阶段路线

每个阶段结束时按现有习惯产出候选和证据，下一阶段在上一阶段的基线上开始。工作量按一人估算，不含 VMware 和模拟器的排队时间。

**阶段 0：保护现有资产（约 1 天，先于一切改动）**
- 内容：E2 证据迁出 `target/` 并备份，E1 建立 Git 基线和版本标签，E4 删除 `.bak` 并修正打包排除规则；用户建立/指定 GitHub 私有仓库后配置默认分支保护、Actions artifact 保留期和分支规则。
- 验收：执行 `cargo clean` 后，文档中指向证据的链接全部仍然有效（用脚本检查）；`git log` 有基线提交和 4 个版本标签；重新打出的源码包不含 `.bak`。首次推送后，hosted workflow 可完成一轮全绿。

**阶段 1：低风险修复（下一个候选，约 2 天加一轮常规验证）**
- 内容：D1 补丁级依赖；E3 修正 `dist/` 通用名和 `SHA256SUMS.txt`；E5 中 README 的过时陈述；以及上面第 8 节中标为 P1 的代码问题。
- 验收：GitHub Actions 的 portable、Windows 与 Android API 36 emulator job 全部成功；若修改驱动或音频输出，还需额外通过指定 VMware 测试。`dist/` 每个发布文件都能在哈希清单中查到。

**阶段 2：发布工程（约 3 天）**
- 内容：S1 正式签名（建议作为 Android 0.8.0 发布，版本说明写明需要卸载一次）；E6 版本与兼容表；E7 第三方许可声明；D6 固定工具链和 `cargo deny`；T1 Actions job 继续强化；T3 跨版本互通矩阵。
- 验收：GitHub Actions 的 portable、Windows、Android 和 API 36 emulator job 全绿，artifact 留存日志、manifest 与哈希；按需手动 dispatch 且经受保护 environment 批准后才运行 VMware job。`scripts/verify-all.ps1` 可作为维护者本地复现入口，但不得作为唯一验收或要求用户在本机运行；`apksigner verify --print-certs` 显示正式证书；EXE、APK、Root 包都带第三方声明。

**阶段 3：依赖升级（约 5 到 7 天，分成三个候选）**
- 候选 A：D2 加密栈。先有 T3 的矩阵，再升级。
- 候选 B：D3 egui 0.38，同时做 M2 的改名，两者都动主题代码。
- 候选 C：D4 cpal 0.18 和 D7 的 Gradle、zxing core 升级。
- 验收：每个候选单独通过 T3 矩阵和对应的 VMware 回归；B 另做 8 种主题组合的截图对比。

**阶段 4：Android 平台（约 3 天）**
- 内容：A1 targetSdk 36；S2 密钥加密存储；为 A2 预先实现本地网络权限的请求和诊断代码，但 targetSdk 仍保持 36，等 Android 17 设备实测后再升到 37。
- 验收：API 36 模拟器上全部 instrumentation 通过，逐页检查边到边显示和返回行为；旧版明文密钥升级后能自动迁移，且配对不中断。

**阶段 5：结构整理（约 4 天，可穿插在前面各阶段的间隙）**
- 内容：M1 抽出接收端 crate；M3 拆分大文件；M4 文案整理；T2 JVM 单元测试；D5 jni 0.22；E8、E9 清理；以及第 8 节中的 P2、P3 项。
- 验收：行为不变，测试数量不减少，clippy 不再需要 `allow(dead_code)`。

## 12. 不建议做的事

- 在本地网络权限流程完成并实测之前，不要把 targetSdk 升到 37（A2）。
- 不要把 D2 和 D3 放进同一个候选。一个改协议，一个改界面，混在一起出了回归很难定位。
- 不要为了减少重复依赖单独升级 `windows-sys` 或 `jni`。这些重复大多来自 eframe 和 cpal 的传递依赖，部分还按平台条件编译、并不实际参与构建，跟随 D3、D4 一起处理即可。
- 不要把构建默认并行度直接调高（E9）。
- 不要把证据大文件直接提交进 Git（E2）。
- 不要把 Windows 驱动和真实音频运行测试搬到 GitHub-hosted runner；应由 GitHub Actions 受保护地触发指定 VMware 自托管 runner。
- `scripts/package-driver.ps1` 的桌面客户端 0.x.y 版本门槛已改宽，但本次没有执行它；把 0.7.3 客户端打进驱动包仍须在远程 Windows 构建/VMware 验收中确认。
