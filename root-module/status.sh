#!/system/bin/sh
# Source-only, read-only status. It never repairs an installation, launches a
# process, edits markers, or reads app preferences, heartbeat, audio or keys.
om_root_status() (
    om_s_dest=$1
    om_s_state=$2
    printf 'ODDLYMIC_ROOT_STATUS_1\n'
    # Only open an existing lock, read-only. Do not create a state directory just
    # to inspect an uninstalled module. Busy results omit a mixed snapshot.
    om_s_locked=0
    if [ -e "$om_s_state/operation.lock" ]; then
        exec 9<"$om_s_state/operation.lock" || exit 1
        if ! flock -sn 9 9>&9; then printf 'state=busy\n'; exit 0; fi
        om_s_locked=1
    fi
    om_s_installed=0
    [ ! -f "$om_s_dest/module.prop" ] || om_s_installed=1
    om_s_version=unknown
    if [ "$om_s_installed" = 1 ]; then
        while IFS= read -r om_s_line || [ -n "$om_s_line" ]; do
            case "$om_s_line" in
                version=*)
                    om_s_value=${om_s_line#version=}
                    case "$om_s_value" in ''|*[!0-9A-Za-z.+_-]*) ;; *)
                        [ "${#om_s_value}" -gt 32 ] || om_s_version=$om_s_value ;;
                    esac
                    break ;;
            esac
        done < "$om_s_dest/module.prop"
    fi
    om_s_enabled=0
    om_s_disabled=0
    om_s_remove=0
    om_s_running=0
    [ ! -f "$om_s_state/enabled" ] || om_s_enabled=1
    [ ! -f "$om_s_dest/disable" ] || om_s_disabled=1
    [ ! -f "$om_s_dest/remove" ] || om_s_remove=1
    om_s_pid=$(cat "$om_s_state/watchdog.lock/pid" 2>/dev/null || :)
    if om_watchdog_matches "$om_s_pid" "$om_s_dest/watchdog.sh"; then om_s_running=1; fi
    om_s_transaction=none
    if [ -d "$om_s_state/install-transaction" ]; then
        om_s_transaction=staging
        [ ! -f "$om_s_state/install-transaction/switching" ] || om_s_transaction=switching
        [ ! -f "$om_s_state/install-transaction/committed" ] || om_s_transaction=committed
    fi
    # A first installation can create the lock after the initial existence
    # check. Discard that observation rather than return a mixed snapshot.
    if [ "$om_s_locked" = 0 ] && [ -e "$om_s_state/operation.lock" ]; then
        printf 'state=busy\n'
        exit 0
    fi
    printf 'state=ready\ninstalled=%s\nversion=%s\nenabled=%s\ndisabled=%s\nremove=%s\nrunning=%s\ntransaction=%s\n' \
        "$om_s_installed" "$om_s_version" "$om_s_enabled" "$om_s_disabled" "$om_s_remove" "$om_s_running" "$om_s_transaction"
)
