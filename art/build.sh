#!/usr/bin/env bash
# Rebuild every character .blend and .glb (one niced Blender at a time by default;
# set JOBS=2 on an idle machine).
#   art/build.sh            build and check
#   art/build.sh --preview  also render the proof shots into docs/local/shots/art
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
BLENDER="${BLENDER:-$HOME/.local/opt/blender-4.5.9-linux-x64/blender}"
names=(zombie_shuffler zombie_sprinter zombie_boxer zombie_hugger zombie_drummer zombie_stitcher zombie_rammer zombie_lobber samurai_a samurai_b samurai_c samurai_d props)
mkdir -p "$here/../app/assets/models"
JOBS="${JOBS:-1}"
run() { nice -n 19 "$BLENDER" -b -t 2 --factory-startup --python-exit-code 1 --python "$@"; }
export -f run
export BLENDER here
printf '%s\n' "${names[@]}" | xargs -P "$JOBS" -I{} bash -c 'run "$here/characters/{}.py" >/dev/null && echo built {}'
if [[ "${1:-}" == "--preview" ]]; then
  printf '%s\n' "${names[@]}" | xargs -P "$JOBS" -I{} bash -c 'run "$here/characters/preview.py" -- {} >/dev/null && echo shot {}'
fi
python3 -I "$here/check_glb.py"
