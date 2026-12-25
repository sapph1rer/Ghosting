"""Fills in the website from page.html, where [[English||ไทย]] holds both languages.
   python web/build.py <folder with the release: update.json, files, third-party.txt> <new folder for the site>"""
import hashlib, html, json, pathlib, re, shutil, sys
from fontTools.ttLib import TTFont

here = pathlib.Path(__file__).resolve().parent
root = here.parent
release, out = map(pathlib.Path, sys.argv[1:3])
out.mkdir(parents=True)  # must be new, so nothing old stays public
note = json.loads(json.loads((release / "update.json").read_text("utf-8"))["note"])


def icon(path):
    return f'<svg viewBox="0 0 24 24" aria-hidden="true"><path d="{path}"/></svg>'


values = {
    "version": note["version"],
    "style": hashlib.sha256((here / "style.css").read_bytes()).hexdigest()[:10],
    "cipher": " ".join(hashlib.sha256(bytes([i])).hexdigest()[j:j + 8] for i in range(5) for j in range(0, 64, 8)) + " …",
    "icon_win": icon("M3 5.5l7.5-1v7H3zM11.5 4.3L21 3v8.5h-9.5zM3 12.5h7.5v7l-7.500-1zM11.500 12.500H21V21l-9.500-1.300z"),
    "icon_android": icon("M7.200 4.200a.6.6 0 0 1 1-.6l1.300 2A8 8 0 0 1 12 5.200a8 8 0 0 1 2.500.4l1.300-2a.6.6 0 0 1 1 .6l-1.200 1.900A7.500 7.500 0 0 1 20 12.500H4a7.500 7.500 0 0 1 4.400-6.400zM8.700 8.800a.9.9 0 1 0 0 1.800.9.9 0 0 0 0-1.800zm6.600 0a.9.9 0 1 0 0 1.800.9.9 0 0 0 0-1.800zM4 13.700h16V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z"),
}
for key, platform in ("win", "windows"), ("apk", "android"):
    f = note["files"][platform]
    data = (release / f["name"]).read_bytes()
    assert hashlib.sha256(data).hexdigest() == f["sha256"], f"{f['name']} isn't the signed file"
    values |= {f"{key}_file": html.escape(f["name"]), f"{key}_size": f"{f['size'] / 1e6:.0f}", f"{key}_sha": f["sha256"]}
    (out / "download").mkdir(exist_ok=True)
    shutil.copy2(release / f["name"], out / "download")
shutil.copy2(release / "update.json", out)
shutil.copy2(release / "SHA256SUMS.txt", out / "download")

page = (here / "page.html").read_text("utf-8")
for side, lang in enumerate(("en", "th")):
    text = re.sub(r"\[\[(.*?)\|\|(.*?)\]\]", lambda m: m[side + 1], page)
    text = re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], text)
    assert not re.search(r"\[\[|\]\]|\{\{|\|\|", text), "something in page.html wasn't filled in"
    (out / lang).mkdir()
    (out / lang / "index.html").write_text(text, "utf-8", newline="\n")

shutil.copytree(here / "static", out, dirs_exist_ok=True)
shutil.copy2(here / "style.css", out)
shutil.copy2(root / "assets/logo/icon.ico", out / "favicon.ico")
shutil.copy2(root / "assets/logo/icon.png", out / "img")
shutil.copy2(root / "deploy/LICENSE.txt", out / "license.txt")
shutil.copy2(release / "third-party.txt", out)
(out / "fonts").mkdir()
for name in ("mitr_regular", "mitr_medium"):
    font = TTFont(root / f"assets/fonts/{name}.ttf")
    font.flavor = "woff"
    font.save(out / f"fonts/{name}.woff")
for page in out.glob("*/index.html"):
    for path in re.findall(r'(?:src|href)="/([^"?]+)', page.read_text("utf-8")):
        assert (out / path).exists(), f"{path} is missing"
print(f"The site is in {out}")
