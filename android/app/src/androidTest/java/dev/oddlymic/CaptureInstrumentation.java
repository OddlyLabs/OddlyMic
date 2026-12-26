package dev.oddlymic;

import android.app.Instrumentation;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.SharedPreferences;
import android.os.Bundle;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.BooleanSupplier;

/** Exercises production loop/coordinator with faulting inputs. Never opens a microphone. */
public final class CaptureInstrumentation extends Instrumentation {
    private final List<String> passed = new ArrayList<>();
    private String rootReports;
    private String diagnosticHost;
    private boolean opusFixture;
    private String qrFixtures;
    private boolean qrCamera;
    private boolean permissionProbe;
    private boolean permissionDenial;
    private String captureGap;
    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        rootReports = arguments == null ? null : arguments.getString("root_reports");
        diagnosticHost = arguments == null ? null : arguments.getString("diagnostic_host");
        opusFixture = arguments != null && "true".equals(arguments.getString("opus_fixture"));
        qrFixtures = arguments == null ? null : arguments.getString("qr_fixtures");
        qrCamera = arguments != null && "true".equals(arguments.getString("qr_camera"));
        permissionProbe = arguments != null && "true".equals(arguments.getString("permission_probe"));
        permissionDenial = arguments != null && "true".equals(arguments.getString("permission_denial"));
        captureGap = arguments == null ? null : arguments.getString("capture_gap");
        start();
    }
    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            if (captureGap != null) {
                if (!captureGap.equals("read") && !captureGap.equals("between")) throw new IllegalArgumentException("Unknown capture gap scenario");
                check("capture partial frame expires after " + captureGap + " pause", () -> CaptureGapChecks.stall(captureGap.equals("between")));
                result.putString("stream", "\nPASS: capture pause regression\n");
                finish(-1, result);
                return;
            }
            if (permissionProbe) {
                check("pending recording permission survives Activity recreation", () -> PermissionRecreationProbe.run(this, permissionDenial));
                result.putString("stream", "\nPASS: permission recreation probe\n");
                finish(-1, result);
                return;
            }
            check("legacy pairing migrates to Android Keystore without plaintext fallback", this::pairingStorage);
            check("dead object discards partial PCM and preserves mute", this::deadObject);
            CaptureGapChecks.run(this::check);
            check("temporary initialization failure rebuilds input", this::initializationRetry);
            check("empty read recovers; actual zero samples do not", this::emptyRead);
            check("cancel wakes backoff without reopening", this::cancelRetry);
            check("permission loss is terminal and releases resources", this::permissionLoss);
            check("permission loss during a successful read prevents submission", this::revokedDuringRead);
            check("unmute during a read discards muted partial samples", () -> muteDuringRead(false));
            check("a mute cycle during a read invalidates the native queue", () -> muteDuringRead(true));
            check("unmute flushes buffered input before enabling live sender", this::unmuteFlushesBeforeLiveAudio);
            check("direct mute barrier rejects an in-flight push from the capture thread", this::directMuteBarrierBlocksInflightPush);
            check("direct unmute notification drains buffered input before new revision", this::directUnmuteDrainsBeforeNewRevision);
            check("direct mute propagation during slow sender close never blocks or throws", this::directMuteDuringSlowClose);
            check("retry attempt opens replacement sender with current nonzero mute revision", this::retryPreservesNonZeroRevision);
            check("mute transition wakes empty-read wait immediately", this::muteWakesEmptyRead);
            check("failed mute commit never exposes uncommitted state", this::muteCommitRollback);
            check("coordinator stopIfOwned only claims the active session", this::coordinatorStopIfOwned);
            check("invalid parameters and sender failure stop without retry", this::terminalFailures);
            check("rapid replacement cannot overlap inputs or cancel successor", this::replacement);
            check("cold restart requires both persisted start signals", this::persistedIntent);
            check("failed state write cancels automatic recovery", this::stateWriteFailure);
            RootChecks.run(this::check, rootReports);
            DiagnosticChecks.run(this::check, this, diagnosticHost);
            TransportChecks.run(this::check);
            PairingChecks.run(this::check, this, qrFixtures, qrCamera);
            RecordingChecks.run(this::check, this);
            PermissionChecks.run(this::check, this, !qrCamera);
            if (!qrCamera) ServiceChecks.run(this::check, this);
            if (opusFixture) check("JNI sends muted and synthetic Opus audio to the production receiver", OpusChecks::run);
            result.putString("stream", "\nPASS: " + passed.size() + " Android regression tests\n" + String.join("\n", passed));
            finish(-1, result);
        } catch (Throwable failure) {
            result.putString("stream", "\nFAIL: " + failure + "\n" + android.util.Log.getStackTraceString(failure));
            finish(0, result);
        }
    }
    private void pairingStorage() {
        android.content.SharedPreferences prefs = getTargetContext().getSharedPreferences("pairing_test", 0);
        String key = new String(new char[64]).replace((char)0, 'a');
        try {
            if (!prefs.edit().clear().putString("key", key).commit() || !key.equals(PairingStorage.read(prefs)))
                throw new AssertionError("Legacy read failed");
            if (!PairingStorage.save(prefs.edit(), key).commit() || prefs.contains("key")
                    || !key.equals(PairingStorage.read(prefs))) throw new AssertionError("Migration failed");
            String first = prefs.getString("pairing_v1", "");
            if (!PairingStorage.save(prefs.edit(), key).commit() || first.equals(prefs.getString("pairing_v1", "")))
                throw new AssertionError("Expected fresh encryption");
            if (!prefs.edit().putString("key", key).putString("pairing_v1", "invalid").commit())
                throw new AssertionError("Test setup failed");
            try { PairingStorage.read(prefs); throw new AssertionError("Unexpected fallback"); }
            catch (IllegalStateException expected) { /* corrupted data stays locked */ }
        } finally { prefs.edit().clear().commit(); }
    }
    interface Test { void run() throws Exception; }
    private void check(String name, Test test) throws Exception {
        test.run();
        passed.add(name);
        Bundle progress = new Bundle(); progress.putString("stream", "PASS: " + name + "\n"); sendStatus(0, progress);
    }
    private static void require(boolean value, String message) {
        if (!value) throw new AssertionError(message);
    }
    private static void await(BooleanSupplier condition, long milliseconds) throws Exception {
        long end = System.nanoTime() + milliseconds * 1_000_000L;
        while (!condition.getAsBoolean()) {
            if (System.nanoTime() >= end) throw new AssertionError("Condition timeout");
            Thread.sleep(5);
        }
    }
    private static class Events implements CaptureLoop.Listener {
        final CountDownLatch done = new CountDownLatch(1);
        volatile int recoveries;
        volatile String error;
        volatile boolean disabled;
        @Override public void progress(String text, long frames, int recovery) { recoveries = recovery; }
        @Override public void finished(String text, boolean disable) { error = text; disabled = disable; done.countDown(); }
        void complete() throws Exception { require(done.await(5, TimeUnit.SECONDS), "Worker did not finish"); }
    }
    private static class Fake implements CaptureLoop.Backend {
        volatile boolean enabled = true, permitted = true, muted = true;
        final AtomicInteger inputs = new AtomicInteger(), inputCloses = new AtomicInteger();
        final AtomicInteger senders = new AtomicInteger(), senderCloses = new AtomicInteger();
        final List<short[]> packets = new ArrayList<>();
        final List<Boolean> initialMute = new ArrayList<>();
        @Override public boolean enabled() { return enabled; }
        @Override public boolean permitted() { return permitted; }
        @Override public boolean muted() { return muted; }
        @Override public CaptureLoop.Input openInput() {
            inputs.incrementAndGet();
            return input((frame, offset, count) -> { Arrays.fill(frame, offset, offset + count, (short) 333); return count; });
        }
        interface Read { int read(short[] frame, int offset, int count); }
        CaptureLoop.Input input(Read read) {
            return new CaptureLoop.Input() {
                @Override public int read(short[] frame, int offset, int count) { return read.read(frame, offset, count); }
                @Override public void close() { inputCloses.incrementAndGet(); }
            };
        }
        @Override public CaptureLoop.Sender openSender(boolean muted) {
            senders.incrementAndGet(); initialMute.add(muted);
            return new CaptureLoop.Sender() {
                @Override public void mute(boolean value) { }
                @Override public void push(short[] frame) { packets.add(frame.clone()); enabled = false; }
                @Override public String status() { return "test"; }
                @Override public void close() { senderCloses.incrementAndGet(); }
            };
        }
    }
    private static Thread start(CaptureLoop loop) {
        Thread thread = new Thread(loop); thread.start(); return thread;
    }
    private void deadObject() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                int attempt = inputs.incrementAndGet();
                AtomicInteger reads = new AtomicInteger();
                return input((frame, offset, count) -> {
                    if (attempt == 1) {
                        if (reads.getAndIncrement() > 0) return -6;
                        Arrays.fill(frame, offset, offset + 100, (short) 111); return 100;
                    }
                    Arrays.fill(frame, offset, offset + count, (short) 222); return count;
                });
            }
        };
        Events events = new Events(); CaptureLoop loop = new CaptureLoop(fake, events); start(loop); events.complete();
        require(events.error == null && events.recoveries == 1, "Dead object did not recover");
        require(fake.inputs.get() == 2 && fake.inputCloses.get() == 2 && fake.senderCloses.get() == 2, "Attempt resources leaked");
        require(fake.initialMute.equals(Arrays.asList(true, true)), "Retry lost initial mute");
        require(fake.packets.size() == 1, "Partial frame was transmitted");
        for (short sample : fake.packets.get(0)) require(sample == 222, "Old partial PCM crossed a retry boundary");
    }
    private void emptyRead() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                int attempt = inputs.incrementAndGet();
                return input((frame, offset, count) -> {
                    if (attempt == 1) return 0;
                    Arrays.fill(frame, offset, offset + count, (short) 0); return count;
                });
            }
        };
        Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
        require(events.recoveries == 1 && fake.packets.size() == 1, "Zero-return stall was not recovered");
        require(fake.inputs.get() == 2, "Silence triggered another recovery");
    }
    private void initializationRetry() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                if (inputs.incrementAndGet() < 3) throw new CaptureLoop.RetryInput("audio server unavailable");
                return input((frame, offset, count) -> count);
            }
        };
        Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
        require(events.error == null && events.recoveries == 2 && fake.packets.size() == 1, "Initialization did not recover");
        require(fake.inputCloses.get() == 1 && fake.senderCloses.get() == 3, "Failed initialization leaked resources");
    }
    private void cancelRetry() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() { inputs.incrementAndGet(); throw new CaptureLoop.RetryInput("busy"); }
        };
        Events events = new Events(); CaptureLoop loop = new CaptureLoop(fake, events); start(loop);
        await(() -> events.recoveries >= 3, 3000);
        int before = fake.inputs.get(); long started = System.nanoTime(); loop.cancel(); events.complete();
        require(System.nanoTime() - started < 500_000_000L, "Stop waited through retry delay");
        require(fake.inputs.get() == before && fake.senders.get() == fake.senderCloses.get(), "Stop reopened or leaked a sender");
    }
    private void permissionLoss() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                inputs.incrementAndGet();
                return input((frame, offset, count) -> { permitted = false; return -6; });
            }
        };
        Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
        require(events.disabled && events.error != null, "Permission loss retained auto-recovery");
        require(fake.inputs.get() == 1 && fake.inputCloses.get() == 1 && fake.senderCloses.get() == 1, "Permission failure leaked or retried");
    }
    private void revokedDuringRead() throws Exception {
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                return input((frame, offset, count) -> { permitted = false; return count; });
            }
        };
        Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
        require(events.disabled && fake.packets.isEmpty(), "Revoked audio reached the sender");
        require(fake.inputCloses.get() == 1 && fake.senderCloses.get() == 1, "Resource leak after revocation");
    }
    private void muteDuringRead(boolean cycle) throws Exception {
        List<Boolean> changes = new ArrayList<>();
        Fake fake = new Fake() {
            long revision;
            int reads;
            @Override public long muteRevision() { return revision; }
            @Override public CaptureLoop.Input openInput() {
                return input((frame, offset, count) -> {
                    reads++;
                    if (reads == 1) count = 120;
                    if (reads == 2) { muted = false; revision += cycle ? 2 : 1; }
                    Arrays.fill(frame, offset, offset + count, (short)(reads < 3 ? 111 : 222));
                    return count;
                });
            }
            @Override public CaptureLoop.Sender openSender(boolean initial) {
                initialMute.add(initial);
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { changes.add(value); }
                    @Override public void push(short[] frame) { packets.add(frame.clone()); enabled = false; }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        fake.muted = !cycle;
        Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
        require(fake.initialMute.equals(Arrays.asList(!cycle)), "Wrong initial mute");
        require(changes.equals(cycle ? Arrays.asList(true, false) : Arrays.asList(false)), "Wrong mute transitions");
        require(fake.packets.size() == 1 && events.error == null, "Expected one fresh packet");
        for (short sample : fake.packets.get(0)) require(sample == 222, "PCM crossed mute boundary");
    }
    private void unmuteFlushesBeforeLiveAudio() throws Exception {
        // Part 1: buffered pre-unmute audio must be drained before sender.mute(false).
        List<String> order = new ArrayList<>();
        Fake drainFake = new Fake() {
            volatile Config.MuteState state = new Config.MuteState(true, 0);
            boolean flushed;
            int reads;
            @Override public Config.MuteState muteState() { return state; }
            @Override public CaptureLoop.Input openInput() {
                return new CaptureLoop.Input() {
                    @Override public int read(short[] frame, int offset, int count) {
                        reads++;
                        if (reads == 1) {
                            state = new Config.MuteState(false, 1);
                            return 0;
                        }
                        Arrays.fill(frame, offset, offset + count, (short)(flushed ? 222 : 111));
                        return count;
                    }
                    @Override public void flush() { order.add("flush"); flushed = true; }
                    @Override public void close() { inputCloses.incrementAndGet(); }
                };
            }
            @Override public CaptureLoop.Sender openSender(boolean initial) {
                initialMute.add(initial);
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { order.add("mute:" + value); }
                    @Override public void push(short[] frame) { packets.add(frame.clone()); enabled = false; }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events drainEvents = new Events(); start(new CaptureLoop(drainFake, drainEvents)); drainEvents.complete();
        require(order.equals(Arrays.asList("flush", "mute:false")), "Flush did not precede unmute: " + order);
        require(drainFake.packets.size() == 1, "Expected one post-flush frame");
        for (short sample : drainFake.packets.get(0)) require(sample == 222, "Buffered muted audio leaked after unmute");

        // Part 2: if re-muted during flush(), sender.mute(false) must never be called.
        List<String> remuteOrder = new ArrayList<>();
        Fake remuteFake = new Fake() {
            volatile Config.MuteState state = new Config.MuteState(true, 0);
            int reads;
            @Override public Config.MuteState muteState() { return state; }
            @Override public CaptureLoop.Input openInput() {
                return new CaptureLoop.Input() {
                    @Override public int read(short[] frame, int offset, int count) {
                        reads++;
                        if (reads == 1) { state = new Config.MuteState(false, 1); return 0; }
                        Arrays.fill(frame, offset, offset + count, (short) 333);
                        return count;
                    }
                    @Override public void flush() {
                        remuteOrder.add("flush");
                        state = new Config.MuteState(true, 2);
                    }
                    @Override public void close() { inputCloses.incrementAndGet(); }
                };
            }
            @Override public CaptureLoop.Sender openSender(boolean initial) {
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { remuteOrder.add("mute:" + value); }
                    @Override public void push(short[] frame) { packets.add(frame.clone()); enabled = false; }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events remuteEvents = new Events(); start(new CaptureLoop(remuteFake, remuteEvents)); remuteEvents.complete();
        require(!remuteOrder.contains("mute:false"), "Unmuted sender after re-mute during flush: " + remuteOrder);
        require(remuteOrder.equals(Arrays.asList("flush", "mute:true")), "Unexpected re-mute sequence: " + remuteOrder);
    }
    private void directMuteBarrierBlocksInflightPush() throws Exception {
        CountDownLatch inPush = new CountDownLatch(1), allowPush = new CountDownLatch(1);
        java.util.concurrent.atomic.AtomicReference<Config.MuteState> state =
                new java.util.concurrent.atomic.AtomicReference<>(new Config.MuteState(false, 0));
        List<Long> acceptedRevisions = new ArrayList<>();
        AtomicInteger rejected = new AtomicInteger();
        Fake fake = new Fake() {
            int reads;
            @Override public Config.MuteState muteState() { return state.get(); }
            @Override public CaptureLoop.Input openInput() {
                return input((frame, offset, count) -> {
                    reads++;
                    Arrays.fill(frame, offset, offset + count, (short)(reads == 1 ? 111 : 222));
                    return count;
                });
            }
            @Override public CaptureLoop.Sender openSender(Config.MuteState initial) {
                return new CaptureLoop.Sender() {
                    long senderRev = initial.revision;
                    boolean senderMuted = initial.muted;
                    @Override public void mute(boolean value) { }
                    @Override public synchronized void mute(boolean value, long rev) {
                        if (rev > senderRev) { senderMuted = value; senderRev = rev; }
                    }
                    @Override public void push(short[] frame) { }
                    @Override public boolean push(short[] frame, long expectedRev) {
                        if (expectedRev == 0) {
                            inPush.countDown();
                            try { require(allowPush.await(2, TimeUnit.SECONDS), "Mute race release timed out"); }
                            catch (InterruptedException e) { throw new AssertionError(e); }
                        }
                        synchronized (this) {
                            if (expectedRev != senderRev) { rejected.incrementAndGet(); return false; }
                            require(senderMuted, "Unmuted frame slipped past mute barrier");
                            acceptedRevisions.add(expectedRev);
                            packets.add(frame.clone());
                            enabled = false;
                            return true;
                        }
                    }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events events = new Events();
        CaptureLoop loop = new CaptureLoop(fake, events);
        start(loop);
        require(inPush.await(2, TimeUnit.SECONDS), "Capture thread did not reach push window");
        Config.MuteState next = new Config.MuteState(true, 1);
        state.set(next);
        loop.onMuteChanged(next);
        allowPush.countDown();
        events.complete();
        require(rejected.get() == 1, "In-flight rev 0 push was not rejected: " + rejected.get());
        require(acceptedRevisions.equals(Arrays.asList(1L)), "Expected only rev 1 accepted: " + acceptedRevisions);
        require(fake.packets.size() == 1 && fake.packets.get(0)[0] == 222, "Unexpected accepted frame");
    }
    private void directUnmuteDrainsBeforeNewRevision() throws Exception {
        CountDownLatch inPush = new CountDownLatch(1), allowPush = new CountDownLatch(1);
        java.util.concurrent.atomic.AtomicReference<Config.MuteState> state =
                new java.util.concurrent.atomic.AtomicReference<>(new Config.MuteState(true, 0));
        java.util.concurrent.atomic.AtomicBoolean flushed = new java.util.concurrent.atomic.AtomicBoolean();
        List<Long> acceptedRevisions = new ArrayList<>();
        Fake fake = new Fake() {
            @Override public Config.MuteState muteState() { return state.get(); }
            @Override public CaptureLoop.Input openInput() {
                return new CaptureLoop.Input() {
                    @Override public int read(short[] frame, int offset, int count) {
                        Arrays.fill(frame, offset, offset + count, (short)(flushed.get() ? 222 : 111));
                        return count;
                    }
                    @Override public void flush() { flushed.set(true); }
                    @Override public void close() { inputCloses.incrementAndGet(); }
                };
            }
            @Override public CaptureLoop.Sender openSender(Config.MuteState initial) {
                return new CaptureLoop.Sender() {
                    long senderRev = initial.revision;
                    @Override public void mute(boolean value) { }
                    @Override public synchronized void mute(boolean value, long rev) {
                        if (rev > senderRev) senderRev = rev;
                    }
                    @Override public void push(short[] frame) { }
                    @Override public boolean push(short[] frame, long expectedRev) {
                        if (expectedRev == 0) {
                            inPush.countDown();
                            try { require(allowPush.await(2, TimeUnit.SECONDS), "Unmute race release timed out"); }
                            catch (InterruptedException e) { throw new AssertionError(e); }
                        }
                        synchronized (this) {
                            if (expectedRev != senderRev) return false;
                            require(flushed.get(), "Frame accepted before AudioRecord flush completed");
                            acceptedRevisions.add(expectedRev);
                            packets.add(frame.clone());
                            enabled = false;
                            return true;
                        }
                    }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events events = new Events();
        CaptureLoop loop = new CaptureLoop(fake, events);
        start(loop);
        require(inPush.await(2, TimeUnit.SECONDS), "Capture thread did not reach muted push");
        Config.MuteState unmuted = new Config.MuteState(false, 1);
        state.set(unmuted);
        loop.onMuteChanged(unmuted);
        allowPush.countDown();
        events.complete();
        require(flushed.get(), "AudioRecord buffer was not flushed on direct unmute");
        require(acceptedRevisions.equals(Arrays.asList(1L)), "Expected rev 1 after flush: " + acceptedRevisions);
        for (short sample : fake.packets.get(0)) require(sample == 222, "Pre-flush muted audio leaked");
    }
    private void directMuteDuringSlowClose() throws Exception {
        CaptureCoordinator coordinator = new CaptureCoordinator();
        CountDownLatch opened = new CountDownLatch(1), inClose = new CountDownLatch(1), allowClose = new CountDownLatch(1);
        Fake fake = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                opened.countDown();
                return input((frame, offset, count) -> 0);
            }
            @Override public CaptureLoop.Sender openSender(Config.MuteState initial) {
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { }
                    @Override public void mute(boolean value, long revision) { }
                    @Override public void push(short[] frame) { }
                    @Override public String status() { return "test"; }
                    @Override public void close() {
                        inClose.countDown();
                        try { require(allowClose.await(5, TimeUnit.SECONDS), "Slow close release timed out"); }
                        catch (InterruptedException e) { throw new AssertionError(e); }
                        senderCloses.incrementAndGet();
                    }
                };
            }
        };
        Events events = new Events();
        CaptureLoop loop = new CaptureLoop(fake, events);
        try {
            coordinator.start(loop);
            require(opened.await(2, TimeUnit.SECONDS), "Capture loop did not open input");
            coordinator.stop(loop);
            require(inClose.await(2, TimeUnit.SECONDS), "Sender did not enter close()");
            long started = System.nanoTime();
            coordinator.onMuteChanged(new Config.MuteState(true, 1));
            long elapsed = System.nanoTime() - started;
            require(elapsed < 200_000_000L, "Direct mute blocked on slow sender.close(): " + elapsed / 1_000_000 + " ms");
            allowClose.countDown();
            events.complete();
        } finally {
            allowClose.countDown();
            coordinator.stopCurrent();
        }
    }
    private void retryPreservesNonZeroRevision() throws Exception {
        List<Long> openedRevisions = new ArrayList<>();
        List<Long> pushedRevisions = new ArrayList<>();
        Fake fake = new Fake() {
            @Override public Config.MuteState muteState() { return new Config.MuteState(true, 7); }
            @Override public CaptureLoop.Input openInput() {
                if (inputs.incrementAndGet() == 1) throw new CaptureLoop.RetryInput("transient");
                return input((frame, offset, count) -> { Arrays.fill(frame, offset, offset + count, (short) 444); return count; });
            }
            @Override public CaptureLoop.Sender openSender(Config.MuteState initial) {
                openedRevisions.add(initial.revision);
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { }
                    @Override public void push(short[] frame) { }
                    @Override public boolean push(short[] frame, long expectedRev) {
                        pushedRevisions.add(expectedRev);
                        packets.add(frame.clone());
                        enabled = false;
                        return true;
                    }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events events = new Events();
        start(new CaptureLoop(fake, events));
        events.complete();
        require(events.recoveries == 1 && events.error == null, "Retry did not recover");
        require(openedRevisions.equals(Arrays.asList(7L, 7L)), "Replacement sender lost nonzero revision: " + openedRevisions);
        require(pushedRevisions.equals(Arrays.asList(7L)), "Frame did not carry nonzero revision: " + pushedRevisions);
    }
    private void muteWakesEmptyRead() throws Exception {
        CountDownLatch waiting = new CountDownLatch(1), mutedSeen = new CountDownLatch(1);
        java.util.concurrent.atomic.AtomicReference<Config.MuteState> state =
                new java.util.concurrent.atomic.AtomicReference<>(new Config.MuteState(false, 0));
        Fake fake = new Fake() {
            @Override public Config.MuteState muteState() { return state.get(); }
            @Override public CaptureLoop.Input openInput() {
                return input((frame, offset, count) -> { waiting.countDown(); return 0; });
            }
            @Override public CaptureLoop.Sender openSender(boolean initial) {
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { if (value) { mutedSeen.countDown(); enabled = false; } }
                    @Override public void push(short[] frame) { }
                    @Override public String status() { return "test"; }
                    @Override public void close() { senderCloses.incrementAndGet(); }
                };
            }
        };
        Events events = new Events(); CaptureLoop loop = new CaptureLoop(fake, events); start(loop);
        require(waiting.await(2, TimeUnit.SECONDS), "Loop did not enter empty read");
        long started = System.nanoTime();
        state.set(new Config.MuteState(true, 1));
        loop.wake();
        require(mutedSeen.await(500, TimeUnit.MILLISECONDS), "Mute change did not reach sender");
        events.complete();
        require(System.nanoTime() - started < 500_000_000L, "Mute wakeup stalled");
    }
    private void muteCommitRollback() throws Exception {
        boolean previousServiceMute = MicService.muted;
        final boolean[] inMemory = new boolean[]{true};
        final boolean[] allowCommit = new boolean[]{false};
        final int[] commitCalls = new int[]{0};
        final Config.MuteState[] observedDuringCommit = new Config.MuteState[1];
        ContextWrapper[] holder = new ContextWrapper[1];
        SharedPreferences failingPrefs = new SharedPreferences() {
            @Override public java.util.Map<String, ?> getAll() { return java.util.Collections.singletonMap("muted", inMemory[0]); }
            @Override public String getString(String key, String defValue) { return defValue; }
            @Override public java.util.Set<String> getStringSet(String key, java.util.Set<String> defValues) { return defValues; }
            @Override public int getInt(String key, int defValue) { return defValue; }
            @Override public long getLong(String key, long defValue) { return defValue; }
            @Override public float getFloat(String key, float defValue) { return defValue; }
            @Override public boolean getBoolean(String key, boolean defValue) { return "muted".equals(key) ? inMemory[0] : defValue; }
            @Override public boolean contains(String key) { return "muted".equals(key); }
            @Override public void registerOnSharedPreferenceChangeListener(OnSharedPreferenceChangeListener listener) { }
            @Override public void unregisterOnSharedPreferenceChangeListener(OnSharedPreferenceChangeListener listener) { }
            @Override public Editor edit() {
                return new Editor() {
                    Boolean pending;
                    @Override public Editor putString(String key, String value) { return this; }
                    @Override public Editor putStringSet(String key, java.util.Set<String> values) { return this; }
                    @Override public Editor putInt(String key, int value) { return this; }
                    @Override public Editor putLong(String key, long value) { return this; }
                    @Override public Editor putFloat(String key, float value) { return this; }
                    @Override public Editor putBoolean(String key, boolean value) { if ("muted".equals(key)) pending = value; return this; }
                    @Override public Editor remove(String key) { return this; }
                    @Override public Editor clear() { return this; }
                    @Override public boolean commit() {
                        commitCalls[0]++;
                        if (pending != null) inMemory[0] = pending;
                        // Simulate Android SharedPreferencesImpl publishing to memory before disk I/O finishes.
                        observedDuringCommit[0] = Config.muteState(holder[0]);
                        return allowCommit[0];
                    }
                    @Override public void apply() { if (pending != null) inMemory[0] = pending; }
                };
            }
        };
        holder[0] = new ContextWrapper(getTargetContext()) {
            @Override public SharedPreferences getSharedPreferences(String name, int mode) { return failingPrefs; }
        };
        try {
            resetMuteCache();
            Config.MuteState initial = Config.muteState(holder[0]);
            require(initial.muted && initial.revision == 0, "Initial mute snapshot mismatch");
            // Redundant same-value call must not hit commit().
            Config.setMuted(holder[0], true);
            require(commitCalls[0] == 0 && Config.muteState(holder[0]).revision == 0, "Redundant mute triggered commit");
            boolean failed = false;
            try { Config.setMuted(holder[0], false); } catch (IllegalStateException expected) { failed = true; }
            require(failed, "Failed mute commit did not throw");
            require(observedDuringCommit[0] != null && observedDuringCommit[0].muted && observedDuringCommit[0].revision == 0,
                    "Uncommitted mute value leaked during commit");
            require(inMemory[0] && Config.muted(holder[0]) && Config.muteState(holder[0]).revision == 0 && MicService.muted,
                    "Failed commit corrupted mute snapshot or rollback");
            allowCommit[0] = true;
            Config.setMuted(holder[0], false);
            Config.MuteState updated = Config.muteState(holder[0]);
            require(!updated.muted && updated.revision == 1 && !MicService.muted, "Successful commit did not publish snapshot");
        } finally {
            resetMuteCache();
            MicService.muted = previousServiceMute;
        }
    }
    private void coordinatorStopIfOwned() {
        CaptureCoordinator coordinator = new CaptureCoordinator();
        Fake aFake = new Fake(), bFake = new Fake();
        aFake.enabled = false; bFake.enabled = false;
        CaptureLoop a = new CaptureLoop(aFake, new Events());
        CaptureLoop b = new CaptureLoop(bFake, new Events());
        coordinator.start(a);
        coordinator.start(b);
        require(!coordinator.stopIfOwned(a), "Replaced session claimed coordinator ownership");
        require(coordinator.owns(b), "Stale stopIfOwned cleared successor");
        require(coordinator.stopIfOwned(b) && !coordinator.owns(b) && !coordinator.stopIfOwned(b), "Active stopIfOwned did not claim once");
    }
    private void resetMuteCache() throws Exception {
        java.lang.reflect.Field field = Config.class.getDeclaredField("mute");
        field.setAccessible(true); field.set(null, null);
    }
    private void terminalFailures() throws Exception {
        for (boolean badSender : new boolean[]{false, true}) {
            Fake fake = new Fake() {
                @Override public CaptureLoop.Input openInput() { inputs.incrementAndGet(); return input((a, b, c) -> -2); }
                @Override public CaptureLoop.Sender openSender(boolean muted) {
                    if (badSender) throw new UnsatisfiedLinkError("test missing JNI");
                    return super.openSender(muted);
                }
            };
            Events events = new Events(); start(new CaptureLoop(fake, events)); events.complete();
            require(events.disabled && events.recoveries == 0, "Permanent failure retried");
            require(fake.inputs.get() == fake.inputCloses.get(), "Terminal failure leaked input");
        }
    }
    private void replacement() throws Exception {
        CaptureCoordinator coordinator = new CaptureCoordinator();
        CountDownLatch closing = new CountDownLatch(1), allowClose = new CountDownLatch(1);
        AtomicInteger firstInputClosed = new AtomicInteger();
        Fake first = new Fake() {
            @Override public CaptureLoop.Input openInput() {
                inputs.incrementAndGet();
                return new CaptureLoop.Input() {
                    @Override public int read(short[] frame, int offset, int count) { return 0; }
                    @Override public void close() { inputCloses.incrementAndGet(); firstInputClosed.incrementAndGet(); }
                };
            }
            @Override public CaptureLoop.Sender openSender(boolean muted) {
                senders.incrementAndGet();
                return new CaptureLoop.Sender() {
                    @Override public void mute(boolean value) { }
                    @Override public void push(short[] pcm) { }
                    @Override public String status() { return "test"; }
                    @Override public void close() {
                        closing.countDown();
                        try { require(allowClose.await(5, TimeUnit.SECONDS), "Release not permitted"); }
                        catch (InterruptedException error) { throw new AssertionError(error); }
                        senderCloses.incrementAndGet();
                    }
                };
            }
        };
        Fake skipped = new Fake(), latest = new Fake();
        Events one = new Events(), two = new Events(), three = new Events();
        CaptureLoop a = new CaptureLoop(first, one), b = new CaptureLoop(skipped, two), c = new CaptureLoop(latest, three);
        try {
            coordinator.start(a); await(() -> first.inputs.get() == 1, 2000);
            coordinator.stop(a); coordinator.start(b);
            require(closing.await(2, TimeUnit.SECONDS), "Old sender did not enter shutdown");
            require(firstInputClosed.get() == 1, "Microphone release waited on network shutdown");
            coordinator.start(c);
            coordinator.stop(a); // delayed old Service.onDestroy must not cancel c
            require(coordinator.owns(c) && coordinator.active(), "Old owner cancelled successor");
            require(skipped.inputs.get() == 0 && latest.inputs.get() == 0, "New microphone opened before old sender closed");
            allowClose.countDown(); three.complete(); one.complete();
            require(skipped.inputs.get() == 0 && latest.inputs.get() == 1, "Replacement did not coalesce requests");
            require(first.inputCloses.get() == 1 && latest.inputCloses.get() == 1, "Resource cleanup mismatch");
        } finally { allowClose.countDown(); coordinator.stopCurrent(); }
    }

    private void resetIntentCache() throws Exception {
        java.lang.reflect.Field field = Config.class.getDeclaredField("desired");
        field.setAccessible(true); field.set(null, null);
    }
    private Context stateContext(File files) {
        return new ContextWrapper(getTargetContext()) {
            @Override public File getFilesDir() { return files; }
            @Override public SharedPreferences getSharedPreferences(String name, int mode) {
                return super.getSharedPreferences("capture-intent-regression", mode);
            }
        };
    }
    private void persistedIntent() throws Exception {
        File dir = new File(getTargetContext().getCacheDir(), "capture-intent-test");
        require(dir.mkdirs() || dir.isDirectory(), "Cannot create test directory");
        Context isolated = stateContext(dir);
        File marker = new File(dir, "desired");
        try {
            marker.delete();
            Config.prefs(isolated).edit().putBoolean("enabled", true).commit();
            resetIntentCache();
            require(!Config.enabled(isolated), "Stale preferences revived recording without a marker");
            Config.setEnabled(isolated, true); resetIntentCache();
            require(Config.enabled(isolated), "Complete intent did not survive cold read");
            Config.setEnabled(isolated, false); resetIntentCache();
            require(!Config.enabled(isolated), "Stopped intent resumed after cold read");
            require(new String(new android.util.AtomicFile(marker).readFully(), StandardCharsets.UTF_8).equals("off"), "Root marker retained on");
        } finally {
            Config.prefs(isolated).edit().clear().commit();
            new android.util.AtomicFile(marker).delete(); dir.delete(); resetIntentCache();
        }
    }
    private void stateWriteFailure() throws Exception {
        File blocker = new File(getTargetContext().getCacheDir(), "capture-intent-blocker");
        require(blocker.createNewFile() || blocker.isFile(), "Cannot create fault fixture");
        Context isolated = stateContext(blocker); // a file cannot contain desired
        try {
            resetIntentCache();
            boolean failed = false;
            try { Config.setEnabled(isolated, true); } catch (IllegalStateException expected) { failed = true; }
            require(failed && !Config.enabled(isolated), "Failed write retained in-memory start intent");
            resetIntentCache();
            require(!Config.enabled(isolated), "Failed write revived on cold read");
        } finally {
            Config.prefs(isolated).edit().clear().commit(); blocker.delete(); resetIntentCache();
        }
    }
}
