#!/system/bin/sh
# Run the exact production timing logic without su, installing a module,
# changing the device clock, opening a microphone, or invoking am.
set -eu
SOURCE=${1:?Pass the directory containing watchdog-state.sh}
. "$SOURCE/watchdog-state.sh"

checks=0
expect() {
    expected=$1
    shift
    actual=0
    om_watchdog_due "$@" || actual=$?
    [ "$actual" = "$expected" ] || {
        echo "FAIL: uptime=$1 heartbeat=$2 expected=$expected actual=$actual"
        exit 1
    }
    checks=$((checks + 1))
}

# Wall clock forward and backward jumps still mean a live, changing heartbeat.
om_watchdog_init
expect 1 100 1800000000
expect 1 105 1900000000
expect 1 130 1700000000
expect 1 155 1700000025
# A frozen token from the future cannot suppress recovery indefinitely.
expect 1 180 1700000025
expect 0 181 1700000025
expect 1 240 1700000025
expect 0 241 1700000025
# Fresh tokens after recovery reset the stale observation window.
expect 1 245 1600000000
expect 1 270 1600000025
expect 1 295 1600000025
expect 0 301 1600000025

# Missing/invalid data does not count as progress or bypass the cooldown.
om_watchdog_init
expect 1 0 ''
expect 1 25 'not-a-number'
expect 0 30 ''
expect 1 80 '999999999999999999999999999999'
expect 0 90 'broken'

# Inactive/locked/stopped sessions get a fresh grace period on reactivation,
# while retaining the cooldown from a prior recovery.
om_watchdog_inactive
expect 1 91 123
expect 1 116 123
expect 1 120 123
expect 0 150 123

# Wake after a long suspend: elapsed uptime, not loop counts, controls recovery.
om_watchdog_init
expect 1 200 123
expect 0 800 123
expect 1 805 456

# Invalid or regressing clocks fail closed and reacquire a baseline.
expect 2 '' 456
expect 2 '1;false' 456
expect 2 9999999999999999999999999 456
expect 1 810 456
expect 1 010 456
expect 1 040 456
expect 0 070 456

# Lockscreen parser covers Android 8-16 dumpsys window policy & trust formats.
expect_locked() {
    expected=$1
    shift
    actual=0
    printf '%s\n' "$@" | om_watchdog_locked_from_dumpsys || actual=$?
    [ "$actual" = "$expected" ] || {
        echo "FAIL: locked parser expected=$expected actual=$actual"
        exit 1
    }
    checks=$((checks + 1))
}
expect_locked 0 '  isStatusBarKeyguard=true'
expect_locked 0 '  mShowingLockscreen=true mDreamingLockscreen=false'
expect_locked 0 '  mKeyguardShowing=true'
expect_locked 0 '  KeyguardServiceDelegate' '    showing=true'
expect_locked 0 '  user=0 deviceLocked=1'
expect_locked 0 '  isStatusBarKeyguard=false' '  mShowingLockscreen=true'
expect_locked 1 '  isStatusBarKeyguard=false' '  mShowingLockscreen=false'
expect_locked 1 '  mStatusBar showing=true' '  KeyguardServiceDelegate' '    showing=false'
expect_locked 1 '  user=0 deviceLocked=0' '  user=10 deviceLocked=1'
expect_locked 2 '  mStatusBar showing=true'
expect_locked 2 '  user=10 deviceLocked=1'
expect_locked 2 ''
expect_locked 2 '  unrelated dumpsys output'

# Foreground MainActivity detection distinguishes active app from other windows.
expect_fg() {
    expected=$1
    shift
    actual=0
    printf '%s\n' "$@" | om_watchdog_main_foreground_from_dumpsys dev.oddlymic || actual=$?
    [ "$actual" = "$expected" ] || {
        echo "FAIL: foreground parser expected=$expected actual=$actual"
        exit 1
    }
    checks=$((checks + 1))
}
expect_fg 0 '  mCurrentFocus=Window{1234 u0 dev.oddlymic/dev.oddlymic.MainActivity}'
expect_fg 0 '  mCurrentFocus=Window{1234 u0 dev.oddlymic/.MainActivity}'
expect_fg 0 '  topResumedActivity=ActivityRecord{abc u0 dev.oddlymic/.MainActivity t5}'
expect_fg 0 '  mResumedActivity=ActivityRecord{abc u0 dev.oddlymic/.MainActivity t5}'
expect_fg 1 '  mCurrentFocus=Window{1234 u0 dev.oddlymic.evil/.MainActivity}'
expect_fg 1 '  mCurrentFocus=Window{1234 u0 dev.oddlymic/.MainActivityExtra}'
expect_fg 1 '  mCurrentFocus=Window{1234 u0 dev.oddlymic/dev.oddlymic.PairingScanActivity}'
expect_fg 1 '  mCurrentFocus=Window{1234 u0 com.google.android.apps.nexuslauncher/.NexusLauncherActivity}'
expect_fg 1 '  mCurrentFocus=Window{1234 u0 Application Not Responding: dev.oddlymic}'
expect_fg 1 ''

# Foreground recovery uses single-top first, then escalates to restart if still stale.
expect_plan() {
    fg_arg=$1
    expected=$2
    om_watchdog_plan_recovery "$fg_arg"
    [ "$om_recovery_action" = "$expected" ] || {
        echo "FAIL: recovery plan fg=$fg_arg expected=$expected actual=$om_recovery_action"
        exit 1
    }
    checks=$((checks + 1))
}
om_watchdog_init
expect_plan 1 soft
expect_plan 1 restart
expect_plan 1 soft
expect_plan 0 restart
# Fresh heartbeat resets soft escalation so a future foreground pause starts gentle again.
expect 1 100 1000
expect 0 130 1000
expect_plan 1 soft
expect 1 135 1001
expect 0 200 1001
expect_plan 1 soft
# Locking (om_watchdog_inactive) also resets soft escalation.
om_watchdog_inactive
expect_plan 1 soft

# The production clock source is readable in the target Android shell.
uptime=$(om_watchdog_uptime)
case "$uptime" in ''|*[!0-9]*) echo 'FAIL: unreadable uptime'; exit 1 ;; esac
echo "PASS: $checks watchdog timing and guard checks; real uptime readable. No root or recording used."
