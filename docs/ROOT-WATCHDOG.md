# Root 守护时序与进程控制

Root 0.2.0 / Android 0.5.1 建立了下述时序与进程控制；后续 Root 0.3.0 / Android 0.5.2 新增安装失败恢复、操作锁和启动确认，见 [ROOT-INSTALLATION.md](ROOT-INSTALLATION.md)。通用交付仍保留此前版本，本轮未安装 Root 模块。所有实际安装、su 授权、重启和锁屏行为仍须在已授权 Root 真机验收。

## 心跳与恢复

`watchdog-state.sh` 是生产循环与测试共用的纯时序逻辑。APK 的数字心跳仅作为变化标记，保持旧版本兼容。守护用 `/proc/uptime` 计算经过时间；系统日期前移或后退不会直接触发恢复或延长冷却。

- 每五秒检查一次；连续超过 25 秒未观察到有效变化，才尝试恢复。
- 首次启用、首次解锁或从停止状态重新激活后，先建立观察基线。
- 两次恢复至少相隔 60 秒；禁用再启用不绕过已有冷却。
- 无效时钟暂停恢复并重建基线；时钟倒退时重新建立冷却。
- boot 未完成、模块禁用或 `desired` 不是 `on` 时不恢复。恢复前再次读取停止意图。

恢复仍通过可见 Activity 启动已有 microphone 前台服务，不隐藏通知、不授予录音权限、不改 SELinux。调整 OOM 优先级不能保证进程永久存活。Root 行为受系统和管理器影响，脚本测试不能替代这些运行验收。

## APK 内升级

旧 shell 已解析的循环不会因磁盘脚本被覆盖而自动换成新逻辑。`install-local.sh` 先检查完整文件集，再通过 `watchdog-control.sh` 核对 PID、shell 类型和实际脚本参数，发送 TERM，等待旧守护释放锁。十秒内未退出就返回失败，模块文件不替换；不升级为强制杀死。

识别支持 `sh/ash/mksh/bash SCRIPT` 及 `busybox sh/ash SCRIPT`。仅有后续参数包含相同路径、`sh -c`、无关进程或无效 PID 都不作为停止对象。首次安装没有 PID 文件也能继续。安装不改 APK 的 `desired`，用户已停止时仍保持停止意图。

Magisk 的模块脚本运行于 BusyBox ash standalone 环境，参考 [Magisk 官方指南](https://topjohnwu.github.io/Magisk/guides.html)（2026-12-06 核对）。本轮测试包含 Android shell 与从官方 Magisk v31.1 APK 提取的 BusyBox；只运行普通权限临时脚本，不安装该 APK 或 Root。来源与哈希记录在 `target/root-v02-tools/provenance.json`。

## 可复现回归

`scripts/test-root-watchdog.sh` 调用真实时序逻辑，覆盖日期跳变对应的心跳、冻结/缺失心跳、激活、冷却、长间隔和异常时钟。`scripts/test-root-watchdog-control.sh` 验证生产 argv 解析与真实临时进程，覆盖首次安装、过期 PID、无关进程、正常退出和拒绝退出。

将上述测试及两个 helper 推送到 Android 的独立临时目录，然后运行：

```sh
sh /data/local/tmp/TEST/test-root-watchdog.sh /data/local/tmp/TEST
sh /data/local/tmp/TEST/test-root-watchdog-control.sh /data/local/tmp/TEST /data/local/tmp/TEST/new-cases
# 官方 BusyBox 的单独可执行文件，不能指向未知来源的二进制：
ASH_STANDALONE=1 /data/local/tmp/TEST/busybox sh /data/local/tmp/TEST/test-root-watchdog-control.sh /data/local/tmp/TEST /data/local/tmp/TEST/new-busybox-cases
```

每次进程测试要求全新的 cases 目录。测试只操作自己创建的进程，不调用 su、am 或录音 API，不修改设备日期。使用 `scripts/verify-root-packages.ps1 -Apk PATH -ModuleZip PATH` 核对 APK/ZIP 中每个模块文件与源码的 SHA-256，防止测试完成后交付旧脚本。详细结果见 [VERIFICATION.md](VERIFICATION.md)。

Root 0.3.0 已加入复制失败保留旧版、切换/启动失败回滚及下次操作恢复中断事务。仍需实际 Root 安装/升级、用户停止与恢复竞争、权限撤回、管理器禁用/移除、开机首次解锁与锁屏恢复验收。

Root 0.4.0 将 APK 升级切换改为完整目录原子交换；模块启动入口在同一操作锁内先恢复事务，再启动恢复后版本。禁用意图在事务内标记，回滚中断不会重新启用已禁用的模块。守护时序、权限、通知和 desired 语义未改。新模块 ZIP 限 ARM64，目录辅助程序的实际 ARM64/SELinux 行为及真正开机仍待验收，详见 [ROOT-INSTALLATION.md](ROOT-INSTALLATION.md)。
