#!/usr/bin/env python3
"""What of other people's work is built into cogitata, and under which licences.

    packaging/third-party.py          writes THIRD-PARTY.md (the Linux program) and
                                      android/THIRD-PARTY.md (the Android app)
    packaging/third-party.py --check  says whether they are what would be written now;
                                      status 1 if one is not

Run it after a library was added, removed or changed for another version. It asks cargo which
crates are built into each program (not those that only build it), reads each crate's licence
and the copyright lines of its licence files, and writes them down with the texts of the
licences. cargo is used offline: the crates have to be on this machine already.
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Of the licences a crate offers, the one cogitata takes: the first of these that is offered.
PREFERRED = ["MIT", "Apache-2.0", "Zlib", "BSD-3-Clause", "BSD-2-Clause", "ISC", "0BSD", "Unlicense"]

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""


def cargo(*args):
    env = dict(os.environ, CARGO_TERM_COLOR="never")
    done = subprocess.run(["cargo", *args], capture_output=True, text=True, cwd=ROOT, env=env)
    if done.returncode != 0:
        sys.exit("third-party.py: cargo " + " ".join(args[:2]) + " failed:\n" + done.stderr)
    return done.stdout


def built_in(manifest, package, target):
    """The crates of others that are part of the program: (name, version), sorted."""
    tree = cargo("tree", "--offline", "--manifest-path", manifest, "-p", package, "--target", target,
                 "-e", "no-dev,no-build,no-proc-macro", "--prefix", "none", "--format", "{p}")
    crates = set()
    for line in tree.splitlines():
        found = re.match(r"^(\S+) v(\S+)(.*)$", line.strip())
        # (Our own crates are named with the folder they are in.)
        if found and "(/" not in found.group(3) and "(proc-macro)" not in found.group(3):
            crates.add((found.group(1), found.group(2)))
    return sorted(crates)


def known(manifest):
    """What cargo knows of every crate of a workspace's lock file."""
    packages = json.loads(cargo("metadata", "--offline", "--format-version", "1", "--manifest-path", manifest))
    return {(p["name"], p["version"]): p for p in packages["packages"]}


def taken(expression):
    """The licences a crate is used under, of those its expression offers."""
    expression = expression.replace("/", " OR ")
    parts = []
    for part in re.split(r"\s+AND\s+", expression):
        offered = [one.strip() for one in re.split(r"\s+OR\s+", part.strip("() "))]
        chosen = next((licence for licence in PREFERRED if licence in offered), offered[0])
        if chosen not in parts:
            parts.append(chosen)
    return parts


def licence_files(folder):
    names = sorted(os.listdir(folder))
    wanted = re.compile(r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICEN[CS]E)", re.I)
    return [os.path.join(folder, name) for name in names if wanted.match(name) and os.path.isfile(os.path.join(folder, name))]


def read(path):
    with open(path, encoding="utf-8", errors="replace") as file:
        return file.read()


def copyrights(package):
    """The copyright lines of a crate's licence files; its authors, if it has none."""
    lines = []
    for path in licence_files(os.path.dirname(package["manifest_path"])):
        for line in read(path).splitlines():
            line = re.sub(r"\s+", " ", line).strip(" */#")
            # ("(c)" begins a clause of the Apache licence too: only before a year is it a notice.)
            is_notice = re.match(r"^(Copyright\b|©|\(c\)\s*\d)", line, re.I)
            # (Not the blanks of a licence's own form, nor the licence's own copyright line.)
            is_form = re.search(r"\[yyyy\]|\{yyyy\}|<year>|\[year\]|YEAR|Free Software Foundation|"
                                r"Apache Software Foundation|^Copyright and related rights|"
                                r"^Copyright notice|^Copyright holders?\b|^copyright license", line, re.I)
            if is_notice and not is_form and line not in lines:
                lines.append(line.rstrip("."))
    if not lines:
        authors = [re.sub(r"\s*<[^>]*>", "", author) for author in package.get("authors") or []]
        lines = ["by " + ", ".join(authors)] if authors else ["by the authors of " + package["name"]]
    return lines[:4]


def own_text(package, licence):
    """The text of a licence as a crate has it in its files."""
    paths = licence_files(os.path.dirname(package["manifest_path"]))
    hint = licence.split("-")[0].upper()
    named = [path for path in paths if hint in os.path.basename(path).upper()]
    plain = [path for path in paths if re.match(r"^(LICEN[CS]E|COPYING)(\.(md|txt))?$", os.path.basename(path), re.I)]
    chosen = named or plain or paths
    return "\n\n".join(read(path).strip() for path in chosen)


def apache_text(packages):
    for package in packages:
        for path in licence_files(os.path.dirname(package["manifest_path"])):
            text = read(path)
            if "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION" in text and "END OF TERMS AND CONDITIONS" in text:
                # (Without the appendix, which says how to put the licence on one's own work.)
                return text[:text.index("END OF TERMS AND CONDITIONS") + len("END OF TERMS AND CONDITIONS")].strip()
    sys.exit("third-party.py: no crate has the text of the Apache licence in its files")


def document(title, about, manifest, package, target, data):
    crates = built_in(manifest, package, target)
    facts = known(manifest)
    out = [f"# {title}", "", about, "",
           "Written by `packaging/third-party.py`; not changed by hand.", "",
           "## Libraries", "",
           f"{len(crates)} Rust crates are part of the program. Where a crate offers several licences, the",
           "one in the third column is the one it is used under here. All of them allow the whole to be",
           "given on under the GNU General Public License, version 3 or later.", "",
           "| Crate | Offered under | Used under | Copyright |", "|---|---|---|---|"]
    by_licence, packages = {}, []
    for name, version in crates:
        fact = facts.get((name, version))
        if fact is None or not fact.get("license"):
            sys.exit(f"third-party.py: no licence is known of {name} {version}")
        packages.append(fact)
        licences = taken(fact["license"])
        for licence in licences:
            by_licence.setdefault(licence, []).append(fact)
        where = fact.get("repository") or f"https://crates.io/crates/{name}"
        holders = "; ".join(copyrights(fact)).replace("|", "/")
        out.append(f"| [{name}]({where}) {version} | {fact['license']} | {' and '.join(licences)} | {holders} |")
    out += ["", "## Data", ""] + data + ["", "## The licences", ""]
    if "MIT" in by_licence:
        out += ["### MIT", "", "For every crate used under it, with the copyright lines of the table above:", "",
                "```", MIT, "```", ""]
    if "Apache-2.0" in by_licence:
        names = ", ".join(fact["name"] for fact in by_licence["Apache-2.0"])
        out += ["### Apache-2.0", "", f"For {names}:", "", "```", apache_text(packages), "```", ""]
        for fact in by_licence["Apache-2.0"]:
            for path in licence_files(os.path.dirname(fact["manifest_path"])):
                if os.path.basename(path).upper().startswith("NOTICE"):
                    out += [f"The notice of {fact['name']}:", "", "```", read(path).strip(), "```", ""]
    for licence in sorted(by_licence):
        if licence in ("MIT", "Apache-2.0"):
            continue
        for fact in by_licence[licence]:
            out += [f"### {licence}, as {fact['name']} has it", "", "```", own_text(fact, licence), "```", ""]
    return "\n".join(out).rstrip() + "\n"


PATTERNS = ("- Hyphenation patterns for English (American and British), German and French, from the hyph-utf8 "
            "package of the TeX project, unchanged. "
            "Their notices and licences are in `crates/hyphen/patterns/LICENCES.txt`")

FILES = {
    "THIRD-PARTY.md": lambda: document(
        "What is built into cogitata for Linux",
        "cogitata itself is free software under the GNU General Public License, version 3 or later (`LICENSE`).\n"
        "This file names what of other people's work is part of the program for Linux, built with both of\n"
        "its front ends, and gives the notices their licences ask for.",
        "Cargo.toml", "cogitata", "x86_64-unknown-linux-gnu",
        [PATTERNS + ".",
         "- The fonts Noto Serif (regular, bold, italic, bold italic), when the program is built with its own "
         "fonts: SIL Open Font License 1.1, `crates/bundled-fonts/fonts/OFL.txt`."]),
    "android/THIRD-PARTY.md": lambda: document(
        "What is built into cogitata for Android",
        "cogitata itself is free software under the GNU General Public License, version 3 or later (`LICENSE`).\n"
        "This file names what of other people's work is part of the Android app, and gives the notices\n"
        "their licences ask for. It is in the app's package too, as `assets/third-party.txt`, beside the\n"
        "licence.",
        "android/core/Cargo.toml", "cogitata-android", "aarch64-linux-android",
        [PATTERNS + "; in the app's package as `assets/hyphenation-patterns.txt`.",
         "- No fonts: the app sets text in the fonts of the device."]),
}


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        sys.exit(__doc__)
    stale = False
    for name, make in FILES.items():
        path, text = os.path.join(ROOT, name), make()
        if check:
            if not os.path.exists(path) or read(path) != text:
                print(f"{name} is not what would be written now: run packaging/third-party.py")
                stale = True
        else:
            with open(path, "w", encoding="utf-8") as file:
                file.write(text)
            print(f"{name}: written")
    sys.exit(1 if stale else 0)


if __name__ == "__main__":
    main()
