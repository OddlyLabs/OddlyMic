#!/system/bin/sh
# Source-only installer. The public entry point fixes production paths and
# requires uid 0; tests call this helper on isolated directories without su.
om_install_owner() { chown -R 0:0 "$1"; }

om_operation_lock() {
    mkdir -p "$1" && chmod 700 "$1" || return 1
    exec 9>>"$1/operation.lock" || return 1
    # mksh marks extra descriptors close-on-exec unless explicitly redirected.
    flock -n 9 9>&9 || { echo 'Another OddlyMic Root operation is running'; return 1; }
}

om_install_owns_candidate() {
    om_install_path_is_candidate "$om_i_dest"
}

om_install_path_is_candidate() {
    [ -f "$1/.oddlymic-install-token" ] && [ -f "$om_i_txn/token" ] &&
        [ "$(cat "$1/.oddlymic-install-token")" = "$(cat "$om_i_txn/token")" ]
}

om_install_swap() {
    [ -f "$om_i_txn/directory-exchange" ] && [ ! -L "$om_i_txn/directory-exchange" ] || return 1
    "$om_i_txn/directory-exchange" "$@"
}

om_install_restore_enabled() {
    if [ -f "$om_i_txn/disable-requested" ]; then
        rm -f "$om_i_state/enabled" || return 1
        [ ! -d "$om_i_dest" ] || touch "$om_i_dest/disable" || return 1
    elif [ -f "$om_i_txn/enabled-before" ]; then
        cp -p "$om_i_txn/enabled-before" "$om_i_state/enabled" || return 1
    else
        rm -f "$om_i_state/enabled" || return 1
    fi
    if [ "${om_i_boot:-0}" != 1 ] && [ ! -f "$om_i_txn/disable-requested" ] &&
       [ -f "$om_i_txn/was-running" ] && [ -d "$om_i_dest" ] &&
       [ ! -f "$om_i_dest/disable" ] && [ ! -f "$om_i_dest/remove" ]; then
        om_watchdog_start "$om_i_state" "$om_i_dest/watchdog.sh" || return 1
    fi
}

om_install_finish() {
    # Detach a completed transaction before recursive cleanup. If cleanup is
    # interrupted, its partially removed markers can never be replayed.
    [ ! -L "$om_i_state/install-cleanup" ] || return 1
    rm -rf "$om_i_state/install-cleanup" || return 1
    mv "$om_i_txn" "$om_i_state/install-cleanup" || return 1
    rm -rf "$om_i_state/install-cleanup"
}

# Compatibility for transactions created by Android 0.5.2/0.5.3.
om_install_recover_legacy() {
    [ -d "$om_i_txn" ] || return 0
    if [ -f "$om_i_txn/committed" ]; then
        # The new daemon was confirmed before this marker was written.
        if [ -e "$om_i_dest/.oddlymic-install-token" ]; then
            om_install_owns_candidate || return 1
            rm -f "$om_i_dest/.oddlymic-install-token" || return 1
        fi
    elif [ -f "$om_i_txn/switching" ]; then
        if [ -d "$om_i_txn/previous" ] || [ ! -f "$om_i_txn/had-previous" ]; then
            if [ -e "$om_i_dest" ]; then
                om_install_owns_candidate || { echo 'Unexpected module directory; transaction retained'; return 1; }
                om_watchdog_stop "$om_i_state" "$om_i_dest/watchdog.sh" || return 1
                [ ! -e "$om_i_txn/rejected" ] || return 1
                mv "$om_i_dest" "$om_i_txn/rejected" || return 1
            fi
            if [ -d "$om_i_txn/previous" ]; then
                mv "$om_i_txn/previous" "$om_i_dest" || return 1
            fi
        fi
        om_install_restore_enabled || return 1
        echo 'Previous module and enable state restored'
    fi
    if [ -f "$om_i_txn/disable-requested" ]; then
        rm -f "$om_i_state/enabled" || return 1
        [ ! -d "$om_i_dest" ] || touch "$om_i_dest/disable" || return 1
    fi
    om_install_finish
}

om_install_recover() {
    [ -d "$om_i_txn" ] || return 0
    [ ! -L "$om_i_txn" ] || return 1
    if [ ! -e "$om_i_txn/format" ]; then om_install_recover_legacy; return $?; fi
    [ "$(cat "$om_i_txn/format")" = exchange-v1 ] || { echo 'Unknown transaction format; files retained'; return 1; }
    if [ -f "$om_i_txn/committed" ]; then
        [ -d "$om_i_dest" ] || { echo 'Committed module missing; backup retained'; return 1; }
        if [ -e "$om_i_dest/.oddlymic-install-token" ]; then
            om_install_owns_candidate || return 1
            rm -f "$om_i_dest/.oddlymic-install-token" || return 1
        fi
        if [ -f "$om_i_txn/disable-requested" ]; then
            rm -f "$om_i_state/enabled" && touch "$om_i_dest/disable" || return 1
        fi
    elif [ -f "$om_i_txn/switching" ]; then
        if [ -f "$om_i_txn/had-previous" ]; then
            # Before exchange (or after an interrupted rollback), the candidate
            # is new/. After exchange it is the live directory. Neither rename
            # ever removes the live module path.
            if om_install_owns_candidate; then
                [ -d "$om_i_txn/new" ] && [ ! -L "$om_i_txn/new" ] || return 1
                if om_install_path_is_candidate "$om_i_txn/new"; then return 1; fi
                om_watchdog_stop "$om_i_state" "$om_i_dest/watchdog.sh" || return 1
                # Preserve a disable/remove decision made by a module manager
                # after the candidate became visible.
                for om_i_marker in disable remove; do
                    [ ! -f "$om_i_dest/$om_i_marker" ] || touch "$om_i_txn/new/$om_i_marker" || return 1
                done
                om_install_swap exchange "$om_i_dest" "$om_i_txn/new" || return 1
            else
                [ -d "$om_i_dest" ] && [ ! -L "$om_i_dest" ] &&
                    om_install_path_is_candidate "$om_i_txn/new" || { echo 'Unexpected exchange state; files retained'; return 1; }
            fi
        elif om_install_owns_candidate; then
            om_watchdog_stop "$om_i_state" "$om_i_dest/watchdog.sh" || return 1
            om_install_swap install "$om_i_dest" "$om_i_txn/rejected" || return 1
        elif [ -e "$om_i_dest" ]; then
            echo 'Unexpected first-install destination; files retained'; return 1
        fi
        om_install_restore_enabled || return 1
        echo 'Previous module and enable state restored'
    fi
    if [ -f "$om_i_txn/disable-requested" ]; then
        rm -f "$om_i_state/enabled" || return 1
        [ ! -d "$om_i_dest" ] || touch "$om_i_dest/disable" || return 1
    fi
    om_install_finish
}

om_install_exit() {
    om_i_result=$1
    trap - EXIT INT TERM
    if ! om_install_recover; then
        echo 'Recovery incomplete; previous files and transaction retained for retry'
        exit 1
    fi
    exit "$om_i_result"
}

om_install() (
    om_i_source=$1
    om_i_dest=$2
    om_i_state=$3
    case "$om_i_source:$om_i_dest:$om_i_state" in *'/../'*|*'/./'*) echo 'Invalid install path'; exit 1 ;; esac
    case "$om_i_dest" in /*/*) ;; *) echo 'An absolute module path is required'; exit 1 ;; esac
    case "$om_i_state" in /*/*) ;; *) echo 'An absolute state path is required'; exit 1 ;; esac
    [ -d "$om_i_source" ] && [ ! -L "$om_i_dest" ] && [ ! -L "$om_i_state" ] || exit 1
    om_i_txn=$om_i_state/install-transaction
    [ ! -L "$om_i_txn" ] || exit 1
    om_operation_lock "$om_i_state" || exit 1
    mkdir -p "$(dirname "$om_i_dest")" || exit 1
    # Directory switching must use a rename, never mv's cross-filesystem copy.
    [ "$(stat -c %d "$om_i_state")" = "$(stat -c %d "$(dirname "$om_i_dest")")" ] || {
        echo 'Module and staging directories must share a filesystem'; exit 1;
    }
    om_install_recover || { echo 'An earlier install needs recovery; no new files copied'; exit 1; }
    mkdir "$om_i_txn" || exit 1
    trap 'om_install_exit $?' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    printf 'exchange-v1\n' > "$om_i_txn/format" || exit 1
    mkdir "$om_i_txn/new" || exit 1
    printf '%s\n' "$$" > "$om_i_txn/token" || exit 1
    cp "$om_i_txn/token" "$om_i_txn/new/.oddlymic-install-token" || exit 1
    for om_i_name in module.prop service.sh watchdog.sh watchdog-state.sh watchdog-control.sh uninstall.sh install-transaction.sh directory-exchange; do
        [ -f "$om_i_source/$om_i_name" ] && [ ! -L "$om_i_source/$om_i_name" ] || {
            echo "Missing or invalid module file: $om_i_name"; exit 1;
        }
        cp "$om_i_source/$om_i_name" "$om_i_txn/new/$om_i_name" || exit 1
    done
    for om_i_file in "$om_i_txn/new/"*.sh; do sh -n "$om_i_file" || exit 1; done
    om_install_owner "$om_i_txn/new" || exit 1
    chmod 755 "$om_i_txn/new" "$om_i_txn/new/service.sh" "$om_i_txn/new/watchdog.sh" "$om_i_txn/new/uninstall.sh" || exit 1
    chmod 644 "$om_i_txn/new/module.prop" "$om_i_txn/new/watchdog-state.sh" "$om_i_txn/new/watchdog-control.sh" "$om_i_txn/new/install-transaction.sh" || exit 1
    chmod 755 "$om_i_txn/new/directory-exchange" || exit 1
    cp "$om_i_txn/new/directory-exchange" "$om_i_txn/directory-exchange" && chmod 755 "$om_i_txn/directory-exchange" || exit 1
    # Fail before touching an old process or installation on kernels/filesystems
    # that do not support the required atomic exchange operation.
    mkdir "$om_i_txn/probe-a" "$om_i_txn/probe-b" || exit 1
    om_install_swap exchange "$om_i_txn/probe-a" "$om_i_txn/probe-b" || exit 1
    rmdir "$om_i_txn/probe-a" "$om_i_txn/probe-b" || exit 1
    touch "$om_i_txn/new/skip_mount" || exit 1
    [ ! -d "$om_i_dest" ] || touch "$om_i_txn/had-previous" || exit 1
    [ ! -f "$om_i_state/enabled" ] || cp -p "$om_i_state/enabled" "$om_i_txn/enabled-before" || exit 1
    om_i_oldpid=$(cat "$om_i_state/watchdog.lock/pid" 2>/dev/null || :)
    if om_watchdog_matches "$om_i_oldpid" "$om_i_dest/watchdog.sh"; then
        touch "$om_i_txn/was-running" || exit 1
    fi
    # Everything is staged before the old loop or directory is touched.
    touch "$om_i_txn/switching" || exit 1
    om_watchdog_stop "$om_i_state" "$om_i_dest/watchdog.sh" || exit 1
    if [ -d "$om_i_dest" ]; then
        om_install_swap exchange "$om_i_txn/new" "$om_i_dest" || exit 1
    else
        om_install_swap install "$om_i_txn/new" "$om_i_dest" || exit 1
    fi
    touch "$om_i_state/enabled" && chmod 600 "$om_i_state/enabled" || exit 1
    om_watchdog_start "$om_i_state" "$om_i_dest/watchdog.sh" || exit 1
    touch "$om_i_txn/committed" || exit 1
    echo 'Root watchdog installed; running process confirmed. App Stop disables recording and recovery.'
)

om_disable() (
    om_i_dest=$1
    om_i_state=$2
    om_i_txn=$om_i_state/install-transaction
    [ ! -L "$om_i_dest" ] && [ ! -L "$om_i_state" ] && [ ! -L "$om_i_txn" ] || exit 1
    om_operation_lock "$om_i_state" || exit 1
    # If an installer was interrupted, restore its directory before disabling it.
    # Recovery must not restart the old loop on this explicit disable path.
    if [ -d "$om_i_txn" ]; then
        touch "$om_i_txn/disable-requested" || exit 1
        om_install_recover || exit 1
    fi
    if [ -d "$om_i_dest" ]; then touch "$om_i_dest/disable" || exit 1; fi
    rm -f "$om_i_state/enabled" || exit 1
    om_watchdog_stop "$om_i_state" "$om_i_dest/watchdog.sh" || exit 1
    echo 'Root watchdog disabled. Use Stop in the app to end current recording.'
)

om_module_boot() (
    om_i_dest=$1
    om_i_state=$2
    om_i_txn=$om_i_state/install-transaction
    om_i_boot=1
    [ -d "$om_i_dest" ] && [ ! -L "$om_i_dest" ] && [ ! -L "$om_i_state" ] && [ ! -L "$om_i_txn" ] || exit 1
    om_operation_lock "$om_i_state" || exit 1
    om_install_recover || { echo 'Boot recovery incomplete; watchdog not started'; exit 1; }
    [ -d "$om_i_dest" ] && [ -f "$om_i_state/enabled" ] || exit 0
    [ ! -f "$om_i_dest/disable" ] && [ ! -f "$om_i_dest/remove" ] || exit 0
    om_watchdog_start "$om_i_state" "$om_i_dest/watchdog.sh"
)
