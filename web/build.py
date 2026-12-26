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
    "cipher": " ".join(hashlib.sha256(bytes([i])).hexdigest()[j:j + 8] for i in range(24) for j in range(0, 64, 8)) + " …",
    "icon_win": icon("M3 5.5l7.5-1v7H3zM11.5 4.3L21 3v8.5h-9.5zM3 12.5h7.5v7l-7.500-1zM11.500 12.500H21V21l-9.500-1.300z"),
    "icon_phone": icon("M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zm0 3v13h10V5zm4 14.300h2v1.200h-2z"),
    "icon_server": icon("M5 3h14a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm1.500 3v2h2V6zM5 13h14a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2zm1.500 3v2h2v-2z"),
    "icon_features": icon("M12 2l2.400 7.600L22 12l-7.600 2.400L12 22l-2.400-7.600L2 12l7.600-2.400z"),
    "icon_security": icon("M12 2l8 3v6c0 5.200-3.400 9-8 11-4.600-2-8-5.800-8-11V5zm-1.300 13.600l5.800-5.800-1.500-1.500-4.300 4.300-2-2L7.200 12z"),
    "icon_download": icon("M10.700 3h2.600v8.200l3-3 1.800 1.800L12 16.200 5.900 10l1.800-1.800 3 3zM4 18.400h16V21H4z"),
    "icon_faq": icon("M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm-1.200 14.200v2.200h2.300v-2.200zM12 5.800c-2.200 0-3.800 1.300-3.900 3.500h2.200c.1-1 .7-1.600 1.700-1.600s1.600.6 1.600 1.400c0 .7-.4 1.100-1.200 1.700-1.100.8-1.600 1.500-1.500 3.100v.7h2.100v-.5c0-.9.400-1.200 1.200-1.800.9-.7 1.700-1.500 1.700-3.100 0-2-1.600-3.400-3.900-3.400z"),
    "icon_support": icon("M5 3h14a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-7l-5.500 4.500V17H5a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zm2 4.500v2h10v-2zm0 4v2h6v-2z"),
    "icon_mic": icon("M12 2.500a3.500 3.500 0 0 1 3.500 3.500v5.500a3.500 3.500 0 0 1-7 0V6A3.500 3.500 0 0 1 12 2.500zM5 11.500h2a5 5 0 0 0 10 0h2a7 7 0 0 1-6 6.900V21.500h-2v-3.100a7 7 0 0 1-6-6.900z"),
    "icon_video": icon("M5 5.500h8.500a2.500 2.500 0 0 1 2.500 2.500v8a2.500 2.500 0 0 1-2.500 2.500H5A2.500 2.500 0 0 1 2.500 16V8A2.500 2.500 0 0 1 5 5.500zm12.500 4.800L21.500 7.500v9l-4-2.800z"),
    "icon_end": icon("M12 8.500c-2 0-3.900.3-5.700 1v2.900c0 .4-.2.8-.6 1-1 .5-1.900 1.100-2.700 1.800-.2.200-.4.3-.7.3s-.5-.1-.7-.3L.3 13.900a1 1 0 0 1 0-1.400C3.300 9.600 7.400 7.900 12 7.900s8.700 1.700 11.700 4.600a1 1 0 0 1 0 1.400l-1.300 1.300c-.2.200-.4.3-.7.3s-.5-.1-.7-.3c-.8-.7-1.700-1.300-2.700-1.800-.4-.2-.6-.6-.6-1V9.500c-1.800-.7-3.700-1-5.700-1z"),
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


def news(lang, changes):
    """The front page: what the newest version brought, at most five things."""
    newest = re.split(r"\n(?=## )", changes)[1]
    assert re.match(r"## ([\d.]+)", newest)[1] == note["version"], "the changelog doesn't start with this version"
    added = re.search(r"\n(?:New|ใหม่)\n\n((?:- .+\n?)+)", newest)
    return "".join(f"<li>{inline(line[2:])}</li>" for line in added[1].splitlines()[:5])


def picture(name):
    path = here / "static/img" / name
    return hashlib.sha256((path if path.exists() else root / "assets/logo" / name).read_bytes()).hexdigest()[:10]


frame = (here / "page.html").read_text("utf-8")
home = (here / "home.html").read_text("utf-8")
for side, lang in enumerate(("en", "th")):
    pages = {"": ("[[Ghosting: a private messenger for Windows and Android||Ghosting: แอปแชทส่วนตัวสำหรับ Windows และ Android]]", "[[End-to-end encrypted chats, groups and files. No phone number, no e-mail, no ads.||แชท กลุ่ม และไฟล์ที่เข้ารหัสจากต้นทางถึงปลายทาง ไม่ใช้เบอร์โทร ไม่ใช้อีเมล ไม่มีโฆษณา]]", home)}
    pages["support/"] = ("[[Support||แจ้งปัญหา]] · Ghosting", "[[Report a problem or ask a question. No account and no e-mail address needed.||แจ้งปัญหาหรือถามคำถามได้ ไม่ต้องมีบัญชี ไม่ต้องใส่อีเมล]]", (here / "support.html").read_text("utf-8"))
    changes = (root / ("CHANGELOG.md" if lang == "en" else "docs/changelog.th.md")).read_text("utf-8").replace("\r\n", "\n")
    texts = {n: (root / f"docs/{n}.{lang}.md").read_text("utf-8").replace("\r\n", "\n") for n in ("whitepaper", "privacy", "terms", "verify", "dashboard", "faq", "compare")}
    for name, text in (texts | {"releases": releases(lang, changes)}).items():
        body, listed = markdown(text)
        if name == "faq":
            # A question opens its answer.
            body = re.sub(r"<h3 (id=[^>]+)>(.+?)</h3>\n(.+?)(?=\n<h[23] |$)", r"<details \1><summary>\2</summary>\n<div>\3</div></details>", body, flags=re.S)
        title, first = re.match(r"# (.+)\n\n(.+)", text).groups()
        contents = "".join(f'<li><a href="#{html.escape(n)}">{inline(t)}</a></li>' for n, t in listed)
        toc = f'<nav class="toc" aria-label="[[Contents||สารบัญ]]"><ul>{contents}</ul></nav>'
        pages[name + "/"] = (html.escape(title) + " · Ghosting", html.escape(first), f'<main id="main" class="wrap doc">\n{toc}\n<div>\n{body}\n</div>\n</main>')
    for path, (title, description, main) in pages.items():
        text = frame
        for key, value in ("main", main), ("news", news(lang, changes)), ("title", title), ("description", description), ("path", path):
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
