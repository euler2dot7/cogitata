#!/usr/bin/env bash
# Builds the Android app without Gradle: the SDK's command-line tools, javac and cargo.
#
#   android/build.sh          everything: Rust, Java, one APK per ABI in android/build/out
#   android/build.sh java     the same, but keeps the native libraries of the last build
#   android/build.sh clean    removes android/build/tmp and android/build/out
#
# Environment (relative paths are taken from the repository root):
#   ANDROID_HOME   the SDK (~/Android/Sdk)       ABIS          "arm64-v8a x86_64 armeabi-v7a x86"
#   NDK_OLD        NDK r23, for the two 32-bit types (Android before 5.0); without it they are left out
#   NDK            $ANDROID_HOME/ndk/28.2.13676358
#   BUILD_TOOLS    $ANDROID_HOME/build-tools/36.0.0
#   APP_DIR        android/app                   CORE_DIR      android/core
#   VERSION_CODE   1                             ONLINE        1 lets cargo download crates
#   NATIVE_LIBS    compressed (needs android:extractNativeLibs="true") or
#                  stored     (needs android:extractNativeLibs="false")
set -euo pipefail

say() { printf '== %s\n' "$*"; }
die() { printf 'build.sh: %s\n' "$*" >&2; exit 1; }

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
[ -f android/build.sh ] || die "this script has to be android/build.sh of the repository"
build=$root/android/build
tmp=$build/tmp
out=$build/out

# What is removed is always written out in full, never made from a variable.
command=${1:-all}
case $command in
    all | java) ;;
    clean) rm -rf ./android/build/tmp ./android/build/out; exit 0 ;;
    *) die "unknown command '$command' (nothing, java or clean)" ;;
esac

ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}
ANDROID_HOME=${ANDROID_HOME%/}
NDK=${NDK:-$ANDROID_HOME/ndk/28.2.13676358}
# Devices of 32 bits are built for Android 4.3, which the NDK of today no longer serves (it
# begins at 5.0): an older one does it, r23. Without it those two are left out.
NDK_OLD=${NDK_OLD:-$ANDROID_HOME/ndk/23.1.7779620}
BUILD_TOOLS=${BUILD_TOOLS:-$ANDROID_HOME/build-tools/36.0.0}
ABIS=${ABIS:-arm64-v8a x86_64 armeabi-v7a x86}
NATIVE_LIBS=${NATIVE_LIBS:-compressed}
VERSION_CODE=${VERSION_CODE:-1}
min_sdk=18
# What a library is built for: devices of 64 bits came with Android 5.0.
min_sdk_64=21
target_sdk=34
platform=$ANDROID_HOME/platforms/android-$target_sdk
android_jar=$platform/android.jar
app=$(realpath -m "${APP_DIR:-android/app}")
core=$(realpath -m "${CORE_DIR:-android/core}")

for tool in javac java keytool zip unzip; do
    command -v "$tool" >/dev/null || die "'$tool' is not on PATH"
done
for tool in aapt2 d8 zipalign apksigner; do
    [ -x "$BUILD_TOOLS/$tool" ] || die "no $tool in $BUILD_TOOLS (set BUILD_TOOLS)"
done
for file in "$android_jar" "$platform/core-for-system-modules.jar"; do
    [ -f "$file" ] || die "no $file (install the SDK platform android-$target_sdk)"
done
[ -f "$app/AndroidManifest.xml" ] || die "no AndroidManifest.xml in $app"
[ -d "$app/res" ] || die "no res folder in $app"
[ -d "$app/java" ] || die "no java folder in $app"
[ -f "$core/Cargo.toml" ] || die "no Cargo.toml in $core"
case $NATIVE_LIBS in compressed | stored) ;; *) die "NATIVE_LIBS is 'compressed' or 'stored'" ;; esac
version_name=$(sed -n 's/^version = "\(.*\)".*/\1/p' Cargo.toml | head -n 1)
[ -n "$version_name" ] || die "no version line in $root/Cargo.toml"

rust_target() {
    case $1 in
        arm64-v8a) echo aarch64-linux-android ;;
        x86_64) echo x86_64-linux-android ;;
        armeabi-v7a) echo armv7-linux-androideabi ;;
        x86) echo i686-linux-android ;;
        *) die "unknown ABI '$1' (arm64-v8a, x86_64, armeabi-v7a, x86)" ;;
    esac
}
# The compiler that links a library: its name is not the target's on ARM of 32 bits.
clang_of() {
    case $1 in
        arm64-v8a) echo "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android$min_sdk_64-clang" ;;
        x86_64) echo "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android$min_sdk_64-clang" ;;
        armeabi-v7a) echo "$NDK_OLD/toolchains/llvm/prebuilt/linux-x86_64/bin/armv7a-linux-androideabi$min_sdk-clang" ;;
        x86) echo "$NDK_OLD/toolchains/llvm/prebuilt/linux-x86_64/bin/i686-linux-android$min_sdk-clang" ;;
    esac
}
for abi in $ABIS; do rust_target "$abi" >/dev/null; done
if [ ! -d "$NDK_OLD" ]; then
    kept=
    for abi in $ABIS; do
        case $abi in
            armeabi-v7a | x86) say "no NDK r23 in $NDK_OLD (set NDK_OLD): $abi, for Android before 5.0, is left out" ;;
            *) kept="$kept $abi" ;;
        esac
    done
    ABIS=${kept# }
    [ -n "$ABIS" ] || die "nothing to build: every processor type asked for needs NDK r23 (set NDK_OLD)"
    # (What an earlier build made for them is not left beside what is made now.)
    rm -f ./android/build/out/cogitata-armeabi-v7a.apk ./android/build/out/cogitata-x86.apk
fi

mkdir -p "$tmp" "$out"

# ---- Rust ----------------------------------------------------------------------------------------

install_rust() {
    if [ -f "$build/rust/ready" ]; then return; fi
    say "installing a private Rust toolchain in $build/rust"
    command -v curl >/dev/null || die "'curl' is not on PATH"
    mkdir -p "$build/rust"
    curl -fsSL -o "$build/rust/rustup-init" \
        https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
    chmod +x "$build/rust/rustup-init"
    RUSTUP_HOME=$build/rust/rustup CARGO_HOME=$build/rust/cargo "$build/rust/rustup-init" \
        -y -q --no-modify-path --profile minimal --default-toolchain stable \
        --target aarch64-linux-android,x86_64-linux-android
    touch "$build/rust/ready"
}

# The targets of 32 bits came later than the toolchain: they are added to it when they are wanted.
want_targets() {
    local abi target
    for abi in $ABIS; do
        target=$(rust_target "$abi")
        [ -d "$build/rust/rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/$target" ] && continue
        say "adding the Rust target $target"
        RUSTUP_HOME=$build/rust/rustup CARGO_HOME=$build/rust/cargo "$build/rust/cargo/bin/rustup" \
            target add "$target"
    done
}

build_rust() {
    install_rust
    want_targets
    local bin=$build/rust/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin
    local llvm
    [ -x "$bin/cargo" ] || die "no cargo in $bin (remove $build/rust/ready to install it again)"
    [ -d "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin" ] || die "no NDK in $NDK (set NDK)"
    local offline=--offline
    if [ "${ONLINE:-}" = 1 ]; then offline=; fi
    rm -rf ./android/build/tmp/lib ./android/build/tmp/core-dir
    local abi target clang lower
    for abi in $ABIS; do
        target=$(rust_target "$abi")
        clang=$(clang_of "$abi")
        llvm=$(dirname "$clang")
        [ -x "$clang" ] || die "no $clang"
        lower=${target//-/_}
        say "Rust for $abi"
        env PATH="$bin:$PATH" RUSTC="$bin/rustc" \
            "CARGO_TARGET_${lower^^}_LINKER=$clang" "CC_$lower=$clang" "AR_$lower=$llvm/llvm-ar" \
            "$bin/cargo" build --release $offline --manifest-path "$core/Cargo.toml" \
            --target "$target" --target-dir "$build/target"
        mkdir -p "$tmp/lib/$abi"
        cp "$build/target/$target/release/libcogitata.so" "$tmp/lib/$abi/"
    done
    # Which sources the libraries came from, so that `java` never packs those of another project.
    echo "$core" >"$tmp/core-dir"
}

libraries_kept() {
    [ "$(cat "$tmp/core-dir" 2>/dev/null)" = "$core" ] || return 1
    local abi
    for abi in $ABIS; do [ -f "$tmp/lib/$abi/libcogitata.so" ] || return 1; done
}

if [ "$command" = java ] && libraries_kept; then
    say "Rust: the libraries of the last build are kept"
else
    build_rust
fi

# ---- resources and Java --------------------------------------------------------------------------

say "resources"
rm -rf ./android/build/tmp/{gen,classes,dex,system,apk,base.apk,res.zip}
mkdir -p "$tmp/gen" "$tmp/classes" "$tmp/dex" "$tmp/system/java.base" "$tmp/apk"
"$BUILD_TOOLS/aapt2" compile --dir "$app/res" -o "$tmp/res.zip"
# The licence goes with the program, and the notices of what is built into it (the hyphenation
# patterns): whoever has the APK has them, in its assets.
rm -rf "$tmp/assets"
mkdir -p "$tmp/assets"
cp "$root/LICENSE" "$tmp/assets/LICENSE.txt"
cp "$root/crates/hyphen/patterns/LICENCES.txt" "$tmp/assets/hyphenation-patterns.txt"
# (The vector drawings are kept as they are for every system: left to itself the packer keeps
# them whole only for Android 5.0 and later, which draws them itself, and gives older systems
# empty ones. The app draws them itself, `Icon`, and needs them whole everywhere.)
"$BUILD_TOOLS/aapt2" link -I "$android_jar" --manifest "$app/AndroidManifest.xml" \
    --min-sdk-version $min_sdk --target-sdk-version $target_sdk --no-version-vectors \
    --version-code "$VERSION_CODE" --version-name "$version_name" \
    -A "$tmp/assets" --java "$tmp/gen" -o "$tmp/base.apk" "$tmp/res.zip"

# javac gets Android's own java.base instead of the JDK's, so a java.* class or method that Android
# does not have is an error here and not a crash on the phone (--release 17 would let it through).
say "Java"
(
    cd "$tmp/system/java.base"
    unzip -q "$platform/core-for-system-modules.jar" -x 'META-INF/*'
    {
        echo 'module java.base {'
        find . -name '*.class' -printf '%h\n' | sort -u | sed 's,^\./,,; s,/,.,g; s,.*,  exports &;,'
        echo '}'
    } >"$tmp/system/module-info.java"
)
javac --system=none --patch-module java.base="$platform/core-for-system-modules.jar" \
    -d "$tmp/system/java.base" "$tmp/system/module-info.java"
mapfile -d '' sources < <(find "$app/java" "$tmp/gen" -name '*.java' -print0)
# Android has no string concatenation through invokedynamic: hence stringConcat=inline.
javac -source 17 -target 17 -encoding UTF-8 -Xlint:all -XDstringConcat=inline \
    --system=none --upgrade-module-path "$tmp/system" -classpath "$android_jar" \
    -d "$tmp/classes" "${sources[@]}"
mapfile -d '' classes < <(find "$tmp/classes" -name '*.class' -print0)
"$BUILD_TOOLS/d8" --release --min-api $min_sdk --lib "$android_jar" --output "$tmp/dex" "${classes[@]}"

# ---- packages ------------------------------------------------------------------------------------

keystore=$build/debug.keystore
if [ ! -f "$keystore" ]; then
    say "making a debug key"
    keytool -genkeypair -keystore "$keystore" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
        -dname 'CN=Android Debug,O=Android,C=US'
fi

# The installer refuses a compressed library when the manifest says not to extract it.
extract=$("$BUILD_TOOLS/aapt2" dump xmltree --file AndroidManifest.xml "$tmp/base.apk" |
    sed -n 's/.*:extractNativeLibs(.*)=\(true\|false\).*/\1/p')
if [ "$NATIVE_LIBS" = compressed ]; then
    wanted=true plain='^resources\.arsc$'
else
    wanted=false plain='^(resources\.arsc|lib/.*\.so)$'
fi
[ "$extract" = "$wanted" ] || printf 'warning: NATIVE_LIBS=%s needs extractNativeLibs="%s"; the manifest has "%s"\n' \
    "$NATIVE_LIBS" "$wanted" "${extract:-nothing}" >&2

# (zipalign prints its usage with an error status, so it is read before it is searched.)
usage=$("$BUILD_TOOLS/zipalign" 2>&1 || true)
case $usage in *'-P <pagesize_kb>'*) pages='-P 16' ;; *) pages=-p ;; esac

# apksigner loads a library of its own, about which new JDKs print a page of warnings.
quiet=-J-enable-native-access=ALL-UNNAMED

for abi in $ABIS; do
    tree=$tmp/apk/$abi
    apk=$out/cogitata-$abi.apk
    mkdir -p "$tree/lib/$abi"
    unzip -q "$tmp/base.apk" -d "$tree"
    cp "$tmp/dex/"*.dex "$tree/"
    cp "$tmp/lib/$abi/libcogitata.so" "$tree/lib/$abi/"
    find "$tree" -exec touch -t 198001010000 {} +
    # resources.arsc has to be stored; everything else is packed as tightly as deflate can. Two passes,
    # because -9 makes zip ignore its list of suffixes to store (-n).
    (
        cd "$tree"
        find . -type f | sed 's,^\./,,' | LC_ALL=C sort >"$tmp/apk/$abi.list"
        grep -E "$plain" "$tmp/apk/$abi.list" | zip -q -0 -X -D "$tmp/apk/$abi.zip" -@
        grep -vE "$plain" "$tmp/apk/$abi.list" | zip -q -9 -X -D "$tmp/apk/$abi.zip" -@
    )
    "$BUILD_TOOLS/zipalign" $pages -f 4 "$tmp/apk/$abi.zip" "$tmp/apk/$abi-aligned.apk"
    # From Android 7 on, v2 is the only signature that is needed; before it the old one, of
    # the files in the package one by one, is the only one that is read.
    "$BUILD_TOOLS/apksigner" $quiet sign --ks "$keystore" --ks-key-alias androiddebugkey \
        --ks-pass pass:android --key-pass pass:android --min-sdk-version $min_sdk \
        --v1-signing-enabled true --v2-signing-enabled true \
        --v3-signing-enabled false --v4-signing-enabled false \
        --out "$apk" "$tmp/apk/$abi-aligned.apk"
    "$BUILD_TOOLS/apksigner" $quiet verify --min-sdk-version $min_sdk "$apk" || die "the signature of $apk is not valid"
    "$BUILD_TOOLS/zipalign" -c $pages 4 "$apk" >/dev/null || die "$apk is not aligned"
    say "$apk: $(stat -c %s "$apk") bytes, native library $NATIVE_LIBS"
    unzip -lv "$apk"
done

say "total"
(cd "$out" && for abi in $ABIS; do stat -c '%s  %n' "cogitata-$abi.apk"; done |
    awk '{ print; sum += $1 } END { print sum "  all" }')
