package dev.oddlymic;

import java.util.concurrent.Executor;

/** Process-local operation state; contains no Activity, views or saved credentials. */
final class RootOperations {
    enum Action { CHECK, INSTALL, DISABLE }
    interface Task { RootStatus run() throws Exception; }

    static final class Snapshot {
        final Action action;
        final boolean busy;
        final long finishedAt;
        final RootStatus result;
        final String error;

        Snapshot(Action action, boolean busy, long finishedAt, RootStatus result, String error) {
            this.action = action;
            this.busy = busy;
            this.finishedAt = finishedAt;
            this.result = result;
            this.error = error;
        }
    }

    private final Executor executor;
    private volatile Snapshot snapshot = new Snapshot(null, false, 0, null, null);

    RootOperations(Executor executor) { this.executor = executor; }
    Snapshot snapshot() { return snapshot; }

    synchronized boolean start(Action action, Task task) {
        if (snapshot.busy) return false;
        snapshot = new Snapshot(action, true, 0, null, null);
        try {
            executor.execute(() -> {
                RootStatus result = null;
                String error = null;
                try {
                    result = task.run();
                    if (result == null) throw new IllegalStateException("未收到守护状态");
                } catch (Exception failure) {
                    error = failure.getMessage();
                    if (error == null || error.isEmpty()) error = "Root 请求失败，无法确认守护状态";
                } finally {
                    if (result == null && error == null) error = "Root 请求中断，无法确认守护状态";
                    snapshot = new Snapshot(action, false, System.currentTimeMillis(), result, error);
                }
            });
        } catch (RuntimeException failure) {
            snapshot = new Snapshot(action, false, System.currentTimeMillis(), null, "无法启动 Root 请求，请重试");
        }
        return true;
    }
}
