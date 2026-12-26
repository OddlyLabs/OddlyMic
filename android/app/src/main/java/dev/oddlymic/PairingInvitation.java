package dev.oddlymic;

import android.content.Context;

/** Validated in the shared Rust parser. Keep only in memory until explicit Start. */
final class PairingInvitation {
    final String canonical, host, port, key, mode;
    final boolean autoDiscover, udp, opus;

    private PairingInvitation(String canonical, String[] fields) {
        this.canonical = canonical;
        mode = fields[1]; autoDiscover = fields[2].equals("auto");
        host = autoDiscover ? "" : fields[2]; port = fields[3]; key = fields[4];
        udp = !mode.equals("tcp"); opus = mode.equals("opus");
    }

    static PairingInvitation parse(String text) {
        if (text == null || text.length() > 256) throw new IllegalArgumentException("无效或不支持的 OddlyMic 配对码");
        String canonical = NativeBridge.parsePairing(text);
        String[] fields = canonical.split("\\|", -1);
        if (fields.length != 5) throw new IllegalArgumentException("无效的配对结果");
        return new PairingInvitation(canonical, fields);
    }

    String summary(Context context) {
        String transport = mode.equals("opus") ? "UDP Opus" : mode.equals("udp") ? "UDP PCM" : "TCP PCM";
        return context.getString(R.string.scan_summary, autoDiscover ? context.getString(R.string.scan_auto) : host, port, transport);
    }
}
