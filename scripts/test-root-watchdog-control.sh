#!/system/bin/sh
# Test production PID checks with harmless shell-owned processes. No su,
# actual app process, /data/adb, or microphone is used.
set -eu
SOURCE=${1:?Pass the directory containing watchdog-control.sh}
TEST_DIR=${2:?Pass a new isolated temporary directory}
[ ! -e "$TEST_DIR" ] || { echo 'Use a new test directory'; exit 1; }
mkdir -p "$TEST_DIR"
. "$SOURCE/watchdog-control.sh"

probe=
unrelated=
other_shell=
stubborn=
checks=0
passed() {
    checks=$((checks + 1))
    printf 'PASS %s: %s\n' "$checks" "$1"
}
cleanup() {
    [ -z "$probe" ] || kill -TERM "$probe" 2>/dev/null || :
    [ -z "$unrelated" ] || kill -TERM "$unrelated" 2>/dev/null || :
    [ -z "$other_shell" ] || kill -TERM "$other_shell" 2>/dev/null || :
    [ -z "$stubborn" ] || kill -USR1 "$stubborn" 2>/dev/null || :
}
trap cleanup EXIT
trap 'exit 1' INT TERM

# Test the exact production argv parser for root-manager launch conventions.
# The real PID/termination checks below still run on actual Android processes.
argv_expect() {
    argv_expected=$1
    shift
    argv_status=1
    if printf '%s\n' "$@" | om_watchdog_command_matches "$TEST_DIR/watchdog.sh"; then argv_status=0; fi
    [ "$argv_status" = "$argv_expected" ] || { echo 'FAIL: command argument matching'; exit 1; }
    passed "argv parser result $argv_expected for $1"
}
argv_expect 0 /system/bin/sh "$TEST_DIR/watchdog.sh"
argv_expect 0 /system/bin/mksh "$TEST_DIR/watchdog.sh"
argv_expect 0 /data/adb/magisk/ash "$TEST_DIR/watchdog.sh"
argv_expect 0 /data/adb/magisk/busybox sh "$TEST_DIR/watchdog.sh"
argv_expect 0 /data/adb/magisk/busybox ash "$TEST_DIR/watchdog.sh"
argv_expect 1 /data/adb/magisk/busybox sleep "$TEST_DIR/watchdog.sh"
argv_expect 1 /data/adb/magisk/busybox sh -c "$TEST_DIR/watchdog.sh"
argv_expect 1 /system/bin/sh "$TEST_DIR/other.sh" "$TEST_DIR/watchdog.sh"
argv_expect 1 /system/bin/sh -c "$TEST_DIR/watchdog.sh"
argv_expect 1 /system/bin/sh
argv_expect 1 /system/bin/sh "${TEST_DIR}/watchdog.sh-extra"
argv_expect 1 /system/bin/not-a-shell "$TEST_DIR/watchdog.sh"

# These calls intentionally leave set -e active, outside an if/|| list.
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
passed 'fresh install without a state directory'
mkdir -p "$TEST_DIR/state/watchdog.lock"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
passed 'missing pidfile under set -eu'
: > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
passed 'empty pidfile'
echo 'not-a-pid' > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
passed 'malformed pidfile'

cat > "$TEST_DIR/watchdog.sh" <<'PROBE'
#!/system/bin/sh
trap 'exit 0' TERM INT
while :; do sleep 1; done
PROBE
sh "$TEST_DIR/watchdog.sh" &
probe=$!
sleep 1
om_watchdog_matches "$probe" "$TEST_DIR/watchdog.sh" || { echo 'FAIL: own script not recognized'; exit 1; }
passed 'running script recognized'
for invalid in '' 0 1 -1 not-a-pid "$$"; do
    if om_watchdog_matches "$invalid" "$TEST_DIR/watchdog.sh"; then echo 'FAIL: invalid PID accepted'; exit 1; fi
    passed "invalid or current PID rejected: $invalid"
done
if om_watchdog_matches "$probe" "$TEST_DIR/watchdog.sh-extra"; then echo 'FAIL: script path prefix accepted'; exit 1; fi
passed 'partial path rejected'

cp "$TEST_DIR/watchdog.sh" "$TEST_DIR/other.sh"
sh "$TEST_DIR/other.sh" "$TEST_DIR/watchdog.sh" &
other_shell=$!
sleep 1
echo "$other_shell" > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
kill -0 "$other_shell" || { echo 'FAIL: unrelated shell with matching later argument stopped'; exit 1; }
passed 'matching later argument cannot authorize termination'
kill -TERM "$other_shell"
wait "$other_shell" || :
other_shell=

sh -c 'trap "exit 0" TERM INT; while :; do sleep 1; done' "$TEST_DIR/watchdog.sh" &
other_shell=$!
sleep 1
echo "$other_shell" > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
kill -0 "$other_shell" || { echo 'FAIL: unrelated sh -c process stopped'; exit 1; }
passed 'sh -c with matching argument cannot authorize termination'
kill -TERM "$other_shell"
wait "$other_shell" || :
other_shell=

sleep 120 &
unrelated=$!
echo "$unrelated" > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
kill -0 "$unrelated" || { echo 'FAIL: unrelated process stopped'; exit 1; }
om_watchdog_matches "$probe" "$TEST_DIR/watchdog.sh" || { echo 'FAIL: probe unexpectedly stopped'; exit 1; }
passed 'unrelated non-shell process preserved'

echo "$probe" > "$TEST_DIR/state/watchdog.lock/pid"
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
if om_watchdog_matches "$probe" "$TEST_DIR/watchdog.sh"; then echo 'FAIL: old watchdog still running'; exit 1; fi
wait "$probe" || :
probe=
passed 'matching watchdog stopped gracefully'
om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/watchdog.sh"
kill -0 "$unrelated" || { echo 'FAIL: stale PID affected another process'; exit 1; }
passed 'repeat stop with stale pidfile is harmless'
kill -TERM "$unrelated"
wait "$unrelated" || :
unrelated=

# A process refusing TERM must cause failure instead of allowing replacement.
cat > "$TEST_DIR/stubborn.sh" <<'PROBE'
#!/system/bin/sh
trap '' TERM
trap 'exit 0' USR1 INT
while :; do sleep 1; done
PROBE
sh "$TEST_DIR/stubborn.sh" &
stubborn=$!
sleep 1
echo "$stubborn" > "$TEST_DIR/state/watchdog.lock/pid"
if om_watchdog_stop "$TEST_DIR/state" "$TEST_DIR/stubborn.sh"; then echo 'FAIL: refused stop reported success'; exit 1; fi
kill -0 "$stubborn" || { echo 'FAIL: refusing process was forcibly killed'; exit 1; }
passed 'refused TERM prevents replacement without escalating to KILL'
kill -USR1 "$stubborn"
wait "$stubborn" || :
stubborn=

printf 'PASS: %s watchdog process-control checks\n' "$checks"
