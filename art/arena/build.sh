#!/bin/sh
# Rebuilds a place from scratch: its .blend, its .glb, then the checks.
#   build.sh [fair|bath|snow] [--shots]
# Gentle on the machine by default: low priority, two threads (BLENDER_THREADS overrides).
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
BLENDER=${BLENDER:-$HOME/.local/opt/blender-4.5.9-linux-x64/blender}
PLACE=fair
case "$1" in
    fair | bath | snow) PLACE=$1 && shift ;;
esac
case $PLACE in
    fair) SCRIPT=build.py ;;
    bath) SCRIPT=bath.py ;;
    snow) SCRIPT=snow.py ;;
esac
run() {
    nice -n 19 "$BLENDER" -b -t "${BLENDER_THREADS:-2}" --factory-startup --python-exit-code 1 --python "$@"
}
run "$HERE/$SCRIPT"
python3 -I "$HERE/check.py" "$PLACE"
if [ "$1" = "--shots" ]; then
    run "$HERE/preview.py" -- "$PLACE"
    if [ "$PLACE" = snow ]; then
        python3 -I "$HERE/sheet.py" "${OUT:-$HERE/../../docs/local/arena/snow}"
    fi
fi
