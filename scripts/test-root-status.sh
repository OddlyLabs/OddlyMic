#!/system/bin/sh
# Production read-only status on isolated fixtures and harmless shell processes.
# Does not use su, /data/adb, the app, audio, or installation/repair functions.
set -eu
SOURCE=${1:?Pass the directory containing status.sh and watchdog-control.sh}
TEST_DIR=${2:?Pass a new isolated temporary directory}
[ ! -e "$TEST_DIR" ] || { echo 'Use a new test directory'; exit 1; }
mkdir -p "$TEST_DIR/reports"
. "$SOURCE/watchdog-control.sh"
. "$SOURCE/status.sh"
module=$TEST_DIR/module
state=$TEST_DIR/state
probe=
checks=0
cleanup() {
    if [ -n "$probe" ]; then kill -TERM "$probe" 2>/dev/null || :; wait "$probe" || :; fi
}
trap cleanup EXIT
trap 'exit 1' INT TERM
passed() { checks=$((checks + 1)); printf 'PASS %s: %s\n' "$checks" "$1"; }
field() {
    printf '%s\n' "$report" | grep -qx "$1" || { printf 'FAIL: expected %s\n%s\n' "$1" "$report"; exit 1; }
}
report_to() { report=$(om_root_status "$module" "$state"); printf '%s\n' "$report" > "$TEST_DIR/reports/$1.txt"; }

report_to absent
field state=ready; field installed=0; field running=0; field version=unknown
[ ! -e "$module" ] && [ ! -e "$state" ] || { echo 'FAIL: checking an absent module created directories'; exit 1; }
passed 'absent module does not create any directory or lock'

mkdir -p "$module" "$state/watchdog.lock"
printf 'id=oddlymic\nversion=0.3.0\n' > "$module/module.prop"
: > "$state/enabled"
: > "$state/operation.lock"
report_to stopped
field installed=1; field version=0.3.0; field enabled=1; field running=0
passed 'installed and enabled module without a process'

cat > "$module/watchdog.sh" <<'PROBE'
#!/system/bin/sh
trap 'exit 0' TERM INT
while :; do sleep 1; done
PROBE
sh "$module/watchdog.sh" &
probe=$!
printf '%s\n' "$probe" > "$state/watchdog.lock/pid"
sleep 1
report_to running
field running=1
passed 'exact live daemon process recognized'

: > "$module/disable"
report_to disabled
field disabled=1; field running=1
passed 'disabled marker does not hide or stop a live daemon'
: > "$module/remove"
report_to remove
field remove=1; field running=1
passed 'removal marker is reported without acting on it'

mkdir "$state/install-transaction"
report_to staging
field transaction=staging
passed 'staging transaction is observed without cleanup'
: > "$state/install-transaction/switching"
report_to recovery
field transaction=switching
passed 'interrupted switching transaction is not recovered by a check'
: > "$state/install-transaction/committed"
report_to committed
field transaction=committed
passed 'committed transaction is not removed by a check'

fingerprint() (
    cd "$TEST_DIR"
    find module state -type f | sort | while IFS= read -r path; do
        sha256sum "$path"
        stat -c '%n %a %u %g %s %Y' "$path"
    done
)
fingerprint > "$TEST_DIR/before.txt"
report_to unchanged
fingerprint > "$TEST_DIR/after.txt"
cmp "$TEST_DIR/before.txt" "$TEST_DIR/after.txt" || { echo 'FAIL: status changed fixture contents or metadata'; exit 1; }
kill -0 "$probe" || { echo 'FAIL: status stopped fixture process'; exit 1; }
passed 'module, markers, transaction, ownership and process are preserved'

printf '%s\n' "$$" > "$state/watchdog.lock/pid"
report_to unrelated
field running=0
passed 'PID alone does not identify the daemon'
printf 'bad-pid\n' > "$state/watchdog.lock/pid"
report_to stale
field running=0
passed 'invalid pidfile is preserved and reported as not running'

printf 'version=unsafe value\n' > "$module/module.prop"
report_to invalid-version
field version=unknown
passed 'unsafe version text is not reflected into the report'
printf 'version=123456789012345678901234567890123\n' > "$module/module.prop"
report_to long-version
field version=unknown
passed 'oversized version is not reflected into the report'
printf 'version=0.3.0-rc.1+test' > "$module/module.prop"
report_to no-newline
field version=0.3.0-rc.1+test
passed 'version on the last line without a newline is recognized'

# The exclusive writer lock is held on a separately opened description.
(
    exec 8>>"$state/operation.lock"
    flock -n 8 8>&8
    report_to busy
    [ "$report" = "$(printf 'ODDLYMIC_ROOT_STATUS_1\nstate=busy')" ] || { echo 'FAIL: busy report contains mixed state'; exit 1; }
)
passed 'exclusive operation returns only busy, never a partial snapshot'
report_to unlocked
field state=ready
(
    exec 8>>"$state/operation.lock"
    flock -n 8 8>&8
) || { echo 'FAIL: read-only check retained a lock that blocks writers'; exit 1; }
passed 'read-only lock is released after inspection'

# Inject the creation of the first install lock during process observation.
# A fresh state path is used; production status must discard that snapshot.
(
    state=$TEST_DIR/race-state
    om_watchdog_matches() { mkdir -p "$state"; : > "$state/operation.lock"; return 1; }
    report_to first-install-race
    [ "$report" = "$(printf 'ODDLYMIC_ROOT_STATUS_1\nstate=busy')" ] || { echo 'FAIL: first install race returned mixed state'; exit 1; }
)
passed 'first installation beginning during inspection returns busy'

printf 'PASS: %s read-only root status checks\n' "$checks"
