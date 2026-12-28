#!/usr/bin/env python3
"""Write the licence texts of everything built into the executable to one file, for a release's archive.

  python3 scripts/third_party_licenses.py OUT.txt

The crates are those cargo links into the executable (Linux and Windows, SDL3 built from source), and the code in
third_party/. A crate that ships no licence file is listed with its licence's name and where its source is."""
import json
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
NAMES = re.compile(r"^(licen[cs]e|copying|notice|copyright|ofl|ufl)|-(licen[cs]e)(\.|$)", re.IGNORECASE)
TEXTS = {"", ".txt", ".md", ".mit", ".apache", ".zlib", ".bsd", ".html"}


def texts(folder: Path):
    """The licence files under `folder`, by path."""
    for path in sorted(folder.rglob("*")):
        plain = path.suffix.lower() in TEXTS or path.name.upper().startswith(("LICENSE-", "LICENCE-"))
        # (HIDAPI, inside SDL3, comes under a choice of licences: it is used under its BSD-style one, not the GPL.)
        if path.is_file() and NAMES.search(path.name) and plain and "gpl" not in path.name.lower():
            yield path


def crates():
    features = ["--locked", "--features", "aerugo/sdl-from-source"]
    metadata = ["cargo", "metadata", "--format-version", "1", *features]
    data = json.loads(subprocess.run(metadata, cwd=REPO, check=True, capture_output=True, text=True).stdout)
    built = set()
    for target in ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"):
        # (Build dependencies too: SDL3's source comes as one. `cargo metadata` alone also names crates that are not built.)
        tree = ["cargo", "tree", "-p", "aerugo", "-e", "normal,build", "--prefix", "none", "--format", "{p}", "--target", target]
        for line in subprocess.run([*tree, *features], cwd=REPO, check=True, capture_output=True, text=True).stdout.splitlines():
            name, version = line.split()[:2]
            built.add((name, version.removeprefix("v")))
    found = [p for p in data["packages"] if p["source"] and (p["name"], p["version"]) in built]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def main():
    out = [
        "Aerugo is released under the MIT licence (see LICENSE). It is built with the following software, each under",
        "its own licence. The source of every crate is at https://crates.io/crates/<name>/<version>.",
        "",
    ]
    users = {}  # a licence text -> who comes with it
    bare = []
    for p in crates():
        name = f"{p['name']} {p['version']}"
        out.append(f"  {name}: {p['license'] or 'see its licence file'}")
        found = list(texts(Path(p["manifest_path"]).parent))
        if not found:
            bare.append(f"  {name}: {p['license']}, {', '.join(p['authors']) or 'its authors'}, {p['repository']}")
        for path in found:
            users.setdefault(path.read_text(errors="replace").strip(), []).append(name)
    for folder in sorted((REPO / "third_party").iterdir()):
        out.append(f"  {folder.name}: in third_party/")
        for path in texts(folder):
            users.setdefault(path.read_text(errors="replace").strip(), []).append(folder.name)
    if bare:
        out += ["", "These come without a licence file of their own:", "", *bare]
    for text, names in users.items():
        out += ["", "=" * 100, ", ".join(dict.fromkeys(names)), "=" * 100, "", text]
    Path(sys.argv[1]).write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{len(users)} licence texts; without one of their own: {len(bare)}")


if __name__ == "__main__":
    main()
