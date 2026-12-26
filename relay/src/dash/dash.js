// The dashboard. It holds no key of the desk: the owner's app opens the reports and sends them here in sealed envelopes,
// and what is asked here goes back the same way. box.wasm is the apps' own envelope code (relay/box).
const $ = id => document.getElementById(id)
const utf8 = new TextEncoder(), text = new TextDecoder()

// ---------- sealing ----------

let wasm
const loaded = WebAssembly.instantiateStreaming(fetch('/desk/box.wasm'), {
  env: { random: (at, n) => crypto.getRandomValues(new Uint8Array(wasm.memory.buffer, at, n)) },
}).then(m => { wasm = m.instance.exports })

const put = s => {
  const b = utf8.encode(s), at = wasm.room(b.length)
  new Uint8Array(wasm.memory.buffer, at, b.length).set(b)
  return [at, b.length]
}
const got = n => n < 0 ? null : text.decode(new Uint8Array(wasm.memory.buffer, wasm.result(), n))
const seal = (key, to, s) => got(wasm.seal(...put(key), ...put(to), ...put(s)))
const open = (key, me, s) => got(wasm.open(...put(key), ...put(me), ...put(s)))

/** The same six digits as in the app: see `digits` in proto/src/desk.rs. */
async function digits(key) {
  const h = new DataView(await crypto.subtle.digest('SHA-256', utf8.encode('ghosting-dashboard:' + key)))
  return String(h.getUint32(0) % 1_000_000).padStart(6, '0')
}

// ---------- the session ----------

let secret, mine, app, seen = 0, asked = 0, timer, view, pictures = {}, flash = 0, closed = false, sure = 0

const post = (to, body) => fetch('/desk/' + to, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })

/** For a reload. Only this tab has it, and it is forgotten when the tab is closed or the session is over. */
const keep = () => sessionStorage.setItem('desk', JSON.stringify([secret, mine, app, asked]))

/** Until the app lets this browser in. */
async function wait() {
  $('digits').textContent = (await digits(mine)).replace(/(...)/, '$1 ')
  show('wait')
}

$('login').addEventListener('submit', async e => {
  e.preventDefault()
  const button = e.target.querySelector('button')
  button.disabled = true
  $('wrong').textContent = ''
  try {
    await loaded
    const [key, own] = got(wasm.keypair()).split(' ')
    const r = await post('login', { user: $('user').value.trim(), password: $('password').value, key: own })
    if (r.ok) {
      ;[secret, mine, app, seen, asked, view, pictures, flash] = [key, own, null, 0, 0, null, {}, 0]
      keep()
      await wait()
      look()
    } else {
      const wait = +r.headers.get('retry-after')
      $('wrong').textContent = r.status === 401 ? 'ชื่อหรือรหัสผ่านไม่ถูกต้อง'
        : r.status === 429 ? `ลองผิดหลายครั้ง รอ ${wait > 90 ? Math.ceil(wait / 60) + ' นาที' : (wait || 60) + ' วินาที'}แล้วลองใหม่`
        : 'เข้าไม่ได้ในตอนนี้ ลองใหม่อีกครั้ง'
    }
  } catch { $('wrong').textContent = 'ต่อเซิร์ฟเวอร์ไม่ได้' }
  $('password').value = ''
  button.disabled = false
})

function show(what) {
  $('enter').hidden = what === 'desk'
  $('login').hidden = what !== 'login'
  $('wait').hidden = what !== 'wait'
  $('desk').hidden = what !== 'desk'
}

function leave(why = '') {
  clearTimeout(timer)
  ;[secret, app, view, pictures] = [null, null, null, {}]
  sessionStorage.removeItem('desk')
  for (const id of ['cases', 'notes', 'people', 'bulletins']) $(id).replaceChildren()
  for (const f of document.forms) f.reset()
  $('wrong').textContent = why
  show('login')
}

async function look() {
  clearTimeout(timer)
  try {
    const r = await fetch('/desk/state?got=' + seen)
    if (r.status === 401) return leave(app ? 'ออกจากระบบแล้ว' : 'ไม่ได้รับอนุญาตจากแอป หรือรอนานเกินไป')
    if (r.ok) {
      const s = await r.json()
      for (const [n, sealed] of s.said) {
        if (n <= seen) continue
        seen = n
        const w = JSON.parse(open(secret, 'dashboard-browser', sealed) ?? '{}')
        if (w.hello && !app) { app = w.hello.key; keep(); show('desk'); times() }
        if (w.view) { view = w.view; draw() }
        if (w.picture) { addPicture(w.picture) }
      }
      $('link').textContent = app && s.app > 12 ? 'ติดต่อแอปไม่ได้ เปิด Ghosting ในเครื่องที่อนุญาตไว้ ถ้าเพิ่งเปิดแอปใหม่ ให้ออกแล้วเข้าสู่ระบบอีกครั้ง' : ''
    }
  } catch { if (app) $('link').textContent = 'ต่อเซิร์ฟเวอร์ไม่ได้ กำลังลองใหม่' }
  if (secret) timer = setTimeout(look, 1500)
}

async function ask(what) {
  asked++
  keep()
  const r = await post('ask', { n: asked, sealed: seal(app, 'dashboard-app', JSON.stringify({ n: asked, ask: what })) }).catch(() => null)
  if (!r?.ok) toast('ส่งไม่สำเร็จ ลองใหม่อีกครั้ง')
  setTimeout(look, 300)
  return !!r?.ok
}

$('giveup').onclick = $('out').onclick = () => { post('out', {}).catch(() => {}); leave() }

// ---------- what is on the page: texts only ever go in as text ----------

const el = (tag, props = {}, ...inside) => {
  const e = Object.assign(document.createElement(tag), props)
  e.append(...inside)
  return e
}
const when = (ts, o = { dateStyle: 'medium', timeStyle: 'short' }) => new Date(ts * 1000).toLocaleString('th-TH', o)
const KIND = { bug: 'ใช้งานไม่ได้', idea: 'ข้อเสนอแนะ', security: 'ความปลอดภัย', other: 'อื่นๆ' }
const ORDER = { grant: 'ให้สิทธิ์ dev', revoke: 'เพิกถอนสิทธิ์ dev', announce: 'ประกาศ' }
const FLASH = {
  "This isn't a full Ghosting ID": 'ต้องใช้ Ghosting ID แบบเต็ม',
  'They are on the team already': 'คนนี้อยู่ในทีมแล้ว',
  'The team is full': 'ทีมเต็มแล้ว',
  "They can't be removed": 'เพิกถอนคนนี้ไม่ได้',
  'Check the text and the times': 'ตรวจข้อความและเวลาอีกครั้ง',
  'There are too many announcements. Cancel one first.': 'มีประกาศครบ 5 รายการแล้ว ยกเลิกสักรายการก่อน',
  'Answer the ones in the app first': 'ยืนยันรายการที่ค้างในแอปก่อน',
  'No longer available': 'ไม่มีเรื่องนี้แล้ว',
}

function toast(s) {
  $('toast').textContent = s
  clearTimeout(toast.t)
  toast.t = setTimeout(() => { $('toast').textContent = '' }, 5000)
}

function draw() {
  // After a reload what it said last is old news.
  flash ??= view.flash[0]
  if (view.flash[0] !== flash) { flash = view.flash[0]; if (view.flash[1]) toast(FLASH[view.flash[1]] ?? 'ทำรายการไม่สำเร็จ ลองใหม่อีกครั้ง') }
  $('orders').hidden = !view.orders.length
  $('orders').querySelector('ul').replaceChildren(...view.orders.map(o => el('li', {}, el('b', { textContent: ORDER[o.what] }), ' ', el('span', { textContent: o.text }))))

  const cases = view.cases.filter(c => c.closed === closed)
  $('cases').replaceChildren(...cases.map(c => {
    const b = el('button', { onclick: () => pick(c.id) },
      el('span', { className: 'dot', hidden: c.answered || c.closed, title: 'ยังไม่ได้ตอบ' }),
      el('b', { textContent: c.text }),
      el('small', { textContent: [KIND[c.kind] ?? KIND.other, c.web && 'เว็บไซต์', when(c.ts, { dateStyle: 'medium' })].filter(Boolean).join(' · ') }))
    if (view.case?.id === c.id) b.setAttribute('aria-current', 'true')
    return el('li', {}, b)
  }))
  if (!cases.length) $('cases').append(el('li', { className: 'empty', textContent: 'ไม่มีเรื่อง' }))
  drawCase()

  $('people').replaceChildren(...view.team.map(p => el('li', {},
    el('span', {}, el('b', { textContent: p.name }), el('small', { textContent: p.id })),
    p.me ? el('em', { textContent: 'เจ้าของ' }) : el('button', { className: 'bad', textContent: 'เพิกถอน', onclick: () => ask({ revoke: p.id }) }))))
  const now = Date.now() / 1000
  $('bulletins').replaceChildren(...view.news.map(n => el('li', {},
    el('span', {}, el('b', { textContent: n.title }), el('span', { textContent: n.text }),
      el('small', { textContent: `${n.until <= now ? 'จบแล้ว' : n.from > now ? 'ยังไม่เริ่ม' : 'กำลังแสดง'} · ${when(n.from)} – ${when(n.until)}` })),
    el('button', { className: 'bad', textContent: 'ยกเลิก', onclick: () => ask({ cancel: n.id }) }))))
  if (!view.news.length) $('bulletins').append(el('li', { className: 'empty', textContent: 'ไม่มีประกาศ' }))
}

function pick(id) {
  $('text').value = ''
  drop()
  ask({ open: id })
}

function drop() {
  Object.values(pictures).forEach(URL.revokeObjectURL)
  pictures = {}
}

function drawCase() {
  const c = view.case, head = c && view.cases.find(x => x.id === c.id)
  document.body.classList.toggle('reading', !!c)
  $('case').hidden = !c
  $('none').hidden = !!c
  if (!c) return
  $('notes').replaceChildren(...(c.cut ? [el('li', { className: 'empty', textContent: `ข้อความเก่ากว่านี้ ${c.cut} ข้อความ ดูได้ในแอป` })] : []), ...c.notes.map(n => el('li', { className: n.desk ? 'mine' : '' },
    el('b', { textContent: n.desk ? 'คุณ' : 'ผู้แจ้ง' }), ' ', el('small', { textContent: when(n.ts) }),
    ...(n.text ? [el('p', { textContent: n.text })] : []), ...(n.info ? [el('small', { textContent: n.info })] : []),
    ...(n.picture ? [picture(c.id, n.at)] : []))))
  if (!c.loaded) $('notes').append(el('li', { className: 'empty', textContent: 'กำลังเปิด…' }))
  $('answer').hidden = !c.loaded
  $('close').textContent = head?.closed ? 'เปิดเรื่องอีกครั้ง' : 'ปิดเรื่อง'
  if (sure !== c.id) $('delete').textContent = 'ลบ'
}

const picture = (ticket, at) => {
  const url = pictures[ticket + at]
  return url ? el('img', { src: url, alt: 'รูปที่แนบมา' }) : el('small', { textContent: 'กำลังโหลดรูป…' })
}

function addPicture(p) {
  const bytes = Uint8Array.from(atob(p.data), c => c.charCodeAt(0))
  const kind = bytes[0] === 0x89 ? 'image/png' : 'image/jpeg'
  pictures[p.ticket + p.at] = URL.createObjectURL(new Blob([bytes], { type: kind }))
  if (view?.case?.id === p.ticket) drawCase()
}

$('back').onclick = () => { drop(); ask('shut') }
$('answer').onsubmit = async e => {
  e.preventDefault()
  if (await ask({ answer: { ticket: view.case.id, text: $('text').value } })) $('text').value = ''
}
$('close').onclick = () => ask({ close: { ticket: view.case.id, closed: !view.cases.find(c => c.id === view.case.id)?.closed } })
$('delete').onclick = () => {
  const id = view.case.id
  if (sure === id) { sure = 0; ask({ delete: id }) } else { sure = id; $('delete').textContent = 'ลบแน่ไหม' }
}
for (const b of document.querySelectorAll('[data-closed]')) b.onclick = () => {
  closed = b.dataset.closed === '1'
  for (const o of document.querySelectorAll('[data-closed]')) o.setAttribute('aria-pressed', o === b)
  draw()
}
for (const b of document.querySelectorAll('[data-tab]')) b.onclick = () => {
  for (const o of document.querySelectorAll('[data-tab]')) {
    o === b ? o.setAttribute('aria-current', 'true') : o.removeAttribute('aria-current')
    $(o.dataset.tab).hidden = o !== b
  }
}
$('grant').onsubmit = async e => {
  e.preventDefault()
  if (await ask({ grant: $('who').value.trim() })) $('who').value = ''
}

/** Now, until tomorrow. */
function times() {
  const local = d => new Date(d - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16)
  $('from').value = local(new Date())
  $('until').value = local(new Date(Date.now() + 86400000))
}
$('announce').onsubmit = async e => {
  e.preventDefault()
  const at = id => Math.floor(new Date($(id).value) / 1000)
  if (at('until') <= at('from') || at('until') * 1000 <= Date.now()) return toast('เวลาสิ้นสุดต้องอยู่หลังเวลาเริ่มและยังมาไม่ถึง')
  if (await ask({ announce: { title: $('title').value, text: $('body').value, from: at('from'), until: at('until') } })) { e.target.reset(); times() }
}

const kept = JSON.parse(sessionStorage.getItem('desk'))
if (kept) {
  ;[secret, mine, app, asked] = kept
  flash = null
  if (app) { show('desk'); times() } else wait()
  loaded.then(() => { if (app) ask('again'); look() }, () => leave('ต่อเซิร์ฟเวอร์ไม่ได้'))
} else {
  // Without its key, whatever session there was is of no use.
  post('out', {}).catch(() => {})
  show('login')
}
