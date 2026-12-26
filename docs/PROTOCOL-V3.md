# UDP Opus v3（当前 Android 0.7.5 / Windows 0.7.3 候选）

v1 TCP PCM 和 v2 UDP PCM 保持原有格式与默认设置。v3 必须由两端明确选择：配对码 `ODDLYMIC1|opus|…`，认证发现类型 3，桌面 CLI `--opus`；不得自动降级。旧版本不认识 `opus` 时应拒绝。USB / ADB 仍使用 TCP。

## 编解码配置

48 kHz、单声道，采集继续按 480 样本（10 ms）提交，共享核心将两个连续块编码成一个 960 样本（20 ms）Opus 包。候选参数为 VOIP、Voice、32,000 bit/s、约束 VBR、复杂度 5、inband FEC、预期丢包率 10%、关闭 DTX。预期丢包率是编码器配置，不是测得的网络丢包率。FEC 是否存在由 Opus 实际包内容决定，不能由开关推断。

依赖锁定 `opus 0.4.0`、`opusic-sys 0.7.9`，静态编译其附带 libopus 1.6.1；DRED/OSCE 未启用。许可证随 APK assets 和候选 ZIP 附带。构建需要 CMake、Ninja 和目标平台编译器；脚本支持 Android SDK CMake 或 Visual Studio CMake 安装。

## 会话与包格式

延用 v2 的 NNpsk0、TCP 控制/认证端口交换、双向 ready、500 ms 心跳、3 s 存活检测、完整操作期限和可取消 TCP I/O，但 Noise prologue 为：

`OddlyMic/v3/udp-opus/48000/mono/960/epoch-mute`

prologue 不匹配时认证失败，不能把 PCM 当作 Opus。每次重连创建新的 Noise 会话和新编解码器。

UDP 外层为 8 字节大端 nonce，后面是 Noise AEAD 密文与 16 字节认证标签。nonce 高位为媒体域，其余位为单调发送序号；每次加密占用一个序号，即使后续发送失败也不重用。128 包重放窗口仅在认证与结构验证成功后推进。密文的明文如下：

| 偏移 | 长度 | 内容 |
| --- | --- | --- |
| 0 | 1 | 类型 3 |
| 1 | 8 | capture_sample，大端采集样本序号 |
| 9 | 8 | epoch，大端本次编码器状态起点样本序号 |
| 17 | 1 | 0=正常，1=静音；其他值拒绝 |
| 18 | 1–400 | 单个 20 ms、单声道 Opus 帧 |

完整 datagram 最大 442 字节。时间戳必须在 u64 安全范围内，epoch 对齐 480 样本，capture_sample 不早于 epoch，且相对 epoch 对齐 960 样本。验证 Opus 包结构、声道数和时长后才更新重放窗口。编码器不接受倒退的采集时钟。

## 排序、丢包与状态切换

- Windows 0.7.3 对每个待解码包从首次入队起计时。满 100 ms 时跳过最靠后的过期位置及此前的所有位置，清理播放缓存、重置解码器并重新预缓冲 20 ms。跳过的位置不做 PLC/FEC。切换 epoch 前先处理过期，拒绝起点与已播放或放弃区间重叠的代次。见[接收恢复](UDP-RECEIVE-EXPIRY.md)。
- 先认证并排序压缩包，再调用有状态解码器。启动/缺包最多等待 20 ms 的排序时间；窗口至多 5 个 20 ms 位置（100 ms）。这不是端到端延迟指标。
- 仅有后续包证明缺口存在时才补偿。紧邻的下一包带 LBRR 时，用该包 FEC 解出缺失的 960 样本，再正常解出下一包。否则调用 960 样本 PLC；连续缺包的前几包也使用 PLC。
- 没有后续包时不无限合成音频，既有输出缓冲耗尽后补静音；音频和心跳超时结束会话。FEC 无法保证恢复所有丢包。
- 长缺口清空待解码包、重置解码器并重新预缓冲，不输出大量历史补偿音频。丢弃迟到包、重复时间戳和旧 generation；已输出的采集时钟不能后退。
- Windows 0.6.1 固定长缺口重同步的最早接收位置：重新预缓冲期间，该起点之前的迟到包仍被丢弃，不能重新引入已放弃的音频或使后续包触发额外重同步。起点之后继续排序；首次启动和切换到新 epoch 时仍允许新代次内的启动乱序。
- 发送队列断档、静音/取消静音时，丢弃不完整的半包并重置编码器。新 epoch 放在每个后续包中，因此首个新包丢失也能传递重置边界。接收端见到新 epoch 清空旧包/播放缓冲，并重置解码器；不得跨 epoch FEC。
- Android 0.7.3 还在编码器相邻合法输入间隔达到 100 ms 时执行相同重置，即使采样序号仍连续。旧半包计入 discarded/dropped_frames；完整包后的停顿仅重置历史与 epoch，不虚增丢弃数。该间隔是本地调用观察，不是硬件采样时间或端到端上限，详见 [Opus 停顿恢复](OPUS-CAPTURE-PAUSE.md)。
- Android 0.7.6 从 Rust 提交时刻起计算本地等待时间。第一块满 100 ms 时丢掉旧半包，以新块重建 epoch。若编码或加密后任一块已经过期，丢弃两块并在下次输入时重置历史，已用的媒体 nonce 不复用。见[发送期限](SENDER-FRAME-EXPIRY.md)。
- 静音数据在编码前置零，接收端按已认证的静音标志强制输出精确零，避免预测状态、FEC 或 PLC 残留。已经交给音频设备的旧音频无法撤回；对端尚未收到静音边界时也无法预知本地操作。
- 结构有效但解码失败时，计入 decode_errors，当前 20 ms 输出零并重置解码器。FEC/PLC 计数仅记录成功的对应解码调用。

播放/增益/静音/WAV 接口仍接收两个 480 样本块。`frames`/`sent`/`dropped_frames` 继续以 10 ms 块计数；Opus 模式的 lost/reordered/late/FEC/PLC 以 20 ms 网络包计数。`frames` 包括通过认证及结构校验、但随后因迟到被时间轴丢弃的音频块，不等于已播放量。`lost` 包含补偿的缺口和重同步放弃的采集位置，也可能源于发送队列丢弃，不是独立测得的链路丢包率。epoch 清除和长缺口记 resyncs；这些计数不能证明无波形断点。

## 验证边界

自动测试使用合成信号，不打开麦克风。覆盖认证篡改、跨会话重放、模式不匹配、排序与直接解码的一致性、真实 LBRR/PLC、丢包后迟到、长缺口、静音及采集断档、JNI 与生产接收链路。Android 模拟器可以验证共享算法和用户态接收源码；Windows 音频设备/驱动加载必须在指定 VMware 验证。候选参数尚需实体手机/AP 的音质、延迟、CPU、耗电、弱网和长时间测试，TCP 默认值不变。

API 依据：随固定依赖分发的 `opus/include/opus.h`（opus_decode、opus_packet_has_lbrr）和 `opus/include/opus_defines.h`（OPUS_SET_INBAND_FEC、OPUS_SET_PACKET_LOSS_PERC），以及 `opus` wrapper 源码。官方入口：<https://opus-codec.org/docs/>。
