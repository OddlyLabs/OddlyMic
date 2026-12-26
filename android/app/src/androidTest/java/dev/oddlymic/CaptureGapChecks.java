package dev.oddlymic;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Synthetic input only; exercises the production capture loop without AudioRecord. */
final class CaptureGapChecks {
    static void run(RootChecks.Check check) throws Exception {
        check.run("capture read pause discards the previous partial PCM frame", () -> stall(false));
        check.run("capture loop pause expires partial PCM before the next read", () -> stall(true));
        check.run("partial PCM expires at 100 ms before or during a read", CaptureGapChecks::deadline);
        check.run("empty or trickling reads cannot extend partial PCM assembly", CaptureGapChecks::noExtension);
    }

    static void stall(boolean betweenReads) {
        List<short[]> sent = new ArrayList<>();
        int[] reads = {0}, checks = {0}, inputCloses = {0}, senderCloses = {0}, recoveries = {0};
        String[] failure = {null};
        CaptureLoop.Backend backend = new CaptureLoop.Backend() {
            @Override public boolean enabled() {
                if (betweenReads && reads[0] == 1 && ++checks[0] == 2) pause();
                return sent.isEmpty();
            }
            @Override public boolean permitted() { return true; }
            @Override public boolean muted() { return false; }
            @Override public CaptureLoop.Input openInput() {
                return new CaptureLoop.Input() {
                    @Override public int read(short[] frame, int offset, int count) {
                        int read = ++reads[0];
                        if (read > 4) throw new IllegalStateException("Capture did not assemble a fresh frame");
                        if (read == 1) {
                            int partial = Math.min(120, count);
                            Arrays.fill(frame, offset, offset + partial, (short) 111);
                            return partial;
                        }
                        if (read == 2 && !betweenReads) pause();
                        Arrays.fill(frame, offset, offset + count, (short) 222);
                        return count;
                    }
                    @Override public void close() { inputCloses[0]++; }
                };
            }
            @Override public CaptureLoop.Sender openSender(boolean muted) {
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { }
                    @Override public void push(short[] frame) { sent.add(frame.clone()); }
                    @Override public String status() { return "synthetic capture pause"; }
                    @Override public void close() { senderCloses[0]++; }
                };
            }
        };
        new CaptureLoop(backend, new CaptureLoop.Listener() {
            @Override public void progress(String text, long frames, int retries) { recoveries[0] = retries; }
            @Override public void finished(String error, boolean cancelIntent) {
                failure[0] = error != null ? error : cancelIntent ? "Recovery intent cancelled" : null;
            }
        }).run();
        require(failure[0] == null, "Capture failed: " + failure[0]);
        require(sent.size() == 1 && sent.get(0).length == 480, "Expected one complete fresh frame");
        for (short sample : sent.get(0)) require(sample == 222,
            "Old partial PCM crossed a short capture pause: sample=" + sample);
        require(recoveries[0] == 0 && inputCloses[0] == 1 && senderCloses[0] == 1,
            "Short pause restarted or leaked capture resources");
    }

    private static void pause() {
        try { Thread.sleep(180); }
        catch (InterruptedException error) { Thread.currentThread().interrupt(); throw new IllegalStateException(error); }
    }

    private static void deadline() {
        for (boolean duringRead : new boolean[]{false, true}) {
            for (long gap : new long[]{0, 99, 100, 180, 2000}) {
                CaptureFrame frame = new CaptureFrame();
                int first = frame.prepare(0);
                Arrays.fill(frame.samples, first, first + 120, (short) 111);
                frame.append(120, 0);
                int offset = frame.prepare(duringRead ? 0 : gap);
                int count = frame.samples.length - offset;
                Arrays.fill(frame.samples, offset, offset + count, (short) 222);
                frame.append(count, gap);
                if (!frame.complete()) {
                    require(duringRead && gap >= 100, "Normal partial frame was lost");
                    offset = frame.prepare(gap);
                    count = frame.samples.length - offset;
                    Arrays.fill(frame.samples, offset, offset + count, (short) 222);
                    frame.append(count, gap);
                }
                require(frame.complete(), "Fresh samples failed to complete the frame");
                for (int i = 0; i < frame.samples.length; i++) {
                    short expected = gap < 100 && i < 120 ? (short) 111 : (short) 222;
                    require(frame.samples[i] == expected, "Wrong sample across assembly deadline: " + gap);
                }
            }
        }
    }

    private static void noExtension() {
        CaptureFrame frame = new CaptureFrame();
        for (long time : new long[]{0, 50, 99}) {
            int offset = frame.prepare(time);
            Arrays.fill(frame.samples, offset, offset + 80, (short) 111);
            frame.append(80, time);
        }
        frame.append(0, 99);
        require(frame.prepare(100) == 0, "Recent partial data extended the oldest sample's deadline");
        Arrays.fill(frame.samples, (short) 0);
        frame.append(480, 100);
        require(frame.complete(), "Actual silent samples were treated as empty input");
        frame.consumed();
        require(frame.prepare(199) == 0, "Consumed frame retained old occupancy");
        Arrays.fill(frame.samples, 0, 120, (short) 333);
        frame.append(120, 199);
        require(frame.prepare(298) == 120, "New frame inherited the previous deadline");
        frame.append(0, 298);
        require(frame.prepare(299) == 0, "An empty read extended the assembly deadline");
    }

    private static void require(boolean value, String message) {
        if (!value) throw new AssertionError(message);
    }

    private CaptureGapChecks() { }
}
