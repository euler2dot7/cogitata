#!/usr/bin/env bash
# lint-old.sh: what of the app's code Android 4.3 does not have.
#
# The app is compiled against the newest Android, and runs on 4.3 as well. This compiles its
# sources against Android 4.3's own classes (Java's too), so that a class or method which
# that system lacks is an error here and not a crash there. The few classes that are for
# newer systems - they ask the system's number first, or are never loaded on an old one -
# are left out: Newer, Edges, Handles, Ripples, TreeFolders.
#
# It needs the classes of the last build (android/build.sh), the SDK platform android-18 and
# a JDK that can still compile for Java 8 (JAVAC_OLD; a JDK 17 by default).
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
jar=$sdk/platforms/android-18/android.jar
javac=${JAVAC_OLD:-/usr/lib/jvm/java-17-openjdk/bin/javac}
[ -f "$jar" ] || { echo "lint-old.sh: no $jar (install the SDK platform android-18)" >&2; exit 2; }
[ -x "$javac" ] || { echo "lint-old.sh: no $javac (set JAVAC_OLD to a javac that compiles Java 8)" >&2; exit 2; }
[ -d "$here/build/tmp/classes" ] || { echo "lint-old.sh: build the app first (android/build.sh)" >&2; exit 2; }
out=$here/build/tmp/lint-old
rm -rf "$out"
mkdir -p "$out"
mapfile -t sources < <(ls "$here"/app/java/it/golovchenko/cogitata/*.java |
    grep -v -E '/(Newer|Edges|Handles|Ripples|TreeFolders)\.java$')
# (The compiler is told to stop once it has looked every name up. Going on, it would fall
# over the first lambda: Android 4.3's Java has not the classes that one is made of, and the
# builder makes it another way.)
"$javac" -source 8 -target 8 -proc:none -Xlint:-options -Xmaxerrs 1000 -bootclasspath "$jar" \
    -XDcompilePolicy=attr -XDshould-stop.ifNoError=FLOW \
    -cp "$here/build/tmp/classes" -d "$out" "${sources[@]}" 2>"$out/found.txt" || true
# A compiler that fell over has found nothing, and that is not the same as nothing to find.
if grep -q -e 'An exception has occurred' -e 'CompletionFailure' "$out/found.txt"; then
    sed -n 1,8p "$out/found.txt" >&2
    echo "lint-old.sh: the compiler did not finish; nothing is known" >&2
    exit 2
fi
# (A file that is closed at the end of a `try` is not an error: before Android 4.4 the
# classes did not say that they can be closed so, and the builder writes the closing out.)
found=$(grep 'error:' "$out/found.txt" | grep -v 'try-with-resources not applicable' || true)
if [ -n "$found" ]; then
    echo "$found" | sed "s,^$here/,,"
    echo "== Android 4.3 lacks what is named above"
    exit 1
fi
echo "== nothing that Android 4.3 lacks"
