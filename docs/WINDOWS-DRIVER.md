# Windows 虚拟麦克风路线

OddlyMic 0.3 使用既有专用驱动原型和 Rust 输出后端。驱动基于微软 SimpleAudioSample，使用 PortCls/WaveRT 呈现一个 48 kHz 单声道 PCM16 捕获端点；Rust 经本地 PCM 接口写入数据。默认 TCP 与可选 UDP 在用户态认证、解包并还原 PCM，驱动不解析网络数据。原有 CPAL/WASAPI 到 VB-CABLE 的后端继续可用。

仓库不包含第三方驱动二进制，也不自动安装驱动、不关闭 Secure Boot、不启用测试签名。驱动的许可、安装、费用条件以供应商为准。

源码位于 drivers/windows；[驱动说明](../drivers/windows/README.md)记录构建、测试安装和自测命令，[接口规格](DRIVER-ABI.md)定义控制码、版本、长度、所有权和状态。开发测试签名包已在指定 VMware Windows 11 来宾安装、加载。12 月 5 日修正包首采样时间戳，升级驱动至 0.3.0.0，并给 Windows 音频线程接入系统多媒体调度。原生、TCP、UDP 三条合成音录音路径已有独立通过记录，ABI 通过；组合运行曾出现 TCP 波形失败，独立复测通过，尚不能确认高负载稳定。具体日志与边界见[验证记录](VERIFICATION.md)。要发布独立端点产品，还需要完成：

1. 定位间歇性断续并完成不同负载下的重复稳定性验收，再联调实体手机的 TCP / UDP → 原生端点链路。
2. 扩展设备移除、电源转换、多录音应用及持续反复启停验收。
3. 在隔离测试机运行 Driver Verifier、长时间传输、安装升级与回滚。
4. 完成 INF、设备安装/卸载、HLK/适用测试与正式签名、分发许可。

Windows 10/11 的驱动签名要求见[微软文档](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-requirements--windows-vista-and-later-)。当前采用 Rust 用户态和 C++/WDK 内核层；自签名开发证书不能替代生产发行所需的微软签名。当前原型目标为 x64 Windows 10 2004+ / Windows 11，未验证 Windows ARM64。

