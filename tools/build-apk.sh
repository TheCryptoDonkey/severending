#!/usr/bin/env bash
#
# Build the Severending APK without Gradle (after Stampede's, MIT):
#   cargo-ndk -> aapt2 -> javac + d8 -> zip -> zipalign -> apksigner.
#
# Usage:
#   tools/build-apk.sh                  # release, arm64-v8a
#   PROFILE=debug tools/build-apk.sh    # unoptimised workspace crates
#   ABI=x86_64 tools/build-apk.sh       # emulator
#   DIAG=1 tools/build-apk.sh           # unstripped library and a debuggable manifest, still optimised.
#                                       # Only such a build listens to launch arguments (--es args).
#   TRYOUT=1 tools/build-apk.sh         # the Try-out: an app of its own beside the normal one, with its own
#                                       # package, name, icon and data, and no permission but to vibrate.
#
#   AGAIN=1 tools/build-apk.sh          # the number in Cargo.toml once more, although it is on a device already
#
# Signing: KEYSTORE if it is given, else a release key at ~/.severending-release/severending.keystore if there is one,
# else the Android debug keystore, ~/.android/debug.keystore. KEYSTORE_PASS and KEY_ALIAS are "android" and
# "androiddebugkey" unless given. It never creates a keystore. Android only updates an app that was signed with the same key.
#
# Optional environment: ANDROID_HOME, ANDROID_NDK_HOME, BUILD_TOOLS, PLATFORM, JOBS (default 2),
# NICE (default 19), CARGO_TARGET_DIR (default ~/.cache/severending-android/target), OUT.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/.." && pwd)"
ANDROID_DIR="$REPO/app/android"
LIB=libseverending.so
# The Java classes keep their full names in either app: the native code finds them by those.
JAVA_ID=org.decented.severending

SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)}"
BUILD_TOOLS="${BUILD_TOOLS:-$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -1)}"
PLATFORM="${PLATFORM:-$(ls -d "$SDK"/platforms/* 2>/dev/null | sort -V | tail -1)}"
ABI="${ABI:-arm64-v8a}"
PROFILE="${PROFILE:-release}"
DIAG="${DIAG:-0}"
TRYOUT="${TRYOUT:-0}"
JOBS="${JOBS:-2}"
NICE="${NICE:-19}"
OUT="${OUT:-${XDG_CACHE_HOME:-$HOME/.cache}/severending-android/out}"
RELEASE_KEYSTORE="$HOME/.severending-release/severending.keystore"
if [ -z "${KEYSTORE:-}" ] && [ -f "$RELEASE_KEYSTORE" ]; then KEYSTORE="$RELEASE_KEYSTORE"; fi
KEYSTORE="${KEYSTORE:-$HOME/.android/debug.keystore}"
export KEYSTORE_PASS="${KEYSTORE_PASS:-android}"
KEY_ALIAS="${KEY_ALIAS:-androiddebugkey}"
AGAIN="${AGAIN:-0}"

die() { echo "ERROR: $*" >&2; exit 1; }
[ -f "$KEYSTORE" ] || die "no keystore at $KEYSTORE. This script does not create one: see README.md, \"Building\""
if [ "$DIAG" = "1" ] && [ "$KEYSTORE" -ef "$RELEASE_KEYSTORE" ]; then
    die "DIAG=1 would sign a debuggable app with the release key: set KEYSTORE to another one"
fi
for tool in aapt2 zipalign apksigner d8; do [ -x "$BUILD_TOOLS/$tool" ] || die "$tool not in $BUILD_TOOLS"; done
command -v javac >/dev/null || die "javac not on PATH"
command -v cargo-ndk >/dev/null || die "cargo-ndk missing"
[ -f "$PLATFORM/android.jar" ] || die "no android.jar in $PLATFORM"
[ -d "$NDK" ] || die "NDK not found (set ANDROID_NDK_HOME)"
case "$TRYOUT" in
    0) APP_ID=$JAVA_ID NAME=severending FEATURES="" ;;
    1) APP_ID=$JAVA_ID.tryout NAME=severending-tryout FEATURES="--features tryout" ;;
    *) die "TRYOUT must be 0 or 1" ;;
esac
case "$PROFILE" in release|debug) ;; *) die "PROFILE must be release or debug" ;; esac
case "$OUT" in "$REPO"|"$REPO"/*) die "OUT must be outside the repo" ;; esac

VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$REPO/Cargo.toml" | head -1)"
[ -n "$VERSION" ] || die "no version in Cargo.toml"
PART='(0|[1-9][0-9]{0,2})'
[[ "$VERSION" =~ ^$PART\.$PART\.$PART$ ]] || die "$VERSION in Cargo.toml is not three numbers under 1000, such as 0.2.0"
IFS=. read -r V_MAJ V_MIN V_PAT <<< "$VERSION"
VERSION_CODE=$(( V_MAJ * 1000000 + V_MIN * 1000 + ${V_PAT:-0} ))
# A number that is on a device already belongs to its commit, and none after it is lower (docs/versions.md).
code_of() { local a b c; IFS=. read -r a b c <<< "$1"; echo $(( a * 1000000 + b * 1000 + ${c:-0} )); }
HEAD_IS="$(git -C "$REPO" rev-parse HEAD 2>/dev/null || true)"
[ -z "$(git -C "$REPO" status --porcelain 2>/dev/null)" ] || HEAD_IS=changed
[ -f "$REPO/docs/versions.md" ] || die "no docs/versions.md: it says which numbers are on a device"
USED=""
LISTED=0
while IFS='|' read -r _ number commit _; do
    number="${number// /}"; commit="${commit// /}"
    case "$number$commit" in ""|NumberCommit|---*) continue ;; esac
    # A row that cannot be read may be the very one that counts.
    [[ "$number" =~ ^$PART\.$PART\.$PART$ && "$commit" =~ ^[0-9a-f]{7,40}$ ]] ||
        die "docs/versions.md: cannot read the row '$number | $commit': a plain number and a plain commit, as in 0.2.0 | 88cf3d7"
    LISTED=1
    [ "$number" = "$VERSION" ] && [[ "$HEAD_IS" = "$commit"* ]] && { USED=""; break; }
    [ "$number" = "$VERSION" ] && [ "${AGAIN:-0}" = 1 ] && continue
    [ "$(code_of "$number")" -lt "$VERSION_CODE" ] || USED="$number ($commit)"
done < "$REPO/docs/versions.md"
[ "$LISTED" = 1 ] || die "docs/versions.md names no version"
[ -z "$USED" ] || die "$VERSION is not a new number: $USED is on a device. Raise it in Cargo.toml (docs/versions.md), or set AGAIN=1 to build the same version once more."
VERSION_NAME="$VERSION"
[ "$DIAG" = "1" ] && VERSION_NAME="$VERSION-test"

MIN_SDK="$(sed -n 's/.*minSdkVersion="\([0-9]*\)".*/\1/p' "$ANDROID_DIR/AndroidManifest.xml" | head -1)"
echo "ABI=$ABI PROFILE=$PROFILE JOBS=$JOBS NICE=$NICE minSdk=$MIN_SDK DIAG=$DIAG APP_ID=$APP_ID"

# A folder of its own for either app, so that building one never clears away the other's.
STAGE="$OUT/stage"
[ "$TRYOUT" = "1" ] && STAGE="$OUT/stage-tryout"
rm -rf "$STAGE"
mkdir -p "$STAGE/lib/$ABI" "$STAGE/classes" "$STAGE/dex"

# Everything after this works without the net.
( cd "$REPO" && cargo fetch --locked ) || die "cannot fetch the libraries"

# The licences shown in the app belong to exactly what is built. OUT means something else there.
OUT="$REPO/app/assets/licences.txt" "$REPO/tools/notices.sh"

echo ">>> [1/5] native library"
export ANDROID_NDK_HOME="$NDK"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/severending-android/target}"
# The shipping library is stripped here, not by cargo, so DIAG builds share the same cache.
export CARGO_PROFILE_RELEASE_STRIP=false
REL_FLAG=""
[ "$PROFILE" = "release" ] && REL_FLAG="--release"
# -lc++abi: rodio -> cpal -> oboe compiles C++, and cargo-ndk links libc++_static without it.
( cd "$REPO" && RUSTFLAGS="${RUSTFLAGS:-} -Clink-arg=-lc++abi" nice -n "$NICE" \
    cargo ndk -t "$ABI" -P "$MIN_SDK" -o "$STAGE/lib_cargo" build $REL_FLAG $FEATURES -p severending --lib -j "$JOBS" )
cp "$STAGE/lib_cargo/$ABI/$LIB" "$STAGE/lib/$ABI/"
# The library says itself which app it is: the wrong one would start with the other's first screen.
NM="$(ls "$NDK"/toolchains/llvm/prebuilt/*/bin/llvm-nm | head -1)"
IS_TRYOUT=0
"$NM" -D --defined-only "$STAGE/lib/$ABI/$LIB" > "$STAGE/symbols"
grep -q ' SEVERENDING_TRYOUT$' "$STAGE/symbols" && IS_TRYOUT=1
[ "$IS_TRYOUT" = "$TRYOUT" ] || die "the library is not the app asked for"
if [ "$DIAG" = "0" ]; then
    STRIP="$(ls "$NDK"/toolchains/llvm/prebuilt/*/bin/llvm-strip | head -1)"
    "$STRIP" --strip-unneeded "$STAGE/lib/$ABI/$LIB"
fi
rm -rf "$STAGE/lib_cargo"

echo ">>> [2/5] resources and manifest ($VERSION_NAME, code $VERSION_CODE)"
DEBUG_MODE=""
[ "$DIAG" = "1" ] && DEBUG_MODE="--debug-mode"
MANIFEST="$ANDROID_DIR/AndroidManifest.xml"
"$BUILD_TOOLS/aapt2" compile --dir "$ANDROID_DIR/res" -o "$STAGE/res.zip"
OWN=()
if [ "$TRYOUT" = "1" ]; then
    # One player and no radio: it asks for nothing but to vibrate.
    sed -e '/<uses-permission /{/\.VIBRATE"/!d}' -e '/<uses-feature .*hardware\.\(wifi\|bluetooth_le\)"/d' \
        -e 's/android:label="Severending"/android:label="Severending Try-out"/' "$MANIFEST" > "$STAGE/AndroidManifest.xml"
    MANIFEST="$STAGE/AndroidManifest.xml"
    "$BUILD_TOOLS/aapt2" compile --dir "$ANDROID_DIR/tryout/res" -o "$STAGE/own.zip"
    OWN=(-R "$STAGE/own.zip" --rename-manifest-package "$APP_ID")
fi
"$BUILD_TOOLS/aapt2" link -I "$PLATFORM/android.jar" --manifest "$MANIFEST" \
    -R "$STAGE/res.zip" "${OWN[@]}" --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" \
    -o "$STAGE/unaligned.apk" $DEBUG_MODE --auto-add-overlay

if [ "$TRYOUT" = "1" ]; then
    # What it is must not depend on how the manifest is laid out.
    BADGING="$("$BUILD_TOOLS/aapt2" dump badging "$STAGE/unaligned.apk")"
    grep -q "^package: name='$APP_ID' " <<< "$BADGING" || die "the Try-out has the wrong package"
    grep -q "^application-label:'Severending Try-out'" <<< "$BADGING" || die "the Try-out has the wrong name"
    grep -q "^launchable-activity: name='$JAVA_ID.SeverendingActivity'" <<< "$BADGING" || die "the Try-out does not start"
    ASKS="$(sed -n "s/^uses-permission[^:]*: name='\([^']*\)'.*/\1/p" <<< "$BADGING")"
    [ "$ASKS" = "android.permission.VIBRATE" ] || die "the Try-out asks for: $ASKS"
fi

echo ">>> [3/5] java"
find "$ANDROID_DIR/java" -name '*.java' | sort > "$STAGE/sources.txt"
javac --release 11 -d "$STAGE/classes" -cp "$PLATFORM/android.jar" @"$STAGE/sources.txt"
D8_MODE=--release
[ "$DIAG" = "1" ] && D8_MODE=--debug
mapfile -t CLASSES < <(find "$STAGE/classes" -name '*.class' | sort)
"$BUILD_TOOLS/d8" "$D8_MODE" --min-api "$MIN_SDK" --lib "$PLATFORM/android.jar" --output "$STAGE/dex" "${CLASSES[@]}"

echo ">>> [4/5] package and align"
( cd "$STAGE" && zip -q -r unaligned.apk lib && zip -q -j unaligned.apk dex/classes.dex )
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$STAGE/unaligned.apk" "$STAGE/aligned.apk"

echo ">>> [5/5] sign with $KEYSTORE"
APK="$OUT/${NAME}_${VERSION_NAME}_${ABI}.apk"
"$BUILD_TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-pass env:KEYSTORE_PASS --key-pass env:KEYSTORE_PASS \
    --ks-key-alias "$KEY_ALIAS" --out "$APK" "$STAGE/aligned.apk"
rm -f "$APK.idsig"
rm -rf "$STAGE"
ln -sf "$(basename "$APK")" "$OUT/$NAME.apk"

echo
echo "BUILT: $APK ($(du -h "$APK" | cut -f1))"
"$BUILD_TOOLS/aapt2" dump badging "$APK" | grep -E "^(package|minSdkVersion|sdkVersion|targetSdkVersion|application-label:|native-code|uses-permission)" || true
echo
echo "  adb install -r $OUT/$NAME.apk"
echo "  adb shell am start -n $APP_ID/$JAVA_ID.SeverendingActivity"
[ "$DIAG" = "1" ] && echo "  adb shell am start -n $APP_ID/$JAVA_ID.SeverendingActivity --es args '--fps'    # DIAG builds only"
echo "  adb logcat -s severending:V"
