#!/usr/bin/env bash
# Only the fresh x86_64 AVD in the GitHub-hosted job. No su or hardware permissions.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_OS:-} == Linux ]] || exit 1
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-/usr/local/lib/android/sdk}}"
export ANDROID_SERIAL=emulator-5554
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
# Use the same configuration directory for the Java SDK tools and emulator.
export ANDROID_USER_HOME="$HOME/.android"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"
inputs=artifacts/emulator
logs=artifacts/android-results
mkdir -p "$logs"
fixture=''
discovery=''
cleanup() {
    if [[ -n "$fixture" ]]; then kill "$fixture" 2>/dev/null || true; fi
    if [[ -n "$discovery" ]]; then kill "$discovery" 2>/dev/null || true; fi
    if [[ -n "${avd:-}" ]]; then kill "$avd" 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'echo "::error file=.github/ci/run-android.sh,line=$LINENO::Android acceptance failed (exit $?)"' ERR
(cd "$inputs" && sha256sum --check SHA256SUMS.txt)
# Avoid a broken pipe from an endless yes when sdkmanager closes stdin early.
sdkmanager --licenses < <(printf 'y\n%.0s' {1..100})
sdkmanager 'platform-tools' 'emulator' 'system-images;android-36;google_apis;x86_64'
avdmanager create avd -n oddlymic_ci -k 'system-images;android-36;google_apis;x86_64' <<< no
test -s "$ANDROID_AVD_HOME/oddlymic_ci.ini"
emulator -list-avds | tee "$logs/avds.log" | grep -Fx oddlymic_ci
# Refuse an unavailable accelerator rather than silently timing out under emulation.
emulator -accel-check
adb start-server
emulator -avd oddlymic_ci -port 5554 -accel on -no-snapshot -no-window -no-audio -no-boot-anim -gpu swiftshader >"$logs/boot.log" 2>&1 &
avd=$!
for ((i=0; i<150; i++)); do
    if ! kill -0 "$avd" 2>/dev/null; then tail -50 "$logs/boot.log"; exit 1; fi
    if [[ $(timeout 5 adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r') == 1 ]]; then break; fi
    sleep 2
done
[[ $(adb shell getprop sys.boot_completed) == 1 && $(adb shell getprop ro.product.cpu.abi) == x86_64 ]]
[[ $(adb shell getprop ro.build.version.sdk) == 36 && $(adb shell id -u) != 0 ]]
adb shell input keyevent 82
remote=/data/local/tmp/oddlymic-ci
adb shell mkdir "$remote"
adb push "$inputs/rust" "$remote/rust"
# Use the test manifest, not a wildcard over a build directory. The clock suite
# is intentionally ignored in normal Cargo runs; execute it explicitly here.
jq -er '.[].file' "$inputs/rust/tests.json" > "$logs/rust-targets.txt"
while IFS= read -r name <&3; do
    [[ $name =~ ^[A-Za-z0-9_-]+$ ]]
    adb shell chmod 700 "$remote/rust/$name"
    flags=(--test-threads=1)
    if [[ $name == playback_clock-* ]]; then flags+=(--ignored); fi
    timeout 300 adb shell "TMPDIR=$remote" "$remote/rust/$name" "${flags[@]}" | tee "$logs/$name.log"
    grep -Eq 'test result: ok\. [1-9][0-9]* passed; 0 failed' "$logs/$name.log"
    case "$name" in
        playback_clock-*) grep -Fq '4 passed; 0 failed; 0 ignored' "$logs/$name.log" ;;
        portable_receiver-*) grep -Eq '([3][6-9]|[4-9][0-9]|[1-9][0-9]{2,}) passed; 0 failed; 0 ignored' "$logs/$name.log" ;;
    esac
done < "$logs/rust-targets.txt" 3< "$logs/rust-targets.txt"

# Never run an installer. These tests use temporary trees and harmless fixtures.
# Only this test tree gets the x86_64 helper; the shipped module stays ARM64.
adb push root-module "$remote/module"
adb push "$inputs/directory-exchange" "$remote/module/directory-exchange"
adb push scripts/test-root-*.sh scripts/test-directory-exchange.sh "$remote/"
adb push "$(command -v busybox)" "$remote/busybox"
adb shell chmod 700 "$remote/busybox" "$remote/module/directory-exchange"
adb shell sh "$remote/test-directory-exchange.sh" "$remote/module/directory-exchange" "$remote/native" | tee "$logs/directory-exchange.log"
grep -q 'PASS: 11 native' "$logs/directory-exchange.log"
reports=()
# The Android image installs mksh as /system/bin/sh, without a mksh alias.
adb shell 'echo "$KSH_VERSION"' | tee "$logs/system-shell.log" | grep -Ei 'MIRBSD KSH|mksh'
for kind in mksh busybox; do
    shell=(/system/bin/sh)
    if [[ $kind == busybox ]]; then shell=("$remote/busybox" sh); fi
    for test in watchdog watchdog-control install boot-recovery status; do
        log="$logs/$kind-$test.log"
        adb shell "${shell[@]}" "$remote/test-root-$test.sh" "$remote/module" "$remote/$kind-$test" | tee "$log"
        grep -Eq '^PASS: [1-9][0-9]* ' "$log"
    done
    for report in absent running disabled remove recovery busy first-install-race; do
        content=$(adb shell cat "$remote/$kind-status/reports/$report.txt")
        reports+=("$content")
    done
done
# RootChecks expects seven reports per shell, separated by a literal line of dashes.
payload=$({ printf '%s' "${reports[0]}"; printf '\n---\n%s' "${reports[@]:1}"; } | base64 -w0)

adb install "$inputs/app.apk"
adb install -t "$inputs/tests.apk"
adb push "$inputs/opus_fixture" "$inputs/discovery_fixture" "$inputs/pairing_qr_fixture" "$remote/"
adb shell chmod 700 "$remote/opus_fixture" "$remote/discovery_fixture" "$remote/pairing_qr_fixture"
adb shell "$remote/pairing_qr_fixture" "$remote/qr"
# The app UID cannot open shell-owned /data/local/tmp directly.
adb shell "tar -C $remote -cf - qr | run-as dev.oddlymic tar -xf -"
qr_dir=$(adb shell run-as dev.oddlymic pwd | tr -d '\r')/qr
host=$(adb shell ip -4 -o addr show scope global | awk 'NR==1 {split($4,a,"/"); print a[1]}')
[[ $host =~ ^[0-9]+(\.[0-9]+){3}$ ]]
adb shell "$remote/discovery_fixture" "$remote/diagnostics.done" > "$logs/discovery.log" 2>&1 &
discovery=$!
adb shell "$remote/opus_fixture" > "$logs/opus.log" 2>&1 &
fixture=$!
for ((i=0; i<40; i++)); do
    if grep -q '^READY:' "$logs/opus.log" && grep -q '^READY:' "$logs/discovery.log"; then break; fi
    kill -0 "$fixture" || { cat "$logs/opus.log"; exit 1; }
    sleep 0.5
done
grep -q '^READY:' "$logs/opus.log"
grep -q '^READY:' "$logs/discovery.log"
instrument() {
    local log="$logs/$1.log"
    shift
    adb shell am instrument -w -r "$@" dev.oddlymic.test/dev.oddlymic.CaptureInstrumentation | tr -d '\r' | tee "$log"
    # adb can return 0 for a failed instrumentation run.
    grep -qx 'INSTRUMENTATION_CODE: -1' "$log"
    if grep -Eq 'FAIL:|INSTRUMENTATION_FAILED|Process crashed' "$log"; then return 1; fi
}
instrument instrumentation -e opus_fixture true -e root_reports "$payload" -e qr_fixtures "$qr_dir" -e diagnostic_host "$host"
adb shell touch "$remote/diagnostics.done"
wait "$discovery"
discovery=''
grep -q '^PASS:' "$logs/discovery.log"
grep -Eq 'PASS: (7[7-9]|[89][0-9]|[1-9][0-9]{2,}) Android regression tests' "$logs/instrumentation.log"
for test in 'legacy pairing migrates' 'Rust pairing QR images' 'scanned settings' 'real JNI discovery' 'diagnostic UI retains'; do
    grep -Fq "PASS: $test" "$logs/instrumentation.log"
done
wait "$fixture"
fixture=''
grep -q '^PASS:' "$logs/opus.log"
for gap in read between; do
    instrument "gap-$gap" -e capture_gap "$gap"
    grep -q 'PASS: capture pause regression' "$logs/gap-$gap.log"
done
