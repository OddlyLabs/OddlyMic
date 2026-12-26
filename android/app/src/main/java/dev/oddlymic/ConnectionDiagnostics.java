package dev.oddlymic;

import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.Executor;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Discovery only: never starts a service, requests permission, or saves settings. */
final class ConnectionDiagnostics {
    interface Backend { String inspect(Input input) throws Exception; }
    static final ConnectionDiagnostics INSTANCE = new ConnectionDiagnostics(
            task -> new Thread(task, "oddlymic-connection-check").start(),
            input -> NativeBridge.inspectDiscovery(input.host, input.key, input.autoDiscover));

    static final class Input {
        final String host, key, fingerprint, summary, mode;
        final int port;
        final boolean udp, autoDiscover;

        Input(String host, String port, String key, boolean udp, boolean autoDiscover) {
            this(host, port, key, udp, false, autoDiscover);
        }
        Input(String host, String port, String key, boolean udp, boolean opus, boolean autoDiscover) {
            this.host = host.trim();
            this.key = key.trim();
            try { this.port = Integer.parseInt(port.trim()); }
            catch (NumberFormatException error) { throw new IllegalArgumentException("端口应为 1–65535 的整数"); }
            if (this.port < 1 || this.port > 65535) throw new IllegalArgumentException("端口范围是 1–65535");
            if (!this.key.matches("[0-9a-fA-F]{64}")) throw new IllegalArgumentException("密钥应为 64 位十六进制字符");
            this.udp = udp;
            this.mode = mode(udp, opus);
            this.autoDiscover = autoDiscover;
            this.fingerprint = fingerprint(host, port, key, udp, opus, autoDiscover);
            this.summary = (this.host.isEmpty() ? "同一局域网搜索" : "定向检查 " + this.host + ":" + this.port)
                    + " · 手机 " + label(mode);
        }

        boolean broadcast() { return host.isEmpty() && autoDiscover; }
    }

    // Completed snapshots contain a comparison digest, never the pairing secret or an Activity.
    static final class Snapshot {
        final boolean busy;
        final long finishedAt;
        final String fingerprint, summary, message;
        Snapshot(boolean busy, long finishedAt, String fingerprint, String summary, String message) {
            this.busy = busy; this.finishedAt = finishedAt;
            this.fingerprint = fingerprint; this.summary = summary; this.message = message;
        }
    }

    private final Executor executor;
    private final Backend backend;
    private volatile Snapshot snapshot = new Snapshot(false, 0, null, null, null);

    ConnectionDiagnostics(Executor executor, Backend backend) { this.executor = executor; this.backend = backend; }
    Snapshot snapshot() { return snapshot; }

    synchronized boolean start(Input input) {
        if (snapshot.busy) return false;
        snapshot = new Snapshot(true, 0, input.fingerprint, input.summary, null);
        try {
            executor.execute(() -> {
                String message = "检查中断，请重试。";
                try { message = Result.parse(backend.inspect(input)).describe(input); }
                catch (Exception | LinkageError failure) {
                    // Do not surface arbitrary native/backend messages or settings in errors.
                    message = "检查失败，无法确认电脑状态。请确认网络可用后重试。";
                } finally {
                    snapshot = new Snapshot(false, System.currentTimeMillis(), input.fingerprint, input.summary, message);
                }
            });
        } catch (RuntimeException failure) {
            snapshot = new Snapshot(false, System.currentTimeMillis(), input.fingerprint, input.summary, "无法启动检查，请重试。");
        }
        return true;
    }

    static String fingerprint(String host, String port, String key, boolean udp, boolean autoDiscover) {
        return fingerprint(host, port, key, udp, false, autoDiscover);
    }
    static String mode(boolean udp, boolean opus) { return udp ? (opus ? "opus" : "udp") : "tcp"; }
    static String label(String mode) { return mode.equals("opus") ? "UDP Opus" : mode.equals("udp") ? "UDP PCM" : "TCP PCM"; }
    static String fingerprint(String host, String port, String key, boolean udp, boolean opus, boolean autoDiscover) {
        String value = host.trim() + "\n" + port.trim() + "\n" + key.trim().toLowerCase(Locale.ROOT)
                + "\n" + mode(udp, opus) + "\n" + autoDiscover;
        try {
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8));
            StringBuilder hex = new StringBuilder(64);
            for (byte part : digest) hex.append(Character.forDigit((part & 255) >>> 4, 16)).append(Character.forDigit(part & 15, 16));
            return hex.toString();
        } catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }

    static final class Endpoint {
        final String host;
        final int port;
        final boolean udp;
        final String mode;
        Endpoint(String host, int port, String mode) { this.host = host; this.port = port; this.mode = mode; this.udp = !mode.equals("tcp"); }
    }

    static final class Result {
        final String kind;
        final List<Endpoint> receivers;
        final boolean truncated;
        private Result(String kind, List<Endpoint> receivers, boolean truncated) {
            this.kind = kind;
            this.receivers = Collections.unmodifiableList(receivers);
            this.truncated = truncated;
        }

        static Result parse(String text) {
            try {
                if (text == null || text.length() > 4096) throw new JSONException("size");
                JSONObject object = new JSONObject(text);
                if (!Integer.valueOf(1).equals(object.get("version"))) throw new JSONException("version");
                String kind = object.getString("kind");
                List<Endpoint> receivers = new ArrayList<>();
                if (kind.equals("loopback") || kind.equals("ipv6")) return new Result(kind, receivers, false);
                if (!kind.equals("complete")) throw new JSONException("kind");
                if (!(object.get("truncated") instanceof Boolean)) throw new JSONException("truncated");
                boolean truncated = object.getBoolean("truncated");
                JSONArray entries = object.getJSONArray("receivers");
                if (entries.length() > 16 || (truncated && entries.length() != 16)) throw new JSONException("count");
                for (int i = 0; i < entries.length(); i++) {
                    JSONObject entry = entries.getJSONObject(i);
                    String host = entry.getString("host");
                    if (!validIpv4(host)) throw new JSONException("host");
                    Object port = entry.get("port");
                    if (!(port instanceof Integer) || (Integer) port < 1 || (Integer) port > 65535) throw new JSONException("port");
                    String mode = entry.getString("transport");
                    if (!mode.equals("tcp") && !mode.equals("udp") && !mode.equals("opus")) throw new JSONException("transport");
                    receivers.add(new Endpoint(host, (Integer) port, mode));
                }
                return new Result(kind, receivers, truncated);
            } catch (JSONException error) {
                throw new IllegalArgumentException("无法读取连接检查结果，请重试");
            }
        }

        private static boolean validIpv4(String host) {
            if (!host.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}")) return false;
            for (String part : host.split("\\.")) {
                if (Integer.parseInt(part) > 255 || (part.length() > 1 && part.startsWith("0"))) return false;
            }
            return true;
        }

        String describe(Input input) {
            if (kind.equals("loopback")) return "回环地址不使用局域网发现，本次未发送检查请求。\nUSB 模式请关闭自动查找、使用 TCP，并在电脑端确认设备已授权且 USB 转发已建立。本项检查不能验证 USB 音频连接。";
            if (kind.equals("ipv6")) return "局域网发现仅支持 IPv4，本次未发送检查请求。\n这不代表 IPv6 音频连接失败；可直接连接，或填写电脑的 IPv4 地址后检查。";
            if (receivers.isEmpty()) return "未收到持有同一密钥的电脑回应。\n请确认电脑接收端已启动并开启局域网发现、两端密钥一致，且防火墙允许 UDP 48764。检查同一网络、访客隔离或 VPN。\n没有回应不能区分密钥不一致、电脑离线和网络拦截，也不能据此判断手动音频连接失败。";
            StringBuilder text = new StringBuilder("收到已验证配对密钥的电脑回应：");
            for (Endpoint receiver : receivers) {
                text.append('\n').append(receiver.host).append(':').append(receiver.port)
                        .append(" · ").append(label(receiver.mode));
                if (!receiver.mode.equals(input.mode)) text.append(" · 模式不一致，请统一两端模式");
                if (!input.broadcast() && receiver.port != input.port) text.append(" · 端口不一致，手机填写的是 ").append(input.port);
                if (receiver.mode.equals(input.mode) && (input.broadcast() || receiver.port == input.port)) text.append(" · 发现设置匹配");
            }
            if (input.broadcast()) text.append("\n自动发现使用电脑回复的端口。");
            if (receivers.size() > 1) text.append("\n收到多个接收端或配置的回应；不同电脑建议使用不同配对密钥。");
            if (truncated) text.append("\n回应较多，仅显示前 16 项。");
            return text.append("\n仅确认发现服务和配对密钥；音频端口、音频握手、麦克风及电脑输出尚未验证。").toString();
        }
    }
}
