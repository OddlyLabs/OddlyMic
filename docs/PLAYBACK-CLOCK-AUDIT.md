# 播放时钟与发现迁移验证

2026-12-08，在 Android 0.7.1 / Windows 0.7.0 源码基线上扩展自动测试。本轮没有修改产品音频算法、协议或版本；针对已有实现补充更长的虚拟时钟、波形与明确配置旧地址时的自动发现恢复证据。Windows 运行仍限定指定 VMware。

## 虚拟时钟

生产 `PlaybackBuffer` 逐样本运行，输入使用每包 1 或 2 个 480 样本块，分别对应 10 毫秒 PCM 和 20 毫秒 Opus 解码后的成批到达。丢包与编解码不在这个模型中，输入抖动固定为 0–3 毫秒的确定性序列。每个输入样本和输出样本各自按其时钟推进，没有真实录音、播放或等待。

| 场景 | 模拟时长 | 已观察结果 |
| --- | --- | --- |
| 10 / 20 毫秒成批到达，-1000 / 0 / +1000 ppm 时钟偏差 | 6 组 × 30 分钟 | 起始预缓冲后无意外静音，硬丢弃和欠载均为 0；最终补偿与设定值差小于 44 ppm |
| 20 毫秒成批到达，中途切换 ±1000 ppm 的方向 | 2 组 × 10 分钟 | 无意外静音或硬丢弃；最小队列分别为 349、104 样本；最终补偿误差小于 62 ppm |
| 1000 Hz 合成正弦，10 / 20 毫秒成批到达，±1000 ppm | 4 组 × 5 分钟 | RMS 7060.95–7060.97；频率 998.993–1001.020 Hz（源时钟也有设定偏差）；最大相邻 PCM16 差 1305–1307，无硬拼接跳变 |
| 偏差收敛后断流、重新预缓冲、显式重连清空 | 2 分钟后中断 | 一次缺流计一次欠载；估计时钟归零，新会话不输出旧样本，重新积累预缓冲后输出新值 |

合计约 **222 分钟虚拟音频**。4 项显式长时测试在 Android x86_64 模拟器中以 release 模式执行，用时约 9 秒。这不是连续 222 分钟的设备运行，也不是音质、CPU/耗电、真实调度或端到端延迟测量。最小队列只剩 104 样本的场景表明余量有限，不能由此声称可容忍更多抖动。没有将未知的物理音频断续原因归结为该模型。

测试文件：[playback_clock.rs](../crates/oddlymic-core/tests/playback_clock.rs)。长时检查默认标为 ignored，避免每次调试构建运行完整模型；专用脚本必须显式执行并核对四项全部通过，不能把忽略视作成功。

```powershell
./scripts/test-playback-clock-android.ps1 -Serial emulator-5590 -Sdk D:/Android/Sdk -AdbServerPort 5048 -Evidence target/new-clock-run
```

脚本仅接受 x86_64 Android 模拟器，交叉编译且冻结测试二进制，保留 SHA-256 和输出；已有证据目录会被拒绝覆盖。宿主只负责构建，不运行 Windows 测试程序。

## 明确旧地址时的发现迁移

原有 TCP/UDP 测试覆盖不填手动地址的自动发现。本轮新增真实套接字回归：发送器配置旧音频地址和认证发现地址，在初次成功连接后，把发现服务切到另一个接收端口。TCP、UDP PCM、UDP Opus 均重新发现并握手连接到新端口，保持发送端静音，播放端检查精确全零；手动取消静音后出现非零合成样本；停止后再次输出全零，解码错误为 0。

此项与原有接收、播放、增益、WAV、时间轴和停止检查共 **19 项**通过，执行的是 Android 上的共享生产接收源码。测试模拟音频端口迁移，未测试真实 DHCP 地址变化、AP 切换、广播过滤、Windows 网卡或音频设备。

## 证据

目录：`target/playback-clock-audit/`。

- [最终虚拟时钟运行](../evidence/history/playback-clock-audit/final-clock/run.log)、[脚本结果和二进制哈希](../evidence/history/playback-clock-audit/final-clock/result.json)。
- [19 项接收链路回归](../evidence/history/playback-clock-audit/receiver-run.log)。
- [Windows 全 targets Clippy](../evidence/history/playback-clock-audit/clippy-windows.log)、[Windows 测试只编译](../evidence/history/playback-clock-audit/windows-test-build.log)。
- 初始 2 项和扩展 4 项的运行、源码与测试二进制均保留；最终脚本显式执行 ignored 项，未隐藏失败。

实体手机/Windows 音频链路、真实网络切换、长期运行、Root、电源生命周期与完整产品验收仍开放，见 [路线图](ROADMAP.md)。
