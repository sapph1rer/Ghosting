# share.py en|th: the banner as a page, with the ghost from the front page
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parents[2]
th = sys.argv[1] == "th"
home = (root / "web/home.html").read_text("utf-8")
ghost = re.search(r'<svg class="ghost".*?</svg>\s*(?=\n)', home, re.S)[0].split("]]\"", 1)[1]
big, bar, small = ("คุยได้เต็มที่", "แม้แต่เราก็อ่านไม่ได้", "แอปแชทส่วนตัว ไม่ใช้เบอร์โทร ไม่ใช้อีเมล") if th else ("Talk freely.", "Even we can't read it.", "A private messenger. No phone number, no e-mail.")
print(f"""<!doctype html><meta charset="utf-8"><style>
@font-face {{ font-family: Mitr; src: url("{(root / 'assets/fonts/mitr_medium.ttf').as_uri()}"); }}
body {{ margin: 0; width: 1200px; height: 630px; overflow: hidden; position: relative; color: #eceeef; font-family: {'Mitr, ' if th else ''}"Segoe UI", sans-serif; background: radial-gradient(700px 500px at 85% 45%, #30343a, #0e0f11); }}
svg {{ position: absolute; right: 50px; top: 118px; width: 430px; }}
.body {{ fill: #d2d4d6; }} .tail {{ fill: #56595d; }} .eyes {{ fill: #101113; }} .says {{ fill: #3a3e44; }} .lines {{ fill: #a4aab1; }} .dots {{ display: none; }}
h1 {{ position: absolute; left: 76px; top: 150px; margin: 0; font-size: {62 if th else 58}px; line-height: 1.35; font-weight: {500 if th else 700}; white-space: nowrap; }}
p {{ position: absolute; left: 78px; margin: 0; font-size: {29 if th else 27}px; color: #a4aab1; }}
</style><p style="top:76px;font-weight:600;color:#d2d4d6;font-family:Segoe UI">Ghosting</p><h1>{big}<br>{bar}</h1><p style="top:372px">{small}</p><p style="top:500px;font-family:Segoe UI">ghostrelay.link</p><svg viewBox="12 48 484 412">{ghost}""")
