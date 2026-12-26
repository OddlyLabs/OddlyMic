package dev.oddlymic;

import android.Manifest;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import java.util.Collections;
import java.util.concurrent.atomic.AtomicReference;

/** Requests the real permission dialog but never grants microphone access. */
final class PermissionRecreationProbe {
    static void run(Instrumentation instrumentation, boolean waitForDenial) throws Exception {
        Context context = instrumentation.getTargetContext();
        require(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_DENIED,
                "Probe requires denied microphone permission");
        require(!MicService.active() && !Config.enabled(context), "Probe requires stopped recording intent");
        MainActivity first = (MainActivity) instrumentation.startActivitySync(
                new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        AtomicReference<MainActivity> current = new AtomicReference<>(first);
        Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(MainActivity.class.getName(), null, false);
        try {
            onMain(instrumentation, () -> {
                first.applyPairing("ODDLYMIC1|tcp|127.0.0.1|48763|" + String.join("", Collections.nCopies(32, "ab")));
                Button start = button(first.getWindow().getDecorView(), "开始连接");
                require(start != null, "Start button missing");
                start.performClick();
                require(button(first.getWindow().getDecorView(), "停止录音和自动连接") != null, "Permission wait did not begin");
            });
            // The system dialog owns focus. Recreate only the application Activity.
            instrumentation.waitForIdleSync();
            onMain(instrumentation, first::recreate);
            MainActivity recreated = (MainActivity) instrumentation.waitForMonitorWithTimeout(monitor, 15_000);
            require(recreated != null && recreated != first, "Permission-wait Activity did not recreate");
            current.set(recreated);
            instrumentation.waitForIdleSync();
            onMain(instrumentation, () -> require(button(recreated.getWindow().getDecorView(), "停止录音和自动连接") != null,
                    "Recreation discarded the pending recording permission request"));
            if (waitForDenial) {
                Bundle progress = new Bundle(); progress.putString("stream", "READY: recreated permission request; deny microphone and notifications in system UI\n");
                instrumentation.sendStatus(0, progress);
                AtomicReference<Boolean> denied = new AtomicReference<>(false);
                long deadline = android.os.SystemClock.uptimeMillis() + 120_000;
                do {
                    onMain(instrumentation, () -> denied.set(button(recreated.getWindow().getDecorView(), "开始连接") != null));
                    if (denied.get()) break;
                    Thread.sleep(50);
                } while (android.os.SystemClock.uptimeMillis() < deadline);
                require(denied.get(), "Permission denial did not clear pending start after recreation");
            }
            require(!MicService.active() && !Config.enabled(context), "Permission wait enabled recording");
            require(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_DENIED,
                    "Probe changed microphone permission");
        } finally {
            instrumentation.removeMonitor(monitor);
            onMain(instrumentation, () -> current.get().finish());
        }
    }
    private static Button button(View view, String text) {
        if (view instanceof Button && text.contentEquals(((Button) view).getText())) return (Button) view;
        if (view instanceof ViewGroup) for (int i = 0; i < ((ViewGroup) view).getChildCount(); i++) {
            Button result = button(((ViewGroup) view).getChildAt(i), text);
            if (result != null) return result;
        }
        return null;
    }
    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> error = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable failure) { error.set(failure); } });
        if (error.get() != null) throw new AssertionError("Permission UI check failed", error.get());
    }
    private static void require(boolean value, String message) { if (!value) throw new AssertionError(message); }
}
