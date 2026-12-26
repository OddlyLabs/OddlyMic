#!/system/bin/sh
SKIPMOUNT=true
[ "$ARCH" = arm64 ] || abort 'OddlyMic currently packages an ARM64 directory helper'
ui_print '- OddlyMic opt-in microphone watchdog'
ui_print '- Install the APK, allow microphone access, then press Start in the app.'
ui_print '- The watchdog may open the app when recovering after a kill or reboot.'
mkdir -p /data/adb/oddlymic
chmod 700 /data/adb/oddlymic
touch /data/adb/oddlymic/enabled
chmod 600 /data/adb/oddlymic/enabled
set_perm_recursive "$MODPATH" 0 0 0755 0644
set_perm "$MODPATH/service.sh" 0 0 0755
set_perm "$MODPATH/watchdog.sh" 0 0 0755
set_perm "$MODPATH/uninstall.sh" 0 0 0755
set_perm "$MODPATH/directory-exchange" 0 0 0755
touch "$MODPATH/skip_mount"
