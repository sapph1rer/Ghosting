"""Lists the licences of every Rust package inside the apps, with their texts. Needed because we hand out programs.
   python deploy/licenses.py out.txt"""
import collections, json, pathlib, re, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
seen = {}
for platform in ("x86_64-pc-windows-msvc", "aarch64-linux-android"):
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", platform], cwd=root, capture_output=True, check=True).stdout)
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [p["id"] for p in meta["packages"] if p["name"] in ("ghosting", "ghosting-ffi") and p["source"] is None]
    used = set()
    while todo:
        i = todo.pop()
        if i in used:
            continue
        used.add(i)
        # Build and test helpers don't end up in the program.
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    seen |= {p["id"]: p for p in meta["packages"] if p["id"] in used and (p["source"] or "vendor" in pathlib.Path(p["manifest_path"]).parts)}

texts = collections.defaultdict(list)
for p in sorted(seen.values(), key=lambda p: (p["name"], p["version"])):
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and re.match(r"(licen[cs]e|copying|notice|copyright)", f.name, re.I)]
    text = "\n\n".join(f.read_text("utf-8", "replace").strip() for f in files)
    texts[text].append(f'{p["name"]} {p["version"]} ({p["license"] or "see below"})')

with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as out:
    out.write("Ghosting is built with the work of others. Thank you.\n\n")
    out.write("Android app: AndroidX and Jetpack Compose, Kotlin, UnifiedPush connector and its bridge to Google push (Apache-2.0); WebRTC by the webrtc-sdk project (BSD-3-Clause, MIT); JNA (Apache-2.0 or LGPL-2.1-or-later)\n")
    out.write("Font: Mitr (SIL Open Font License 1.1). Word list: EFF (CC BY 3.0). Icons: Phosphor (MIT).\n")
    for text, names in texts.items():
        out.write("\n" + "=" * 78 + "\n" + "\n".join(names) + "\n\n" + (text or "The package has no licence file; the licence is the one named above.") + "\n")
    # Inside both apps, with everything it is itself built from.
    out.write("\n" + "=" * 78 + "\nlibwebrtc\n\n" + (root / "tools/webrtc/LICENSE.md").read_text("utf-8", "replace") + "\n")
if "--summary" in sys.argv:
    for l, n in collections.Counter(p["license"] for p in seen.values()).most_common():
        print(n, l)
