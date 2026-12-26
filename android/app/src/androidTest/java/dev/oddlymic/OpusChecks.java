package dev.oddlymic;

import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;

/** Packaged JNI -> authenticated UDP -> production Rust receiver, synthetic audio only. */
final class OpusChecks {
    static void run() throws Exception {
        String key = "abababababababababababababababababababababababababababababababab";
        try (Socket control = new Socket()) {
            control.connect(new InetSocketAddress("127.0.0.1", 48766), 8_000);
            long handle = NativeBridge.startTransport("127.0.0.1", 48765, key, 3, false, true);
            try {
                long deadline = System.nanoTime() + 8_000_000_000L;
                while (!NativeBridge.status(handle).contains("Authenticated UDP")) {
                    if (System.nanoTime() > deadline) throw new AssertionError("Opus fixture handshake timed out");
                    Thread.sleep(10);
                }
                // Submission counts do not prove delivery on a loaded emulator. The fixture
                // acknowledges actual playback in each phase before changing codec epochs.
                InputStream progress = control.getInputStream();
                int frame = pumpUntil(handle, progress, 'M', 0);
                NativeBridge.setMuted(handle, false);
                frame = pumpUntil(handle, progress, 'V', frame);
                NativeBridge.setMuted(handle, true);
                pumpUntil(handle, progress, 'Z', frame);
                String status = NativeBridge.status(handle);
                if (!status.endsWith("retries=0") || status.contains("sent=0 ")) throw new AssertionError("Opus sender reconnected or sent no audio: " + status);
            } finally { NativeBridge.stop(handle); }
        }
    }
    private static int pumpUntil(long handle, InputStream progress, int expected, int frame) throws Exception {
        long deadline = System.nanoTime() + 30_000_000_000L;
        while (true) {
            if (progress.available() > 0) {
                if (progress.read() != expected) throw new AssertionError("Unexpected Opus fixture phase");
                return frame;
            }
            String status = NativeBridge.status(handle);
            if (!status.endsWith("retries=0")) throw new AssertionError("Opus sender reconnected: " + status);
            if (System.nanoTime() > deadline) throw new AssertionError("Opus fixture phase " + (char) expected + " timed out: " + status);
            short[] pcm = new short[480];
            for (int i = 0; i < pcm.length; i++) pcm[i] = (short)(9000.0 * Math.sin((frame * 480L + i) * 440.0 * Math.PI * 2.0 / 48000.0));
            NativeBridge.push(handle, pcm);
            frame++;
            Thread.sleep(10);
        }
    }
    private OpusChecks() { }
}
