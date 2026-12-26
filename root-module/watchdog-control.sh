#!/system/bin/sh
# Source-only process helpers. A stale PID is never sufficient authority to
# terminate a process: both its interpreter and exact script argument must match.
om_watchdog_command_matches() {
    # Read argv converted from NUL delimiters to lines. No evaluation or word
    # splitting: a matching path in a later argument never identifies a script.
    IFS= read -r om_interpreter || return 1
    IFS= read -r om_script_arg || return 1
    case "${om_interpreter##*/}" in
        sh|ash|mksh|bash) ;;
        busybox)
            case "$om_script_arg" in sh|ash) ;; *) return 1 ;; esac
            IFS= read -r om_script_arg || return 1
            ;;
        *) return 1 ;;
    esac
    [ "$om_script_arg" = "$1" ]
}

om_watchdog_matches() {
    om_pid=$1
    om_script=$2
    case "$om_pid" in ''|0|1|*[!0-9]*) return 1 ;; esac
    [ "$om_pid" != "$$" ] && [ -r "/proc/$om_pid/cmdline" ] || return 1
    # Module managers may use BusyBox ash; APK installs use the Android shell.
    tr '\000' '\n' 2>/dev/null < "/proc/$om_pid/cmdline" | om_watchdog_command_matches "$om_script"
}

om_watchdog_stop() {
    # A fresh install has no lock or pidfile. This is normal even under set -e.
    om_stop_state=$1
    om_stop_path=$2
    om_watchdog_stop_pid "$(cat "$om_stop_state/watchdog.lock/pid" 2>/dev/null || :)" "$om_stop_path" || return 1
    # Covers a launched child that has not yet written its singleton pidfile.
    om_watchdog_stop_pid "$(cat "$om_stop_state/watchdog.launch-pid" 2>/dev/null || :)" "$om_stop_path"
}

om_watchdog_stop_pid() {
    om_stop_pid=$1
    om_stop_script=$2
    om_watchdog_matches "$om_stop_pid" "$om_stop_script" || return 0
    if ! kill -TERM "$om_stop_pid"; then
        om_watchdog_matches "$om_stop_pid" "$om_stop_script" || return 0
        echo 'Cannot stop the previous OddlyMic watchdog'
        return 1
    fi
    om_waited=0
    while om_watchdog_matches "$om_stop_pid" "$om_stop_script"; do
        if [ "$om_waited" -ge 10 ]; then
            echo 'Previous OddlyMic watchdog did not exit; module files were not replaced'
            return 1
        fi
        sleep 1
        om_waited=$((om_waited + 1))
    done
}

om_watchdog_start() (
    om_start_state=$1
    om_start_script=$2
    # Serialize launches; the child must not inherit either operation lock.
    exec 8>>"$om_start_state/watchdog.launch-lock" || exit 1
    flock -n 8 8>&8 || { echo 'Another watchdog launch is in progress'; exit 1; }
    om_existing=$(cat "$om_start_state/watchdog.lock/pid" 2>/dev/null || :)
    om_watchdog_matches "$om_existing" "$om_start_script" && exit 0
    nohup sh "$om_start_script" "$om_start_state" 8>&- 9>&- </dev/null >/dev/null 2>&1 &
    om_launched=$!
    if ! printf '%s\n' "$om_launched" > "$om_start_state/watchdog.launch-pid"; then
        om_watchdog_stop_pid "$om_launched" "$om_start_script" || :
        exit 1
    fi
    om_start_wait=0
    while [ "$om_start_wait" -lt 5 ]; do
        om_ready=$(cat "$om_start_state/watchdog.lock/pid" 2>/dev/null || :)
        if om_watchdog_matches "$om_ready" "$om_start_script"; then
            sleep 1
            om_watchdog_matches "$om_ready" "$om_start_script" && exit 0
        fi
        sleep 1
        om_start_wait=$((om_start_wait + 1))
    done
    echo 'Watchdog did not become ready'
    om_watchdog_stop_pid "$om_launched" "$om_start_script" || :
    exit 1
)
