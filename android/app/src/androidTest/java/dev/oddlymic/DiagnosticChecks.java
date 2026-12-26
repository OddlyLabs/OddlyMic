package dev.oddlymic;

import android.Manifest;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.BooleanSupplier;

/** Synthetic pairing data and discovery only. Never grants permission or records. */
final class DiagnosticChecks {
    private static final String KEY = repeat("ab", 32);
    private static final String EMPTY = "{\"version\":1,\"kind\":\"complete\",\"receivers\":[],\"truncated\":false}";
    private static final String UDP = "{\"version\":1,\"kind\":\"complete\",\"receivers\":[{\"host\":\"192.168.1.9\",\"port\":48763,\"transport\":\"udp\"}],\"truncated\":false}";

    static void run(RootChecks.Check check, Instrumentation instrumentation, String fixtureHost) throws Exception {
        check.run("connection reports distinguish mode and manual port mismatches", DiagnosticChecks::reports);
        check.run("connection timeout and unsupported routes never claim an audio failure", DiagnosticChecks::uncertainty);
        check.run("connection report rejects malformed or oversized native results", DiagnosticChecks::malformed);
        check.run("connection settings identity detects every edit without storing the key", DiagnosticChecks::identity);
        check.run("connection requests are single-flight with immutable result snapshots", DiagnosticChecks::singleFlight);
        check.run("failed checks clear previous success and redact backend errors", DiagnosticChecks::failures);
        check.run("connection executor failure and concurrent clicks permit safe retry", DiagnosticChecks::concurrent);
        check.run("native discovery skips USB and IPv6 and rejects invalid settings", DiagnosticChecks::nativeSkipped);
        check.run("Opus selection survives recreation and TCP disables compression without saving", () -> opusDraft(instrumentation));
        if (fixtureHost != null) {
            check.run("real JNI discovery authenticates the fixture and rejects a different key", () -> nativeDiscovery(fixtureHost));
            check.run("diagnostic UI retains unsaved draft and result across recreation without recording", () -> activity(instrumentation, fixtureHost));
        }
    }

    private static String repeat(String text, int count) { StringBuilder result = new StringBuilder(); for (int i = 0; i < count; i++) result.append(text); return result.toString(); }
    private static void require(boolean value, String message) { if (!value) throw new AssertionError(message); }
    private static ConnectionDiagnostics.Input input(String host, String port, boolean udp, boolean auto) { return new ConnectionDiagnostics.Input(host, port, KEY, udp, auto); }
    private static void await(BooleanSupplier condition) throws Exception {
        long end = System.nanoTime() + TimeUnit.SECONDS.toNanos(12);
        while (!condition.getAsBoolean()) { if (System.nanoTime() > end) throw new AssertionError("Diagnostic timeout"); Thread.sleep(10); }
    }

    private static void reports() {
        ConnectionDiagnostics.Result result = ConnectionDiagnostics.Result.parse(UDP);
        String text = result.describe(input("192.168.1.9", "49000", false, true));
        require(text.contains("模式不一致") && text.contains("端口不一致") && !text.contains("发现设置匹配"), "Wrong settings accepted");
        text = result.describe(input("192.168.1.9", "48763", true, false));
        require(text.contains("发现设置匹配") && text.contains("尚未验证"), "Discovery overstated or match missing");
        text = result.describe(input("", "49000", true, true));
        require(text.contains("发现设置匹配") && !text.contains("端口不一致") && text.contains("回复的端口"), "Broadcast incorrectly requires manual port");
    }

    private static void uncertainty() {
        ConnectionDiagnostics.Input input = input("192.168.1.9", "48763", false, false);
        String text = ConnectionDiagnostics.Result.parse(EMPTY).describe(input);
        require(text.contains("不能区分") && text.contains("手动音频连接"), "Silence was assigned a false cause");
        for (String kind : new String[]{"loopback", "ipv6"}) {
            text = ConnectionDiagnostics.Result.parse("{\"version\":1,\"kind\":\"" + kind + "\"}").describe(input);
            require(text.contains("未发送"), "Unsupported check was reported as performed");
        }
    }

    private static void malformed() {
        for (String text : new String[]{null, "", "untrusted-secret", repeat("x", 4097),
                UDP.replace("\"version\":1", "\"version\":2"), UDP.replace("\"udp\"", "\"unknown\""),
                UDP.replace("48763", "0"), UDP.replace("48763", "65536"), UDP.replace("48763", "\"48763\""),
                UDP.replace("192.168.1.9", "bad-host"), UDP.replace("192.168.1.9", "999.1.1.1"),
                UDP.replace("false", "true"), UDP.replace("\"complete\"", "\"other\""),
                "{\"version\":1,\"kind\":\"complete\"}"}) {
            try { ConnectionDiagnostics.Result.parse(text); throw new AssertionError("Malformed report accepted"); }
            catch (IllegalArgumentException expected) { require(!expected.getMessage().contains("untrusted"), "Report leaked in error"); }
        }
    }

    private static void identity() {
        ConnectionDiagnostics.Input original = input("192.168.1.9", "48763", false, false);
        require(!original.fingerprint.contains(KEY) && !original.summary.contains(KEY), "Settings key stored in display state");
        require(original.fingerprint.equals(ConnectionDiagnostics.fingerprint(" 192.168.1.9 ", "48763", KEY.toUpperCase(java.util.Locale.ROOT), false, false)), "Harmless normalization lost");
        for (String changed : new String[]{
                ConnectionDiagnostics.fingerprint("192.168.1.8", "48763", KEY, false, false),
                ConnectionDiagnostics.fingerprint("192.168.1.9", "49000", KEY, false, false),
                ConnectionDiagnostics.fingerprint("192.168.1.9", "48763", repeat("cd", 32), false, false),
                ConnectionDiagnostics.fingerprint("192.168.1.9", "48763", KEY, true, false),
                ConnectionDiagnostics.fingerprint("192.168.1.9", "48763", KEY, false, true)}) {
            require(!original.fingerprint.equals(changed), "A changed setting retained the previous result identity");
        }
    }

    private static void singleFlight() {
        List<Runnable> tasks = new ArrayList<>();
        ConnectionDiagnostics operations = new ConnectionDiagnostics(tasks::add, ignored -> UDP);
        ConnectionDiagnostics.Input input = input("192.168.1.9", "48763", true, false);
        require(operations.start(input), "First request rejected");
        ConnectionDiagnostics.Snapshot pending = operations.snapshot();
        require(!operations.start(input) && tasks.size() == 1, "Duplicate check dispatched");
        tasks.get(0).run();
        ConnectionDiagnostics.Snapshot completed = operations.snapshot();
        require(!completed.busy && completed.finishedAt > 0 && completed.message.contains("发现设置匹配"), "Result not retained");
        require(pending.busy && pending.message == null, "Pending snapshot mutated");
    }

    private static void failures() {
        AtomicInteger calls = new AtomicInteger();
        ConnectionDiagnostics operations = new ConnectionDiagnostics(Runnable::run, ignored -> {
            switch (calls.getAndIncrement()) {
                case 0: return UDP;
                case 1: throw new IllegalStateException(KEY);
                case 2: throw new UnsatisfiedLinkError(KEY);
                default: return null;
            }
        });
        ConnectionDiagnostics.Input input = input("192.168.1.9", "48763", true, false);
        operations.start(input);
        for (int i = 0; i < 3; i++) {
            require(operations.start(input), "Failed check remained busy");
            ConnectionDiagnostics.Snapshot result = operations.snapshot();
            require(!result.busy && result.message.contains("检查失败") && !result.message.contains(KEY) && !result.message.contains("匹配"), "Failure leaked or retained success");
        }
    }

    private static void concurrent() throws Exception {
        AtomicInteger attempts = new AtomicInteger();
        ConnectionDiagnostics.Input input = input("192.168.1.9", "48763", false, false);
        ConnectionDiagnostics rejected = new ConnectionDiagnostics(task -> {
            if (attempts.getAndIncrement() == 0) throw new IllegalStateException();
            task.run();
        }, ignored -> EMPTY);
        rejected.start(input);
        require(!rejected.snapshot().busy && rejected.start(input) && rejected.snapshot().message.contains("未收到"), "Executor failure prevented retry");
        AtomicInteger dispatched = new AtomicInteger();
        ConnectionDiagnostics operations = new ConnectionDiagnostics(task -> dispatched.incrementAndGet(), ignored -> EMPTY);
        CountDownLatch begin = new CountDownLatch(1), done = new CountDownLatch(8);
        for (int i = 0; i < 8; i++) new Thread(() -> {
            try { begin.await(); operations.start(input); } catch (InterruptedException error) { Thread.currentThread().interrupt(); }
            finally { done.countDown(); }
        }).start();
        begin.countDown(); require(done.await(5, TimeUnit.SECONDS), "Concurrent clicks timed out");
        require(dispatched.get() == 1, "Concurrent checks overlapped");
    }

    private static void nativeSkipped() {
        for (String host : new String[]{"127.0.0.1", "127.2.3.4", "::1", "fd00::123"}) {
            ConnectionDiagnostics.Result result = ConnectionDiagnostics.Result.parse(NativeBridge.inspectDiscovery(host, KEY, false));
            require(result.kind.equals(host.equals("fd00::123") ? "ipv6" : "loopback"), "Native route classification differs");
        }
        try { NativeBridge.inspectDiscovery("0.0.0.0", KEY, false); throw new AssertionError("Invalid destination accepted"); }
        catch (IllegalStateException expected) { }
    }

    private static void nativeDiscovery(String host) {
        ConnectionDiagnostics.Result result = ConnectionDiagnostics.Result.parse(NativeBridge.inspectDiscovery(host, KEY, false));
        require(result.receivers.size() == 1 && result.receivers.get(0).host.equals(host) && result.receivers.get(0).udp
                && result.receivers.get(0).port == 48763, "Real JNI did not return the authenticated fixture");
        require(result.describe(input(host, "49000", false, false)).contains("端口不一致"), "Native result lost the actual advertised port");
        result = ConnectionDiagnostics.Result.parse(NativeBridge.inspectDiscovery(host, repeat("cd", 32), false));
        require(result.receivers.isEmpty(), "Native discovery accepted the wrong pairing key");
    }

    private static void onMain(Instrumentation instrumentation, Runnable action) {
        AtomicReference<Throwable> error = new AtomicReference<>();
        instrumentation.runOnMainSync(() -> { try { action.run(); } catch (Throwable failure) { error.set(failure); } });
        if (error.get() != null) throw new AssertionError("UI check failed", error.get());
    }

    private static void opusDraft(Instrumentation instrumentation) throws Exception {
        Context context = instrumentation.getTargetContext();
        Map<String, ?> before = Config.prefs(context).getAll();
        int permission = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO);
        require(!MicService.active(), "Test requires stopped microphone");
        MainActivity first = (MainActivity) instrumentation.startActivitySync(new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        AtomicReference<MainActivity> current = new AtomicReference<>(first);
        try {
            onMain(instrumentation, () -> {
                CheckBox udp = first.findViewById(R.id.connection_udp);
                CheckBox opus = first.findViewById(R.id.connection_opus);
                udp.setChecked(false);
                require(!opus.isEnabled() && !opus.isChecked(), "TCP left Opus selectable");
                udp.setChecked(true);
                require(opus.isEnabled(), "UDP cannot select Opus");
                opus.setChecked(true);
            });
            Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(MainActivity.class.getName(), null, false);
            try {
                onMain(instrumentation, first::recreate);
                MainActivity recreated = (MainActivity) instrumentation.waitForMonitorWithTimeout(monitor, 10_000);
                require(recreated != null && recreated != first, "Recreation failed");
                current.set(recreated);
                instrumentation.waitForIdleSync();
                onMain(instrumentation, () -> {
                    CheckBox udp = recreated.findViewById(R.id.connection_udp);
                    CheckBox opus = recreated.findViewById(R.id.connection_opus);
                    require(udp.isChecked() && opus.isChecked() && opus.isEnabled(), "Opus draft lost");
                    udp.setChecked(false);
                    require(!opus.isChecked() && !opus.isEnabled(), "TCP did not clear stale Opus selection");
                });
            } finally { instrumentation.removeMonitor(monitor); }
            require(before.equals(Config.prefs(context).getAll()), "Draft saved settings");
            require(permission == context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) && !MicService.active(), "Draft changed microphone state");
        } finally { onMain(instrumentation, () -> current.get().finish()); }
    }

    private static void activity(Instrumentation instrumentation, String fixtureHost) throws Exception {
        Context context = instrumentation.getTargetContext();
        Map<String, ?> before = Config.prefs(context).getAll();
        boolean enabled = Config.enabled(context);
        int permission = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO);
        require(!MicService.active(), "Fixture unexpectedly has an active microphone service");
        MainActivity first = (MainActivity) instrumentation.startActivitySync(new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        AtomicReference<MainActivity> current = new AtomicReference<>(first);
        try {
            onMain(instrumentation, () -> {
                ((EditText) first.findViewById(R.id.connection_host)).setText(fixtureHost);
                ((EditText) first.findViewById(R.id.connection_port)).setText("48763");
                ((EditText) first.findViewById(R.id.connection_key)).setText(KEY);
                ((CheckBox) first.findViewById(R.id.connection_auto)).setChecked(false);
                ((CheckBox) first.findViewById(R.id.connection_udp)).setChecked(true);
                Button button = first.findViewById(R.id.connection_check);
                button.performClick();
                require(ConnectionDiagnostics.INSTANCE.snapshot().busy && !button.isEnabled(), "UI check did not start or duplicate click remained possible");
                ((EditText) first.findViewById(R.id.connection_port)).setText("49000");
                require(((TextView) first.findViewById(R.id.connection_result)).getText().toString().contains("此前设置"), "Busy result not marked stale");
            });
            await(() -> !ConnectionDiagnostics.INSTANCE.snapshot().busy);
            onMain(instrumentation, () -> {
                ((EditText) first.findViewById(R.id.connection_port)).setText("48763");
                require(((TextView) first.findViewById(R.id.connection_result)).getText().toString().contains("发现设置匹配"), "Native success missing in UI");
            });
            ConnectionDiagnostics.Snapshot observed = ConnectionDiagnostics.INSTANCE.snapshot();
            Instrumentation.ActivityMonitor monitor = instrumentation.addMonitor(MainActivity.class.getName(), null, false);
            try {
                onMain(instrumentation, first::recreate);
                MainActivity recreated = (MainActivity) instrumentation.waitForMonitorWithTimeout(monitor, 10_000);
                require(recreated != null && recreated != first, "Activity was not recreated");
                current.set(recreated);
                instrumentation.waitForIdleSync();
                onMain(instrumentation, () -> {
                    require(((EditText) recreated.findViewById(R.id.connection_host)).getText().toString().equals(fixtureHost), "Unsaved host lost");
                    require(((EditText) recreated.findViewById(R.id.connection_key)).getText().toString().equals(KEY), "Unsaved key lost");
                    require(((CheckBox) recreated.findViewById(R.id.connection_udp)).isChecked(), "Unsaved mode lost");
                    require(((TextView) recreated.findViewById(R.id.connection_result)).getText().toString().contains("发现设置匹配"), "Observation lost on recreation");
                    ((CheckBox) recreated.findViewById(R.id.connection_udp)).setChecked(false);
                    require(((TextView) recreated.findViewById(R.id.connection_result)).getText().toString().contains("设置已修改"), "Stale result displayed as current");
                });
            } finally { instrumentation.removeMonitor(monitor); }
            require(ConnectionDiagnostics.INSTANCE.snapshot() == observed, "Recreation automatically started another check");
            require(before.equals(Config.prefs(context).getAll()) && enabled == Config.enabled(context), "Diagnostic saved settings or recording intent");
            require(permission == context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) && !MicService.active(), "Diagnostic changed microphone state");
        } finally { onMain(instrumentation, () -> current.get().finish()); }
    }
}
