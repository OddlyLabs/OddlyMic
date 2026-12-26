package dev.oddlymic;

import android.Manifest;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.TextView;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.Result;
import com.journeyapps.barcodescanner.BarcodeView;
import com.journeyapps.barcodescanner.Decoder;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Collections;
import java.util.Map;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/** Synthetic QR images and virtual camera only. Never requests microphone permission. */
final class PairingChecks {
    static void run(RootChecks.Check check, Instrumentation instrumentation, String fixtures, boolean camera) throws Exception {
        check.run("pairing parser rejects foreign codes without exposing secrets", () -> validation(instrumentation));
        if (fixtures != null) {
            check.run("Rust pairing QR images decode in Android across modes addresses rotations and contrast", () -> decodeFixtures(fixtures));
            check.run("scanned settings use the shared parser and stay unsaved without recording", () -> draft(instrumentation, fixtures));
            if (camera) {
                check.run("scan confirmation survives recreation and returns only on explicit import", () -> activity(instrumentation, fixtures));
                check.run("cancelling camera scan preserves the existing connection draft", () -> cancel(instrumentation));
            }
        }
    }

    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> failure = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable error) { failure.set(error); } });
        if (failure.get() != null) throw new AssertionError("Pairing UI check failed", failure.get());
    }
    private static void awaitFocus(Instrumentation instrumentation, Activity activity) throws Exception {
        long deadline = System.nanoTime() + 10_000_000_000L;
        AtomicBoolean focused = new AtomicBoolean();
        do {
            onMain(instrumentation, () -> focused.set(activity.hasWindowFocus() && !activity.isFinishing()));
            if (focused.get()) return;
            Thread.sleep(20);
        } while (System.nanoTime() < deadline);
        throw new AssertionError("Pairing activity did not become interactive");
    }
    private static String text(String fixtures, int index) throws Exception {
        return new String(Files.readAllBytes(new File(fixtures, "qr-" + index + ".txt").toPath()), StandardCharsets.UTF_8);
    }
    private static void validation(Instrumentation instrumentation) {
        for (String candidate : new String[]{null, "https://example.com", "ODDLYMIC2|tcp|auto|1|bad", new String(new char[300])}) {
            try { PairingInvitation.parse(candidate); throw new AssertionError("Invalid scan accepted"); }
            catch (RuntimeException expected) { }
        }
        String key = String.join("", Collections.nCopies(32, "ab"));
        PairingInvitation invitation = PairingInvitation.parse("ODDLYMIC1|opus|auto|48763|" + key);
        String summary = invitation.summary(instrumentation.getTargetContext());
        require(summary.contains("UDP Opus") && summary.contains("48763") && !summary.contains(key), "Scan summary omitted mode or exposed key");
    }
    private static final class Pixels {
        final int side;
        final byte[] data;
        Pixels(int side, byte[] data) { this.side = side; this.data = data; }
        Pixels rotated() {
            byte[] copy = new byte[data.length];
            for (int y = 0; y < side; y++) for (int x = 0; x < side; x++) copy[x * side + side - 1 - y] = data[y * side + x];
            return new Pixels(side, copy);
        }
        Pixels lowerContrast() {
            byte[] copy = data.clone();
            for (int i = 0; i < copy.length; i++) copy[i] = (byte) ((copy[i] & 255) == 0 ? 45 : 215);
            return new Pixels(side, copy);
        }
    }
    private static Pixels pixels(String fixtures, int index) throws Exception {
        byte[] bytes = Files.readAllBytes(new File(fixtures, "qr-" + index + ".pgm").toPath());
        int offset = 0, lines = 0;
        while (offset < bytes.length && lines < 3) if (bytes[offset++] == '\n') lines++;
        String[] header = new String(bytes, 0, offset, StandardCharsets.US_ASCII).trim().split("\\s+");
        require(header.length == 4 && header[0].equals("P5") && header[3].equals("255"), "Bad PGM fixture");
        int side = Integer.parseInt(header[1]);
        require(side == Integer.parseInt(header[2]) && bytes.length - offset == side * side, "Bad PGM dimensions");
        return new Pixels(side, java.util.Arrays.copyOfRange(bytes, offset, bytes.length));
    }
    private static String decode(Pixels image) {
        Decoder decoder = PairingScanActivity.decoderFactory().createDecoder(Collections.emptyMap());
        Result result = decoder.decode(new PlanarYUVLuminanceSource(image.data, image.side, image.side, 0, 0, image.side, image.side, false));
        require(result != null, "Production Android decoder could not read Rust QR fixture");
        return result.getText();
    }
    private static void decodeFixtures(String fixtures) throws Exception {
        for (int i = 0; i < 12; i++) {
            Pixels image = pixels(fixtures, i);
            String expected = text(fixtures, i);
            for (int rotation = 0; rotation < 4; rotation++) {
                require(decode(image).equals(expected), "Rotated QR changed pairing payload");
                require(decode(image.lowerContrast()).equals(expected), "Contrast QR changed pairing payload");
                image = image.rotated();
            }
            require(PairingInvitation.parse(expected).canonical.equals(expected), "Decoded QR failed JNI validation");
        }
    }
    private static void checkDraft(MainActivity activity, PairingInvitation invitation) {
        require(((EditText) activity.findViewById(R.id.connection_host)).getText().toString().equals(invitation.host), "Wrong imported host");
        require(((EditText) activity.findViewById(R.id.connection_port)).getText().toString().equals(invitation.port), "Wrong imported port");
        require(((EditText) activity.findViewById(R.id.connection_key)).getText().toString().equals(invitation.key), "Wrong imported key");
        require(((CheckBox) activity.findViewById(R.id.connection_auto)).isChecked() == invitation.autoDiscover, "Wrong imported discovery");
        require(((CheckBox) activity.findViewById(R.id.connection_udp)).isChecked() == invitation.udp, "Wrong imported UDP mode");
        require(((CheckBox) activity.findViewById(R.id.connection_opus)).isChecked() == invitation.opus, "Wrong imported Opus mode");
    }
    private static MainActivity main(Instrumentation instrumentation) {
        return (MainActivity) instrumentation.startActivitySync(new Intent(instrumentation.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
    private static void draft(Instrumentation instrumentation, String fixtures) throws Exception {
        Context context = instrumentation.getTargetContext();
        Map<String, ?> before = Config.prefs(context).getAll();
        boolean enabled = Config.enabled(context);
        int permission = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO);
        require(!MicService.active(), "Microphone must be stopped");
        MainActivity activity = main(instrumentation);
        try {
            for (int i = 0; i < 12; i++) {
                String decoded = decode(pixels(fixtures, i));
                PairingInvitation expected = PairingInvitation.parse(decoded);
                onMain(instrumentation, () -> { activity.applyPairing(decoded); checkDraft(activity, expected); });
            }
            require(before.equals(Config.prefs(context).getAll()) && enabled == Config.enabled(context), "Pairing saved settings or enabled recovery");
            require(permission == context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) && !MicService.active(), "Pairing requested microphone or recorded");
        } finally { onMain(instrumentation, activity::finish); }
    }
    private static PairingScanActivity open(Instrumentation instrumentation, MainActivity main) throws Exception {
        Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(PairingScanActivity.class.getName(), null, false);
        try {
            onMain(instrumentation, () -> ((Button) main.findViewById(R.id.pairing_scan)).performClick());
            PairingScanActivity activity = (PairingScanActivity) instrumentation.waitForMonitorWithTimeout(monitor, 10_000);
            require(activity != null, "Scan page did not open");
            instrumentation.waitForIdleSync(); awaitFocus(instrumentation, activity); return activity;
        } finally { instrumentation.removeMonitor(monitor); }
    }
    private static void activity(Instrumentation instrumentation, String fixtures) throws Exception {
        Context context = instrumentation.getTargetContext();
        require(context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED, "Virtual camera requires permission before UI tests");
        Map<String, ?> before = Config.prefs(context).getAll();
        MainActivity main = main(instrumentation);
        AtomicReference<PairingScanActivity> current = new AtomicReference<>();
        String valid = decode(pixels(fixtures, 8)), other = text(fixtures, 0);
        PairingInvitation expected = PairingInvitation.parse(valid);
        try {
            PairingScanActivity first = open(instrumentation, main); current.set(first);
            onMain(instrumentation, () -> {
                first.receiveDecoded("https://example.com");
                require(first.findViewById(R.id.scan_accept).getVisibility() != android.view.View.VISIBLE, "Foreign QR enabled import");
                first.receiveDecoded(valid); first.receiveDecoded(other);
                require(((TextView) first.findViewById(R.id.scan_message)).getText().toString().contains("UDP Opus"), "Duplicate decode replaced pending invitation");
                require(!((BarcodeView) first.findViewById(R.id.scan_preview)).isPreviewActive(), "Camera stayed active during confirmation");
                Bundle state = new Bundle(); first.onSaveInstanceState(state);
                require(!state.toString().contains(expected.key), "Secret written to instance state");
            });
            Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(PairingScanActivity.class.getName(), null, false);
            try {
                onMain(instrumentation, first::recreate);
                PairingScanActivity recreated = (PairingScanActivity) instrumentation.waitForMonitorWithTimeout(monitor, 10_000);
                require(recreated != null && recreated != first, "Scan recreation failed"); current.set(recreated);
                instrumentation.waitForIdleSync();
                awaitFocus(instrumentation, recreated);
                onMain(instrumentation, () -> {
                    require(recreated.findViewById(R.id.scan_accept).getVisibility() == android.view.View.VISIBLE, "Confirmation lost across rotation");
                    require(!((BarcodeView) recreated.findViewById(R.id.scan_preview)).isPreviewActive(), "Rotation reopened confirmation camera");
                    ((Button) recreated.findViewById(R.id.scan_accept)).performClick();
                });
            } finally { instrumentation.removeMonitor(monitor); }
            instrumentation.waitForIdleSync();
            awaitFocus(instrumentation, main);
            onMain(instrumentation, () -> checkDraft(main, expected));
            require(before.equals(Config.prefs(context).getAll()) && !MicService.active(), "Scan import saved or started microphone");
        } finally {
            onMain(instrumentation, () -> { if (current.get() != null) current.get().finish(); main.finish(); });
        }
    }
    private static void cancel(Instrumentation instrumentation) throws Exception {
        MainActivity main = main(instrumentation);
        String original = "ODDLYMIC1|udp|192.168.1.7|49000|" + String.join("", Collections.nCopies(32, "cd"));
        PairingInvitation expected = PairingInvitation.parse(original);
        try {
            onMain(instrumentation, () -> main.applyPairing(original));
            PairingScanActivity scanner = open(instrumentation, main);
            onMain(instrumentation, () -> ((Button) scanner.findViewById(R.id.scan_cancel)).performClick());
            instrumentation.waitForIdleSync();
            awaitFocus(instrumentation, main);
            onMain(instrumentation, () -> checkDraft(main, expected));
            require(!MicService.active(), "Cancelled scan started microphone");
        } finally { onMain(instrumentation, main::finish); }
    }
}
