package dev.oddlymic;

/** Platform-independent capture/retry loop. Each attempt owns its input and sender. */
final class CaptureLoop implements Runnable {
    interface Input extends AutoCloseable {
        // Must be nonblocking. Negative values use Android AudioRecord error codes.
        int read(short[] frame, int offset, int count);
        default void flush() { }
        default boolean silenced() { return false; }
        @Override void close();
    }
    interface Sender extends AutoCloseable {
        void mute(boolean muted);
        // Must be thread-safe and tolerate a concurrent close().
        default void mute(boolean muted, long revision) { mute(muted); }
        void push(short[] frame);
        default boolean push(short[] frame, long revision) { push(frame); return true; }
        String status();
        @Override void close();
    }
    interface Backend {
        boolean enabled();
        boolean permitted();
        boolean muted();
        default long muteRevision() { return muted() ? 1 : 0; }
        default Config.MuteState muteState() { return new Config.MuteState(muted(), muteRevision()); }
        Input openInput();
        Sender openSender(boolean muted);
        default Sender openSender(Config.MuteState mute) { return openSender(mute.muted); }
        default void prepareThread() { }
    }
    interface Listener {
        void progress(String text, long frames, int recoveries);
        void finished(String error, boolean cancelIntent);
    }
    static final class RetryInput extends IllegalStateException {
        RetryInput(String message) { super(message); }
        RetryInput(String message, Throwable cause) { super(message, cause); }
    }
    static final class InvalidInput extends IllegalStateException {
        InvalidInput(String message) { super(message); }
    }
    private final Backend backend;
    private final Listener listener;
    private volatile boolean cancelled;
    private volatile boolean finished;
    private volatile Sender activeSender;

    CaptureLoop(Backend backend, Listener listener) {
        this.backend = backend;
        this.listener = listener;
    }
    synchronized void cancel() { cancelled = true; notifyAll(); }
    synchronized void wake() { notifyAll(); }
    void onMuteChanged(Config.MuteState state) {
        try {
            Sender sender = activeSender;
            if (sender != null && state != null) sender.mute(state.muted, state.revision);
        } finally {
            wake();
        }
    }
    boolean active() { return !cancelled && !finished; }
    private boolean wanted() { return !cancelled && backend.enabled(); }
    private static long now() { return System.nanoTime() / 1_000_000L; }
    private synchronized void pause(long milliseconds) throws InterruptedException {
        long deadline = now() + milliseconds;
        while (!cancelled && now() < deadline) wait(Math.max(1, deadline - now()));
    }
    private synchronized void pauseWhileSameMute(long milliseconds, long appliedRevision) throws InterruptedException {
        long deadline = now() + milliseconds;
        while (!cancelled && backend.muteState().revision == appliedRevision && now() < deadline) {
            wait(Math.max(1, deadline - now()));
        }
    }
    private void permission() {
        if (!backend.permitted()) throw new SecurityException("麦克风授权已撤回，请重新授权后手动开始");
    }

    @Override public void run() {
        String error = null;
        boolean cancelIntent = false;
        long frames = 0;
        int recoveries = 0;
        int failures = 0;
        try {
            backend.prepareThread();
            while (wanted()) {
                permission();
                long attemptFrames = 0;
                Config.MuteState initial = backend.muteState();
                long appliedRevision = initial.revision;
                boolean appliedMute = initial.muted;
                try (Sender sender = backend.openSender(initial)) {
                    activeSender = sender;
                    try {
                        if (!wanted()) break;
                        permission();
                        // Release the microphone before network shutdown can wait.
                        try (Input input = backend.openInput()) {
                            CaptureFrame frame = new CaptureFrame();
                            long lastData = now();
                            long lastReport = lastData - 1000;
                            while (wanted()) {
                                while (wanted()) {
                                    Config.MuteState next = backend.muteState();
                                    if (next.revision == appliedRevision) break;
                                    frame.consumed();
                                    if (!next.muted) {
                                        // A full mute/unmute cycle can occur between reads.
                                        // Invalidate the native queue and drain buffered PCM before unmuting.
                                        if (!appliedMute) {
                                            long invalidateRevision = (next.revision > appliedRevision && next.revision - 1 > appliedRevision)
                                                    ? next.revision - 1 : appliedRevision;
                                            sender.mute(true, invalidateRevision);
                                            appliedMute = true;
                                        }
                                        input.flush();
                                        if (!wanted()) break;
                                        if (backend.muteState().revision != next.revision) continue;
                                        sender.mute(false, next.revision);
                                        appliedMute = false;
                                        appliedRevision = next.revision;
                                    } else {
                                        sender.mute(true, next.revision);
                                        appliedMute = true;
                                        appliedRevision = next.revision;
                                    }
                                }
                                if (!wanted()) break;
                                long time = now();
                                if (time - lastReport >= 1000) {
                                    permission();
                                    String text = input.silenced()
                                        ? "系统暂时将本应用的麦克风静音 · " + sender.status()
                                        : sender.status();
                                    listener.progress(text, frames, recoveries);
                                    lastReport = time;
                                }
                                int offset = frame.prepare(now());
                                int count = input.read(frame.samples, offset, frame.samples.length - offset);
                                if (!wanted()) break;
                                if (count == -2 || count > frame.samples.length - offset)
                                    throw new InvalidInput("麦克风返回无效长度/参数：" + count);
                                if (count < 0) throw new RetryInput("麦克风读取失败：" + count);
                                if (count == 0) {
                                    if (now() - lastData >= 2000) throw new RetryInput("麦克风连续两秒没有返回样本");
                                    pauseWhileSameMute(5, appliedRevision);
                                    continue;
                                }
                                lastData = now();
                                if (backend.muteState().revision != appliedRevision) {
                                    frame.consumed();
                                    continue;
                                }
                                frame.append(count, lastData);
                                if (frame.complete()) {
                                    permission();
                                    if (!wanted()) break;
                                    if (backend.muteState().revision != appliedRevision) {
                                        frame.consumed();
                                        continue;
                                    }
                                    boolean accepted = sender.push(frame.samples, appliedRevision);
                                    frame.consumed();
                                    if (accepted) {
                                        frames++;
                                        if (++attemptFrames >= 100) failures = 0;
                                    }
                                }
                            }
                        }
                    } finally {
                        activeSender = null;
                    }
                } catch (RetryInput failure) {
                    if (!wanted()) break;
                    permission();
                    recoveries++;
                    long delay = Math.min(5000L, 250L << failures);
                    failures = Math.min(failures + 1, 5);
                    // Report during a responsive backoff so the Root watchdog only
                    // restarts an unresponsive worker, not one already recovering.
                    long deadline = now() + delay;
                    do {
                        listener.progress(failure.getMessage() + "；正在重试采集", frames, recoveries);
                        pause(Math.min(1000, Math.max(1, deadline - now())));
                        if (wanted()) permission();
                    } while (wanted() && now() < deadline);
                }
            }
        } catch (SecurityException failure) {
            error = failure.getMessage();
            cancelIntent = true;
        } catch (InterruptedException failure) {
            Thread.currentThread().interrupt();
        } catch (RuntimeException | LinkageError failure) {
            // Invalid format/configuration or a broken native library needs user
            // action. Do not turn these errors into an infinite Root restart loop.
            error = "无法继续采集：" + failure.getMessage();
            cancelIntent = true;
        } finally {
            finished = true;
            listener.finished(error, cancelIntent);
        }
    }
}
