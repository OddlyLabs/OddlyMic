package dev.oddlymic;

import java.util.HashMap;
import java.util.Map;

/** A single read-only observation. It is never a promise of future liveness. */
final class RootStatus {
    private static final String HEADER = "ODDLYMIC_ROOT_STATUS_1";
    enum Health { BUSY, RECOVERY_PENDING, REMOVAL_PENDING, NOT_INSTALLED, DISABLED, RUNNING, NOT_RUNNING }
    final boolean busy, installed, enabled, disabled, removalPending, running;
    final String version, transaction;

    private RootStatus(boolean busy, boolean installed, String version, boolean enabled,
                       boolean disabled, boolean removalPending, boolean running, String transaction) {
        this.busy = busy; this.installed = installed; this.version = version; this.enabled = enabled;
        this.disabled = disabled; this.removalPending = removalPending; this.running = running;
        this.transaction = transaction;
    }

    static RootStatus parse(String output) {
        if (output == null || output.length() > 16_384) throw invalid();
        String[] lines = output.trim().split("\\r?\\n", -1);
        int header = -1;
        for (int i = 0; i < lines.length; i++) {
            if (HEADER.equals(lines[i])) {
                if (header != -1) throw invalid();
                header = i;
            }
        }
        if (header == -1) throw invalid();
        Map<String, String> fields = new HashMap<>();
        for (int i = header + 1; i < lines.length; i++) {
            int equals = lines[i].indexOf('=');
            if (equals < 1 || fields.put(lines[i].substring(0, equals), lines[i].substring(equals + 1)) != null) throw invalid();
        }
        if ("busy".equals(fields.get("state")) && fields.size() == 1)
            return new RootStatus(true, false, "unknown", false, false, false, false, "none");
        if (!"ready".equals(fields.remove("state")) || fields.size() != 7) throw invalid();
        String version = fields.remove("version"), transaction = fields.remove("transaction");
        if (version == null || !version.matches("[0-9A-Za-z.+_-]{1,32}")) throw invalid();
        if (!"none".equals(transaction) && !"staging".equals(transaction) &&
            !"switching".equals(transaction) && !"committed".equals(transaction)) throw invalid();
        boolean installed = flag(fields, "installed"), enabled = flag(fields, "enabled"),
                disabled = flag(fields, "disabled"), removal = flag(fields, "remove"), running = flag(fields, "running");
        if (!fields.isEmpty()) throw invalid();
        return new RootStatus(false, installed, version, enabled, disabled, removal, running, transaction);
    }

    private static boolean flag(Map<String, String> fields, String key) {
        String value = fields.remove(key);
        if ("1".equals(value)) return true;
        if ("0".equals(value)) return false;
        throw invalid();
    }

    Health health() {
        if (busy) return Health.BUSY;
        if (!"none".equals(transaction)) return Health.RECOVERY_PENDING;
        if (removalPending) return Health.REMOVAL_PENDING;
        if (!installed) return Health.NOT_INSTALLED;
        if (disabled || !enabled) return Health.DISABLED;
        return running ? Health.RUNNING : Health.NOT_RUNNING;
    }

    String describe() {
        switch (health()) {
            case BUSY: return "另一项 Root 操作正在进行，请稍后重新检查。";
            case RECOVERY_PENDING: return "有待处理的安装事务。再次安装或禁用守护可尝试恢复；检查本身不会修改模块。";
            case REMOVAL_PENDING: return "模块已标记移除，请在 Root 管理器中确认移除状态。";
            case NOT_INSTALLED: return "未检测到已安装的 Root 守护模块。" + (running ? "仍检测到匹配进程，请检查 Root 管理器。" : "");
            case DISABLED: return "模块 " + version + " 已禁用。" + (running ? "仍检测到守护进程，可再次禁用并检查。" : "");
            case RUNNING: return "模块 " + version + " 已启用，本次检查检测到守护进程。";
            default: return "模块 " + version + " 已启用，但本次检查未检测到守护进程。可重新安装并检查启动结果。";
        }
    }

    private static IllegalArgumentException invalid() {
        // Never echo untrusted shell output or configuration into a status error.
        return new IllegalArgumentException("无法识别守护状态，不能据此判断是否运行");
    }
}
