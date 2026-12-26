package dev.oddlymic;

import android.Manifest;
import android.app.ActivityManager;
import android.app.Instrumentation;
import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.SystemClock;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.BooleanSupplier;

/** Real Android Service entry points. Recording and camera access stay denied. */
final class ServiceChecks {
    static void run(RootChecks.Check check, Instrumentation instrumentation) throws Exception {
        check.run("boot cancels recovery with microphone permission denied", () -> recovery(instrumentation, Intent.ACTION_BOOT_COMPLETED));
        check.run("upgrade cancels recovery with microphone permission denied", () -> recovery(instrumentation, Intent.ACTION_MY_PACKAGE_REPLACED));
        check.run("ordinary foreground entry clears revoked recovery without starting", () -> recovery(instrumentation, null));
        check.run("resume button clears revoked recovery and updates UI immediately", () -> resumeButtonRevoked(instrumentation));
        check.run("unrelated broadcasts leave recording preferences intact", () -> ignoredAction(instrumentation));
        check.run("background FGS restriction classifier only matches null system restarts", ServiceChecks::backgroundRestrictionClassifier);
        check.run("real MicService rejects denied microphone and cancels persisted recovery", () -> entry(instrumentation, false));
        check.run("real notification Stop PendingIntent cancels recovery and shuts down service", () -> entry(instrumentation, true));
    }

    private static void backgroundRestrictionClassifier() {
        Intent explicit = new Intent("dev.oddlymic.START");
        require(MicService.isBackgroundStartRestriction(null, new SecurityException("fgs")), "Null restart SecurityException not classified");
        require(!MicService.isBackgroundStartRestriction(explicit, new SecurityException("fgs")), "Explicit start SecurityException preserved recovery");
        require(!MicService.isBackgroundStartRestriction(null, new IllegalStateException("other")), "Generic RuntimeException misclassified");
        if (android.os.Build.VERSION.SDK_INT >= 31) {
            android.app.ForegroundServiceStartNotAllowedException blocked =
                    new android.app.ForegroundServiceStartNotAllowedException("bg");
            require(MicService.isBackgroundStartRestriction(null, blocked), "Null restart FGS block not classified");
            require(!MicService.isBackgroundStartRestriction(explicit, blocked), "Explicit start FGS block preserved recovery");
        }
    }

    private static void resumeButtonRevoked(Instrumentation instrumentation) throws Exception {
        Context context = instrumentation.getTargetContext();
        requireDenied(context);
        MainActivity activity = (MainActivity) instrumentation.startActivitySync(
                new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        instrumentation.waitForIdleSync();
        try {
            AtomicBoolean focused = new AtomicBoolean();
            await(() -> {
                onMain(instrumentation, () -> focused.set(activity.hasWindowFocus() && !activity.isFinishing()));
                return focused.get();
            }, "Activity never reached the foreground");
            onMain(instrumentation, () -> {
                Config.setEnabled(context, true);
                Config.write(context, "heartbeat", "stale");
            });
            AtomicBoolean resumeShown = new AtomicBoolean();
            await(() -> {
                onMain(instrumentation, () -> resumeShown.set(
                        activity.findViewById(R.id.recording_resume).getVisibility() == android.view.View.VISIBLE));
                return resumeShown.get();
            }, "Resume button did not appear");
            onMain(instrumentation, () -> {
                activity.findViewById(R.id.recording_resume).performClick();
                // Must update immediately on click without waiting for the 1s refresh timer.
                require(!Config.enabled(context), "Resume click kept revoked recovery");
                require(activity.findViewById(R.id.recording_resume).getVisibility() == android.view.View.GONE,
                        "Resume button stayed visible after revocation");
                require("开始连接".contentEquals(((android.widget.Button) activity.findViewById(R.id.recording_start)).getText()),
                        "Start button stayed in stop state after resume click");
                require(activity.findViewById(R.id.connection_host).isEnabled(),
                        "Connection fields stayed disabled after resume click");
            });
            require("off".equals(new String(Files.readAllBytes(new File(context.getFilesDir(), "desired").toPath()),
                    StandardCharsets.UTF_8)), "Resume click did not persist off marker");
            require(!new File(context.getFilesDir(), "heartbeat").exists(), "Resume click left stale heartbeat");
            require(!MicService.active() && !servicePresent(context), "Resume click started service without permission");
        } finally {
            onMain(instrumentation, () -> { MicService.stopByUser(context); activity.finish(); });
        }
    }

    private static void ignoredAction(Instrumentation instrumentation) {
        Context context = instrumentation.getTargetContext();
        requireDenied(context);
        onMain(instrumentation, () -> {
            try {
                Config.setEnabled(context, true);
                new BootReceiver().onReceive(context, new Intent("dev.oddlymic.TEST"));
                require(Config.enabled(context), "Unrelated action changed settings");
            } finally { MicService.stopByUser(context); }
        });
    }

    private static void recovery(Instrumentation instrumentation, String action) throws Exception {
        Context context = instrumentation.getTargetContext();
        requireDenied(context);
        RecordingStart outstanding = new RecordingStart();
        int code = outstanding.awaitPermission();
        MainActivity activity = null;
        try {
            onMain(instrumentation, () -> {
                Config.setEnabled(context, true);
                Config.write(context, "heartbeat", "stale");
                if (action != null) new BootReceiver().onReceive(context, new Intent(action));
            });
            if (action == null) {
                activity = (MainActivity) instrumentation.startActivitySync(
                        new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                instrumentation.waitForIdleSync();
                MainActivity screen = activity;
                onMain(instrumentation, () -> require(screen.findViewById(R.id.recording_resume).getVisibility()
                        == android.view.View.GONE, "Revoked entry offered resume"));
            }
            require(!Config.enabled(context) && !Config.prefs(context).getBoolean("enabled", true), "Stale recovery intent");
            require("off".equals(new String(Files.readAllBytes(new File(context.getFilesDir(), "desired").toPath()),
                    StandardCharsets.UTF_8)), "Stale recovery marker");
            require(!new File(context.getFilesDir(), "heartbeat").exists(), "Stale heartbeat");
            require(!outstanding.permissionResult(code, true), "Late permission result revived recording");
            require(!MicService.active() && !servicePresent(context), "Unexpected service start");
            requireDenied(context);
        } finally {
            MainActivity screen = activity;
            onMain(instrumentation, () -> { MicService.stopByUser(context); if (screen != null) screen.finish(); });
        }
    }

    private static void entry(Instrumentation instrumentation, boolean notificationStop) throws Exception {
        Context context = instrumentation.getTargetContext();
        requireDenied(context);
        require(!Config.enabled(context) && !MicService.active(), "Service checks require stopped recording intent");
        MainActivity activity = (MainActivity) instrumentation.startActivitySync(
                new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        instrumentation.waitForIdleSync();
        PendingIntent[] stop = new PendingIntent[1];
        try {
            AtomicBoolean focused = new AtomicBoolean();
            await(() -> {
                onMain(instrumentation, () -> focused.set(activity.hasWindowFocus() && !activity.isFinishing()));
                return focused.get();
            }, "Activity never reached the foreground");
            RecordingStart outstanding = new RecordingStart();
            int code = outstanding.awaitPermission();
            String waiting = "waiting-for-real-service-entry";
            onMain(instrumentation, () -> {
                requireDenied(context);
                Config.setEnabled(context, true);
                Config.write(context, "heartbeat", "service-regression");
                MicService.status = waiting;
                Intent intent = new Intent(context, MicService.class);
                if (notificationStop) {
                    intent.setAction(MicService.STOP);
                    stop[0] = PendingIntent.getService(context, 1, intent,
                            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
                    try { stop[0].send(); }
                    catch (PendingIntent.CanceledException error) { throw new AssertionError(error); }
                } else {
                    ComponentName started = context.startService(intent);
                    require(started != null && MicService.class.getName().equals(started.getClassName()),
                            "System did not accept the explicit service start");
                }
            });
            AtomicBoolean exited = new AtomicBoolean();
            await(() -> {
                // Observe after onStartCommand completes on the main thread. The
                // in-memory stopped flag is set before the atomic file is saved.
                onMain(instrumentation, () -> exited.set(!Config.enabled(context)
                        && !waiting.equals(MicService.status)));
                return exited.get();
            }, "Service did not clear the pending start intent");
            String expected = notificationStop ? "已由你停止" : "麦克风授权已撤回，请手动开始并重新授权";
            require(expected.equals(MicService.status), "Unexpected service exit: " + MicService.status);
            require(!Config.prefs(context).getBoolean("enabled", true), "Service retained enabled preferences");
            require("off".equals(new String(Files.readAllBytes(new File(context.getFilesDir(), "desired").toPath()),
                    StandardCharsets.UTF_8)), "Service did not persist the stopped marker");
            require(!outstanding.permissionResult(code, true) && !outstanding.pending(),
                    "Service exit left an older Activity start request alive");
            await(() -> !servicePresent(context), "MicService remained registered after stopSelfResult");
            require(!MicService.active(), "Service created or retained a capture session");
            require(!new File(context.getFilesDir(), "heartbeat").exists(), "Service exit retained the old heartbeat");
            requireDenied(context);
        } finally {
            if (stop[0] != null) stop[0].cancel();
            onMain(instrumentation, () -> { MicService.stopByUser(context); activity.finish(); });
        }
    }

    @SuppressWarnings("deprecation") // Android still returns the caller's own services.
    private static boolean servicePresent(Context context) {
        for (ActivityManager.RunningServiceInfo info : context.getSystemService(ActivityManager.class).getRunningServices(100)) {
            if (MicService.class.getName().equals(info.service.getClassName())) return true;
        }
        return false;
    }

    private static void requireDenied(Context context) {
        require(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_DENIED,
                "Service tests must not have microphone permission");
        require(context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_DENIED,
                "Service tests must not have camera permission");
    }

    private static void await(BooleanSupplier ready, String failure) throws Exception {
        long deadline = SystemClock.uptimeMillis() + 5000;
        while (!ready.getAsBoolean()) {
            require(SystemClock.uptimeMillis() < deadline, failure);
            Thread.sleep(20);
        }
    }

    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> failure = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable error) { failure.set(error); } });
        if (failure.get() != null) throw new AssertionError("Service entry failed", failure.get());
    }

    private static void require(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }
}
