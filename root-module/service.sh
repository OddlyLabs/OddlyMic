#!/system/bin/sh
MODDIR=$(dirname "$0")
[ -f "$MODDIR/disable" ] && exit 0
[ -f "$MODDIR/remove" ] && exit 0
. "$MODDIR/watchdog-control.sh" || exit 1
. "$MODDIR/install-transaction.sh" || exit 1
# Recover an interrupted exchange before choosing which complete version to run.
# The live module directory always survives an exchange, including at reboot.
om_module_boot "$MODDIR" /data/adb/oddlymic
