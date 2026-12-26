package dev.oddlymic;

import android.Manifest;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.AudioRecordingConfiguration;
import android.media.MediaRecorder;
import android.os.Build;

final class AndroidCapture implements CaptureLoop.Backend {
    private final Context context;
    private final String host, key;
    private final int port;
    private final boolean discover;
    private final int transport;

    AndroidCapture(Context context) {
        this.context = context.getApplicationContext();
        SharedPreferences prefs = Config.prefs(context);
        host = prefs.getString("host", "");
        key = PairingStorage.read(prefs);
        port = prefs.getInt("port", 48763);
        transport = prefs.getBoolean("udp", false) ? (prefs.getBoolean("opus", false) ? 3 : 2) : 1;
        discover = prefs.getBoolean("auto_discover", false);
    }
    @Override public boolean enabled() { return Config.enabled(context); }
    @Override public boolean permitted() {
        return context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }
    @Override public boolean muted() { return Config.muted(context); }
    @Override public Config.MuteState muteState() { return Config.muteState(context); }
    @Override public void prepareThread() {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_AUDIO);
    }
    @Override public CaptureLoop.Input openInput() {
        NativeBridge.validateSettings(host, port, key, discover);
        int minimum = AudioRecord.getMinBufferSize(48000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        if (minimum == AudioRecord.ERROR_BAD_VALUE)
            throw new CaptureLoop.InvalidInput("本设备不支持 48 kHz 单声道 PCM16 采集");
        if (minimum <= 0) throw new CaptureLoop.RetryInput("系统音频服务暂时不可用");
        int bufferBytes = Math.max(minimum, 480 * 2 * 4);
        int drainLimit = (bufferBytes + 1) / 2;
        AudioRecord recorder = null;
        try {
            recorder = new AudioRecord.Builder()
                .setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
                .setAudioFormat(new AudioFormat.Builder().setSampleRate(48000).setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                .setBufferSizeInBytes(bufferBytes).build();
            if (recorder.getState() != AudioRecord.STATE_INITIALIZED)
                throw new CaptureLoop.RetryInput("麦克风暂时无法初始化");
            recorder.startRecording();
            if (recorder.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING)
                throw new CaptureLoop.RetryInput("麦克风暂时无法开始录音");
            AudioRecord input = recorder;
            short[] drain = new short[480];
            return new CaptureLoop.Input() {
                @Override public int read(short[] frame, int offset, int count) {
                    try { return input.read(frame, offset, count, AudioRecord.READ_NON_BLOCKING); }
                    catch (IllegalStateException failure) { throw new CaptureLoop.RetryInput("麦克风状态失效", failure); }
                }
                @Override public void flush() {
                    int remaining = drainLimit;
                    while (remaining > 0) {
                        int request = Math.min(drain.length, remaining);
                        int count = read(drain, 0, request);
                        if (count == -2 || count > request)
                            throw new CaptureLoop.InvalidInput("麦克风返回无效长度/参数：" + count);
                        if (count < 0) throw new CaptureLoop.RetryInput("麦克风读取失败：" + count);
                        if (count == 0) break;
                        remaining -= count;
                    }
                }
                @Override public boolean silenced() {
                    if (Build.VERSION.SDK_INT < 29) return false;
                    try {
                        AudioRecordingConfiguration config = input.getActiveRecordingConfiguration();
                        return config != null && config.isClientSilenced();
                    } catch (IllegalStateException failure) {
                        throw new CaptureLoop.RetryInput("麦克风配置暂时不可用", failure);
                    }
                }
                @Override public void close() { release(input); }
            };
        } catch (SecurityException failure) {
            release(recorder);
            throw failure;
        } catch (IllegalStateException failure) {
            release(recorder);
            throw new CaptureLoop.RetryInput("麦克风暂时不可用", failure);
        } catch (RuntimeException failure) {
            release(recorder);
            throw failure;
        }
    }
    private static void release(AudioRecord recorder) {
        if (recorder == null) return;
        try { recorder.stop(); } catch (IllegalStateException ignored) { }
        finally { recorder.release(); }
    }
    @Override public CaptureLoop.Sender openSender(boolean muted) {
        return openSender(new Config.MuteState(muted, 0L));
    }
    @Override public CaptureLoop.Sender openSender(Config.MuteState mute) {
        long handle = NativeBridge.startTransportWithRevision(host, port, key, transport, discover, mute.muted, mute.revision);
        if (handle == 0) throw new IllegalStateException("无法创建发送会话");
        return new CaptureLoop.Sender() {
            private volatile boolean closed;
            @Override public void mute(boolean value) { NativeBridge.setMuted(handle, value); }
            @Override public void mute(boolean value, long revision) {
                if (!closed) NativeBridge.setMutedRevision(handle, value, revision);
            }
            @Override public void push(short[] frame) { NativeBridge.push(handle, frame); }
            @Override public boolean push(short[] frame, long revision) {
                return NativeBridge.pushRevision(handle, frame, revision);
            }
            @Override public String status() { return NativeBridge.status(handle); }
            @Override public void close() { closed = true; NativeBridge.stop(handle); }
        };
    }
}
