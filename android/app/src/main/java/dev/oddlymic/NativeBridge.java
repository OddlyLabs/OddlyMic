package dev.oddlymic;

final class NativeBridge {
    static { System.loadLibrary("oddlymic_android"); }
    static native long startTransportWithRevision(String host, int port, String key, int transport, boolean autoDiscover, boolean muted, long muteRevision);
    static long startTransport(String host, int port, String key, int transport, boolean autoDiscover, boolean muted) {
        return startTransportWithRevision(host, port, key, transport, autoDiscover, muted, 0L);
    }
    static long start(String host, int port, String key, boolean udp, boolean autoDiscover, boolean muted) {
        return startTransport(host, port, key, udp ? 2 : 1, autoDiscover, muted);
    }
    static native String parsePairing(String text);
    static native void validateSettings(String host, int port, String key, boolean autoDiscover);
    // Blocking for approximately two seconds; call only on a background worker.
    static native String inspectDiscovery(String host, String key, boolean autoDiscover);
    static native void setMuted(long handle, boolean muted);
    static native boolean setMutedRevision(long handle, boolean muted, long revision);
    static native void push(long handle, short[] samples);
    static native boolean pushRevision(long handle, short[] samples, long revision);
    static native String status(long handle);
    static native void stop(long handle);
    private NativeBridge() {}
}
