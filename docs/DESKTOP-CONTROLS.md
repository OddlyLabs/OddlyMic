# USB 与电脑音频控制

Windows 0.5.x 兼容 Android 0.4.0 / 0.5.0，沿用 TCP v1 / UDP v2 音频协议和驱动 ABI v1。

## USB 自动转发

1. 停止电脑接收，勾选 **USB / ADB automatic forwarding**。
2. 安装 Android platform-tools。自动查找依次检查 `ANDROID_HOME`、`ANDROID_SDK_ROOT`、当前用户 Android SDK 目录和 PATH；也可填写现有 `adb.exe` 完整路径并点击 **Apply ADB path**。
3. 手机用 USB 连接电脑、开启 USB 调试，亲自在手机上接受调试授权。选择这台手机。
4. 点击 **Start receiving**，再复制电脑配对码并在 Android 导入。邀请包含 `127.0.0.1`、TCP 模式和当前端口，Android 关闭自动发现。
5. 在手机点击开始连接。拔插后电脑约每两秒检查一次映射，恢复选定手机的转发；Rust 发送器继续使用已有重连逻辑。

这依赖已安装的 ADB 和已授权的设备；程序不会授予调试权限。选择列表包含 ADB 看到的设备（也可能包含无线调试设备），应选择 USB 连接对应的 serial。若 Windows 客户端运行在 VMware 内，手机必须连接到来宾的 ADB/USB 环境，宿主的 ADB 列表不会自动出现在来宾。

管理器通过 serial 找到当前 transport ID，用该 ID 操作 `reverse`。端口已有不同目标时明确报错，创建时使用 `--no-rebind`，保留其他端口；退出只尝试清理由本次管理器创建且仍匹配的映射。进程异常退出可能留下映射，下次会复用；ADB 不提供映射所有权令牌，其他工具在同一连接替换为完全相同目标时无法区分。

Windows 上每次 ADB 操作通常限时三秒，停止清理时每条命令限时 500 ms；超时结束的是本次 ADB 客户端，未调用 `adb kill-server`。stdout/stderr 使用可用字节轮询，避免继承管道的后台进程让 UI 退出等待无期限延长；单流超过 64 KiB 会报错，避免使用被截断的设备清单。

命令行示例：

```powershell
./dist/OddlyMic.exe receive --bind 127.0.0.1:48763 --native-driver --key-file ./pairing.key --usb-serial PHONE_SERIAL --adb D:/Android/Sdk/platform-tools/adb.exe
```

USB 只支持 TCP；CLI 不允许同时使用 `--udp` / `--discoverable`。`scripts/usb-connect.ps1` 仍可用于一次性手动设置。

## 增益、静音与电平

- **Gain %**：0–300%，100% 为原始幅度。增益变化在一个 10 ms 帧内平滑；超出 PCM16 范围时饱和截断，并累计显示削波样本数。它不是自动增益控制或降噪。
- **Mute on this PC**：处理后输出为全零并使待播放缓冲失效。连接与手机采集继续；已交给音频设备的样本无法撤回，不能承诺点击瞬间声学静音。
- 输入电平为本帧原始 PCM 峰值，输出电平为处理后峰值。手机已静音时，电脑输入也是零。
- 显式 CLI `--wav` 保存的是处理后的声音，同样受电脑增益/静音影响。GUI 不默认保存音频。
- 增益和静音保存在本地设置，启动接收前就生效；临时文件写入并同步完成后替换旧设置，写入失败会显示错误并保留上次完整文件。

```powershell
./dist/OddlyMic.exe receive --native-driver --key-file ./pairing.key --gain 150
./dist/OddlyMic.exe receive --key-file ./pairing.key --wav ./explicit-recording.wav --muted
```

## 输出设备恢复

GUI 与 CLI 在输出设备暂时不可用或异步报错后，保持网络接收，每两秒尝试重新打开同一输出。成功时旧缓冲失效，恢复使用新收到的音频。CLI 同时指定 WAV 时，输出失败期间录音仍继续。此机制不自动改选其他扬声器/麦克风设备。

验证记录见 [VERIFICATION.md](VERIFICATION.md)。USB 映射逻辑和真实 ADB 子进程超时测试，不能替代实体手机的 USB 拔插验收。

## 原生输出诊断（0.5.1）

原生麦克风后端按队列实际缺口补入 PCM，补齐目标为 20 ms；这不是从手机到会议软件的总延迟。界面显示本次输出观察到的缺失/丢弃样本、最长供音更新间隔和超过 10 ms 的次数。长时间没有录音应用使用麦克风，不计为供音延迟。

合成音自测新增 `--seconds 4..300`，默认仍为四秒。它检查每个稳态秒的幅度、过零数和相邻样本突变，并保持停止静音及写入者重开的检查。示例在指定 VMware 来宾内运行：

```powershell
./OddlyMic.exe driver-self-test --encrypted --seconds 60 --diagnostic-wav ./tcp-60s.wav
./test-native-audio-guest.ps1 -Client ./OddlyMic.exe -ResultPath ./new-results -Seconds 15
```

`scripts/test-native-audio-guest.ps1` 依次检查直接 PCM、TCP、UDP，任何一条失败都会使整体失败，同时保留其他路径的结果。保存的 WAV 仅含自测合成音；它不打开实体麦克风。

## 可选 Opus（Android 0.6.0 / Windows 0.6.1 候选）

两端停止连接后，电脑和手机都选择 UDP 和 Opus，再重新连接。旧设置默认继续使用 TCP；USB 自动转发使用 TCP。配对码和发现回复包含明确的模式，Opus 不会自动回退到 PCM。CLI 的 `--opus` 与 `--udp` 互斥，分别代表 UDP Opus 和 UDP PCM。

电脑仍在解码后应用增益、静音和 WAV 写入。Opus 的 lost / FEC / PLC 按 20 ms 网络包计数，frames / sent 仍按 10 ms 音频块计数；不能直接用两组计数相减估算丢帧。恢复计数不代表音质或延迟验收通过，详见 [协议 v3](PROTOCOL-V3.md)。

在指定 VMware 中，可显式加入 Opus 原生输出检查；脚本原默认三条路径保持不变：

```powershell
./test-native-audio-guest.ps1 -Client ./OddlyMic-0.6.1.exe -ResultPath ./opus-results -Modes opus -Seconds 15
```

此命令尚待指定 VMware 实际运行验收。Windows 0.6.1 修复两种 UDP 模式在长断流重新预缓冲时接受旧音频的问题：重同步起点固定，起点之后继续排序。共享源码的恢复边界、旧播放缓冲清除和 WAV 一致性回归已在 Android 模拟器通过；不含 Windows 音频设备或驱动验收。
