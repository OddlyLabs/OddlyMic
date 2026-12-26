package dev.oddlymic;

import java.io.DataInputStream;
import java.io.IOException;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.util.concurrent.atomic.AtomicReference;

/** Real JNI network workers, synthetic keys, no AudioRecord or MicService. */
final class TransportChecks {
    private static final String KEY = "abababababababababababababababababababababababababababababababab";
    static void run(RootChecks.Check check) throws Exception {
        check.run("native sender stop wakes pending TCP and UDP handshakes", TransportChecks::stopHandshake);
        check.run("native sender stop does not cancel a different live handle", TransportChecks::separateHandles);
        check.run("native handshake deadline is not extended by trickled bytes", TransportChecks::deadline);
        check.run("native Opus pairing and mode validation preserve codec choice", TransportChecks::opusSettings);
        check.run("native mute revision barrier rejects stale frames and negative revisions", TransportChecks::muteRevisionBarrier);
    }
    private static void require(boolean value, String text) { if (!value) throw new AssertionError(text); }
    private static ServerSocket listener() throws IOException {
        ServerSocket listener = new ServerSocket(0, 4, InetAddress.getByName("127.0.0.1"));
        listener.setSoTimeout(5000);
        return listener;
    }
    private static long sender(ServerSocket listener, int mode) {
        return NativeBridge.startTransport("127.0.0.1", listener.getLocalPort(), KEY, mode, false, false);
    }
    private static Socket readHandshake(ServerSocket listener) throws IOException {
        Socket socket = listener.accept();
        try {
            socket.setSoTimeout(5000);
            DataInputStream input = new DataInputStream(socket.getInputStream());
            int length = input.readUnsignedShort();
            require(length > 0 && length <= 128, "Invalid native handshake length");
            input.readFully(new byte[length]);
            return socket;
        } catch (Exception error) { socket.close(); throw error; }
    }
    private static void quickStop(long handle) {
        long started = System.nanoTime();
        NativeBridge.stop(handle);
        long elapsed = System.nanoTime() - started;
        require(elapsed < 750_000_000L, "Native stop waited " + elapsed / 1_000_000 + " ms for the peer");
    }
    private static void stopHandshake() throws Exception {
        for (int mode : new int[]{1, 2, 3}) {
            try (ServerSocket listener = listener()) {
                long handle = sender(listener, mode);
                try (Socket peer = readHandshake(listener)) {
                    quickStop(handle);
                    require(peer.getInputStream().read() == -1, "Stopped sender left the peer open");
                } finally { NativeBridge.stop(handle); }
            }
        }
    }
    private static void separateHandles() throws Exception {
        try (ServerSocket listener = listener()) {
            long first = sender(listener, 1);
            try (Socket peer = readHandshake(listener)) {
                long second = sender(listener, 3);
                try (Socket other = readHandshake(listener)) {
                    quickStop(first);
                    require(peer.getInputStream().read() == -1, "First sender did not close");
                    other.setSoTimeout(100);
                    try { other.getInputStream().read(); throw new AssertionError("Stopping one handle closed another"); }
                    catch (SocketTimeoutException expected) { }
                    require(!NativeBridge.status(second).contains("Stopped"), "Second sender was stopped");
                    quickStop(second);
                } finally { NativeBridge.stop(second); }
            } finally { NativeBridge.stop(first); }
        }
    }
    private static void deadline() throws Exception {
        for (int mode : new int[]{1, 2, 3}) {
            try (ServerSocket listener = listener()) {
                long handle = sender(listener, mode);
                try (Socket peer = readHandshake(listener)) {
                    AtomicReference<Throwable> unexpected = new AtomicReference<>();
                    Thread trickle = new Thread(() -> {
                        try {
                            peer.getOutputStream().write(new byte[]{0, 80});
                            for (int i = 0; i < 80; i++) {
                                peer.getOutputStream().write(0);
                                Thread.sleep(75);
                            }
                        } catch (IOException expected) { /* Sender closed the expired operation. */ }
                        catch (InterruptedException expected) { Thread.currentThread().interrupt(); }
                        catch (Throwable error) { unexpected.set(error); }
                    });
                    trickle.start();
                    try {
                        long started = System.nanoTime();
                        String status;
                        do {
                            status = NativeBridge.status(handle);
                            if (!status.endsWith("retries=0")) break;
                            Thread.sleep(10);
                        } while (System.nanoTime() - started < 3_200_000_000L);
                        require(!status.endsWith("retries=0"), "Trickled native handshake never timed out");
                        require(System.nanoTime() - started >= 1_500_000_000L, "Handshake failed before exercising the deadline");
                    } finally {
                        NativeBridge.stop(handle);
                        trickle.interrupt();
                        trickle.join(3000);
                    }
                    require(!trickle.isAlive() && unexpected.get() == null, "Trickle fixture failed or leaked");
                } finally { NativeBridge.stop(handle); }
            }
        }
    }

    private static void opusSettings() {
        String invitation = "ODDLYMIC1|opus|auto|48763|" + KEY;
        require(NativeBridge.parsePairing(invitation).equals(invitation), "Opus pairing downgraded");
        for (int mode : new int[]{-1, 0, 4}) {
            try {
                long handle = NativeBridge.startTransport("127.0.0.1", 48763, KEY, mode, false, true);
                NativeBridge.stop(handle);
                throw new AssertionError("Unknown mode accepted");
            } catch (IllegalStateException expected) { }
        }
        String udp = "{\"version\":1,\"kind\":\"complete\",\"receivers\":[{\"host\":\"192.168.1.9\",\"port\":48763,\"transport\":\"udp\"}],\"truncated\":false}";
        ConnectionDiagnostics.Input input = new ConnectionDiagnostics.Input("192.168.1.9", "48763", KEY, true, true, false);
        require(ConnectionDiagnostics.Result.parse(udp).describe(input).contains("模式不一致"), "Opus and PCM considered equal");
        require(ConnectionDiagnostics.Result.parse(udp.replace("\"udp\"", "\"opus\"")).describe(input).contains("发现设置匹配"), "Opus report rejected");
        require(!input.fingerprint.equals(ConnectionDiagnostics.fingerprint("192.168.1.9", "48763", KEY, true, false, false)), "Opus edit retained PCM result");
    }

    private static void muteRevisionBarrier() throws Exception {
        short[] frame = new short[480];
        java.util.Arrays.fill(frame, (short) 1234);
        for (long bad : new long[]{-1L, Long.MIN_VALUE}) {
            try {
                long h = NativeBridge.startTransportWithRevision("127.0.0.1", 48763, KEY, 1, false, false, bad);
                NativeBridge.stop(h);
                throw new AssertionError("Negative initial revision accepted");
            } catch (IllegalStateException expected) { }
        }
        try (ServerSocket listener = listener()) {
            long handle = NativeBridge.startTransportWithRevision("127.0.0.1", listener.getLocalPort(), KEY, 1, false, false, 5L);
            try (Socket ignoredPeer = readHandshake(listener)) {
                require(!NativeBridge.pushRevision(handle, frame, 4L), "Stale revision 4 accepted on rev 5 sender");
                require(NativeBridge.status(handle).contains("dropped=1"), "Rejected rev 4 not counted: " + NativeBridge.status(handle));
                require(NativeBridge.pushRevision(handle, frame, 5L), "Current revision 5 rejected");
                require(NativeBridge.setMutedRevision(handle, true, 6L), "Monotonic advance to rev 6 failed");
                require(!NativeBridge.pushRevision(handle, frame, 5L), "Stale rev 5 accepted after rev 6 mute");
                require(NativeBridge.status(handle).contains("dropped=2"), "Rejected rev 5 not counted: " + NativeBridge.status(handle));
                require(!NativeBridge.setMutedRevision(handle, false, 5L), "Out-of-order rev 5 accepted");
                require(!NativeBridge.setMutedRevision(handle, true, 6L), "Duplicate rev 6 accepted");
                for (long bad : new long[]{-1L, Long.MIN_VALUE}) {
                    try { NativeBridge.setMutedRevision(handle, false, bad); throw new AssertionError("Negative mute revision accepted"); }
                    catch (IllegalStateException expected) { }
                    try { NativeBridge.pushRevision(handle, frame, bad); throw new AssertionError("Negative push revision accepted"); }
                    catch (IllegalStateException expected) { }
                }
                quickStop(handle);
                require(!NativeBridge.setMutedRevision(handle, false, 7L), "Closed handle mute returned true");
            } finally { NativeBridge.stop(handle); }
        }
    }
}
