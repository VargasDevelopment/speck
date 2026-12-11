#!/bin/sh
set -eu

repo=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
game="$repo/games/hellbender"
case "$(uname -s):$(uname -m)" in
    Darwin:arm64) ;;
    *) echo "Hellbender packaging requires an Apple silicon Mac." >&2; exit 1 ;;
esac

mkdir -p "$repo/build"
stage=$(mktemp -d "$repo/build/.hellbender.XXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM
cd "$stage"

export MACOSX_DEPLOYMENT_TARGET=14.0
build_game() {
    cargo run --quiet --locked --manifest-path "$repo/Cargo.toml" -- build "$@"
}
build_game "$game/hellbender.spk" --native
build_game "$game/icon.spk"
./build/icon

app=Hellbender.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" Hellbender.iconset
cp build/hellbender_native "$app/Contents/MacOS/Hellbender"
cp "$game/Info.plist" "$app/Contents/Info.plist"
cp "$repo/LICENSE" "$app/Contents/Resources/LICENSE.txt"

# Convert the keyed background to transparency before scaling the pixel art.
for size in 16 32 128 256 512; do
    for suffix in '' '@2x'; do
        pixels=$size
        if [ "$suffix" = '@2x' ]; then pixels=$((2*size)); fi
        ffmpeg -nostdin -loglevel error -i build/frame.ppm \
            -vf "format=rgba,colorkey=0xff00ff:0.01:0,scale=$pixels:$pixels:flags=neighbor" \
            -frames:v 1 -update 1 "Hellbender.iconset/icon_${size}x${size}${suffix}.png"
    done
done
iconutil -c icns Hellbender.iconset -o "$app/Contents/Resources/Hellbender.icns"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

archive=Hellbender-mac-arm64.zip
ditto -c -k --norsrc --keepParent "$app" "$archive"
mv -f "$archive" "$repo/build/$archive"
echo "Packaged build/$archive"
