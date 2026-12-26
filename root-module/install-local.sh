#!/system/bin/sh
set -eu
[ "$(id -u)" = 0 ] || { echo 'Root authorization is required'; exit 1; }
SOURCE=${1:?Pass the extracted module directory}
. "$SOURCE/watchdog-control.sh"
. "$SOURCE/install-transaction.sh"
. "$SOURCE/status.sh"
case "${2:-install}" in
    install) om_install "$SOURCE" /data/adb/modules/oddlymic /data/adb/oddlymic ;;
    disable) om_disable /data/adb/modules/oddlymic /data/adb/oddlymic ;;
    status) om_root_status /data/adb/modules/oddlymic /data/adb/oddlymic ;;
    install-report)
        om_install "$SOURCE" /data/adb/modules/oddlymic /data/adb/oddlymic || exit 1
        om_root_status /data/adb/modules/oddlymic /data/adb/oddlymic ;;
    disable-report)
        om_disable /data/adb/modules/oddlymic /data/adb/oddlymic || exit 1
        om_root_status /data/adb/modules/oddlymic /data/adb/oddlymic ;;
    *) echo 'Unknown Root operation'; exit 1 ;;
esac
