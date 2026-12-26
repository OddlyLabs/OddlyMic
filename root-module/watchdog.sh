#!/system/bin/sh
MODDIR=$(dirname "$0")
. "$MODDIR/watchdog-state.sh" || exit 1
. "$MODDIR/watchdog-control.sh" || exit 1
STATE=/data/adb/oddlymic
APP=/data/user/0/dev.oddlymic/files
PKG=dev.oddlymic
LOCK=$STATE/watchdog.lock
mkdir -p "$STATE" || exit 1
chmod 700 "$STATE" || exit 1
# Kernel releases this lock even after a crash. Keep the PID lock for upgrades
# from older modules and for the installer's readiness check.
exec 7>>"$STATE/watchdog.flock" || exit 1
flock -n 7 7>&7 || exit 0

if ! mkdir "$LOCK" 2>/dev/null; then
    oldpid=$(cat "$LOCK/pid" 2>/dev/null)
    if [ -z "$oldpid" ]; then
        sleep 1 7>&-
        oldpid=$(cat "$LOCK/pid" 2>/dev/null)
    fi
    if om_watchdog_matches "$oldpid" "$MODDIR/watchdog.sh"; then exit 0; fi
    rm -f "$LOCK/pid"
    rmdir "$LOCK" 2>/dev/null
    mkdir "$LOCK" 2>/dev/null || exit 0
fi
echo $$ > "$LOCK/pid" || exit 1
trap '[ "$(cat "$LOCK/pid" 2>/dev/null)" != "$$" ] || { rm -f "$LOCK/pid"; rmdir "$LOCK" 2>/dev/null; }' EXIT
trap 'exit 0' INT TERM
echo -500 > /proc/$$/oom_score_adj 2>/dev/null

log() {
    if [ -f "$STATE/watchdog.log" ] && [ "$(wc -c < "$STATE/watchdog.log")" -gt 65536 ]; then
        mv -f "$STATE/watchdog.log" "$STATE/watchdog.previous.log"
    fi
    echo "$(date '+%Y-%m-%d %H:%M:%S') $*" >> "$STATE/watchdog.log"
}

om_device_locked() {
    om_lock_rc=2
    dumpsys window policy 2>/dev/null 7>&- | om_watchdog_locked_from_dumpsys
    om_lock_rc=$?
    [ "$om_lock_rc" = 0 ] && return 0
    if [ "$om_lock_rc" = 2 ]; then
        dumpsys trust 2>/dev/null 7>&- | om_watchdog_locked_from_dumpsys
        om_lock_rc=$?
        [ "$om_lock_rc" = 0 ] && return 0
    fi
    [ "$om_lock_rc" = 1 ] && return 1
    # Fail safe when lock state cannot be determined so locked FGS starts do not cancel intent.
    return 0
}

om_main_foreground() {
    dumpsys window displays 2>/dev/null 7>&- | om_watchdog_main_foreground_from_dumpsys "$PKG" && return 0
    dumpsys activity activities 2>/dev/null 7>&- | om_watchdog_main_foreground_from_dumpsys "$PKG"
}

om_watchdog_init
while [ ! -f "$MODDIR/disable" ] && [ ! -f "$MODDIR/remove" ]; do
    # Credential-encrypted preferences are intentionally unavailable before first unlock.
    if [ "$(getprop sys.boot_completed)" != "1" ] || [ ! -f "$STATE/enabled" ] || [ "$(cat "$APP/desired" 2>/dev/null)" != "on" ]; then
        om_watchdog_inactive
        sleep 5 7>&-
        continue
    fi
    if om_device_locked; then
        om_watchdog_inactive
        sleep 5 7>&-
        continue
    fi
    now=$(om_watchdog_uptime)
    heartbeat=$(cat "$APP/heartbeat" 2>/dev/null)
    if om_watchdog_due "$now" "$heartbeat"; then
        if [ "$(cat "$APP/desired" 2>/dev/null)" = "on" ] && ! om_device_locked; then
            fg=0
            om_main_foreground && fg=1
            om_watchdog_plan_recovery "$fg"
            if [ "$om_recovery_action" = soft ]; then
                log "Delivering single-top resume to foreground MainActivity"
                am start --user 0 -f 0x20000000 -n "$PKG/.MainActivity" --ez root_resume true 7>&- >> "$STATE/watchdog.log" 2>&1
            else
                log "Recovering microphone service through visible activity"
                am force-stop --user 0 "$PKG" 7>&- >> "$STATE/watchdog.log" 2>&1
                am start --user 0 -n "$PKG/.MainActivity" --ez root_resume true 7>&- >> "$STATE/watchdog.log" 2>&1
            fi
        fi
    fi
    # Apply only to the exact app process, never unrelated apps or the system.
    for pid in $(pidof "$PKG" 2>/dev/null); do
        case "$pid" in ''|*[!0-9]*) continue ;; esac
        first=$(tr '\000' '\n' < "/proc/$pid/cmdline" 2>/dev/null | head -n 1)
        [ "$first" = "$PKG" ] && echo -700 > "/proc/$pid/oom_score_adj" 2>/dev/null
    done
    sleep 5 7>&-
done
log "Watchdog stopped"
