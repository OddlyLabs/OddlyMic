package dev.oddlymic;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.*;
import java.io.File;

public final class MicService extends Service {
    static final String CHANNEL = "microphone";
    static final String STOP = "dev.oddlymic.STOP";
    static final String MUTE = "dev.oddlymic.MUTE";
    static final String EXTRA_MUTED = "dev.oddlymic.EXTRA_MUTED";
    static volatile boolean muted;
    static volatile String status = "Ready";
    private static final CaptureCoordinator CAPTURE = new CaptureCoordinator();
    private static volatile MicService running;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Session session;
    private boolean destroyed;
    private int lastStartId;
    private long lastWakeRenew;
    private PowerManager.WakeLock wakeLock;
    private WifiManager.WifiLock wifiLock;

    static boolean active() { return CAPTURE.active(); }

    static void onMuteChanged(Config.MuteState state) {
        CAPTURE.onMuteChanged(state);
        MicService service = running;
        if (service != null) service.refreshNotificationAsync();
    }

    static boolean isBackgroundStartRestriction(Intent intent, RuntimeException error) {
        if (intent != null) return false;
        if (Build.VERSION.SDK_INT >= 31 && error instanceof ForegroundServiceStartNotAllowedException) return true;
        return error instanceof SecurityException;
    }

    private static int startMode() {
        return Build.VERSION.SDK_INT >= 31 ? START_NOT_STICKY : START_STICKY;
    }

    static void channels(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(CHANNEL, "Microphone streaming", NotificationManager.IMPORTANCE_LOW));
    }

    static void stopByUser(Context context) {
        stop(context, "已由你停止");
    }

    static void stopAfterPermissionLoss(Context context) {
        stop(context, "麦克风未授权，录音已停止");
    }

    static void stopAfterStartFailure(Context context) {
        stop(context, "启动连接失败，请手动重试");
    }

    private static void stop(Context context, String message) {
        String failure = null;
        try { Config.setEnabled(context, false); }
        catch (RuntimeException error) { failure = error.getMessage(); }
        finally {
            CAPTURE.stopCurrent();
            context.stopService(new Intent(context, MicService.class));
            new File(context.getFilesDir(), "heartbeat").delete();
            BootReceiver.dismiss(context);
        }
        status = failure == null ? message : message + "；保存停止状态失败：" + failure;
    }

    private Notification notification(String text) {
        boolean isMuted = Config.muted(this);
        muted = isMuted;
        PendingIntent open = PendingIntent.getActivity(this, 0,
            new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent stop = PendingIntent.getService(this, 1, new Intent(this, MicService.class).setAction(STOP), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        PendingIntent mute = PendingIntent.getService(this, 2,
            new Intent(this, MicService.class).setAction(MUTE).putExtra(EXTRA_MUTED, !isMuted),
            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.ic_mic)
            .setContentTitle(isMuted ? "OddlyMic · 已静音，保持连接" : "OddlyMic · 麦克风连接服务").setContentText(text)
            .setContentIntent(open).setOngoing(true).setOnlyAlertOnce(true)
            .addAction(new Notification.Action.Builder(null, isMuted ? "取消静音" : "静音", mute).build())
            .addAction(new Notification.Action.Builder(null, "停止", stop).build()).build();
    }

    private void refreshNotificationAsync() {
        main.post(() -> {
            if (destroyed || session == null || !CAPTURE.owns(session.loop) || !session.loop.active()) return;
            getSystemService(NotificationManager.class).notify(1, notification(status));
        });
    }

    @Override public void onCreate() { super.onCreate(); running = this; muted = Config.muted(this); channels(this); }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        lastStartId = startId;
        if (intent != null && STOP.equals(intent.getAction())) {
            stopByUser(this);
            stopSelfResult(startId);
            return START_NOT_STICKY;
        }
        if (!Config.enabled(this)) { stopSelfResult(startId); return START_NOT_STICKY; }
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            cancelIntent("麦克风授权已撤回，请手动开始并重新授权");
            stopSelfResult(startId);
            return START_NOT_STICKY;
        }
        if (intent != null && MUTE.equals(intent.getAction())) {
            if (session == null || !CAPTURE.owns(session.loop) || !session.loop.active()) {
                stopSelfResult(startId);
                return START_NOT_STICKY;
            }
            boolean target = intent.hasExtra(EXTRA_MUTED)
                ? intent.getBooleanExtra(EXTRA_MUTED, !muted)
                : !muted;
            try { Config.setMuted(this, target); }
            catch (RuntimeException error) { status = "静音设置失败：" + error.getMessage(); }
            getSystemService(NotificationManager.class).notify(1, notification(status));
            return startMode();
        }
        if (session != null && CAPTURE.owns(session.loop) && session.loop.active()) return startMode();
        try {
            status = "正在启动麦克风；等待上次会话释放资源";
            if (Build.VERSION.SDK_INT >= 30) startForeground(1, notification(status), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
            else startForeground(1, notification(status));
            BootReceiver.dismiss(this);
            if (wakeLock == null) {
                wakeLock = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "OddlyMic:stream");
                wakeLock.setReferenceCounted(false);
            }
            wakeLock.acquire(120_000L);
            lastWakeRenew = SystemClock.elapsedRealtime();
            WifiManager wifi = (WifiManager)getApplicationContext().getSystemService(WIFI_SERVICE);
            if (wifi != null && wifiLock == null) {
                wifiLock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "OddlyMic:wifi");
                wifiLock.setReferenceCounted(false);
            }
            if (wifiLock != null && !wifiLock.isHeld()) wifiLock.acquire();
            session = new Session();
            CAPTURE.start(session.loop);
            return startMode();
        } catch (RuntimeException error) {
            if (isBackgroundStartRestriction(intent, error)
                    && checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                status = "后台无法直接恢复麦克风，请打开应用恢复连接";
                CAPTURE.stopCurrent();
                session = null;
                new File(getFilesDir(), "heartbeat").delete();
                stopSelfResult(startId);
                return START_NOT_STICKY;
            }
            status = "无法启动麦克风服务：" + error.getMessage();
            cancelIntent(status);
            stopSelfResult(startId);
            return START_NOT_STICKY;
        }
    }

    private void cancelIntent(String message) {
        status = message;
        try { Config.setEnabled(this, false); }
        catch (RuntimeException error) { status += "；停止状态保存失败：" + error.getMessage(); }
        CAPTURE.stopCurrent();
        session = null;
        new File(getFilesDir(), "heartbeat").delete();
        BootReceiver.dismiss(this);
    }

    private void revokeIntentOffMain(String message) {
        String text = message;
        try { Config.setEnabled(this, false); }
        catch (RuntimeException error) { text += "；停止状态保存失败：" + error.getMessage(); }
        status = text;
        new File(getFilesDir(), "heartbeat").delete();
        BootReceiver.dismiss(this);
    }

    private final class Session implements CaptureLoop.Listener {
        private final String sessionId = java.util.UUID.randomUUID().toString();
        final CaptureLoop loop = new CaptureLoop(new AndroidCapture(MicService.this), this);
        private boolean current() { return !destroyed && session == this && CAPTURE.owns(loop); }

        @Override public void progress(String text, long frames, int recoveries) {
            main.post(() -> {
                if (!current() || !loop.active()) return;
                status = text + " | captured=" + frames + " recoveries=" + recoveries;
                try {
                    Config.write(MicService.this, "heartbeat", Long.toString(System.currentTimeMillis() / 1000));
                    Config.write(MicService.this, "status", status + " session=" + sessionId);
                    if (SystemClock.elapsedRealtime() - lastWakeRenew >= 60_000L) {
                        wakeLock.acquire(120_000L);
                        lastWakeRenew = SystemClock.elapsedRealtime();
                    }
                    getSystemService(NotificationManager.class).notify(1, notification(status));
                } catch (RuntimeException error) {
                    cancelIntent("无法保存采集状态：" + error.getMessage());
                    stopSelfResult(lastStartId);
                }
            });
        }
        @Override public void finished(String error, boolean disableIntent) {
            // Persist revocation synchronously so an imminent onDestroy() cannot drop it.
            if (CAPTURE.stopIfOwned(loop)) {
                if (disableIntent) revokeIntentOffMain(error);
                else if (error != null) status = error;
                new File(getFilesDir(), "heartbeat").delete();
            }
            main.post(() -> {
                if (destroyed || session != Session.this) return;
                session = null;
                stopSelfResult(lastStartId);
            });
        }
    }

    @Override public void onDestroy() {
        destroyed = true;
        if (running == this) running = null;
        main.removeCallbacksAndMessages(null);
        if (session != null) {
            boolean owner = CAPTURE.owns(session.loop);
            if (owner && Config.enabled(this)
                    && checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                cancelIntent("麦克风授权已撤回，请手动开始并重新授权");
            } else {
                CAPTURE.stop(session.loop);
                if (owner) new File(getFilesDir(), "heartbeat").delete();
                session = null;
            }
        }
        // Input.release and NativeBridge.stop run on the serial worker, never on
        // the main thread. Old completion callbacks cannot change a new session.
        if (wifiLock != null && wifiLock.isHeld()) wifiLock.release();
        if (wakeLock != null && wakeLock.isHeld()) wakeLock.release();
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) { return null; }
}
