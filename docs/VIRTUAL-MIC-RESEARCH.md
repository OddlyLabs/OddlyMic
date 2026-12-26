# 手机麦克风与 Windows 虚拟音频方案调研

核查日期：2026-12-04。重点：Windows 10/11，Android 手机音频进入普通应用的系统麦克风列表。

本记录核对了官方说明、GitHub 当前代码和发布记录；没有安装或运行这些第三方项目。仓库宣称的延迟、音质、后台稳定性不视为本机测试结果。样本用于说明技术路线，不代表市场占比。

## 结论

- VB-CABLE 在开源手机麦克风项目中是常见依赖。它承担 Windows 虚拟音频设备这一层，应用本身负责采音、网络传输和播放。
- WO Mic 随软件提供 WO Mic Virtual Device 内核驱动，官方安装流程不要求 VB-CABLE。
- AudioRelay 在 Windows 10+ 上提供自己的 Virtual Mic；其 Windows 7 文档才推荐 VB-CABLE 作为替代。
- MicYou 当前已由 VB-CABLE 改用 Valve Steam Streaming Microphone，但仍属于复用第三方驱动。
- 存在可参考的开源虚拟麦克风驱动代码，但需要区分“能枚举出一个录音设备”和“能把用户态 PCM 正确送进录音设备”。

## WO Mic 与 AudioRelay

WO Mic 官方明确列出三部分：手机 App、电脑 Client、运行在内核空间的 Virtual Device。Client 将收到的音频交给 Virtual Device，后者模拟麦克风并向录音软件供给数据。下载页提供 Client 与 Driver 的组合安装程序。官方资料没有公开其驱动内部实现，因此不能据此断言它用了某个开源驱动或特定 IOCTL 协议。

来源：[架构](https://wolicheng.com/womic/)、[下载与驱动安装](https://wolicheng.com/womic/download.html)。

AudioRelay 的 Windows 10+ 指南要求在会议软件中选择 Virtual Mic (Virtual Mic for AudioRelay)；Windows 7 指南明确说明其驱动要求 Windows 10，旧系统建议安装 VB-CABLE。

来源：[Windows 10+](https://audiorelay.net/docs/windows/use-your-phone-as-a-mic-for-windows)、[Windows 7](https://audiorelay.net/docs/windows/use-your-phone-as-a-mic-for-windows-7)。

这两个产品用于对照交付体验，不列为本次找到的开源应用。

## 同类开源项目

| 项目 | 手机与电脑之间的路径 | Windows 麦克风路径 | 参考价值 |
| --- | --- | --- | --- |
| [AndroidMic](https://github.com/teamclouday/AndroidMic) | Android 采音；支持 TCP/UDP、USB ADB、USB Serial；桌面主体已迁移到 Rust | CPAL 播放到 VB-CABLE 或 VAC，其他应用读取对应录音端点 | 与 OddlyMic 当前 Rust 用户态接收端最接近；可研究抖动缓冲和设备格式协商 |
| [MicYou](https://github.com/MicYou-Dev/MicYou) | Android/iOS/Web；Wi-Fi/USB；Rust 核心、Tauri 桌面端 | 当前默认安装 Steam Streaming Microphone，向它的 render 端点播放，其他应用从它的 capture 端点读取 | 集成安装和配置体验值得参考；驱动仍来自 Valve |
| [AudioBridge](https://github.com/Lyten02/AudioBridge) | 共享 Rust 核心、Opus、iroh QUIC；手机与电脑双向音频 | WASAPI 输出到 VB-CABLE；Linux 则创建 PipeWire 虚拟源 | 可研究按录音需求启停手机麦克风、网络抖动与时钟偏差处理 |
| [PhoneMic](https://github.com/NLarchive/PhoneMic) | AudioRecord → localhost TCP → ADB forward → Python 桌面端；48 kHz 单声道 PCM16 | 接入已有 VB-CABLE 等虚拟音频设备 | 与当前 USB/ADB PCM 方案相似，协议和流程相对简单 |
| [UniMic](https://github.com/rndllb/UniMic) | 手机浏览器 getUserMedia → WSS → Python 接收端 | WinMM waveOut 播放到 VB-CABLE；Linux 使用 PipeWire/PulseAudio，macOS 使用 BlackHole | 说明手机端即便改成网页，Windows 的虚拟麦克风这一层仍需单独解决 |

AndroidMic 的 README 明确要求虚拟音频线缆；实际 Rust 代码调用 CPAL 的 supported_output_configs 和 build_output_stream，验证了“播放到既有设备”的实现。

- [AndroidMic README](https://github.com/teamclouday/AndroidMic/blob/5cf3962071a1502b0925022576d09f37bbfd0396/README.md)
- [AndroidMic player.rs](https://github.com/teamclouday/AndroidMic/blob/5cf3962071a1502b0925022576d09f37bbfd0396/RustApp/src/audio/player.rs)

AudioBridge 的 Windows 端代码分别查找 CABLE Input 与 CABLE Output，进一步核实了其 VB-CABLE 路径。

- [AudioBridge devices.rs](https://github.com/Lyten02/AudioBridge/blob/5c4ab342d70c39b57e2cbd3d2ec05ee98d5aad2a/crates/desktop/src/audio/devices.rs)

## MicYou 的近期变更与限制

2026-11-18 合并的 PR #394 将 Windows 默认驱动从 VB-CABLE 换成 Steam Streaming Microphone。2026-11-21 发布的 v2.2.3 又修复了两端格式不一致引起的异常音频问题。当前资源说明将两端配置成相同的双声道 48 kHz 32-bit PCM，并调整录音增益等设置。

其环回发生在 Steam Streaming Microphone 的播放端和录音端之间；不能把 Steam Streaming Speakers 当成同一条麦克风链路。

这条路线减少了用户手动安装 VB-CABLE 的步骤，但仍依赖 Valve 的专有驱动。MicYou 仓库的 LICENSE-SteamAudio.txt 明确写出没有获得 Valve 单独的再分发许可；该文件本身也不授予权利。因此不能把“别人仓库中打包了驱动”当成 OddlyMic 可以直接照搬分发的依据。

来源：

- [迁移 PR #394](https://github.com/MicYou-Dev/MicYou/pull/394)
- [v2.2.3 发布记录](https://github.com/MicYou-Dev/MicYou/releases/tag/v2.2.3)
- [驱动工作方式及来源](https://github.com/MicYou-Dev/MicYou/blob/1d7df165d4720345ef344bb890a196d223307f4a/tauri-app/src-tauri/resources/steam-audio/README.md)
- [Steam 驱动许可说明](https://github.com/MicYou-Dev/MicYou/blob/1d7df165d4720345ef344bb890a196d223307f4a/tauri-app/src-tauri/resources/LICENSE-SteamAudio.txt)
- [Rust 集成与安装实现](https://github.com/MicYou-Dev/MicYou/blob/1d7df165d4720345ef344bb890a196d223307f4a/tauri-app/crates/micyou-core/src/platform/steam_audio.rs)

## 可参考的开源驱动

### MicyWMD

[Mithronn/MicyWMD](https://github.com/Mithronn/MicyWMD) 基于微软 SimpleAudioSample。核查代码可见：adapter.cpp 的自定义 IOCTL 路径将用户态输入写入 UserPcmBuffer；minwavertstream.cpp 的录音路径从缓冲读取 PCM，并在欠载时补静音。

这与 OddlyMic 所需的“Rust 接收端 → PCM 注入 → Windows 录音端点”接近，适合作为实现参考。README 将项目定位为学习和研究，开发安装涉及测试签名；本次未验证其构建、安装、接口一致性或运行稳定性，不能视作成熟可直接分发的驱动。

- [IOCTL 写入](https://github.com/Mithronn/MicyWMD/blob/c5d2e11b734fea48d1ebfaf9f450e01fba6634df/Source/Main/adapter.cpp#L982)
- [录音缓冲读取](https://github.com/Mithronn/MicyWMD/blob/c5d2e11b734fea48d1ebfaf9f450e01fba6634df/Source/Main/minwavertstream.cpp#L1404)

### VirtualDrivers/Virtual-Audio-Driver

[项目 README](https://github.com/VirtualDrivers/Virtual-Audio-Driver) 标注 beta、需要测试签名，并宣称提供虚拟扬声器和麦克风。

但当前默认分支的 CMiniportWaveRTStream::WriteBytes 直接用 RtlZeroMemory 填充录音缓冲，即该路径输出静音。就所检查的版本而言，不能仅凭它提供设备名称，就认定它已实现 VB-CABLE 的完整音频转送功能。接入真实 PCM 仍需开发与验证。

- [核查的静音填充代码](https://github.com/VirtualDrivers/Virtual-Audio-Driver/blob/bb34fba15faf569a6ae9bdea360bc1cf4821354e/Source/Main/minwavertstream.cpp#L1392)

### 微软 SimpleAudioSample / SysVAD

[SimpleAudioSample](https://github.com/microsoft/Windows-driver-samples/tree/main/audio/simpleaudiosample) 是较精简的 C++ WDM/WaveRT 虚拟设备示例，可作为专用驱动的起点。[SysVAD](https://github.com/microsoft/Windows-driver-samples/tree/main/audio/sysvad) 展示更完整的音频设备模型。样例仍需补全 OddlyMic 的音频注入接口、缓冲与时钟处理，并完成测试和签名交付。

[Scream](https://github.com/duncanthrax/scream) 也是开源 Windows 虚拟音频驱动，但主方向是“Windows 播放设备 → 网络 PCM → 接收端”，与“手机 → Windows 麦克风”的方向不同，不能直接替换现有方案。

## 对 OddlyMic 的建议

1. 保留现有虚拟声卡输出作为可用后端。Windows 程序将 PCM 播放到虚拟线缆是有实际开源先例的路线，并非 OddlyMic 独有的临时办法。
2. 若目标是 WO Mic 式的一体安装与独立端点，新增专用 OddlyMic Microphone 驱动后端。以官方 SimpleAudioSample 为起点，参考 MicyWMD 的用户态 PCM 注入思路，独立审查实现。
3. 网络、加解密、DSP、缓冲策略、界面保持在 Rust 用户态。驱动只承担必要的设备与数据供给职责。
4. 将“去掉 VB-CABLE 依赖”与“无需安装任何驱动”分开定义。上述专用方案仍需安装驱动，只是由产品负责交付。Linux 的 PipeWire/PulseAudio 虚拟源不能原样套用到 Windows。
5. 不直接照搬第三方项目中的专有驱动包；实际选型需确认适用的集成、分发许可及正常 Windows 安全设置下的安装支持。

VB-CABLE 的播放端到录音端行为可在其[官方网站](https://vb-audio.com/Cable/)核对。其角色是音频路由驱动，网络传输协议与它相互独立。
