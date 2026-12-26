# OddlyMic Microphone：Windows 驱动开发包

当前是已构建、带开发测试签名的 x64 原型，目标 Windows 10 2004+ / Windows 11。
已在指定 VMware Windows 11 中加载。12 月 5 日，0.3.0.0 驱动与 0.3.0
客户端的直接 PCM、加密 TCP、认证 UDP 合成音录音、停止静音和写入者重开
各有独立通过记录；ABI 通过。组合运行中 TCP 曾失败，独立复测通过，
高负载与长期稳定仍未确认。Driver Verifier、休眠恢复和会议应用兼容性仍待验收。
测试签名不是微软生产签名，当前包不具备普通用户一键安装的发布条件。

2026-12-07 新驱动 **0.3.3.0 候选** 保存在 `target/driver-v033/package`，不替换
通用交付。它使用私有采样历史并在 GetReadPacket 时发布完整包，避免后续采样
改写系统正在读取的包，并让重置、暂停恢复后的未发布旧包和半包失效。
可移植算法在 Android 模拟器通过，Windows 加载、原生
合成录音和长期稳定性仍待指定 VMware 验收；不能沿用上述旧版的通过记录。

## 构建与本地测试

依赖 MSVC 14.44、Windows SDK 10.0.26100.0，以及固定版本 NuGet
Microsoft.Windows.WDK.x64 10.0.26100.6584。构建脚本可用参数指定工具目录。

在项目根目录执行：

    ./scripts/build-driver.ps1 -RestoreWdk
    ./scripts/test-driver.ps1 -BuildOnly
    ./scripts/sign-driver-test.ps1
    ./scripts/package-driver.ps1

输出在 dist/driver-x64。WDK 只存放于 .tools；源码来源、修改范围与 MS-PL
许可见 NOTICE.md 和 LICENSE。Rust 应用保留 MIT 许可。

当前开发按用户要求仅在 VMware 运行测试。宿主使用
`./scripts/test-driver.ps1 -BuildOnly` 编译，把生成的
`target/driver-tests/pcm-ring-test.exe`、`capture-buffer-test.exe` 与
`capture-epoch-test.exe` 传入来宾执行。
未传 `-BuildOnly` 的脚本会先要求 VMware 来宾环境，避免在宿主误运行测试。
0.3.0.0 修正捕获包的时间戳，使其指向首个样本；包含首包、回调迟到与
32 位包号回绕回归，接口 ABI 仍为 1。

签名脚本把不可导出的开发私钥保存在当前用户 My 证书库，公开证书随包分发。
它不导入信任根，不改启动设置，也不安装驱动。再次 build-driver 会生成新的
未签名 SYS/CAT，分发前必须重新执行 sign-driver-test。

## 在隔离的 Windows 测试系统验证

先为测试系统创建快照。测试系统须已配置允许加载测试签名驱动，并信任包内
的 OddlyMic-Development.cer。Secure Boot 下的普通生产环境不能靠这个开发
证书替代微软签名。测试启动配置可能需要重启；本项目没有自动修改主机设置。

打包脚本将接收端一起放入 OddlyMic-driver-x64-test.zip。把压缩包解压到测试
系统，先核对证书公钥指纹与 manifest.json 一致。在管理员终端中，仅在你
指定的测试系统上导入开发证书：

    certutil -addstore Root .\OddlyMic-Development.cer
    certutil -addstore TrustedPublisher .\OddlyMic-Development.cer

然后执行：

    .\OddlyMicDriverSetup.exe install
    .\OddlyMic.exe driver-status
    .\OddlyMic.exe driver-self-test
    .\OddlyMic.exe driver-self-test --encrypted
    .\OddlyMic.exe driver-self-test --encrypted --udp

安装器仅匹配 ROOT\OddlyMic，校验 INF 的签名信任，按需创建 root 设备，
安装驱动并检查设备启动状态。它不会修改其他音频设备。新建实例安装失败时
会尝试移除该实例；重启待完成的安装返回 3010，不做自动回滚。收到 3010
须先重启测试系统再验收，不能以仍在运行的旧驱动状态判断新版已经加载。

driver-self-test 只打开名称包含 OddlyMic Microphone 的录音端点，发送四秒
440 Hz 合成音，检查频率、幅度、停止后的静音和写入句柄重开。`--encrypted`
使用实际 AudioSender、Receiver 和原生输出后端，经来宾本机加密 TCP 与
自适应缓冲进入同一个端点；额外加 `--udp` 改用认证 UDP 与乱序恢复。
它不代表真实无线网络或手机验证。默认数据只
保存在内存，显式 `--diagnostic-wav <新文件路径>` 才保存合成 WAV，拒绝覆盖。
每条路径均须取得实际 PASS，不能以直接 PCM 的结果代替加密完整链路结果。

测试通过后，在桌面界面选择 OddlyMic Microphone；也可运行：

    .\OddlyMic.exe receive --native-driver --key-file .\pairing.key

默认 TCP 兼容旧 Android 协议和配对密钥；UDP 需要两端使用 0.3.0 并选择
相同传输模式，接收命令加 `--udp`。录音应用选择 OddlyMic Microphone。
停止测试接收端后，可用下面的命令移除设备：

    .\OddlyMicDriverSetup.exe remove

remove 保留 Driver Store 中的包供回滚。完整移除应先核对系统列出的对应
oemNN.inf，再用 pnputil 删除那个包；不要删除其他音频驱动。测试完成后可按
manifest.json 的指纹删除测试系统中的开发证书信任。

## 还需执行的验收

- 定位间歇性断续，完成多种负载下的重复稳定性验收与手机原生端点联调。
- 用户态异常退出、重复启动停止、关闭句柄后重连，均不回放旧音频。
- 随版本变更回归已通过的权限/ABI 错误、奇数字节、超长写入、第二写入者及只读句柄检查。
- 多个共享模式录音应用、音频服务重启、睡眠唤醒、设备禁用启用与卸载重装。
- 长时间手机传输、队列与时钟统计、丢包和重连；Driver Verifier 与目标系统兼容性。

接口规格见源码中的 docs/DRIVER-ABI.md 或包内 DRIVER-ABI.md。生产发行仍需正式签名、安装回滚和兼容测试。
