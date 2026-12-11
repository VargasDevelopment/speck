#!/bin/sh
set -eu

repo=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
game="$repo/games/hellbender"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export SPECK_SAVE_DIR="$work/saves"

speck() {
    cargo run --quiet --locked --manifest-path "$repo/Cargo.toml" -- "$@"
}

check() {
    speck build "$game/tests/$1.spk" >/dev/null
    actual=$("./build/$1")
    if [ "$actual" != "$2" ]; then
        printf '%s failed. Expected\n%s\nReceived\n%s\n' "$1" "$2" "$actual" >&2
        exit 1
    fi
    echo "$1 passed"
}

check rules "$(printf '%s\n' 1 2 3 4 5 6 7 8)"
check route "$(printf '%s\n' 1 2 3)"
speck replay "$game/hellbender.spk" "$game/tests/first-light.keys"
test "$(wc -c < build/frame.ppm)" -eq 388815

# The top of the gold B in BROOD FREED confirms the replay reached the rescue.
offset=$((15 + 3 * (104 * 480 + 181)))
row=$(od -An -v -j "$offset" -N 18 -tx1 build/frame.ppm | tr -d '[:space:]')
test "$row" = ffb857ffb857ffb857ffb857ffb857ffb857 || {
    echo "First Light replay did not reach the rescue screen." >&2
    exit 1
}
