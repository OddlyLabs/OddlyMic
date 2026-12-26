package dev.oddlymic;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.os.Build;

public final class BootReceiver extends BroadcastReceiver {
    private static final int RESUME = 2;

    static void dismiss(Context context) {
        context.getSystemService(NotificationManager.class).cancel(RESUME);
    }

    static boolean canResume(Context context) {
        if (!Config.enabled(context)) return false;
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED)
            return true;
        MicService.stopAfterPermissionLoss(context);
        return false;
    }

    @Override public void onReceive(Context context, Intent intent) {
        String action = intent.getAction();
        if (!Intent.ACTION_BOOT_COMPLETED.equals(action) && !Intent.ACTION_MY_PACKAGE_REPLACED.equals(action)) return;
        // Android 14+ forbids microphone FGS starts directly from BOOT_COMPLETED.
        // Ordinary mode asks the user to resume; the optional root watchdog launches the activity.
        // Revoke stale intent even when notifications are disabled.
        if (!canResume(context) || MicService.active()) return;
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return;
        MicService.channels(context);
        PendingIntent open = PendingIntent.getActivity(context, RESUME,
            new Intent(context, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP)
                .putExtra("resume_recording", true),
            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification notification = new Notification.Builder(context, MicService.CHANNEL)
            .setSmallIcon(R.drawable.ic_mic).setContentTitle("OddlyMic · 麦克风已暂停")
            .setContentText("点击恢复麦克风连接")
            .setContentIntent(open).setAutoCancel(true).build();
        context.getSystemService(NotificationManager.class).notify(RESUME, notification);
    }
}
