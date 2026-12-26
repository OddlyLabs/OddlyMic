package dev.oddlymic;

import android.content.Context;
import android.content.SharedPreferences;
import android.util.AtomicFile;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;

final class Config {
    static final class MuteState {
        final boolean muted;
        final long revision;
        MuteState(boolean muted, long revision) { this.muted = muted; this.revision = revision; }
    }
    private static volatile Boolean desired;
    private static volatile MuteState mute;
    static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences("oddlymic", Context.MODE_PRIVATE);
    }
    static boolean enabled(Context context) {
        Boolean cached = desired;
        if (cached != null) return cached;
        synchronized (Config.class) {
            if (desired == null) {
                boolean marker = false;
                try {
                    marker = new String(new AtomicFile(new File(context.getFilesDir(), "desired")).readFully(), StandardCharsets.UTF_8).equals("on");
                } catch (Exception ignored) { }
                // Both persisted signals must agree before any automatic restart.
                desired = prefs(context).getBoolean("enabled", false) && marker;
            }
            return desired;
        }
    }
    static MuteState muteState(Context context) {
        MuteState cached = mute;
        if (cached != null) return cached;
        synchronized (Config.class) {
            if (mute == null) mute = new MuteState(prefs(context).getBoolean("muted", false), 0);
            return mute;
        }
    }
    static boolean muted(Context context) { return muteState(context).muted; }
    static void setMuted(Context context, boolean muted) {
        MuteState updated;
        synchronized (Config.class) {
            MuteState current = muteState(context);
            if (current.muted == muted) {
                MicService.muted = muted;
                return;
            }
            if (current.revision == Long.MAX_VALUE) {
                throw new IllegalStateException("静音修订号已达上限，请重启应用");
            }
            if (!prefs(context).edit().putBoolean("muted", muted).commit()) {
                // A failed commit can still have changed the in-process preferences.
                prefs(context).edit().putBoolean("muted", current.muted).apply();
                throw new IllegalStateException("无法保存静音状态");
            }
            updated = new MuteState(muted, current.revision + 1);
            mute = updated;
            MicService.muted = muted;
        }
        MicService.onMuteChanged(updated);
    }
    static synchronized void setEnabled(Context context, boolean enabled) {
        if (!enabled) RecordingStart.invalidateAll();
        desired = false;
        AtomicFile marker = new AtomicFile(new File(context.getFilesDir(), "desired"));
        try {
            if (!prefs(context).edit().putBoolean("enabled", enabled).commit())
                throw new IllegalStateException("Cannot save recording state");
            write(context, "desired", enabled ? "on" : "off");
            desired = enabled;
        } catch (RuntimeException failure) {
            // Stop immediately in memory even on full disk; remove the Root start
            // marker and prevent a later process from reviving stale preferences.
            marker.delete();
            RecordingStart.invalidateAll();
            prefs(context).edit().putBoolean("enabled", false).apply();
            throw failure;
        }
    }
    static void write(Context context, String name, String text) {
        AtomicFile file = new AtomicFile(new File(context.getFilesDir(), name));
        FileOutputStream stream = null;
        try {
            stream = file.startWrite();
            stream.write(text.getBytes(StandardCharsets.UTF_8));
            file.finishWrite(stream);
        } catch (Exception e) {
            if (stream != null) file.failWrite(stream);
            throw new IllegalStateException("Cannot write " + name, e);
        }
    }
    private Config() {}
}
