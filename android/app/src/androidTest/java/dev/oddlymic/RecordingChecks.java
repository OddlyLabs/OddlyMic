package dev.oddlymic;

import android.Manifest;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.widget.Button;
import java.util.concurrent.atomic.AtomicReference;

/** Granted paths use a fake service target; the real microphone stays denied. */
final class RecordingChecks {
    static void run(RootChecks.Check check, Instrumentation instrumentation) throws Exception {
        check.run("recording authorization waits for foreground and dispatches once", RecordingChecks::foreground);
        check.run("cancelled and duplicate permission results cannot start a newer request", RecordingChecks::staleResults);
        check.run("stop from another Activity invalidates every outstanding start", () -> externalStop(instrumentation));
        check.run("denied or interrupted permission requests permit a manual retry", RecordingChecks::denied);
        check.run("permission revocation before dispatch clears recovery intent", RecordingChecks::revoked);
        check.run("failed persistence or service launch clears intent and does not retry", RecordingChecks::failedLaunch);
        check.run("recovery and cold recreation respect stopped intent", RecordingChecks::recovery);
        check.run("stopped Root resume extras are consumed across Activity recreation", () -> stoppedResume(instrumentation));
        check.run("stop remains available before service activation", () -> stopBeforeService(instrumentation));
    }

    private static final class Fake implements RecordingStart.Target {
        boolean allowed = true, enabled, failEnable, failLaunch;
        int enables, launches, losses, failures;
        @Override public boolean microphoneAllowed() { return allowed; }
        @Override public boolean recoveryEnabled() { return enabled; }
        @Override public void enable() { enables++; enabled = true; if (failEnable) throw new IllegalStateException("persist"); }
        @Override public void launch() { launches++; if (failLaunch) throw new IllegalStateException("foreground"); }
        @Override public void permissionLost() { losses++; enabled = false; }
        @Override public void launchFailed() { failures++; enabled = false; }
    }

    private static void foreground() {
        RecordingStart request = new RecordingStart(); Fake target = new Fake();
        int code = request.awaitPermission();
        require(!request.dispatch(true, target) && target.enables == 0, "Unanswered permission started service");
        require(request.permissionResult(code, true), "Current response rejected");
        require(!request.dispatch(false, target) && request.pending() && target.enables == 0, "Background response armed recording");
        require(request.dispatch(true, target) && target.enabled && target.enables == 1 && target.launches == 1, "Foreground start missing");
        require(!request.dispatch(true, target) && !request.pending() && target.launches == 1, "Start duplicated");
        request.userStart(); request.cancel();
        require(!request.dispatch(true, target) && target.launches == 1, "Stop did not cancel a ready start");
    }

    private static void staleResults() {
        RecordingStart request = new RecordingStart(); Fake target = new Fake();
        int first = request.awaitPermission(); request.cancel();
        int next = request.awaitPermission();
        require(first != next && !request.permissionResult(first, true), "Old request matched successor");
        require(request.pending() && !request.dispatch(true, target), "Old result changed successor");
        require(request.permissionResult(next, true) && !request.permissionResult(next, false), "Duplicate result changed authorization");
        require(request.dispatch(true, target) && target.launches == 1, "Successor did not start exactly once");
        request.cancel();
        require(!request.permissionResult(next, true) && !request.dispatch(true, target), "Stopped request revived");
        RecordingStart replacement = new RecordingStart();
        require(replacement.awaitPermission() != next, "Fresh Activity reused an outstanding code");
    }

    private static void denied() {
        RecordingStart request = new RecordingStart(); Fake target = new Fake();
        for (int attempt = 0; attempt < 3; attempt++) {
            int code = request.awaitPermission();
            require(request.permissionResult(code, false) && !request.pending(), "Denial left pending start");
            require(!request.dispatch(true, target) && target.enables == 0, "Cancelled response enabled recording");
        }
        request.awaitPermission(); request.cancel(); // requestPermissions throwing uses the same cancellation path.
        request.userStart();
        require(request.dispatch(true, target) && target.launches == 1, "Failure prevented manual retry");
    }

    private static void externalStop(Instrumentation instrumentation) {
        RecordingStart permission = new RecordingStart(), ready = new RecordingStart(), recovery = new RecordingStart();
        Fake target = new Fake();
        int code = permission.awaitPermission(); ready.userStart(); recovery.resumeExisting();
        // Use the production stop entry, as another Activity or notification would.
        onMain(instrumentation, () -> MicService.stopByUser(instrumentation.getTargetContext()));
        require(!permission.permissionResult(code, true) && !permission.pending(), "External stop left authorization alive");
        require(!ready.dispatch(true, target) && !recovery.dispatch(true, target) && target.launches == 0, "External stop left deferred start alive");
        ready.userStart(); require(ready.dispatch(true, target), "External stop blocked a later explicit start");
    }

    private static void revoked() {
        RecordingStart request = new RecordingStart(); Fake target = new Fake();
        int code = request.awaitPermission(); request.permissionResult(code, true);
        target.allowed = false; target.enabled = true;
        require(!request.dispatch(true, target) && !target.enabled && target.losses == 1 && target.launches == 0, "Permission not rechecked");
        target.allowed = true;
        require(!request.dispatch(true, target), "Permission restoration automatically restarted capture");
    }

    private static void failedLaunch() {
        for (boolean persistence : new boolean[]{true, false}) {
            RecordingStart request = new RecordingStart(); Fake target = new Fake();
            target.failEnable = persistence; target.failLaunch = !persistence;
            request.userStart();
            try { request.dispatch(true, target); throw new AssertionError("Failure swallowed"); }
            catch (IllegalStateException expected) { }
            require(!target.enabled && target.failures == 1 && !request.pending(), "Failure left recovery armed");
            require(!request.dispatch(true, target), "Failed start retried automatically");
            target.failEnable = false; target.failLaunch = false;
            request.userStart(); require(request.dispatch(true, target), "Manual retry rejected");
        }
    }

    private static void recovery() {
        RecordingStart request = new RecordingStart(); Fake target = new Fake();
        request.resumeExisting();
        require(!request.dispatch(true, target) && target.launches == 0 && !request.pending(), "Recovery bypassed stop");
        target.enabled = true;
        require(!request.dispatch(true, target), "Consumed recovery request replayed later");
        request.resumeExisting();
        require(!request.dispatch(false, target), "Recovery launched in background");
        target.enabled = false;
        require(!request.dispatch(true, target), "Stop between resume request and foreground ignored");
        target.enabled = true; request.resumeExisting();
        require(request.dispatch(true, target) && target.enables == 0, "Recovery rewrote user intent");
        request.userStart();
        require(!new RecordingStart().dispatch(true, target), "Cold Activity reconstructed an unsaved start");
    }

    private static MainActivity open(Instrumentation instrumentation, boolean resume) {
        Context context = instrumentation.getTargetContext();
        require(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_DENIED,
                "Recording UI tests require denied microphone permission");
        require(!MicService.active() && !Config.enabled(context), "Recording UI tests require stopped intent");
        MainActivity activity = (MainActivity) instrumentation.startActivitySync(new Intent(context, MainActivity.class)
                .putExtra("root_resume", resume).putExtra("resume_recording", resume).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        instrumentation.waitForIdleSync();
        return activity;
    }

    private static void stoppedResume(Instrumentation instrumentation) throws Exception {
        MainActivity first = open(instrumentation, true);
        AtomicReference<MainActivity> current = new AtomicReference<>(first);
        Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(MainActivity.class.getName(), null, false);
        try {
            onMain(instrumentation, () -> {
                require(!first.getIntent().hasExtra("root_resume") && !first.getIntent().hasExtra("resume_recording"), "Resume extras not consumed");
                first.recreate();
            });
            MainActivity recreated = (MainActivity) instrumentation.waitForMonitorWithTimeout(monitor, 15_000);
            require(recreated != null && recreated != first, "Resume Activity did not recreate"); current.set(recreated);
            instrumentation.waitForIdleSync();
            onMain(instrumentation, () -> {
                require(!recreated.getIntent().hasExtra("root_resume") && !recreated.getIntent().hasExtra("resume_recording"), "Rotation restored consumed extras");
                require("开始连接".contentEquals(((Button) recreated.findViewById(R.id.recording_start)).getText()), "Stopped intent changed UI");
            });
            require(!Config.enabled(first) && !MicService.active(), "Root resume revived stopped capture");
        } finally { instrumentation.removeMonitor(monitor); onMain(instrumentation, () -> current.get().finish()); }
    }

    private static void stopBeforeService(Instrumentation instrumentation) throws Exception {
        MainActivity activity = open(instrumentation, false);
        try {
            // Represent the interval after persisting a start and before service activation.
            // Never launch that service or change the actual permission.
            onMain(instrumentation, () -> Config.setEnabled(activity, true));
            long deadline = android.os.SystemClock.uptimeMillis() + 5000;
            AtomicReference<Boolean> stopping = new AtomicReference<>(false);
            do {
                onMain(instrumentation, () -> stopping.set("停止录音和自动连接".contentEquals(((Button) activity.findViewById(R.id.recording_start)).getText())));
                if (stopping.get()) break;
                Thread.sleep(20);
            } while (android.os.SystemClock.uptimeMillis() < deadline);
            require(stopping.get(), "UI lost Stop before service activation");
            onMain(instrumentation, () -> ((Button) activity.findViewById(R.id.recording_start)).performClick());
            require(!Config.enabled(activity) && !MicService.active(), "Stop did not clear queued intent");
        } finally {
            onMain(instrumentation, () -> { MicService.stopByUser(activity); activity.finish(); });
        }
    }

    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> failure = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable error) { failure.set(error); } });
        if (failure.get() != null) throw new AssertionError("Recording UI check failed", failure.get());
    }
    private static void require(boolean value, String message) { if (!value) throw new AssertionError(message); }
}
