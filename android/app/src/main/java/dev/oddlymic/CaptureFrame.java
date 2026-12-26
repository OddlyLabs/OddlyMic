package dev.oddlymic;

/** A 10 ms PCM frame cannot retain a partial capture indefinitely. */
final class CaptureFrame {
    private static final long ASSEMBLY_TIMEOUT_MS = 100;
    final short[] samples = new short[480];
    private int filled;
    private long started;

    // Called immediately before each nonblocking read. Time is monotonic millis.
    int prepare(long now) {
        if (expired(now)) filled = 0;
        return filled;
    }

    void append(int count, long now) {
        if (count < 0 || count > samples.length - filled)
            throw new IllegalArgumentException("Invalid capture sample count");
        if (count == 0) return;
        // The worker may have been suspended during read. Move only its newly
        // returned suffix to the front; later reads fill the remaining samples.
        if (expired(now)) {
            System.arraycopy(samples, filled, samples, 0, count);
            filled = 0;
        }
        if (filled == 0) started = now;
        filled += count;
    }

    boolean complete() { return filled == samples.length; }
    void consumed() { filled = 0; }
    private boolean expired(long now) { return filled > 0 && now - started >= ASSEMBLY_TIMEOUT_MS; }

    CaptureFrame() { }
}
