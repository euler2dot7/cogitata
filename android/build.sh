#!/usr/bin/env bash
# Builds the Android app without Gradle: the SDK's command-line tools, javac and cargo.
#
#   android/build.sh          everything: Rust, Java, one APK per ABI in android/build/out
#   android/build.sh java     the same, but keeps the native libraries of the last build
#   android/build.sh bundle   everything, and one bundle for Google Play with every processor
#                             type in it: android/build/out/cogitata-<version>.aab
#   android/build.sh clean    removes android/build/tmp and android/build/out
#
# Environment (relative paths are taken from the repository root):
#   ANDROID_HOME   the SDK (~/Android/Sdk)       ABIS          "arm64-v8a x86_64 armeabi-v7a x86"
#   NDK_OLD        NDK r23, for the two 32-bit types (Android before 5.0); without it they are left out
#   NDK            $ANDROID_HOME/ndk/28.2.13676358
#   BUILD_TOOLS    $ANDROID_HOME/build-tools/36.0.0
#   APP_DIR        android/app                   CORE_DIR      android/core
#   VERSION_CODE   from the version (below)      ONLINE        1 lets cargo download crates
#   NATIVE_LIBS    compressed (needs android:extractNativeLibs="true") or
#                  stored     (needs android:extractNativeLibs="false")
#   TOOLCHAIN      private: a Rust toolchain of the version in android/rust-version is kept in
#                  android/build/rust, and downloaded once; system: cargo and rustc are those on
#                  PATH, with the targets of the processor types installed
#   SIGN           debug: signed with a key made here, to be installed and tested; none: left
#                  unsigned, as cogitata-<type>-unsigned.apk, for whoever signs a release;
#                  release: signed with the key of the releases, which is not in the repository:
#                  KEYSTORE is its file, KEYSTORE_PASS its password, KEY_ALIAS the key's name
#                  in it (cogitata, if not given)
#
# The version is the one of Cargo.toml (0.1.0). Its number for Android is major * 10000 +
# minor * 100 + patch (100), and each processor type has its own after it, so that a device that
# can run two takes the better: armeabi-v7a 1, arm64-v8a 2, x86 3, x86_64 4 (1001 to 1004).
# A release for F-Droid: TOOLCHAIN=system SIGN=none ABIS=arm64-v8a android/build.sh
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
    all | java | bundle) ;;
    clean) rm -rf ./android/build/tmp ./android/build/out; exit 0 ;;
    *) die "unknown command '$command' (nothing, java, bundle or clean)" ;;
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
TOOLCHAIN=${TOOLCHAIN:-private}
SIGN=${SIGN:-debug}
min_sdk=18
# What a library is built for: devices of 64 bits came with Android 5.0.
min_sdk_64=21
target_sdk=36
# Google's tool that makes a bundle of what the SDK's tools make: fetched once, and only as the
# very file that was tried.
bundletool_version=1.18.3
bundletool_sha256=a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29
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
case $TOOLCHAIN in private | system) ;; *) die "TOOLCHAIN is 'private' or 'system'" ;; esac
case $SIGN in debug | none | release) ;; *) die "SIGN is 'debug', 'none' or 'release'" ;; esac
if [ "$SIGN" = release ]; then
    [ -f "${KEYSTORE:-}" ] || die "SIGN=release: KEYSTORE is not a file"
    [ -n "${KEYSTORE_PASS:-}" ] || die "SIGN=release: KEYSTORE_PASS is not set"
    KEYSTORE=$(realpath "$KEYSTORE")
    export KEYSTORE_PASS
fi
version_name=$(sed -n 's/^version = "\(.*\)".*/\1/p' Cargo.toml | head -n 1)
[ -n "$version_name" ] || die "no version line in $root/Cargo.toml"
# The version as one number, unless one is given: 1.2.3 is 10203.
if [ -z "${VERSION_CODE:-}" ]; then
    case $version_name in
        *[!0-9.]* | *.*.*.* | .* | *. | *..*) die "the version '$version_name' is not three numbers: set VERSION_CODE" ;;
        *.*.*) ;;
        *) die "the version '$version_name' is not three numbers: set VERSION_CODE" ;;
    esac
    IFS=. read -r major minor patch <<<"$version_name"
    [ "$minor" -lt 100 ] && [ "$patch" -lt 100 ] || die "a part of the version '$version_name' is above 99: set VERSION_CODE"
    VERSION_CODE=$((10#$major * 10000 + 10#$minor * 100 + 10#$patch))
fi
case $VERSION_CODE in '' | *[!0-9]*) die "VERSION_CODE is a number" ;; esac
# A release is built where its tag is: the tag says the version that the files say.
tag=$(git -C "$root" describe --tags --exact-match 2>/dev/null || true)
case $tag in
    v[0-9]*) [ "$tag" = "v$version_name" ] || die "the tag here is $tag, but Cargo.toml says version $version_name" ;;
esac
rust_version=$(tr -d '[:space:]' <android/rust-version 2>/dev/null || true)
[ -n "$rust_version" ] || die "no version of Rust in $root/android/rust-version"

# The number of the version for a processor type: after the version's own, one digit that is
# higher for the type a device would rather run. (The bundle, which has them all, has 0.)
code_of() {
    case $1 in
        armeabi-v7a) echo $((VERSION_CODE * 10 + 1)) ;;
        arm64-v8a) echo $((VERSION_CODE * 10 + 2)) ;;
        x86) echo $((VERSION_CODE * 10 + 3)) ;;
        x86_64) echo $((VERSION_CODE * 10 + 4)) ;;
    esac
}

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

rustup() { RUSTUP_HOME=$build/rust/rustup CARGO_HOME=$build/rust/cargo "$build/rust/cargo/bin/rustup" "$@"; }

# The private toolchain, of the version that android/rust-version says: its folder is in `private`
# after this. (One installed as "stable" when that was this version is the same toolchain.)
install_rust() {
    local toolchains=$build/rust/rustup/toolchains stable
    if [ ! -f "$build/rust/ready" ]; then
        say "installing a private Rust toolchain ($rust_version) in $build/rust"
        command -v curl >/dev/null || die "'curl' is not on PATH"
        mkdir -p "$build/rust"
        curl -fsSL -o "$build/rust/rustup-init" \
            https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
        chmod +x "$build/rust/rustup-init"
        RUSTUP_HOME=$build/rust/rustup CARGO_HOME=$build/rust/cargo "$build/rust/rustup-init" \
            -y -q --no-modify-path --profile minimal --default-toolchain "$rust_version"
        touch "$build/rust/ready"
    fi
    private=$toolchains/$rust_version-x86_64-unknown-linux-gnu
    [ -x "$private/bin/cargo" ] && return
    stable=$toolchains/stable-x86_64-unknown-linux-gnu
    if [ -x "$stable/bin/rustc" ] && [ "$("$stable/bin/rustc" --version | cut -d' ' -f2)" = "$rust_version" ]; then
        private=$stable
        return
    fi
    say "installing Rust $rust_version beside the toolchain that is there"
    rustup toolchain install "$rust_version" --profile minimal
    [ -x "$private/bin/cargo" ] || die "no cargo in $private/bin (remove $build/rust/ready to install it again)"
}

# The targets of the processor types are added to the private toolchain when they are wanted.
want_targets() {
    local abi target
    for abi in $ABIS; do
        target=$(rust_target "$abi")
        [ -d "$private/lib/rustlib/$target" ] && continue
        say "adding the Rust target $target"
        rustup target add --toolchain "$(basename "$private" -x86_64-unknown-linux-gnu)" "$target"
    done
}

# The toolchain on PATH: it has to be there with its targets, and is told if it is another
# version than the one the app is built and tested with.
system_rust() {
    local abi target has libs
    command -v cargo >/dev/null && command -v rustc >/dev/null || die "TOOLCHAIN=system: no cargo and rustc on PATH"
    has=$(rustc --version | cut -d' ' -f2)
    [ "$has" = "$rust_version" ] ||
        printf 'warning: rustc on PATH is %s; the app is built and tested with %s (android/rust-version)\n' "$has" "$rust_version" >&2
    for abi in $ABIS; do
        target=$(rust_target "$abi")
        libs=$(rustc --print target-libdir --target "$target" 2>/dev/null || true)
        [ -n "$libs" ] && [ -d "$libs" ] || die "TOOLCHAIN=system: the Rust target $target is not installed (rustup target add $target)"
    done
}

build_rust() {
    local cargo=cargo rustc=rustc path=$PATH llvm
    if [ "$TOOLCHAIN" = private ]; then
        install_rust
        want_targets
        cargo=$private/bin/cargo rustc=$private/bin/rustc path=$private/bin:$PATH
    else
        system_rust
    fi
    [ -d "$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin" ] || die "no NDK in $NDK (set NDK)"
    local offline=--offline
    if [ "${ONLINE:-}" = 1 ]; then offline=; fi
    # A library says where in the sources a fault is: by paths from the project and from the
    # folder of crates, not by where those are on the machine that built it.
    local plain="--remap-path-prefix=$root=. --remap-path-prefix=$HOME=~"
    rm -rf ./android/build/tmp/lib ./android/build/tmp/core-dir
    local abi target clang lower
    for abi in $ABIS; do
        target=$(rust_target "$abi")
        clang=$(clang_of "$abi")
        llvm=$(dirname "$clang")
        [ -x "$clang" ] || die "no $clang"
        lower=${target//-/_}
        say "Rust for $abi"
        env PATH="$path" RUSTC="$rustc" RUSTFLAGS="${RUSTFLAGS:-} $plain" \
            "CARGO_TARGET_${lower^^}_LINKER=$clang" "CC_$lower=$clang" "AR_$lower=$llvm/llvm-ar" \
            "$cargo" build --release $offline --manifest-path "$core/Cargo.toml" \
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
rm -rf ./android/build/tmp/{gen,classes,dex,system,apk,base.apk,res.zip} ./android/build/tmp/base-*.apk
mkdir -p "$tmp/gen" "$tmp/classes" "$tmp/dex" "$tmp/system/java.base" "$tmp/apk"
"$BUILD_TOOLS/aapt2" compile --dir "$app/res" -o "$tmp/res.zip"
# The licence goes with the program, and the notices of what is built into it (the crates of
# others, the hyphenation patterns): whoever has the APK has them, in its assets.
rm -rf "$tmp/assets"
mkdir -p "$tmp/assets"
cp "$root/LICENSE" "$tmp/assets/LICENSE.txt"
cp "$root/crates/hyphen/patterns/LICENCES.txt" "$tmp/assets/hyphenation-patterns.txt"
cp "$root/android/THIRD-PARTY.md" "$tmp/assets/third-party.txt"
# (The vector drawings are kept as they are for every system: left to itself the packer keeps
# them whole only for Android 5.0 and later, which draws them itself, and gives older systems
# empty ones. The app draws them itself, `Icon`, and needs them whole everywhere.)
# (Once for each processor type: the number of the version is in the manifest, and is its own.)
for abi in $ABIS; do
    "$BUILD_TOOLS/aapt2" link -I "$android_jar" --manifest "$app/AndroidManifest.xml" \
        --min-sdk-version $min_sdk --target-sdk-version $target_sdk --no-version-vectors \
        --version-code "$(code_of "$abi")" --version-name "$version_name" \
        -A "$tmp/assets" --java "$tmp/gen" -o "$tmp/base-$abi.apk" "$tmp/res.zip"
done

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
if [ "$SIGN" = debug ] && [ ! -f "$keystore" ]; then
    say "making a debug key"
    keytool -genkeypair -keystore "$keystore" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
        -dname 'CN=Android Debug,O=Android,C=US'
fi

# The installer refuses a compressed library when the manifest says not to extract it.
extract=$("$BUILD_TOOLS/aapt2" dump xmltree --file AndroidManifest.xml "$tmp/base-${ABIS%% *}.apk" |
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
    [ "$SIGN" = none ] && apk=$out/cogitata-$abi-unsigned.apk
    mkdir -p "$tree/lib/$abi"
    unzip -q "$tmp/base-$abi.apk" -d "$tree"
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
    if [ "$SIGN" = none ]; then
        # Whoever signs the release takes it as it is: aligned, and nothing more.
        cp "$tmp/apk/$abi-aligned.apk" "$apk"
    elif [ "$SIGN" = release ]; then
        "$BUILD_TOOLS/apksigner" $quiet sign --ks "$KEYSTORE" --ks-key-alias "${KEY_ALIAS:-cogitata}" \
            --ks-pass env:KEYSTORE_PASS --key-pass env:KEYSTORE_PASS --min-sdk-version $min_sdk \
            --v1-signing-enabled true --v2-signing-enabled true \
            --v3-signing-enabled false --v4-signing-enabled false \
            --out "$apk" "$tmp/apk/$abi-aligned.apk"
        "$BUILD_TOOLS/apksigner" $quiet verify --min-sdk-version $min_sdk "$apk" || die "the signature of $apk is not valid"
    else
        # From Android 7 on, v2 is the only signature that is needed; before it the old one, of
        # the files in the package one by one, is the only one that is read.
        "$BUILD_TOOLS/apksigner" $quiet sign --ks "$keystore" --ks-key-alias androiddebugkey \
            --ks-pass pass:android --key-pass pass:android --min-sdk-version $min_sdk \
            --v1-signing-enabled true --v2-signing-enabled true \
            --v3-signing-enabled false --v4-signing-enabled false \
            --out "$apk" "$tmp/apk/$abi-aligned.apk"
        "$BUILD_TOOLS/apksigner" $quiet verify --min-sdk-version $min_sdk "$apk" || die "the signature of $apk is not valid"
    fi
    "$BUILD_TOOLS/zipalign" -c $pages 4 "$apk" >/dev/null || die "$apk is not aligned"
    say "$apk: $(stat -c %s "$apk") bytes, version $(code_of "$abi"), native library $NATIVE_LIBS, signed: $SIGN"
    unzip -lv "$apk"
done

# ---- the bundle for Google Play ------------------------------------------------------------------

if [ "$command" = bundle ]; then
    tool=$build/tools/bundletool-all-$bundletool_version.jar
    if [ ! -f "$tool" ]; then
        say "fetching bundletool $bundletool_version"
        command -v curl >/dev/null || die "'curl' is not on PATH"
        mkdir -p "$build/tools"
        curl -fsSL -o "$tool.part" \
            "https://github.com/google/bundletool/releases/download/$bundletool_version/bundletool-all-$bundletool_version.jar"
        mv "$tool.part" "$tool"
    fi
    echo "$bundletool_sha256  $tool" | sha256sum --check --quiet || die "$tool is not the bundletool that was tried"
    say "bundle"
    rm -rf ./android/build/tmp/bundle
    module=$tmp/bundle/base
    mkdir -p "$module/manifest" "$module/dex"
    # The same resources and manifest, as a bundle wants them written.
    "$BUILD_TOOLS/aapt2" link --proto-format -I "$android_jar" --manifest "$app/AndroidManifest.xml" \
        --min-sdk-version $min_sdk --target-sdk-version $target_sdk --no-version-vectors \
        --version-code "$((VERSION_CODE * 10))" --version-name "$version_name" \
        -A "$tmp/assets" -o "$tmp/bundle/base.apk" "$tmp/res.zip"
    unzip -q "$tmp/bundle/base.apk" -d "$module"
    mv "$module/AndroidManifest.xml" "$module/manifest/"
    cp "$tmp/dex/"*.dex "$module/dex/"
    for abi in $ABIS; do
        mkdir -p "$module/lib/$abi"
        cp "$tmp/lib/$abi/libcogitata.so" "$module/lib/$abi/"
    done
    find "$module" -exec touch -t 198001010000 {} +
    (cd "$module" && find . -type f | sed 's,^\./,,' | LC_ALL=C sort | zip -q -X -D "$tmp/bundle/base.zip" -@)
    aab=$out/cogitata-$version_name.aab
    [ "$SIGN" = none ] && aab=$out/cogitata-$version_name-unsigned.aab
    rm -f "$aab"
    java -jar "$tool" build-bundle --modules="$tmp/bundle/base.zip" --output="$aab"
    # A bundle is signed as a jar is: Google Play takes it from whoever has the upload key, and
    # signs what devices get with the key it keeps itself.
    case $SIGN in
        release)
            jarsigner -keystore "$KEYSTORE" -storepass:env KEYSTORE_PASS -keypass:env KEYSTORE_PASS \
                -sigalg SHA256withRSA -digestalg SHA-256 "$aab" "${KEY_ALIAS:-cogitata}" >/dev/null
            jarsigner -verify "$aab" >/dev/null || die "the signature of $aab is not valid"
            ;;
        debug)
            jarsigner -keystore "$keystore" -storepass android -keypass android \
                -sigalg SHA256withRSA -digestalg SHA-256 "$aab" androiddebugkey >/dev/null
            ;;
    esac
    java -jar "$tool" validate --bundle="$aab" >/dev/null || die "$aab is not a bundle that Google's tool accepts"
    say "$aab: $(stat -c %s "$aab") bytes, version $((VERSION_CODE * 10)), signed: $SIGN"
fi

say "total"
ending=.apk
[ "$SIGN" = none ] && ending=-unsigned.apk
(cd "$out" && for abi in $ABIS; do stat -c '%s  %n' "cogitata-$abi$ending"; done |
    awk '{ print; sum += $1 } END { print sum "  all" }')
