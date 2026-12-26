package dev.oddlymic;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/** Production parser and request coordination; no su, module or microphone access. */
final class RootChecks {
    interface Check { void run(String name, CaptureInstrumentation.Test test) throws Exception; }

    static void run(Check check, String reports) throws Exception {
        check.run("root status decodes all observed states and priorities", RootChecks::states);
        check.run("root report permits installer preamble and CRLF", RootChecks::preamble);
        check.run("root report rejects missing, duplicate and unknown fields", RootChecks::fields);
        check.run("root report rejects invalid values and oversized data", RootChecks::invalidValues);
        check.run("root errors never repeat untrusted report contents", RootChecks::sanitizedErrors);
        check.run("root requests are single-flight and survive observer replacement", RootChecks::singleFlight);
        check.run("failed root recheck clears the earlier successful observation", RootChecks::failure);
        check.run("root request executor failure and null results allow retry", RootChecks::executorFailure);
        check.run("concurrent root requests dispatch only one task", RootChecks::concurrent);
        if (reports != null) check.run("real shell reports match the Java protocol", () -> shellReports(reports));
    }

    private static final String READY = "ODDLYMIC_ROOT_STATUS_1\nstate=ready\ninstalled=1\nversion=0.3.0\nenabled=1\ndisabled=0\nremove=0\nrunning=1\ntransaction=none\n";
    private static void require(boolean value, String message) { if (!value) throw new AssertionError(message); }
    private static RootStatus status(String output) { return RootStatus.parse(output); }
    private static void expect(String output, RootStatus.Health health) {
        require(status(output).health() == health, "Incorrect state: " + health);
        require(!status(output).describe().isEmpty(), "Missing state description");
    }
    private static void invalid(String output) {
        try { status(output); throw new AssertionError("Malformed root report accepted"); }
        catch (IllegalArgumentException expected) { /* Must not use malformed reports. */ }
    }

    private static void states() {
        expect(READY, RootStatus.Health.RUNNING);
        expect(READY.replace("running=1", "running=0"), RootStatus.Health.NOT_RUNNING);
        expect(READY.replace("installed=1", "installed=0"), RootStatus.Health.NOT_INSTALLED);
        expect(READY.replace("enabled=1", "enabled=0"), RootStatus.Health.DISABLED);
        expect(READY.replace("disabled=0", "disabled=1"), RootStatus.Health.DISABLED);
        expect(READY.replace("remove=0", "remove=1").replace("disabled=0", "disabled=1"), RootStatus.Health.REMOVAL_PENDING);
        for (String transaction : new String[]{"staging", "switching", "committed"})
            expect(READY.replace("transaction=none", "transaction=" + transaction).replace("installed=1", "installed=0"), RootStatus.Health.RECOVERY_PENDING);
        expect("ODDLYMIC_ROOT_STATUS_1\nstate=busy\n", RootStatus.Health.BUSY);
        require(status(READY.replace("disabled=0", "disabled=1")).describe().contains("仍检测到"), "Disabled daemon warning lost");
    }
    private static void preamble() {
        expect("Root watchdog installed\n\n" + READY.replace("\n", "\r\n"), RootStatus.Health.RUNNING);
        expect(READY.replace("version=0.3.0", "version=unknown"), RootStatus.Health.RUNNING);
        expect(READY.replace("version=0.3.0", "version=0.3.0-rc.1+test"), RootStatus.Health.RUNNING);
    }
    private static void fields() {
        invalid(null); invalid(""); invalid("Root watchdog disabled");
        invalid(READY + READY); invalid(READY + "running=0\n"); invalid(READY + "surprise=1\n");
        invalid(READY.replace("running=1\n", "")); invalid(READY + "garbage\n");
        invalid("ODDLYMIC_ROOT_STATUS_1\nstate=busy\nrunning=1\n");
    }
    private static void invalidValues() {
        invalid(READY.replace("installed=1", "installed=true"));
        invalid(READY.replace("running=1", "running=2"));
        invalid(READY.replace("transaction=none", "transaction=unknown"));
        invalid(READY.replace("state=ready", "state=okay"));
        invalid(READY.replace("version=0.3.0", "version="));
        invalid(READY.replace("version=0.3.0", "version=<unsafe>"));
        invalid(READY.replace("version=0.3.0", "version=" + new String(new char[33]).replace('\0', 'x')));
        invalid(new String(new char[16_385]));
    }
    private static void sanitizedErrors() {
        try { status("untrusted-diagnostic-text"); throw new AssertionError("Invalid report accepted"); }
        catch (IllegalArgumentException expected) {
            require(!expected.getMessage().contains("untrusted"), "Error disclosed raw report");
        }
    }
    private static void singleFlight() {
        List<Runnable> tasks = new ArrayList<>();
        RootOperations operations = new RootOperations(tasks::add);
        require(operations.snapshot().action == null && !operations.snapshot().busy, "Initial status is not unknown");
        require(operations.start(RootOperations.Action.CHECK, () -> status(READY)), "First request rejected");
        RootOperations.Snapshot pending = operations.snapshot();
        require(pending.busy && pending.result == null && pending.finishedAt == 0, "Pending request kept an old result");
        require(!operations.start(RootOperations.Action.INSTALL, () -> { throw new AssertionError("Second task ran"); }), "Overlap accepted");
        require(tasks.size() == 1, "Duplicate task dispatched");
        tasks.get(0).run();
        RootOperations.Snapshot recreatedObserver = operations.snapshot();
        require(!recreatedObserver.busy && recreatedObserver.result.running && recreatedObserver.finishedAt > 0, "Result lost to observer replacement");
        require(pending.busy && pending.result == null, "Published snapshot was mutated");
        require(operations.start(RootOperations.Action.DISABLE, () -> status(READY.replace("enabled=1", "enabled=0"))), "Next operation rejected");
        tasks.get(1).run();
        require(operations.snapshot().result.health() == RootStatus.Health.DISABLED, "Second result not published");
    }
    private static void failure() {
        RootOperations operations = new RootOperations(Runnable::run);
        operations.start(RootOperations.Action.INSTALL, () -> status(READY));
        operations.start(RootOperations.Action.CHECK, () -> { throw new IOException("request denied"); });
        RootOperations.Snapshot failed = operations.snapshot();
        require(!failed.busy && failed.result == null && "request denied".equals(failed.error), "Failure retained stale success");
        operations.start(RootOperations.Action.CHECK, () -> { throw new IOException(); });
        require(operations.snapshot().error != null, "Exception without message produced no error");
    }
    private static void executorFailure() {
        AtomicInteger attempts = new AtomicInteger();
        RootOperations operations = new RootOperations(task -> {
            if (attempts.getAndIncrement() == 0) throw new IllegalStateException("cannot start worker");
            task.run();
        });
        operations.start(RootOperations.Action.CHECK, () -> status(READY));
        require(!operations.snapshot().busy && operations.snapshot().error != null, "Worker dispatch failure stuck busy");
        operations.start(RootOperations.Action.CHECK, () -> null);
        require(!operations.snapshot().busy && operations.snapshot().error != null, "Null result accepted");
        operations.start(RootOperations.Action.CHECK, () -> status(READY));
        require(operations.snapshot().error == null && operations.snapshot().result.running, "Retry did not recover");
    }
    private static void concurrent() throws Exception {
        AtomicInteger scheduled = new AtomicInteger(), accepted = new AtomicInteger();
        RootOperations operations = new RootOperations(task -> scheduled.incrementAndGet());
        CountDownLatch ready = new CountDownLatch(8), go = new CountDownLatch(1), done = new CountDownLatch(8);
        for (int i = 0; i < 8; i++) new Thread(() -> {
            ready.countDown();
            try {
                if (!go.await(5, TimeUnit.SECONDS)) return;
                if (operations.start(RootOperations.Action.CHECK, () -> status(READY))) accepted.incrementAndGet();
            } catch (InterruptedException failure) { Thread.currentThread().interrupt(); }
            finally { done.countDown(); }
        }).start();
        try { require(ready.await(5, TimeUnit.SECONDS), "Concurrent workers did not start"); }
        finally { go.countDown(); }
        require(done.await(5, TimeUnit.SECONDS), "Concurrent workers did not finish");
        require(accepted.get() == 1 && scheduled.get() == 1, "Concurrent requests bypassed single-flight");
    }
    private static void shellReports(String encoded) {
        // Generated by test-root-status.sh using the production shell helper.
        RootStatus.Health[] expected = {RootStatus.Health.NOT_INSTALLED, RootStatus.Health.RUNNING,
                RootStatus.Health.DISABLED, RootStatus.Health.REMOVAL_PENDING, RootStatus.Health.RECOVERY_PENDING,
                RootStatus.Health.BUSY, RootStatus.Health.BUSY};
        String[] reports = new String(android.util.Base64.decode(encoded, android.util.Base64.DEFAULT),
                java.nio.charset.StandardCharsets.UTF_8).split("\n---\n", -1);
        require(reports.length == expected.length * 2, "Expected reports from both shells");
        for (int i = 0; i < reports.length; i++) expect(reports[i], expected[i % expected.length]);
    }
    private RootChecks() {}
}
