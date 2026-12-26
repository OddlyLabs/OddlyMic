package dev.oddlymic;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;

/** A completed denial is a hint for explanation, never proof of a permanent denial. */
final class PermissionGuidance {
    private static SharedPreferences history(Context context) {
        return context.getSharedPreferences("permission_history", Context.MODE_PRIVATE);
    }

    static boolean deniedBefore(Context context, String permission) {
        return history(context).getBoolean(permission, false);
    }

    static boolean needsExplanation(Activity activity, String permission) {
        return activity.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED
                && (deniedBefore(activity, permission) || activity.shouldShowRequestPermissionRationale(permission));
    }

    static void recordResult(Context context, String permission, String[] names, int[] grants) {
        // A dismissed/interrupted request is not evidence of a denial.
        if (names.length == 0 || names.length != grants.length) return;
        for (int i = 0; i < names.length; i++) {
            if (permission.equals(names[i])) {
                history(context).edit().putBoolean(permission, grants[i] != PackageManager.PERMISSION_GRANTED).apply();
                return;
            }
        }
    }

    static AlertDialog explain(Activity activity, String permission, int title, int rationale, int unavailable, Runnable retry) {
        int message = activity.shouldShowRequestPermissionRationale(permission) ? rationale : unavailable;
        AlertDialog dialog = new AlertDialog.Builder(activity, QoderTheme.dialogThemeRes(activity)).setTitle(title).setMessage(message)
                .setNegativeButton(R.string.permission_cancel, null)
                .setPositiveButton(R.string.permission_retry, (ignored, which) -> {
                    if (!activity.isFinishing() && !activity.isDestroyed()) retry.run();
                }).create();
        dialog.show();
        return dialog;
    }

    private PermissionGuidance() { }
}
