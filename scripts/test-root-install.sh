#!/system/bin/sh
# Runs production transactions on temporary directories with harmless daemons.
# No su, /data/adb, am, app data, or microphone access. Only chown is replaced;
# cp/mv wrappers inject a targeted failure and otherwise run real commands.
set -eu
SOURCE=${1:?Pass the root-module directory}
TEST_DIR=${2:?Pass a new isolated directory}
[ ! -e "$TEST_DIR" ] || { echo 'Use a new test directory'; exit 1; }
mkdir -p "$TEST_DIR/source" "$TEST_DIR/modules" "$TEST_DIR/state"
. "$SOURCE/watchdog-control.sh"
. "$SOURCE/install-transaction.sh"
FIXTURE=$TEST_DIR/source
DEST=$TEST_DIR/modules/oddlymic
STATE=$TEST_DIR/state
COPY_FAIL=0
MOVE_FAIL=0
OWNER_FAIL=0
SWAP_FAIL=0
holder=
checks=0
passed() { checks=$((checks + 1)); printf 'PASS %s: %s\n' "$checks" "$1"; }
require() { "$@" || { echo "FAIL: $*"; exit 1; }; }
om_install_owner() { [ "$OWNER_FAIL" = 0 ]; }
cp() {
    if [ "$COPY_FAIL" = 1 ] && [ "${2:-}" = "$STATE/install-transaction/new/watchdog-state.sh" ]; then
        echo 'Injected staging copy failure'; return 1
    fi
    command cp "$@"
}
om_install_swap() {
    if [ "$MOVE_FAIL" = 1 ] && [ "${2:-}" = "$STATE/install-transaction/new" ]; then
        echo 'Injected cutover exchange failure'; return 1
    fi
    [ "$SWAP_FAIL" = 0 ] || { echo 'Injected unsupported exchange'; return 1; }
    "$om_i_txn/directory-exchange" "$@"
}
running_pid() { cat "$STATE/watchdog.lock/pid" 2>/dev/null || :; }
assert_running() { require om_watchdog_matches "$(running_pid)" "$DEST/watchdog.sh"; }
assert_clean() { require test ! -e "$STATE/install-transaction"; require test ! -e "$STATE/install-cleanup"; require test ! -e "$DEST/.oddlymic-install-token"; }
cleanup() {
    om_watchdog_stop "$STATE" "$DEST/watchdog.sh" || :
    om_watchdog_stop "$TEST_DIR/fresh-state" "$TEST_DIR/modules/fresh/watchdog.sh" || :
    [ -z "$holder" ] || kill -TERM "$holder" 2>/dev/null || :
}
trap cleanup EXIT
trap 'exit 1' INT TERM
make_good() {
    printf 'id=oddlymic\nversion=%s\n' "$1" > "$FIXTURE/module.prop"
    cat > "$FIXTURE/watchdog.sh" <<'PROBE'
#!/system/bin/sh
STATE=$1
LOCK=$STATE/watchdog.lock
mkdir -p "$LOCK" || exit 1
echo $$ > "$LOCK/pid" || exit 1
trap '[ "$(cat "$LOCK/pid" 2>/dev/null)" != "$$" ] || { rm -f "$LOCK/pid"; rmdir "$LOCK" 2>/dev/null; }' EXIT
trap 'exit 0' TERM INT
while :; do sleep 1; done
PROBE
    printf '#!/system/bin/sh\nexit 0\n' > "$FIXTURE/service.sh"
    printf '#!/system/bin/sh\nexit 0\n' > "$FIXTURE/uninstall.sh"
    cp "$SOURCE/watchdog-state.sh" "$FIXTURE/watchdog-state.sh"
    cp "$SOURCE/watchdog-control.sh" "$FIXTURE/watchdog-control.sh"
    cp "$SOURCE/install-transaction.sh" "$FIXTURE/install-transaction.sh"
    cp "$SOURCE/directory-exchange" "$FIXTURE/directory-exchange"
}
make_bad_start() { printf '#!/system/bin/sh\nexit 7\n' > "$FIXTURE/watchdog.sh"; }
expect_failure() {
    if om_install "$FIXTURE" "$DEST" "$STATE"; then echo 'FAIL: install unexpectedly succeeded'; exit 1; fi
}
assert_version() { require grep -Fxq "version=$1" "$DEST/module.prop"; }
snapshot_module() { (cd "$DEST" && sha256sum module.prop service.sh watchdog.sh watchdog-state.sh watchdog-control.sh uninstall.sh install-transaction.sh directory-exchange skip_mount); }

make_good one
om_install "$FIXTURE" "$DEST" "$STATE"
assert_running
assert_version one
require test -f "$STATE/enabled"
assert_clean
passed 'first install stages complete files and confirms running process'

oldpid=$(running_pid)
make_good two
om_install "$FIXTURE" "$DEST" "$STATE"
assert_running
require test "$(running_pid)" != "$oldpid"
require test ! -d "/proc/$oldpid"
assert_version two
assert_clean
passed 'reinstall replaces the parsed loop and releases operation locks'
saved_module=$(snapshot_module)

oldpid=$(running_pid)
make_good three
COPY_FAIL=1
expect_failure
COPY_FAIL=0
assert_version two
require test "$(snapshot_module)" = "$saved_module"
require test "$(running_pid)" = "$oldpid"
assert_clean
passed 'partial copy failure leaves old files and daemon intact'

printf '#!/system/bin/sh\nif\n' > "$FIXTURE/watchdog.sh"
expect_failure
assert_version two
require test "$(running_pid)" = "$oldpid"
assert_clean
passed 'invalid shell source rejected before stopping the old daemon'

make_good three
OWNER_FAIL=1
expect_failure
OWNER_FAIL=0
assert_running
require test "$(running_pid)" = "$oldpid"
assert_clean
passed 'ownership failure preserves the old installation'

SWAP_FAIL=1
expect_failure
SWAP_FAIL=0
assert_running
require test "$(running_pid)" = "$oldpid"
require test "$(snapshot_module)" = "$saved_module"
assert_clean
passed 'unsupported atomic exchange fails before stopping or modifying the old installation'

MOVE_FAIL=1
expect_failure
MOVE_FAIL=0
assert_running
assert_version two
require test -f "$STATE/enabled"
assert_clean
passed 'failed directory cutover restores old files and restarts old daemon'
require test "$(snapshot_module)" = "$saved_module"

make_bad_start
expect_failure
assert_running
assert_version two
require test -f "$STATE/enabled"
assert_clean
passed 'failed startup rolls back instead of reporting install success'
require test "$(snapshot_module)" = "$saved_module"

om_disable "$DEST" "$STATE"
require test ! -f "$STATE/enabled"
require test -f "$DEST/disable"
if om_watchdog_matches "$(running_pid)" "$DEST/watchdog.sh"; then echo 'FAIL: disable left daemon alive'; exit 1; fi
passed 'disable stops only the watchdog and clears its enable marker'
expect_failure
require test ! -f "$STATE/enabled"
require test -f "$DEST/disable"
assert_version two
assert_clean
passed 'failed install preserves a previously disabled module'

if om_install "$FIXTURE" "$TEST_DIR/modules/fresh" "$TEST_DIR/fresh-state"; then echo 'FAIL: broken fresh install succeeded'; exit 1; fi
require test ! -e "$TEST_DIR/modules/fresh"
require test ! -f "$TEST_DIR/fresh-state/enabled"
require test ! -e "$TEST_DIR/fresh-state/install-transaction"
passed 'failed first startup leaves no half-installed module'

make_good three
om_install "$FIXTURE" "$DEST" "$STATE"
assert_running
assert_version three
require test ! -e "$DEST/disable"
passed 'explicit reinstall re-enables a disabled module'

cat > "$TEST_DIR/holder.sh" <<'HOLDER'
#!/system/bin/sh
exec 9>>"$1/operation.lock"
flock -n 9 9>&9 || exit 1
trap 'exit 0' TERM INT
touch "$1/holder-ready"
while :; do sleep 1 9>&-; done
HOLDER
sh "$TEST_DIR/holder.sh" "$STATE" &
holder=$!
sleep 1
require test -f "$STATE/holder-ready"
oldpid=$(running_pid)
expect_failure
if om_disable "$DEST" "$STATE"; then echo 'FAIL: concurrent disable accepted'; exit 1; fi
require test "$(running_pid)" = "$oldpid"
require test -f "$STATE/enabled"
kill -TERM "$holder"
wait "$holder" || :
holder=
passed 'concurrent install and disable fail without changing the active module'

# Reconstruct actual persistent cutover checkpoints. This tests recovery from
# those filesystem states, not physical power loss or filesystem durability.
om_watchdog_stop "$STATE" "$DEST/watchdog.sh"
txn=$STATE/install-transaction
mkdir -p "$txn/new"
touch "$txn/switching" "$txn/had-previous" "$txn/was-running"
cp -p "$STATE/enabled" "$txn/enabled-before"
printf 'recovery-test\n' > "$txn/token"
mv "$DEST" "$txn/previous"
make_bad_start
expect_failure
assert_running
assert_version three
assert_clean
passed 'next operation recovers interrupted cutover with destination absent'

om_watchdog_stop "$STATE" "$DEST/watchdog.sh"
mkdir -p "$txn"
touch "$txn/switching" "$txn/had-previous" "$txn/was-running"
cp -p "$STATE/enabled" "$txn/enabled-before"
printf 'recovery-test\n' > "$txn/token"
mv "$DEST" "$txn/previous"
mkdir "$DEST"
cp "$FIXTURE/watchdog.sh" "$DEST/watchdog.sh"
cp "$txn/token" "$DEST/.oddlymic-install-token"
om_disable "$DEST" "$STATE"
assert_version three
require test -f "$DEST/disable"
require test ! -f "$STATE/enabled"
assert_clean
if om_watchdog_matches "$(running_pid)" "$DEST/watchdog.sh"; then echo 'FAIL: recovery restarted during disable'; exit 1; fi
passed 'disable recovers an interrupted switch without restarting the old daemon'

om_disable "$DEST" "$STATE"
om_disable "$TEST_DIR/modules/absent" "$TEST_DIR/absent-state"
passed 'repeat disable and disable before first install both succeed'

mkdir -p "$txn/previous"
touch "$txn/committed"
printf 'committed-test\n' > "$txn/token"
cp "$txn/token" "$DEST/.oddlymic-install-token"
printf 'old contents\n' > "$txn/previous/old-file"
om_disable "$DEST" "$STATE"
assert_version three
assert_clean
passed 'completed transaction cleanup keeps the new files and removes only its backup'
printf 'PASS: %s isolated module installation checks\n' "$checks"
