#!/usr/bin/env bash
# Tests of the app's rules that need no device: plain Java, on this machine.
#
#   android/test-java.sh
#
# The classes named here are free of Android: they are compiled without its classes, so one that
# comes to use them is an error. The tests are in android/app/test and need no library.
set -euo pipefail

free=(Catalogue Folders IconPath Library PathList Shelf State StatusLine Store Stretch Strip ToolsPlace Top Wire Zones)

cd "$(dirname "${BASH_SOURCE[0]}")/.."
[ -f android/test-java.sh ] || { echo "test-java.sh: this has to be android/test-java.sh of the repository" >&2; exit 1; }
for tool in javac java; do
    command -v "$tool" >/dev/null || { echo "test-java.sh: '$tool' is not on PATH" >&2; exit 1; }
done

# What is removed is always written out in full, never made from a variable.
rm -rf ./android/build/tmp/jvm
out=android/build/tmp/jvm
mkdir -p "$out/classes" "$out/files"
# The class path is only what is compiled here: a class that is not named above is not found.
sources=("${free[@]/#/android/app/java/it/golovchenko/cogitata/}")
javac --release 17 -encoding UTF-8 -Xlint:all -Werror -implicit:none -classpath "$out/classes" -d "$out/classes" \
    "${sources[@]/%/.java}" android/app/test/it/golovchenko/cogitata/*.java
java -ea -Dfile.encoding=UTF-8 -Dstdout.encoding=UTF-8 -Djava.io.tmpdir="$PWD/$out/files" \
    -classpath "$out/classes" it.golovchenko.cogitata.Tests
