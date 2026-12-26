package dev.oddlymic;

import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/** One resource-owning worker for the process, including across Service instances. */
final class CaptureCoordinator {
    private final ThreadPoolExecutor worker = new ThreadPoolExecutor(1, 1, 0L, TimeUnit.MILLISECONDS,
        new ArrayBlockingQueue<>(1), job -> {
            Thread thread = new Thread(job, "OddlyMic-capture");
            thread.setDaemon(true);
            return thread;
        });
    private CaptureLoop current;
    private CaptureLoop running;

    synchronized void start(CaptureLoop next) {
        if (current != null) current.cancel();
        // Keep only the latest request while an older input/sender is closing.
        worker.getQueue().clear();
        current = next;
        worker.execute(() -> {
            synchronized (CaptureCoordinator.this) { running = next; }
            try { next.run(); }
            finally {
                synchronized (CaptureCoordinator.this) {
                    if (running == next) running = null;
                }
            }
        });
    }
    synchronized boolean owns(CaptureLoop session) { return current == session && session != null; }
    synchronized boolean active() { return current != null && current.active(); }
    synchronized void stop(CaptureLoop session) {
        if (session != null) session.cancel();
        if (current == session) { current = null; worker.getQueue().clear(); }
    }
    synchronized boolean stopIfOwned(CaptureLoop session) {
        if (session == null || current != session) return false;
        session.cancel();
        current = null;
        worker.getQueue().clear();
        return true;
    }
    synchronized void wake() {
        if (current != null) current.wake();
    }
    void onMuteChanged(Config.MuteState state) {
        CaptureLoop first;
        CaptureLoop second;
        synchronized (this) {
            first = current;
            second = running;
        }
        if (first != null) first.onMuteChanged(state);
        if (second != null && second != first) second.onMuteChanged(state);
    }
    synchronized void stopCurrent() { stop(current); }
}
