# faces.py: the profile pictures of the made-up people as one page, 512 dots each, side by side: small ghosts, softly lit
defs = """<filter id="soft" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="16"/></filter>
<filter id="soft2" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="7"/></filter>
<filter id="far" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="34"/></filter>"""
shape = "M66 560C78 450 78 350 98 262C120 158 182 104 257 104C332 104 394 158 416 262C436 350 436 450 448 560Z"


def eye(x, y, r=1.0, flip=1):
    return f"""<g transform="translate({x} {y}) scale({flip * r} {r})"><ellipse rx="21" ry="30" fill="url(#eye)"/>
<ellipse cx="{7 * flip}" cy="-11" rx="7.500" ry="9" fill="#fff"/><ellipse cx="{-6 * flip}" cy="13" rx="4" ry="4.500" fill="#fff" opacity=".45"/></g>"""


def ghost(n, back, light, body, shade, rim, blush, before="", after="", mouth="M240 300q18 17 36 0", eyes=None):
    """One of them: its backdrop, the colours of its body from lit to dark, and what it wears."""
    x = n * 512
    return f"""<svg x="{x}" width="512" height="512" viewBox="22 14 470 470"><defs>{defs}
<radialGradient id="bg{n}" cx=".3" cy=".18" r="1.05"><stop offset="0" stop-color="{light}"/><stop offset="1" stop-color="{back}"/></radialGradient>
<radialGradient id="b{n}" cx=".36" cy=".2" r=".95"><stop offset="0" stop-color="#fff"/><stop offset=".34" stop-color="{body}"/><stop offset="1" stop-color="{shade}"/></radialGradient>
<radialGradient id="eye" cx=".4" cy=".3" r=".9"><stop offset="0" stop-color="#3a3b46"/><stop offset=".6" stop-color="#14141a"/></radialGradient>
<clipPath id="c{n}"><path d="{shape}"/></clipPath></defs>
<rect width="512" height="512" fill="url(#bg{n})"/>
<circle cx="430" cy="110" r="90" fill="{light}" opacity=".55" filter="url(#far)"/><circle cx="60" cy="430" r="110" fill="{rim}" opacity=".3" filter="url(#far)"/>
<path d="{shape}" transform="translate(20 26)" fill="#000" opacity=".42" filter="url(#soft)"/>{before}
<path d="{shape}" fill="url(#b{n})"/>
<g clip-path="url(#c{n})"><path d="{shape}" fill="none" stroke="{rim}" stroke-width="34" opacity=".75" filter="url(#soft)" transform="translate(-9 -4)"/>
<path d="M430 250C420 380 380 500 300 540H470V250Z" fill="{shade}" opacity=".55" filter="url(#soft)"/>
<ellipse cx="198" cy="164" rx="52" ry="26" fill="#fff" opacity=".85" filter="url(#soft2)" transform="rotate(-32 198 164)"/>
<ellipse cx="170" cy="306" rx="30" ry="18" fill="{blush}" opacity=".6" filter="url(#soft2)"/><ellipse cx="346" cy="306" rx="30" ry="18" fill="{blush}" opacity=".6" filter="url(#soft2)"/></g>
{eyes or eye(202, 254) + eye(312, 254)}<path d="{mouth}" fill="none" stroke="#1b1b22" stroke-width="8" stroke-linecap="round"/>{after}</svg>"""


phones = """<defs><linearGradient id="band" x1="0" x2="1"><stop offset="0" stop-color="#5b5f6a"/><stop offset=".45" stop-color="#23252c"/><stop offset="1" stop-color="#0e0f13"/></linearGradient>
<radialGradient id="cup" cx=".35" cy=".25" r=".9"><stop offset="0" stop-color="#70757f"/><stop offset=".5" stop-color="#2a2d35"/><stop offset="1" stop-color="#0d0e12"/></radialGradient></defs>
<path d="M90 262C82 126 160 66 257 66C354 66 432 126 424 262" fill="none" stroke="url(#band)" stroke-width="26" stroke-linecap="round"/><path d="M122 178C142 116 190 84 250 82" fill="none" stroke="#fff" stroke-width="5" opacity=".35" stroke-linecap="round"/>
<rect x="58" y="212" width="60" height="112" rx="29" fill="url(#cup)"/><rect x="396" y="212" width="60" height="112" rx="29" fill="url(#cup)"/><rect x="70" y="228" width="9" height="56" rx="4.500" fill="#fff" opacity=".3"/>"""
glasses = """<g fill="#bfe3ff" fill-opacity=".2" stroke="#17181d" stroke-width="11"><circle cx="204" cy="256" r="49"/><circle cx="312" cy="256" r="49"/></g><path d="M253 250q5-7 10 0M155 250l-38-12M361 250l40-12" stroke="#17181d" stroke-width="11" fill="none" stroke-linecap="round"/>
<path d="M176 232q10-14 26-16M284 232q10-14 26-16" stroke="#fff" stroke-width="7" opacity=".7" fill="none" stroke-linecap="round"/>"""
leaf = """<defs><linearGradient id="lf" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#c6f29a"/><stop offset="1" stop-color="#2f8f5b"/></linearGradient></defs>
<path d="M256 112C252 84 256 62 268 44" stroke="#3b8f57" stroke-width="10" fill="none" stroke-linecap="round"/><path d="M262 70C222 74 188 54 178 18C220 10 256 30 262 70Z" fill="url(#lf)"/><path d="M266 58C270 22 304 0 346 6C344 44 310 68 266 58Z" fill="url(#lf)"/><path d="M196 28Q236 40 258 66M332 16Q296 28 270 54" stroke="#fff" stroke-width="3" opacity=".45" fill="none"/>"""
beanie = """<defs><linearGradient id="hat" x1=".1" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="#ff9d73"/><stop offset=".5" stop-color="#e0573f"/><stop offset="1" stop-color="#8e2a2c"/></linearGradient>
<linearGradient id="cuff" x1="0" x2="1"><stop offset="0" stop-color="#ffb592"/><stop offset=".5" stop-color="#e96a4c"/><stop offset="1" stop-color="#9c3331"/></linearGradient></defs>
<path d="M112 196C114 96 176 56 258 56C342 56 402 98 402 196Z" fill="url(#hat)"/><path d="M176 84C158 108 148 140 146 176M226 62C214 96 208 136 208 176M290 62C302 96 308 136 308 176M344 84C360 108 370 140 372 176" stroke="#7d2226" stroke-width="5" opacity=".35" fill="none"/>
<rect x="92" y="164" width="330" height="54" rx="27" fill="url(#cuff)"/><path d="M116 178H300" stroke="#fff" stroke-width="7" opacity=".35" stroke-linecap="round"/><ellipse cx="258" cy="224" rx="140" ry="9" fill="#000" opacity=".22"/>"""
wink = eye(206, 262) + '<path d="M286 266q24-24 48 0" fill="none" stroke="#1b1b22" stroke-width="9" stroke-linecap="round"/>'

print('<!doctype html><style>body{margin:0;background:#000}svg{display:block}</style><svg width="2048" height="512">'
      + ghost(0, "#8a2f12", "#ffb45c", "#fff1df", "#e39a62", "#ffd9a6", "#ff8f6b", after=phones)
      + ghost(1, "#12305f", "#6fb4ff", "#eaf4ff", "#7da3d8", "#bfe0ff", "#ff9fb8", after=glasses, mouth="M238 326q20 14 40 0")
      + ghost(2, "#0d4a3b", "#7fe0b0", "#effff5", "#83c4a3", "#cbffe2", "#ff9fa8", before=leaf, mouth="M238 298q19 28 38 0", )
      + ghost(3, "#2b1c5e", "#a58bff", "#f3eeff", "#9a86d2", "#d8ccff", "#ff9fc4", after=beanie, eyes=wink, mouth="M238 308q22 18 42-2")
      + "</svg>")
