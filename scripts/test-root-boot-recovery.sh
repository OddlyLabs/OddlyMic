#!/system/bin/sh
# Real transaction code and native exchanges, isolated directories and sleep
# daemons. A helper kills only its own installer subshell at selected points.
# No su, reboot, real app, /data/adb or microphone access.
set -eu
SOURCE=${1:?Pass the root-module fixture source}
TEST_DIR=${2:?Pass a new isolated directory}
[ ! -e "$TEST_DIR" ] || exit 1
mkdir -p "$TEST_DIR/source" "$TEST_DIR/modules" "$TEST_DIR/state"
. "$SOURCE/watchdog-control.sh"
. "$SOURCE/install-transaction.sh"
FIXTURE=$TEST_DIR/source
DEST=$TEST_DIR/modules/oddlymic
STATE=$TEST_DIR/state
TXN=$STATE/install-transaction
om_install_owner() { :; }
checks=0
passed() { checks=$((checks + 1)); printf 'PASS %s: %s\n' "$checks" "$1"; }
require() { "$@" || { echo "FAIL: $*"; exit 1; }; }
version() { require grep -Fxq "version=$1" "$DEST/module.prop"; }
running() { om_watchdog_matches "$(cat "$STATE/watchdog.lock/pid" 2>/dev/null || :)" "$DEST/watchdog.sh"; }
clean() { require test ! -e "$TXN"; require test ! -e "$STATE/install-cleanup"; require test ! -e "$DEST/.oddlymic-install-token"; }
trap 'om_watchdog_stop "$STATE" "$DEST/watchdog.sh" || :' EXIT
trap 'exit 1' INT TERM
for file in service.sh watchdog-state.sh watchdog-control.sh uninstall.sh install-transaction.sh directory-exchange; do cp "$SOURCE/$file" "$FIXTURE/$file"; done
cat > "$FIXTURE/watchdog.sh" <<'PROBE'
#!/system/bin/sh
STATE=$1
mkdir -p "$STATE/watchdog.lock" || exit 1
echo $$ > "$STATE/watchdog.lock/pid" || exit 1
trap '[ "$(cat "$STATE/watchdog.lock/pid" 2>/dev/null)" != "$$" ] || rm -f "$STATE/watchdog.lock/pid"' EXIT
trap 'exit 0' TERM INT
while :; do sleep 1; done
PROBE
set_version() { printf 'id=oddlymic\nversion=%s\n' "$1" > "$FIXTURE/module.prop"; }
cat > "$TEST_DIR/interrupt.sh" <<'INTERRUPT'
#!/system/bin/sh
set -eu
SOURCE=$1
FIXTURE=$2
DEST=$3
STATE=$4
POINT=$5
. "$SOURCE/watchdog-control.sh"
. "$SOURCE/install-transaction.sh"
om_install_owner() { :; }
crash_self() {
    # Shell redirection opens /proc/self for this exact installer subshell.
    # A KILL bypasses production traps, leaving actual persistent checkpoints.
    read -r self_pid rest < /proc/self/stat
    printf '%s\n' "$self_pid" > "$STATE/interrupted-pid"
    kill -KILL "$self_pid"
    exit 99
}
om_install_swap() {
    if [ "$POINT" = before-exchange ] && [ "${2:-}" = "$STATE/install-transaction/new" ]; then crash_self; fi
    "$om_i_txn/directory-exchange" "$@" || return 1
    if [ "$POINT" = after-exchange ] && [ "${2:-}" = "$STATE/install-transaction/new" ]; then crash_self; fi
    if [ "$POINT" = during-rollback ] && [ "${2:-}" = "$DEST" ]; then crash_self; fi
}
touch() {
    command touch "$@" || return 1
    if [ "$POINT" = after-commit ] && [ "$1" = "$STATE/install-transaction/committed" ]; then crash_self; fi
}
case "$POINT" in
    during-rollback) om_disable "$DEST" "$STATE" ;;
    *) om_install "$FIXTURE" "$DEST" "$STATE" ;;
esac
INTERRUPT
interrupt_at() {
    if sh "$TEST_DIR/interrupt.sh" "$SOURCE" "$FIXTURE" "$DEST" "$STATE" "$1"; then echo 'FAIL: installer was not interrupted'; exit 1; fi
    require test -f "$STATE/interrupted-pid"
    require test -d "$TXN"
}

set_version old
om_install "$FIXTURE" "$DEST" "$STATE"
set_version new
interrupt_at before-exchange
version old
om_module_boot "$DEST" "$STATE"
version old; require running; clean
passed 'boot retains the old complete module after interruption before exchange'

interrupt_at after-exchange
version new
require grep -Fxq version=old "$TXN/new/module.prop"
om_module_boot "$DEST" "$STATE"
version old; require running; clean
passed 'boot rolls back an actual interrupted exchange and starts the old module'

interrupt_at after-exchange
: > "$DEST/disable"
om_module_boot "$DEST" "$STATE"
version old; require test -f "$DEST/disable"; clean
if running; then echo 'FAIL: externally disabled module restarted'; exit 1; fi
passed 'external disable is preserved across rollback and prevents restart'

om_install "$FIXTURE" "$DEST" "$STATE"
version new
set_version newer
interrupt_at after-exchange
: > "$DEST/remove"
om_module_boot "$DEST" "$STATE"
version new; require test -f "$DEST/remove"; clean
if running; then echo 'FAIL: module marked for removal restarted'; exit 1; fi
passed 'external removal marker survives rollback'

om_install "$FIXTURE" "$DEST" "$STATE"
set_version next
interrupt_at after-exchange
interrupt_at during-rollback
version newer
require test -f "$TXN/disable-requested"
om_module_boot "$DEST" "$STATE"
version newer; require test -f "$DEST/disable"; require test ! -e "$STATE/enabled"; clean
if running; then echo 'FAIL: interrupted disable lost its durable intent'; exit 1; fi
passed 'boot resumes an interrupted rollback without losing explicit disable'

om_install "$FIXTURE" "$DEST" "$STATE"
set_version committed
interrupt_at after-commit
version committed
om_module_boot "$DEST" "$STATE"
version committed; require running; clean
passed 'committed candidate survives reboot cleanup instead of rolling back'

om_disable "$DEST" "$STATE"
set_version disabled-upgrade
interrupt_at after-exchange
om_module_boot "$DEST" "$STATE"
version committed; require test -f "$DEST/disable"; require test ! -e "$STATE/enabled"; clean
if running; then echo 'FAIL: disabled prior module was enabled'; exit 1; fi
passed 'boot restores a previously disabled installation as disabled'

# A first install has nothing to restore; the new directory is withdrawn.
original_dest=$DEST
original_state=$STATE
original_txn=$TXN
DEST=$TEST_DIR/modules/fresh
STATE=$TEST_DIR/fresh-state
TXN=$STATE/install-transaction
interrupt_at after-exchange
require test -d "$DEST"
om_module_boot "$DEST" "$STATE"
require test ! -e "$DEST"; require test ! -e "$STATE/enabled"; clean
passed 'interrupted first install rolls back to no installed module'
DEST=$original_dest
STATE=$original_state
TXN=$original_txn

(
    exec 8>>"$STATE/operation.lock"
    flock -n 8 8>&8
    if om_module_boot "$DEST" "$STATE"; then echo 'FAIL: boot ignored an ongoing operation'; exit 1; fi
)
version committed
passed 'boot cannot race a live installer holding the operation lock'

# A previously detached, partially deleted cleanup directory is never a journal.
mkdir -p "$STATE/install-cleanup/new"
printf 'corrupted residue\n' > "$STATE/install-cleanup/switching"
om_module_boot "$DEST" "$STATE"
version committed
if running; then echo 'FAIL: cleanup residue changed disabled state'; exit 1; fi
passed 'detached cleanup residue is not replayed as a transaction'

mkdir -p "$TXN"
printf 'future-version\n' > "$TXN/format"
if om_module_boot "$DEST" "$STATE"; then echo 'FAIL: unknown transaction was accepted'; exit 1; fi
require test -f "$TXN/format"
version committed
passed 'unknown transaction format is retained and boot fails closed'
printf 'PASS: %s interrupted-install boot recovery checks\n' "$checks"
