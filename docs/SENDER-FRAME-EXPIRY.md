# 发送线程暂停后的旧音频处理

Android 0.7.6（versionCode 18）在 Rust 发送器中加入 100 ms 本地期限。一次提交包含 480 个样本，也就是 10 ms PCM。原有三帧队列限制了积压的数量。如果采集和发送同时停顿，只有一帧的队列也能留住很久以前的音频。

## 复现

测试把实际提交的 1111 样本帧取出，等加密握手完成后放回队列，持有队列锁 160 ms，模拟工作线程不能取帧。随后提交 2222，Opus 另提交 3333。TCP 接收端检查解密后的全部样本，UDP PCM 和 Opus 检查首个数据包的采样位置。锁只用于构造测试交错。

旧实现的 TCP 首样本为 1111，两种 UDP 模式的首包位置均为 0。修复后 TCP 收到 2222，UDP PCM 和 Opus 首包从 480 开始，Opus 的 epoch 同样为 480。每条会话均只记一块丢弃、零次重连。见[原始失败](../evidence/history/android-v076/baseline/run.log)和[连续 12 轮复测](../evidence/history/android-v076/repeat.log)。

## 发送时机

`AudioSender::submit` 在取得队列锁之前记录单调时间，采样序号仍在锁内分配。等待到 99 ms 仍可发送，达到 100 ms 时丢弃。发送器在消费时检查时间，无需后台计时器。

| 路径 | 检查与后续处理 |
| --- | --- |
| TCP，包括 USB | 在加密前检查提交时间和静音代次。过期时不调用 `Session::send`，下一个有效帧沿用连续的记录序号。 |
| UDP PCM | 加密前和交给 socket 前均检查。采样位置保留缺口。加密后才发现过期时，已分配的 nonce 不复用。 |
| UDP Opus | 第一块在队列和编码器中的等待时间合并计算。拼包前发现旧半包过期时，丢弃旧块并用新块开始新 epoch。编码加密后再次检查两块中较早的提交时间。若已过期，两块一起丢弃，下次输入重置编码历史，防止旧包经预测或 FEC 带入新包。 |

例如，第一块在发送队列等待 80 ms，再在编码器等待 20 ms，满 100 ms 时只能保留新块。测试也覆盖编码前 99 ms、编码后 100 ms 的交错。已有的[相邻编码输入间隔](OPUS-CAPTURE-PAUSE.md)检查继续处理没有半包的停顿。

`dropped_frames` 按 10 ms 块累加，过期与静音变化重叠时同一块只计一次。开始握手后清空历史和静音切换清空队列的计数规则不变。该计数不能用来计算网络丢包率。丢弃本身不会触发重连，已有的会话超时和对端反馈检查仍然有效。

## 验证范围

计时从 Rust 收到完整帧开始，与 [Java 半帧组装](CAPTURE-FRAME-EXPIRY.md)和[接收端排队](UDP-RECEIVE-EXPIRY.md)分别计时。硬件样本可能更早产生。线程也可能在最后检查之后暂停。已经进入 TCP 加密、系统写缓冲或下游播放的音频无法撤回。端到端延迟和实际音质仍需真机测量。

复测可在专用 x86_64 Android 模拟器中运行 `scripts/test-rust-android.ps1`。核心回归包含 `expires_paused_queue`、`queue_time_and_pending_half_share_one_deadline` 和 `opus_expiring_during_encoding`。完整 APK 与构建记录见[验证记录](VERIFICATION.md)。
