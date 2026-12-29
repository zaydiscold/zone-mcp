#!/bin/bash
# Retakes the Mac app's pictures in docs/media from the current build, with made-up items only.
# Run it after a change to how the app looks (build with dev-build.sh first).
#
#   mac/scripts/make-media.sh            every picture and both GIFs, in about a minute and a half
#
# Nothing real is read: it runs dev-sandbox.sh in a folder of its own, on a port of its own.
# Its windows stay off the edge of the screen. Needs ffmpeg and gifsicle for the GIFs.
set -euo pipefail

mac="$(cd "$(dirname "$0")/.." && pwd)"
media="$mac/../docs/media"
export ZONE_MAC_SANDBOX_DIR="${ZONE_MAC_SANDBOX_DIR:-/tmp/zone-media}" ZONE_PORT="${ZONE_PORT:-47994}"
box="$ZONE_MAC_SANDBOX_DIR"
sandbox() { "$mac/scripts/dev-sandbox.sh" "$@"; }
# One command file at a time: wait until the app has taken the last one.
app() { sandbox cmd "$@"; for _ in $(seq 1 50); do [ -e "$box/command" ] || break; sleep 0.1; done; sleep "${pause:-1.2}"; }
trap 'sandbox stop >/dev/null 2>&1 || true' EXIT

# gif FOLDER RATE WIDTH FILE: the pictures `record` took, as a small GIF with a palette of its own.
# A window that grew while it was recorded is given one size first: ffmpeg would otherwise start
# over at every change of size.
gif() {
    local frame tall height
    tall="$(sips -g pixelHeight "$1"/frame-*.png | awk '/pixelHeight/ && $2 > m { m = $2 } END { print m }')"
    for frame in "$1"/frame-*.png; do
        height="$(sips -g pixelHeight "$frame" | awk '/pixelHeight/ { print $2 }')"
        [ "$height" = "$tall" ] && continue
        ffmpeg -v error -y -i "$frame" -vf "format=rgba,pad=iw:$tall:0:0:color=black@0" "$1/padded.png"
        mv "$1/padded.png" "$frame"
    done
    ffmpeg -v error -y -framerate "$2" -i "$1/frame-%04d.png" \
        -vf "scale=$3:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:reserve_transparent=1[p];[b][p]paletteuse=dither=none:alpha_threshold=128" "$1/whole.gif"
    # Keeps only what changed from one picture to the next: about a tenth of the size.
    gifsicle -O3 "$1/whole.gif" -o "$4"
}

recorded() { for _ in $(seq 1 100); do [ -e "$1/done" ] && return; sleep 0.3; done; echo "recording in $1 never finished" >&2; exit 1; }

sandbox start --fresh --show welcome
sleep 4
app "snap:welcome=$media/mac-welcome.png"

# The whole guide, start to finish.
rm -rf "$box/flow" && mkdir -p "$box/flow"
app "recordflat:welcome=$box/flow,21,8"
pause=2 app "click:welcome=786,569"
pause=2.2 app "click:welcome=786,569"
sleep 1
sandbox phone 180
sleep 3
pause=3.5 app "click:welcome=786,569"
app "click:welcome=786,569"
recorded "$box/flow"
gif "$box/flow" 8 640 "$media/mac-welcome-flow.gif"
app welcome:close

sandbox send 3
app popover
sleep 5  # let the items land and settle, so the GIF starts from a quiet menu
rm -rf "$box/clip" && mkdir -p "$box/clip"
pause=0.2 app "recordflat:popover=$box/clip,8,10"
sleep 1.2
sandbox clip "https://example.com/notes/flash"
recorded "$box/clip"
gif "$box/clip" 10 456 "$media/mac-clip.gif"
sleep 4

app "snap:popover=$media/mac-popover.png"
app hide:on; app "snap:popover=$media/mac-popover-hidden.png" hide:off
app popover:settings; app "snap:popover=$media/mac-popover-more.png"
app popover:agents connect:claude-code connect:codex connect:cursor
pause=4 app test:claude-code test:codex test:cursor
app "snap:popover=$media/mac-agents.png" popover:close
pause=3 app floating flash history
app "snap:floating=$media/mac-floating.png" "snap:flash=$media/mac-flash.png" "snap:history=$media/mac-history.png"
app floating:close flash:close history:close
pause=2.5 app guide:camera
touch "$box/granted"; sleep 1
app "snap:guide=$media/mac-permission-guide.png" "icons:$media/mac-menubar.png" guide:close
ls -la "$media"
