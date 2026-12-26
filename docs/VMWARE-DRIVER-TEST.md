# VMware 驱动测试

VMware Workstation 中的 x64 Windows 10 2004+ / Windows 11 可以验证
OddlyMic 驱动安装、内核加载、音频端点、PCM 接口和系统录音。虚拟机的
调度和网络环境与实体电脑不同；延迟、长期稳定性仍须在实体机复测。

## 准备

1. 选定 Windows 测试虚拟机，关闭来宾系统后创建快照。若虚拟磁盘已经损坏，
   先完整复制磁盘、配置、NVRAM 和快照链；快照不能备份损坏的父磁盘。
2. 在来宾系统安装 VMware Tools。确认 Windows Audio 服务可用。
3. 仅在测试来宾中配置测试签名环境。Secure Boot 启用时，BCDEdit 可能拒绝
   testsigning；先确认虚拟机的启动设置和磁盘加密恢复要求。
4. 把 dist/OddlyMic-driver-x64-test.zip 解压至来宾的
   C:\OddlyMicTest\driver-x64。
5. 在宿主运行 scripts/build-driver-contract-test.ps1，将生成的
   target/driver-tests/OddlyMicDriverContractTest.exe 复制到来宾
   C:\OddlyMicTest；同时复制 scripts/test-driver-guest.ps1。

## 来宾内执行

测试辅助脚本拒绝在非 VMware 系统执行。无密码写入脚本；认证由 VMware
Tools 或测试人员进行。日志保存在 C:\OddlyMicTest\results。

    .\test-driver-guest.ps1 -Phase Inspect

确认测试启动配置后，管理员运行以下命令并手动重启来宾：

    .\test-driver-guest.ps1 -Phase EnableTestSigning

测试签名必须已经在当前启动中生效，脚本会检查实际 Code Integrity 标志。
已有测试环境无需重复设置或重启。在已登录的管理员桌面运行：

    .\test-driver-guest.ps1 -Phase InstallAndTest

使用 VMware Tools 自动执行时，也可以拆分权限：管理员进程在 Session 0
运行 `-Phase Install`，随后用当前已登录的普通测试用户，在桌面会话中运行
`-Phase SelfTest`。vmrun 的桌面测试需要 `-interactive`；安装时不加这个参数。
普通用户应使用自己可写的日志目录，例如：

    .\test-driver-guest.ps1 -Phase SelfTest -ResultPath "$env:USERPROFILE/Documents/OddlyMicTest/results"

账号凭据由本机 VMware Tools 调用提供，不写入项目或测试日志。

更新驱动时，安装器若返回 3010，辅助脚本停止后续自测并报告需要重启。
重启来宾后核对实际服务路径中的 SYS 版本和哈希与新包一致，再用普通用户
桌面会话执行 SelfTest。不要将“包安装成功”视作新内核模块已经加载。

安装前逐一核对包内 SHA-256 和固定的开发证书指纹；只在来宾证书库中
导入开发根和发布者证书。安装后执行接口验收及实际 WASAPI 合成音录音。
后续复测无需重新安装：

    .\test-driver-guest.ps1 -Phase SelfTest
    .\test-driver-guest.ps1 -Phase Diagnose

管理员可执行安装器签名回归测试：

    .\test-driver-guest.ps1 -Phase SignatureTest

该测试在结果目录创建包的副本，修改 INF 的发布者字符串，要求安装器在
注册设备或更新驱动前拒绝它。原安装包保留原样。开发包的有效可信签名
可能使 SetupVerifyInfFile 返回 FALSE 并给出
ERROR_AUTHENTICODE_TRUSTED_PUBLISHER；安装器仅额外接受这个已可信结果，
其余签名失败仍拒绝。

接口验收要求其他接收器及录音程序已经关闭，覆盖只读句柄、唯一写入者、
错误长度/版本/控制码、未录音时丢弃、STOP 和关闭句柄后的清理。合成音
验收只打开 OddlyMic Microphone，检查 440 Hz、幅度、停止静音及重新打开。
SelfTest 依次执行接口验收、直接 PCM、`driver-self-test --encrypted` 与
`driver-self-test --encrypted --udp` 自测。音频模式失败会记录并继续检查其他
模式，最终统一返回失败。加密测试使用实际发送器、接收器、自适应缓冲和原生输出后端，要求
400 帧发送/接收成功且发送队列未丢帧，再检验原生录音波形。它运行在来宾
loopback，不能代替真实无线网络或手机测试。
辅助脚本分别保存直接与加密合成音的 WAV 和驱动计数用于诊断；直接运行
`OddlyMic.exe driver-self-test` 默认只保留内存数据，显式添加
`--diagnostic-wav <新文件路径>` 才写入文件，不覆盖已有 WAV。
不能把编译成功或虚拟机启动成功记作录音验收通过。

### 延长音频回归与构建身份

`scripts/test-native-audio-guest.ps1` 可对指定 EXE 连续运行 native / TCP / UDP，
使用 `-Seconds 15` 或更长时间，`-Repetitions` 控制轮数。结果目录必须尚不存在。
建议传入 `-ExpectedClientSha256` 和 `-ExpectedDriver`（待测包中的 SYS），
脚本核对客户端哈希、运行中服务所指向的 SYS 哈希与版本，并要求桌面会话。
若安装要求重启，再传入 `-BootAfter`，值为安装完成时的 ISO 8601 时间（含时区）。
脚本要求系统最后启动时间晚于此时间；恢复挂起状态不等同于重启。
只检查磁盘文件哈希不能单独证明内存中已加载新版驱动。

每条路径保存独立 stdout / stderr、合成 WAV 和 WAV 哈希；`results.json`
包含已请求/已执行用例、系统启动时间、空闲内存/系统盘空间和驱动身份。
用例开始、结束均更新报告，正在运行时不会标为通过。单条路径超过
`Seconds + TimeoutMarginSeconds`（默认额外 30 秒）后终止本脚本启动的客户端，
确认退出后再继续其他路径；无法确认退出则停止组合测试，防止两轮录音重叠。
任何失败或超时均使最终报告失败，不用重试的成功覆盖既有记录。

2026-12-05 用户恢复宿主 VMware Authorization Service 和测试来宾后，
已执行默认 Rust 测试与三种录音自测。来宾 C: 一度无可用空间，使用临时
共享目录 OddlyMicLab 运行测试并把合成 WAV / 日志保存至宿主
`target/vm-lab`；仅共享这个专用测试目录。共享路径可以传入 `-PackagePath`
和 `-ResultPath`。修正驱动时间戳、重启并加入用户态多媒体调度后，三条路径
各有独立通过记录；组合测试中 TCP 曾失败，复测才通过，详情见 [验证记录](VERIFICATION.md)。

## Rust 默认测试

在宿主用 `cargo test --workspace --locked --offline --no-run --message-format=json`
编译，把输出中 `profile.test` 为 true 的测试 EXE 复制到来宾可读目录。该目录
中的 `tests.json` 为数组，每项包含 `file`（不含路径的文件名）和 `sha256`。
复制 `scripts/test-rust-guest.ps1`，在来宾执行：

```powershell
.\test-rust-guest.ps1 -TestPath C:/OddlyMicTest/rust-tests -ResultPath C:/OddlyMicTest/results-rust
```

辅助脚本验证 VMware 环境和每个 EXE 的 SHA-256，串行执行默认测试，并把
临时文件和 transcript 放入结果目录。不会运行标记为 ignored 的声卡测试。
接收端集成测试校验网络 PCM 到播放缓冲和 WAV 的逐样本一致性，不打开麦克风。

NAT 网络适合宿主发送合成音到来宾 IP。手机直连来宾需可达的局域网地址
（例如桥接网络）或明确配置的 NAT 转发；先完成本地驱动测试再联调手机。
