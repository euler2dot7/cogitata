#!/bin/sh
# Build cogitata as an AppImage: packaging/build/cogitata-<version>-x86_64.AppImage
#
# The program is compiled in a container with an old C library (AlmaLinux 8,
# glibc 2.28, supported until 2029), so that the result runs on practically
# any distribution in use, not only on ones as new as the machine it was
# built on.
#
# Needs docker and curl. It downloads: the almalinux:8 image, the Rust
# toolchain (into packaging/build/cargo, inside the container) and
# appimagetool (into packaging/build/tools). Nothing is installed on the host.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/packaging/build"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
# The version of Rust the project is built and tested with.
rust=$(tr -d '[:space:]' <"$root/android/rust-version")
mkdir -p "$out/target" "$out/cargo" "$out/tools"

echo "== compiling in almalinux:8"
docker run --rm \
    -v "$root":/src:ro -v "$out/target":/target -v "$out/cargo":/cargo \
    -e CARGO_HOME=/cargo -e RUSTUP_HOME=/cargo/rustup -e CARGO_TARGET_DIR=/target -e RUST="$rust" -w /src \
    almalinux:8 sh -ec '
        dnf install -y -q gcc >/dev/null
        [ -x /cargo/bin/rustup ] || {
            curl -sSf -o /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
            chmod +x /tmp/rustup-init
            /tmp/rustup-init -y --profile minimal --default-toolchain none >/dev/null
        }
        /cargo/bin/rustup toolchain install "$RUST" --profile minimal >/dev/null
        /cargo/bin/cargo "+$RUST" build --release --locked -p cogitata
        chown -R '"$(id -u):$(id -g)"' /target /cargo
    '

echo "== laying out the AppDir"
app="$out/AppDir"
rm -rf "$app"
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/metainfo" \
    "$app/usr/share/icons/hicolor/256x256/apps" \
    "$app/usr/share/licenses/cogitata"
cp "$out/target/release/cogitata" "$app/usr/bin/cogitata"
cp "$root/packaging/it.golovchenko.Cogitata.desktop" "$app/usr/share/applications/"
cp "$root/packaging/it.golovchenko.Cogitata.metainfo.xml" "$app/usr/share/metainfo/"
# The icon in every size it was drawn in, under the name the desktop file asks for.
for size in 16 22 24 32 48 64 128 256 512; do
    mkdir -p "$app/usr/share/icons/hicolor/${size}x$size/apps"
    cp "$root/packaging/icons/$size.png" "$app/usr/share/icons/hicolor/${size}x$size/apps/it.golovchenko.Cogitata.png"
done
cp "$root/LICENSE" "$app/usr/share/licenses/cogitata/LICENSE"
cp "$root/THIRD-PARTY.md" "$app/usr/share/licenses/cogitata/THIRD-PARTY.md"
cp "$root/crates/bundled-fonts/fonts/OFL.txt" "$app/usr/share/licenses/cogitata/NotoSerif-OFL.txt"
cp "$root/crates/hyphen/patterns/LICENCES.txt" "$app/usr/share/licenses/cogitata/hyphenation-patterns.txt"
ln -s usr/share/applications/it.golovchenko.Cogitata.desktop "$app/it.golovchenko.Cogitata.desktop"
ln -s usr/share/icons/hicolor/256x256/apps/it.golovchenko.Cogitata.png "$app/it.golovchenko.Cogitata.png"
ln -s it.golovchenko.Cogitata.png "$app/.DirIcon"
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/cogitata" "$@"
RUN
chmod +x "$app/AppRun"

echo "== packing"
tool="$out/tools/appimagetool-x86_64.AppImage"
[ -x "$tool" ] || {
    curl -sSL -o "$tool" \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$tool"
}
ARCH=x86_64 "$tool" --appimage-extract-and-run "$app" "$out/cogitata-$version-x86_64.AppImage"
ls -la "$out/cogitata-$version-x86_64.AppImage"
