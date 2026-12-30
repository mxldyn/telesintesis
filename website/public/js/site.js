// Lo poco que el sitio hace en el navegador: el menú en pantallas chicas,
// agrandar las capturas, el buscador y marcar por dónde va la lectura.

const $ = (sel, from = document) => from.querySelector(sel)
const $$ = (sel, from = document) => [...from.querySelectorAll(sel)]

// —— el menú ——
const menu = $('.menu')
menu?.addEventListener('click', () => {
  const open = $('#nav').classList.toggle('open')
  menu.setAttribute('aria-expanded', String(open))
})

// —— las capturas se agrandan con un clic ——
const lightbox = $('.lightbox')
document.addEventListener('click', (e) => {
  const link = e.target.closest('a.zoom')
  if (!link || !lightbox?.showModal) return
  e.preventDefault()
  const img = $('img', link)
  $('img', lightbox).src = link.href
  $('img', lightbox).alt = img?.alt ?? ''
  $('p', lightbox).textContent = img?.alt ?? ''
  lightbox.showModal()
})
lightbox?.addEventListener('click', () => lightbox.close())

// —— el video del inicio: anda solo mientras se ve, salvo que se lo pare ——
const film = $('.hero-film video')
if (film) {
  const keys = Object.fromEntries($$('[data-film]').map((b) => [b.dataset.film, b]))
  // Quien pidió menos movimiento lo arranca a mano.
  let wanted = !matchMedia('(prefers-reduced-motion: reduce)').matches
  let visible = false
  const label = () => {
    for (const [key, on] of [[keys.play, !film.paused], [keys.sound, !film.muted]]) key.textContent = on ? key.dataset.on : key.dataset.off
    keys.sound.setAttribute('aria-pressed', String(!film.muted))
  }
  const follow = () => (wanted && visible ? film.play().catch(() => {}) : film.pause())
  for (const name of ['play', 'pause', 'volumechange']) film.addEventListener(name, label)
  keys.play.addEventListener('click', () => ((wanted = film.paused), follow()))
  keys.sound.addEventListener('click', () => {
    film.muted = !film.muted
    if (!film.muted) (wanted = true), follow()
  })
  new IntersectionObserver(([e]) => ((visible = e.isIntersecting), follow()), { threshold: 0.2 }).observe(film)
  label()
}

// —— el buscador ——
const search = $('.search')
const input = search && $('input', search)
const results = search && $('ol', search)
let index = null
let chosen = 0

const fold = (s) => s.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '')

async function openSearch() {
  if (!search?.showModal || search.open) return
  search.showModal()
  input.value = ''
  input.focus()
  index ??= await fetch(search.dataset.index).then((r) => r.json()).catch(() => [])
  show('')
}

function show(query) {
  const words = fold(query).split(/\s+/).filter(Boolean)
  const found = !index
    ? []
    : index
        .map((item) => {
          const title = fold(item.title)
          const rest = fold(item.text ?? '')
          if (!words.every((w) => title.includes(w) || rest.includes(w))) return null
          // Primero lo que empieza con lo escrito, después lo que lo tiene en el título.
          const score = words.reduce((n, w) => n + (title.startsWith(w) ? 3 : title.includes(w) ? 2 : 0), 0) + (item.url.includes('#') ? 0 : 1)
          return { item, score }
        })
        .filter(Boolean)
        .sort((a, b) => b.score - a.score)
        .slice(0, 30)
  chosen = 0
  results.innerHTML = ''
  if (!found.length) {
    const li = document.createElement('li')
    li.className = 'empty'
    li.textContent = words.length ? search.dataset.none : search.dataset.empty
    results.append(li)
    return
  }
  for (const [i, { item }] of found.entries()) {
    const li = document.createElement('li')
    if (i === 0) li.className = 'on'
    const a = document.createElement('a')
    a.href = item.url
    const kind = document.createElement('small')
    kind.textContent = item.kind
    const title = document.createElement('span')
    title.textContent = item.title
    a.append(kind, title)
    if (item.text) {
      const where = document.createElement('em')
      where.textContent = item.text
      a.append(where)
    }
    li.append(a)
    results.append(li)
  }
}

function move(by) {
  const items = $$('li:not(.empty)', results)
  if (!items.length) return
  items[chosen]?.classList.remove('on')
  chosen = (chosen + by + items.length) % items.length
  items[chosen].classList.add('on')
  items[chosen].scrollIntoView({ block: 'nearest' })
}

input?.addEventListener('input', () => show(input.value))
input?.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown') (e.preventDefault(), move(1))
  else if (e.key === 'ArrowUp') (e.preventDefault(), move(-1))
  else if (e.key === 'Enter') {
    const link = $('li.on a', results)
    if (link) location.href = link.href
  }
})
search?.addEventListener('click', (e) => {
  if (e.target === search) search.close()
})
$('.search-open')?.addEventListener('click', openSearch)
document.addEventListener('keydown', (e) => {
  const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName ?? '')
  if ((e.key === '/' && !typing) || (e.key === 'k' && (e.metaKey || e.ctrlKey))) {
    e.preventDefault()
    openSearch()
  }
})

// —— por dónde va la lectura, en el índice de la derecha ——
const tocLinks = $$('.toc a')
if (tocLinks.length && 'IntersectionObserver' in window) {
  const byId = new Map(tocLinks.map((a) => [decodeURIComponent(a.hash.slice(1)), a]))
  const seen = new Set()
  const mark = () => {
    const first = $$('article h2[id], article h3[id]').find((h) => seen.has(h.id))
    tocLinks.forEach((a) => a.classList.remove('here'))
    if (first) byId.get(first.id)?.classList.add('here')
  }
  const watch = new IntersectionObserver(
    (entries) => {
      for (const en of entries) en.isIntersecting ? seen.add(en.target.id) : seen.delete(en.target.id)
      mark()
    },
    { rootMargin: '-80px 0px -60% 0px' },
  )
  $$('article h2[id], article h3[id]').forEach((h) => watch.observe(h))
}
