"""Fills in the website: page.html is around every page, home.html is the front page, support.html the form for reports, the rest is made from docs/*.md.
   [[English||ไทย]] holds both languages.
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
assert (root / "releases" / note["version"] / "SHA256SUMS.txt.sig").exists() or "--trial" in sys.argv, "this version's checksums aren't signed"
shutil.copytree(root / "releases", out / "releases")
shutil.copy2(root / "releases" / note["version"] / "SHA256SUMS.txt", out / "download")


def inline(s):
    """The little Markdown we use inside a line. Links go to our own pages, the web, or mail; nothing else."""
    parts = re.split(r"(`[^`]+`)", html.escape(s, quote=False))
    for i, p in enumerate(parts):
        if p.startswith("`"):
            parts[i] = f"<kbd>{p[1:-1]}</kbd>"
            continue
        p = re.sub(r"\[([^\]]+)\]\((/[^)\s]*|https://[^)\s]+|mailto:[^)\s]+)\)", lambda m: f'<a href="{m[2]}"' + (' rel="noopener noreferrer"' if m[2].startswith("https") else "") + f">{m[1]}</a>", p)
        p = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", p)
        parts[i] = re.sub(r"\*(.+?)\*", r"<em>\1</em>", p)
    return "".join(parts)


def markdown(text):
    blocks, listed = [], []
    chunks = re.split(r"(```.*?```)", text, flags=re.S)
    for block in (b.strip() for c in chunks for b in ([c] if c.startswith("```") else re.split(r"\n\s*\n", c)) if b.strip()):
        lines = block.split("\n")
        if m := re.match(r"(#{1,3}) (.+)$", block):
            level, title = len(m[1]), m[2]
            name = re.sub(r"[^\w.]+", "-", title.lower()).strip("-.")
            if level == 2:
                listed.append((name, title))
            blocks.append(f'<h{level} id="{html.escape(name)}">{inline(title)}</h{level}>')
        elif block.startswith("```"):
            code = html.escape("\n".join(lines[1:-1]))
            blocks.append(f'<pre tabindex="0">{code}</pre>')
        elif block.startswith("|"):
            head, _, *rows = [[inline(c.strip()) for c in line.strip("|").split("|")] for line in lines]
            assert all(len(r) == len(head) for r in rows), block
            body = "".join("<tr>" + "".join(f"<td>{c}</td>" for c in r) + "</tr>" for r in rows)
            blocks.append('<div class="scroll" tabindex="0"><table><thead><tr>' + "".join(f"<th>{c}</th>" for c in head) + f"</tr></thead><tbody>{body}</tbody></table></div>")
        elif m := re.match(r"(- |\d+\. )", block):
            tag = "ul" if m[1] == "- " else "ol"
            assert all(re.match(r"- |\d+\. ", line) for line in lines), block
            blocks.append(f"<{tag}>" + "".join(f"<li>{inline(line.split(' ', 1)[1])}</li>" for line in lines) + f"</{tag}>")
        elif block.startswith("> "):
            blocks.append(f'<p class="note">{inline(" ".join(line[2:] for line in lines))}</p>')
        else:
            blocks.append(f"<p>{inline(' '.join(lines))}</p>")
    return "\n".join(blocks), listed


def releases(lang, changes):
    """Every version: what changed, its files with their checksums, and what it was built with."""
    say = lambda en, th: th if lang == "th" else en
    parts = re.split(r"\n(?=## )", changes)
    result = [parts[0], (here / f"check.{lang}.md").read_text("utf-8")]
    for part in parts[1:]:
        version = re.match(r"## ([\d.]+)", part)[1]
        folder = root / "releases" / version
        if not folder.exists():
            continue  # written about, but not out yet
        info = json.loads((folder / "build.json").read_text("utf-8"))
        sums = dict(reversed(line.split("  ")) for line in (folder / "SHA256SUMS.txt").read_text("utf-8").splitlines())
        assert all(sums[n] == f["sha256"] for n, f in info["files"].items()), f"{version}: the build details are about other files"
        rows = [f"| [{n}](https://github.com/sapph1rer/Ghosting/releases/download/v{version}/{n}) | {f['size'] / 1e6:.1f} MB | `{f['sha256']}` |" for n, f in info["files"].items()]
        links = " · ".join(f"[{f.name}](/releases/{version}/{f.name})" for f in sorted(folder.iterdir()))
        made = [(say("Source", "ซอร์สโค้ด"), f"[{info['commit'][:12]}]({info['source']})"), (say("Android certificate (SHA-256)", "ใบรับรอง Android (SHA-256)"), f"`{info['android_certificate_sha256']}`"),
                (say("Tools", "เครื่องมือ"), ", ".join(f"{k.replace('_', ' ')} {re.sub('^(rustc|cargo) ', '', v)}" for k, v in info["tools"].items())),
                (say("Main libraries", "ไลบรารีหลัก"), ", ".join(f"{k} {v}" for k, v in info["libraries"].items()))]
        if "note" in info:
            made.append((say("Note", "หมายเหตุ"), info["note"][lang]))
        result += [part.strip(), f"| {say('File', 'ไฟล์')} | {say('Size', 'ขนาด')} | SHA-256 |\n|---|---|---|\n" + "\n".join(rows), say("To check with: ", "ไฟล์สำหรับตรวจ: ") + links,
                   f"| {say('Built from', 'สร้างจาก')} | |\n|---|---|\n" + "\n".join(f"| {k} | {v} |" for k, v in made)]
    return "\n\n".join(result)


def picture(name):
    path = here / "static/img" / name
    return hashlib.sha256((path if path.exists() else root / "assets/logo" / name).read_bytes()).hexdigest()[:10]


frame = (here / "page.html").read_text("utf-8")
home = (here / "home.html").read_text("utf-8")
for side, lang in enumerate(("en", "th")):
    pages = {"": ("[[Ghosting: a private messenger for Windows and Android||Ghosting: แอปแชทส่วนตัวสำหรับ Windows และ Android]]", "[[End-to-end encrypted chats, groups and files. No phone number, no e-mail, no ads.||แชท กลุ่ม และไฟล์ที่เข้ารหัสจากต้นทางถึงปลายทาง ไม่ใช้เบอร์โทร ไม่ใช้อีเมล ไม่มีโฆษณา]]", home)}
    pages["support/"] = ("[[Support||แจ้งปัญหา]] · Ghosting", "[[Report a problem or ask a question. No account and no e-mail address needed.||แจ้งปัญหาหรือถามคำถามได้ ไม่ต้องมีบัญชี ไม่ต้องใส่อีเมล]]", (here / "support.html").read_text("utf-8"))
    changes = (root / ("CHANGELOG.md" if lang == "en" else "docs/changelog.th.md")).read_text("utf-8").replace("\r\n", "\n")
    texts = {n: (root / f"docs/{n}.{lang}.md").read_text("utf-8").replace("\r\n", "\n") for n in ("whitepaper", "privacy", "terms", "verify", "dashboard")}
    for name, text in (texts | {"releases": releases(lang, changes)}).items():
        body, listed = markdown(text)
        title, first = re.match(r"# (.+)\n\n(.+)", text).groups()
        contents = "".join(f'<li><a href="#{html.escape(n)}">{inline(t)}</a></li>' for n, t in listed)
        toc = f'<nav class="toc" aria-label="[[Contents||สารบัญ]]"><ul>{contents}</ul></nav>'
        pages[name + "/"] = (html.escape(title) + " · Ghosting", html.escape(first), f'<main id="main" class="wrap doc">\n{toc}\n<div>\n{body}\n</div>\n</main>')
    for path, (title, description, main) in pages.items():
        text = frame
        for key, value in ("main", main), ("title", title), ("description", description), ("path", path):
            text = text.replace("{{" + key + "}}", value)
        text = re.sub(r"\[\[(.*?)\|\|(.*?)\]\]", lambda m: m[side + 1], text)
        text = re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], text)
        # Browsers keep pictures for a day; a changed one gets a new address.
        text = re.sub(r'src="/img/([^"]+)"', lambda m: f'src="/img/{m[1]}?{picture(m[1])}"', text)
        assert not re.search(r"\[\[|\]\]|\{\{|\|\|", text), f"something in {lang}/{path} wasn't filled in"
        (out / lang / path).mkdir(parents=True, exist_ok=True)
        (out / lang / path / "index.html").write_text(text, "utf-8", newline="\n")

shutil.copytree(here / "static", out, dirs_exist_ok=True)
shutil.copy2(here / "style.css", out)
shutil.copy2(root / "assets/logo/icon.ico", out / "favicon.ico")
shutil.copy2(root / "assets/logo/icon.png", out / "img")
shutil.copy2(root / "LICENSE", out / "license.txt")
shutil.copy2(release / "third-party.txt", out)
(out / "fonts").mkdir()
for name in ("mitr_regular", "mitr_medium"):
    font = TTFont(root / f"assets/fonts/{name}.ttf")
    font.flavor = "woff"
    font.save(out / f"fonts/{name}.woff")
for page in (*out.glob("*/index.html"), *out.glob("*/*/index.html")):
    for path, part in re.findall(r'(?:src|href)="/([^"?#]*)[^"#]*#?([^"]*)"', page.read_text("utf-8")):
        assert (out / path).exists(), f"{path} is missing"
        assert not part or f'id="{part}"' in (out / path / "index.html").read_text("utf-8"), f"{path}#{part} is missing"
print(f"The site is in {out}")
