#!/system/bin/sh
set -eu
HELPER=${1:?Pass the executable helper}
TEST_DIR=${2:?Pass a new isolated directory}
[ ! -e "$TEST_DIR" ] || exit 1
mkdir -p "$TEST_DIR/a" "$TEST_DIR/b"
printf 'old\n' > "$TEST_DIR/a/value"
printf 'new\n' > "$TEST_DIR/b/value"
checks=0
passed() { checks=$((checks + 1)); printf 'PASS %s: %s\n' "$checks" "$1"; }
reject() { if "$HELPER" "$@"; then echo 'FAIL: invalid operation accepted'; exit 1; fi; }
"$HELPER" exchange "$TEST_DIR/a" "$TEST_DIR/b"
[ "$(cat "$TEST_DIR/a/value")" = new ] && [ "$(cat "$TEST_DIR/b/value")" = old ]
passed 'existing complete directories exchange contents'
"$HELPER" exchange "$TEST_DIR/a" "$TEST_DIR/b"
[ "$(cat "$TEST_DIR/a/value")" = old ] && [ "$(cat "$TEST_DIR/b/value")" = new ]
passed 'exchange restores the prior complete directory'
reject exchange "$TEST_DIR/a" "$TEST_DIR/a"
passed 'same directory is rejected'
reject exchange "$TEST_DIR/a" "$TEST_DIR/missing"
passed 'missing exchange destination is rejected'
reject exchange "$TEST_DIR/a/value" "$TEST_DIR/b"
passed 'regular files cannot be exchanged as module directories'
ln -s "$TEST_DIR/a" "$TEST_DIR/link"
reject exchange "$TEST_DIR/link" "$TEST_DIR/b"
reject exchange "$TEST_DIR/b" "$TEST_DIR/link"
passed 'source and destination directory symlinks are rejected'
mkdir "$TEST_DIR/a/child"
reject exchange "$TEST_DIR/a" "$TEST_DIR/a/child"
[ -d "$TEST_DIR/a/child" ] && [ "$(cat "$TEST_DIR/a/value")" = old ]
passed 'ancestor exchange fails without altering the module'
reject install "$TEST_DIR/a" "$TEST_DIR/b"
[ "$(cat "$TEST_DIR/a/value")" = old ] && [ "$(cat "$TEST_DIR/b/value")" = new ]
passed 'first installation refuses an occupied destination'
"$HELPER" install "$TEST_DIR/b" "$TEST_DIR/fresh"
[ ! -e "$TEST_DIR/b" ] && [ "$(cat "$TEST_DIR/fresh/value")" = new ]
passed 'first installation uses a no-replace rename'
reject install "$TEST_DIR/a" relative-path
reject unknown "$TEST_DIR/a" "$TEST_DIR/fresh"
passed 'relative destinations and unknown operations are rejected'

# Observe the published path while repeatedly exchanging. This checks the
# actual helper on the device filesystem; it is not a power-loss test.
: > "$TEST_DIR/observe"
(
    while [ -e "$TEST_DIR/observe" ]; do
        if [ ! -d "$TEST_DIR/a" ]; then : > "$TEST_DIR/gap"; exit 1; fi
    done
) &
observer=$!
trap 'rm -f "$TEST_DIR/observe"; wait "$observer" 2>/dev/null || :' EXIT
step=0
while [ "$step" -lt 100 ]; do
    "$HELPER" exchange "$TEST_DIR/a" "$TEST_DIR/fresh"
    step=$((step + 1))
done
rm "$TEST_DIR/observe"
wait "$observer"
[ ! -e "$TEST_DIR/gap" ]
[ "$(cat "$TEST_DIR/a/value")" = old ]
passed '100 exchanges preserve the published directory path'
printf 'PASS: %s native directory-exchange checks\n' "$checks"
