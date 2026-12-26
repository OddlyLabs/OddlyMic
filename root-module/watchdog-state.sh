#!/system/bin/sh
# Pure watchdog timing state. Sourcing this file never starts or stops an app.
# Heartbeats remain compatible with all existing APKs: their value is an opaque
# changing decimal token. Only /proc/uptime measures elapsed time and cooldowns.

om_watchdog_init() {
    om_last_check=
    om_last_restart=
    om_watchdog_inactive
}

om_watchdog_inactive() {
    om_last_heartbeat=
    om_last_change=
    om_soft_recovery_used=0
}

om_watchdog_uptime() {
    read -r om_uptime om_idle < /proc/uptime || return 1
    om_uptime=${om_uptime%%.*}
    case "$om_uptime" in ''|*[!0-9]*) return 1 ;; esac
    printf '%s\n' "$om_uptime"
}

# 0: recovery is due, 1: observe only, 2: clock unavailable/invalid.
# Call in this shell, never through $(...), so the observation state persists.
om_watchdog_due() {
    om_now=$1
    om_heartbeat=$2
    case "$om_now" in ''|*[!0-9]*) om_watchdog_inactive; return 2 ;; esac
    [ "${#om_now}" -le 12 ] || { om_watchdog_inactive; return 2; }
    # Avoid shell arithmetic interpreting a leading zero as an octal prefix.
    while [ "${om_now#0}" != "$om_now" ] && [ "$om_now" != 0 ]; do om_now=${om_now#0}; done
    if [ -n "$om_last_check" ] && [ "$om_now" -lt "$om_last_check" ]; then
        # A clock discontinuity must not bypass recovery cooldowns.
        om_watchdog_inactive
        om_last_restart=$om_now
    fi
    om_last_check=$om_now
    case "$om_heartbeat" in ''|*[!0-9]*) om_heartbeat= ;; esac
    [ "${#om_heartbeat}" -le 20 ] || om_heartbeat=
    if [ -z "$om_last_change" ]; then
        # Give a just-enabled or newly-unlocked app a full observation window.
        om_last_change=$om_now
        om_last_heartbeat=$om_heartbeat
        return 1
    fi
    if [ -n "$om_heartbeat" ] && [ "$om_heartbeat" != "$om_last_heartbeat" ]; then
        om_last_change=$om_now
        om_last_heartbeat=$om_heartbeat
        om_soft_recovery_used=0
    fi
    if [ "$((om_now - om_last_change))" -gt 25 ] &&
       { [ -z "$om_last_restart" ] || [ "$((om_now - om_last_restart))" -ge 60 ]; }; then
        om_last_restart=$om_now
        return 0
    fi
    return 1
}

# Parse dumpsys window policy / trust output on stdin.
# Returns 0 if locked/keyguard showing, 1 if explicitly unlocked, 2 if unknown.
om_watchdog_locked_from_dumpsys() {
    om_lock_found=0
    om_in_keyguard=0
    while IFS= read -r om_line; do
        case "$om_line" in
            *KeyguardServiceDelegate*|*KeyguardState*|*KeyguardController*)
                om_in_keyguard=1 ;;
            *'Window{'*|*'DisplayPolicy'*|*'DisplayFrames'*|*'mStatusBar'*|*'mNavigationBar'*|*'mFocusedWindow'*|*'mTopFullscreen'*)
                om_in_keyguard=0 ;;
        esac
        case "$om_line" in
            *'isStatusBarKeyguard=true'*|*'mShowingLockscreen=true'*|*'mDreamingLockscreen=true'*|*'mKeyguardShowing=true'*|*'KeyguardShowing=true'*|*'keyguardShowing=true'*)
                return 0 ;;
            *'isStatusBarKeyguard=false'*|*'mShowingLockscreen=false'*|*'mKeyguardShowing=false'*|*'KeyguardShowing=false'*|*'keyguardShowing=false'*)
                om_lock_found=1 ;;
        esac
        if [ "$om_in_keyguard" = 1 ]; then
            case "$om_line" in
                *'showing=true'*) return 0 ;;
                *'showing=false'*) om_lock_found=1; om_in_keyguard=0 ;;
            esac
        fi
        case "$om_line" in
            *'user=0 '*|*'user=0,'*|*'user=0)'*)
                case "$om_line" in
                    *'deviceLocked=1'*|*'deviceLocked=true'*) return 0 ;;
                    *'deviceLocked=0'*|*'deviceLocked=false'*) om_lock_found=1 ;;
                esac ;;
            *'user='*) ;;
            *'deviceLocked=1'*|*'deviceLocked=true'*) return 0 ;;
            *'deviceLocked=0'*|*'deviceLocked=false'*) om_lock_found=1 ;;
        esac
    done
    [ "$om_lock_found" = 1 ] && return 1
    return 2
}

# Parse dumpsys window / activity output on stdin for the focused/resumed MainActivity.
# Returns 0 if visible in foreground, 1 otherwise.
om_watchdog_main_foreground_from_dumpsys() {
    om_pkg=${1:-dev.oddlymic}
    om_short="${om_pkg}/.MainActivity"
    om_full="${om_pkg}/${om_pkg}.MainActivity"
    while IFS= read -r om_line; do
        case "$om_line" in
            *mCurrentFocus=*|*mFocusedApp=*|*mResumedActivity=*|*topResumedActivity=*)
                case "$om_line" in
                    *" $om_short"|*" $om_short}"*|*" $om_short "*) return 0 ;;
                    *" $om_full"|*" $om_full}"*|*" $om_full "*) return 0 ;;
                    *"=$om_short"|*"=$om_short}"*|*"=$om_short "*) return 0 ;;
                    *"=$om_full"|*"=$om_full}"*|*"=$om_full "*) return 0 ;;
                esac ;;
        esac
    done
    return 1
}

# Choose recovery action once om_watchdog_due returned 0.
# Sets om_recovery_action to "soft" (first foreground attempt) or "restart".
# Call in this shell, never through $(...), so escalation state persists.
om_watchdog_plan_recovery() {
    if [ "${1:-0}" = 1 ] && [ "${om_soft_recovery_used:-0}" = 0 ]; then
        om_soft_recovery_used=1
        om_recovery_action=soft
        return 0
    fi
    om_soft_recovery_used=0
    om_recovery_action=restart
    return 0
}
