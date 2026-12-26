package dev.oddlymic;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.TextView;
import com.journeyapps.barcodescanner.BarcodeView;
import java.lang.reflect.Field;
import java.util.Collections;
import java.util.Map;
import java.util.concurrent.atomic.AtomicReference;

/** Denial recovery with real Activities. Never grants camera or microphone access. */
final class PermissionChecks {
    static void run(RootChecks.Check check, Instrumentation instrumentation, boolean cameraChecks) throws Exception {
        Context context = instrumentation.getTargetContext();
        require(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_DENIED,
                "Permission checks require denied microphone");
        require(!cameraChecks || context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_DENIED,
                "Permission checks require denied camera");
        SharedPreferences history = context.getSharedPreferences("permission_history", Context.MODE_PRIVATE);
        Map<String, ?> before = history.getAll();
        try {
            check.run("interrupted and unrelated permission callbacks do not fabricate denial history", () -> history(context));
            check.run("microphone explanation can be cancelled without saving or starting recording", () -> microphone(instrumentation, false));
            check.run("recreating microphone explanation neither starts nor repeats authorization", () -> microphone(instrumentation, true));
            if (cameraChecks) {
                check.run("denied camera reopens without prompting and can return to the unchanged draft", () -> camera(instrumentation, false));
                check.run("denied camera explanation is dismissed safely across recreation", () -> camera(instrumentation, true));
            }
        } finally {
            SharedPreferences.Editor restore = history.edit().clear();
            for (Map.Entry<String, ?> entry : before.entrySet()) restore.putBoolean(entry.getKey(), (Boolean) entry.getValue());
            require(restore.commit(), "Cannot restore permission history");
        }
    }

    private static void history(Context context) {
        String probe = "dev.oddlymic.test.permission";
        require(!PermissionGuidance.deniedBefore(context, probe), "History fixture not isolated");
        PermissionGuidance.recordResult(context, probe, new String[0], new int[0]);
        PermissionGuidance.recordResult(context, probe, new String[]{probe}, new int[0]);
        PermissionGuidance.recordResult(context, probe, new String[]{Manifest.permission.POST_NOTIFICATIONS}, new int[]{PackageManager.PERMISSION_DENIED});
        require(!PermissionGuidance.deniedBefore(context, probe), "Incomplete or unrelated response marked denied");
        PermissionGuidance.recordResult(context, probe, new String[]{probe}, new int[]{PackageManager.PERMISSION_DENIED});
        require(PermissionGuidance.deniedBefore(context, probe), "Completed denial not retained");
        PermissionGuidance.recordResult(context, probe, new String[]{probe}, new int[]{PackageManager.PERMISSION_GRANTED});
        require(!PermissionGuidance.deniedBefore(context, probe), "Completed grant did not clear history");
    }

    private static MainActivity main(Instrumentation instrumentation) throws Exception {
        MainActivity activity = (MainActivity) instrumentation.startActivitySync(new Intent(instrumentation.getTargetContext(), MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        ready(instrumentation, activity); return activity;
    }

    private static void markDenied(Context context, String permission) {
        // UI metadata only; actual Android permission remains denied throughout.
        PermissionGuidance.recordResult(context, permission, new String[]{permission}, new int[]{PackageManager.PERMISSION_DENIED});
    }

    private static void microphone(Instrumentation instrumentation, boolean recreate) throws Exception {
        Context context = instrumentation.getTargetContext();
        markDenied(context, Manifest.permission.RECORD_AUDIO);
        Map<String, ?> saved = Config.prefs(context).getAll();
        MainActivity first = main(instrumentation);
        AtomicReference<MainActivity> current = new AtomicReference<>(first);
        try {
            onMain(instrumentation, () -> {
                first.applyPairing("ODDLYMIC1|tcp|127.0.0.1|48763|" + String.join("", Collections.nCopies(32, "ab")));
                require(first.findViewById(R.id.recording_permission).getVisibility() == View.VISIBLE, "No persistent denial explanation");
                ((Button) first.findViewById(R.id.recording_start)).performClick();
                require(dialog(first).isShowing(), "Explicit retry omitted explanation");
                require(((EditText) first.findViewById(R.id.connection_host)).isEnabled(), "Explanation locked draft");
            });
            if (recreate) {
                current.set(recreate(instrumentation, first));
                onMain(instrumentation, () -> require(!dialog(first).isShowing(), "Old permission dialog leaked"));
            } else {
                onMain(instrumentation, () -> dialog(first).getButton(AlertDialog.BUTTON_NEGATIVE).performClick());
                ready(instrumentation, first);
            }
            onMain(instrumentation, () -> {
                MainActivity activity = current.get();
                require(activity.findViewById(R.id.recording_permission).getVisibility() == View.VISIBLE, "Denial message lost on return");
                require("开始连接".contentEquals(((Button) activity.findViewById(R.id.recording_start)).getText()), "Explanation armed recording");
                require("127.0.0.1".contentEquals(((EditText) activity.findViewById(R.id.connection_host)).getText()), "Unsaved draft lost");
                require(activity.findViewById(R.id.pairing_scan).isEnabled() && activity.findViewById(R.id.connection_check).isEnabled(), "Denied microphone blocked other features");
            });
            require(saved.equals(Config.prefs(context).getAll()), "Explanation changed saved connection settings");
            require(!Config.enabled(context) && !MicService.active(), "Explanation started microphone");
        } finally { onMain(instrumentation, () -> current.get().finish()); }
    }

    private static void camera(Instrumentation instrumentation, boolean recreate) throws Exception {
        Context context = instrumentation.getTargetContext();
        markDenied(context, Manifest.permission.CAMERA);
        Map<String, ?> saved = Config.prefs(context).getAll();
        MainActivity main = main(instrumentation);
        AtomicReference<PairingScanActivity> current = new AtomicReference<>();
        Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(PairingScanActivity.class.getName(), null, false);
        try {
            onMain(instrumentation, () -> {
                ((EditText) main.findViewById(R.id.connection_host)).setText("192.0.2.9");
                ((Button) main.findViewById(R.id.pairing_scan)).performClick();
            });
            PairingScanActivity first = (PairingScanActivity) instrumentation.waitForMonitorWithTimeout(monitor, 10_000);
            require(first != null, "Scanner did not open"); current.set(first); ready(instrumentation, first);
            onMain(instrumentation, () -> {
                require(first.getString(R.string.permission_help).contentEquals(((Button) first.findViewById(R.id.scan_retry)).getText()), "Scanner still offers an unexplained retry");
                require(!((BarcodeView) first.findViewById(R.id.scan_preview)).isPreviewActive(), "Denied camera opened preview");
                ((Button) first.findViewById(R.id.scan_retry)).performClick();
                require(dialog(first).isShowing(), "Scanner help missing");
            });
            if (recreate) {
                current.set(recreate(instrumentation, first));
                onMain(instrumentation, () -> require(!dialog(first).isShowing(), "Old scanner explanation leaked"));
            } else {
                onMain(instrumentation, () -> dialog(first).getButton(AlertDialog.BUTTON_NEGATIVE).performClick());
                ready(instrumentation, first);
            }
            onMain(instrumentation, () -> {
                PairingScanActivity activity = current.get();
                require(activity.getString(R.string.scan_permission_denied).contentEquals(((TextView) activity.findViewById(R.id.scan_message)).getText()), "Scanner lost denial explanation");
                ((Button) activity.findViewById(R.id.scan_cancel)).performClick();
            });
            ready(instrumentation, main);
            onMain(instrumentation, () -> require("192.0.2.9".contentEquals(((EditText) main.findViewById(R.id.connection_host)).getText()), "Cancelled camera changed existing draft"));
            require(saved.equals(Config.prefs(context).getAll()) && !Config.enabled(context) && !MicService.active(), "Camera explanation persisted or started recording");
        } finally {
            instrumentation.removeMonitor(monitor);
            onMain(instrumentation, () -> { if (current.get() != null) current.get().finish(); main.finish(); });
        }
    }

    @SuppressWarnings("unchecked")
    private static <T extends Activity> T recreate(Instrumentation instrumentation, T activity) throws Exception {
        Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(activity.getClass().getName(), null, false);
        try {
            onMain(instrumentation, activity::recreate);
            T replacement = (T) instrumentation.waitForMonitorWithTimeout(monitor, 15_000);
            require(replacement != null && replacement != activity, "Activity did not recreate");
            ready(instrumentation, replacement); return replacement;
        } finally { instrumentation.removeMonitor(monitor); }
    }

    private static AlertDialog dialog(Activity activity) {
        try { Field field = activity.getClass().getDeclaredField("permissionDialog"); field.setAccessible(true); return (AlertDialog) field.get(activity); }
        catch (ReflectiveOperationException error) { throw new AssertionError("Permission dialog missing", error); }
    }
    private static void ready(Instrumentation instrumentation, Activity activity) throws Exception {
        instrumentation.waitForIdleSync();
        AtomicReference<Boolean> focused = new AtomicReference<>(false);
        long deadline = android.os.SystemClock.uptimeMillis() + 10_000;
        do {
            onMain(instrumentation, () -> focused.set(activity.hasWindowFocus() && !activity.isFinishing()));
            if (focused.get()) return;
            Thread.sleep(25);
        } while (android.os.SystemClock.uptimeMillis() < deadline);
        throw new AssertionError("Activity did not return to foreground");
    }
    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> failure = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable error) { failure.set(error); } });
        if (failure.get() != null) throw new AssertionError("Permission recovery check failed", failure.get());
    }
    private static void require(boolean value, String message) { if (!value) throw new AssertionError(message); }
}
