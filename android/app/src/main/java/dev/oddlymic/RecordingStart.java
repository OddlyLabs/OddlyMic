package dev.oddlymic;

import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;

/** Main-thread, in-memory start intent. Retain across configuration changes only. */
final class RecordingStart {
    interface Target {
        boolean microphoneAllowed();
        boolean recoveryEnabled();
        void enable();
        void launch();
        void permissionLost();
        void launchFailed();
    }
    private static final AtomicInteger NEXT_PERMISSION = new AtomicInteger(100);
    private static final AtomicLong STOP_GENERATION = new AtomicLong();
    private int permissionRequest = -1;
    private boolean ready, recovery;
    private long generation = STOP_GENERATION.get();

    static void invalidateAll() { STOP_GENERATION.incrementAndGet(); }
    private void checkStop() { if (generation != STOP_GENERATION.get()) cancel(); }
    boolean pending() { checkStop(); return permissionRequest != -1 || ready; }

    int awaitPermission() {
        if (pending()) throw new IllegalStateException("Recording start already pending");
        int code = NEXT_PERMISSION.getAndIncrement();
        if (code < 0) throw new IllegalStateException("Permission request limit reached");
        permissionRequest = code;
        return code;
    }

    // Completion means a nonempty response and currently granted microphone access.
    // Notification denial alone does not block recording.
    boolean permissionResult(int code, boolean authorized) {
        checkStop();
        if (code != permissionRequest || permissionRequest == -1) return false;
        permissionRequest = -1;
        ready = authorized;
        return true;
    }

    void userStart() {
        if (pending()) throw new IllegalStateException("Recording start already pending");
        ready = true;
        recovery = false;
    }

    void resumeExisting() {
        if (pending()) return;
        ready = true;
        recovery = true;
    }

    void cancel() { permissionRequest = -1; ready = false; recovery = false; generation = STOP_GENERATION.get(); }

    /** Consumes one start only while the Activity is resumed, rechecking access. */
    boolean dispatch(boolean resumed, Target target) {
        checkStop();
        if (!ready || !resumed) return false;
        boolean resume = recovery;
        cancel();
        if (resume && !target.recoveryEnabled()) return false;
        if (!target.microphoneAllowed()) { target.permissionLost(); return false; }
        try {
            if (!resume) target.enable();
            target.launch();
            return true;
        } catch (RuntimeException failure) {
            // A rejected foreground-service launch must not leave Root recovery armed.
            try { target.launchFailed(); }
            catch (RuntimeException cleanup) { failure.addSuppressed(cleanup); }
            throw failure;
        }
    }
}
