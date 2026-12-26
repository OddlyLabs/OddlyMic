package dev.oddlymic;

import android.content.Context;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.concurrent.TimeUnit;

final class RootManager {
    private static final RootOperations OPERATIONS = new RootOperations(
            task -> new Thread(task, "OddlyMic-root").start());

    static RootOperations.Snapshot snapshot() { return OPERATIONS.snapshot(); }

    static boolean request(Context context, RootOperations.Action action) {
        Context application = context.getApplicationContext();
        return OPERATIONS.start(action, () -> {
            String operation;
            switch (action) {
                case INSTALL: operation = "install-report"; break;
                case DISABLE: operation = "disable-report"; break;
                default: operation = "status"; break;
            }
            return RootStatus.parse(operate(application, operation));
        });
    }

    private static String operate(Context context, String operation) throws Exception {
        if (android.os.Process.myUid() / 100000 != 0) throw new IllegalStateException("Root 守护目前仅支持 Android 主用户");
        // A timed-out su may still have a child. Never overwrite files it
        // could be reading when the user retries with a fresh operation.
        File staging = Files.createTempDirectory(context.getFilesDir().toPath(), "root-stage-").toFile();
        extract(context, staging);
        String result = run(context, "sh " + quote(new File(staging, "install-local.sh").getAbsolutePath()) + " " + quote(staging.getAbsolutePath()) + " " + operation);
        RootStatus.parse(result); // Retain diagnostics if the report is incomplete.
        // Keep failed/timed-out staging for diagnosis; clean a confirmed success.
        File[] files = staging.listFiles();
        if (files != null) for (File file : files) file.delete();
        staging.delete();
        return result;
    }

    private static void extract(Context context, File staging) throws IOException {
        for (String name : new String[]{"module.prop", "service.sh", "watchdog.sh", "watchdog-state.sh", "watchdog-control.sh", "uninstall.sh", "install-local.sh", "install-transaction.sh", "status.sh", "directory-exchange"}) {
            try (InputStream in = context.getAssets().open(name); OutputStream out = new FileOutputStream(new File(staging, name))) {
                byte[] buffer = new byte[8192];
                int count;
                while ((count = in.read(buffer)) != -1) out.write(buffer, 0, count);
            }
        }
    }

    private static String run(Context context, String command) throws Exception {
        File log = File.createTempFile("root-operation-", ".log", context.getCacheDir());
        Process process;
        try { process = new ProcessBuilder("su", "-c", command).redirectErrorStream(true).redirectOutput(log).start(); }
        catch (IOException failure) { throw new IOException("无法调用 su，请检查 Root 管理器是否已安装并允许 OddlyMic 授权", failure); }
        try {
            if (!process.waitFor(45, TimeUnit.SECONDS)) {
                process.destroyForcibly();
                throw new IOException("Root 请求超时，最终状态未知。请检查 Root 管理器授权，再点击检查守护状态；检查不会恢复安装事务");
            }
        } catch (InterruptedException failure) {
            process.destroyForcibly();
            Thread.currentThread().interrupt();
            throw new IOException("Root 请求被中断，最终状态未知，请重新检查守护状态", failure);
        }
        if (process.exitValue() != 0) throw new IOException("Root 请求未完成（退出码 " + process.exitValue() + "）。请检查管理器授权并重新检查守护状态；诊断日志保留在应用缓存中");
        // Bound memory even if a root manager emits unexpected output.
        try (InputStream input = new FileInputStream(log); ByteArrayOutputStream output = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[1024];
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (output.size() + count > 16_384) throw new IOException("Root 返回内容过长，无法确认守护状态");
                output.write(buffer, 0, count);
            }
            return output.toString(StandardCharsets.UTF_8.name());
        }
    }

    private static String quote(String text) { return "'" + text.replace("'", "'\"'\"'") + "'"; }
    private RootManager() {}
}
