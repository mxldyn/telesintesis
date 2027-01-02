// El contenido del sitio: los Markdown de `content/` y, para la referencia
// completa, las secciones del manual del repositorio (`docs/MANUAL.md`).

import MarkdownIt from 'markdown-it'
import { readFileSync, readdirSync, existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')

export function slugify(text) {
  return text
    .toLowerCase()
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
}

const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

/** Un Markdown con lo que el sitio le agrega: anclas en los títulos, las
 * capturas como figuras que se agrandan, y los avisos (`> **Nota:** …`). */
function renderer(lang = 'es') {
  const en = lang === 'en'
  const md = new MarkdownIt({ html: true, linkify: true, typographer: false })
  const used = new Map()
  const toc = []

  md.renderer.rules.heading_open = (tokens, i) => {
    const level = Number(tokens[i].tag.slice(1))
    const title = tokens[i + 1].children.filter((t) => t.type === 'text' || t.type === 'code_inline').map((t) => t.content).join('')
    let id = slugify(title) || 'seccion'
    const seen = used.get(id) ?? 0
    used.set(id, seen + 1)
    if (seen) id = `${id}-${seen + 1}`
    if (level === 2 || level === 3) toc.push({ level, id, title })
    return `<${tokens[i].tag} id="${id}">`
  }
  md.renderer.rules.heading_close = (tokens, i) => {
    const open = tokens[i - 2]
    const level = Number(tokens[i].tag.slice(1))
    const id = toc.length && level >= 2 && level <= 3 ? toc[toc.length - 1].id : null
    return (id && open ? `<a class="anchor" href="#${id}" aria-label="${en ? 'Link to this section' : 'Enlace a esta sección'}">#</a>` : '') + `</${tokens[i].tag}>`
  }

  // Una imagen sola en su párrafo es una captura: figura con su leyenda.
  md.renderer.rules.image = (tokens, i) => {
    const t = tokens[i]
    const src = t.attrGet('src')
    const alt = t.content
    const img = `<img src="${escapeHtml(src)}" alt="${escapeHtml(alt)}" loading="lazy" decoding="async">`
    return `<figure class="shot"><a href="${escapeHtml(src)}" class="zoom" aria-label="${en ? 'Enlarge the screenshot' : 'Agrandar la captura'}">${img}</a>${alt ? `<figcaption>${md.renderInline(alt)}</figcaption>` : ''}</figure>`
  }
  const paragraph = (tokens, i) => {
    const inline = tokens[i + (tokens[i].type === 'paragraph_open' ? 1 : -1)]
    return inline && inline.children && inline.children.length === 1 && inline.children[0].type === 'image'
  }
  md.renderer.rules.paragraph_open = (tokens, i) => (paragraph(tokens, i) ? '' : '<p>')
  md.renderer.rules.paragraph_close = (tokens, i) => (paragraph(tokens, i) ? '' : '</p>')

  // `> **Nota:** …`, `> **Ojo:** …`, `> **Idea:** …` son avisos de color.
  md.renderer.rules.blockquote_open = (tokens, i) => {
    const inline = tokens[i + 2]
    const lead = inline?.children?.[1]?.content?.toLowerCase() ?? ''
    const kind = /^(ojo|warning)/.test(lead) ? 'warn' : /^(idea|truco|tip)/.test(lead) ? 'tip' : /^(nota|note)/.test(lead) ? 'note' : ''
    return kind ? `<blockquote class="callout ${kind}">` : '<blockquote>'
  }

  // Las tablas, dentro de algo que se pueda correr de costado.
  md.renderer.rules.table_open = () => '<div class="table"><table>'
  md.renderer.rules.table_close = () => '</table></div>'

  return { md, toc }
}

export function renderMarkdown(source, lang = 'es') {
  const { md, toc } = renderer(lang)
  const html = md.render(source)
  return { html, toc }
}

/** `--- clave: valor ---` al principio de un archivo. */
function frontMatter(text) {
  const m = /^---\n([\s\S]*?)\n---\n?/.exec(text)
  if (!m) return [{}, text]
  const meta = {}
  for (const line of m[1].split('\n')) {
    const at = line.indexOf(':')
    if (at > 0) meta[line.slice(0, at).trim()] = line.slice(at + 1).trim().replace(/^"(.*)"$/, '$1')
  }
  return [meta, text.slice(m[0].length)]
}

const plain = (html) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ').trim()

/** Los Markdown de una carpeta de `content/`, en orden (`01-…`, `02-…`). */
function collection(dir, base, lang = 'es', transform = (x) => x) {
  const folder = join(root, 'content', dir)
  if (!existsSync(folder)) return []
  return readdirSync(folder)
    .filter((f) => f.endsWith('.md'))
    .sort()
    .map((file) => {
      const [meta, body] = frontMatter(readFileSync(join(folder, file), 'utf8'))
      const slug = file.replace(/^\d+-/, '').replace(/\.md$/, '')
      const { html, toc } = renderMarkdown(transform(body), lang)
      // El número del archivo empareja una página con su traducción.
      const n = /^\d+/.exec(file)?.[0] ?? slug
      return { n, slug, url: `${base}/${slug}`, title: meta.title ?? slug, summary: meta.summary ?? '', group: meta.group ?? '', time: meta.time ?? '', level: meta.level ?? '', cover: meta.cover ?? '', video: meta.video ?? '', html, toc, text: plain(html) }
    })
}

/** Los párrafos que empiezan con un título en negrita pasan a ser
 * subtítulos, para poder ir directo a cada uno. */
function leads(body) {
  let fenced = false
  return body
    .split('\n')
    .map((line, i, lines) => {
      if (line.startsWith('```')) fenced = !fenced
      if (fenced) return line
      const m = /^\*\*([^*|]{3,70}?)[.:]?\*\*(.*)$/.exec(line)
      const starts = i === 0 || lines[i - 1].trim() === ''
      if (!m || !starts) return line
      const rest = m[2].replace(/^[\s.:]+/, '')
      return `### ${m[1].trim()}\n\n${rest}`
    })
    .join('\n')
}

/** Lo que trajo cada versión, para la página de descarga: cada una es un
 * `## …` del archivo y acá baja un nivel, debajo de «Novedades». */
export function changelog(lang) {
  const file = join(root, 'content', lang === 'en' ? 'en/changelog.md' : 'novedades.md')
  return renderMarkdown(readFileSync(file, 'utf8').replace(/^## /gm, '### '), lang).html
}

/** El manual partido en sus secciones (`## …`): la referencia completa.
 * Los párrafos que empiezan con un título en negrita pasan a ser
 * subtítulos, para poder ir directo a cada uno. */
function reference() {
  const file = join(root, '..', 'docs', 'MANUAL.md')
  if (!existsSync(file)) return []
  const text = readFileSync(file, 'utf8')
  const parts = text.split(/^## /m).slice(1)
  const sections = parts.map((part) => slugify(part.slice(0, part.indexOf('\n'))))
  // `[…](#configuración)` apunta a otra sección: acá es otra página.
  const across = (all, text, anchor) => {
    const want = slugify(decodeURIComponent(anchor))
    const to = sections.find((x) => x === want) ?? sections.find((x) => x.startsWith(`${want}-`))
    return to ? `[${text}](/es/referencia/${to})` : all
  }
  return parts
    .map((part, i) => {
      const end = part.indexOf('\n')
      const title = part.slice(0, end).trim()
      let body = part.slice(end + 1)
      body = leads(body)
        .replace(/\[([^\]]+)\]\(#([^)]+)\)/g, across)
        // Los enlaces a otros archivos del repositorio no van a ningún lado acá.
        .replace(/\[([^\]]+)\]\((?!https?:|#|\/)[^)]+\)/g, '$1')
      const { html, toc } = renderMarkdown(body)
      const slug = slugify(title)
      return { n: String(i + 1).padStart(2, '0'), slug, url: `/es/referencia/${slug}`, title, summary: '', html, toc, text: plain(html) }
    })
}

/** Dónde vive cada cosa en cada idioma. */
export const SITES = {
  en: { lang: 'en', home: '/', docs: '/docs', tutorials: '/tutorials', reference: '/reference', download: '/download', about: '/about', contribute: '/contribute', search: '/search.json', shots: '/img/shots/en', video: '/video/en', pages: '', dirs: { docs: 'en/docs', tutorials: 'en/tutorials', pages: 'en/pages', reference: 'en/reference' } },
  es: { lang: 'es', home: '/es', docs: '/es/docs', tutorials: '/es/tutoriales', reference: '/es/referencia', download: '/es/descargar', about: '/es/acerca', contribute: '/es/colaborar', search: '/es/buscar.json', shots: '/img/shots', video: '/video', pages: '/es', dirs: { docs: 'docs', tutorials: 'tutoriales', pages: 'paginas' } },
}

export function load(lang = 'en') {
  const site = SITES[lang]
  const docs = collection(site.dirs.docs, site.docs, lang)
  const tutorials = collection(site.dirs.tutorials, site.tutorials, lang)
  const pages = collection(site.dirs.pages, site.pages, lang)
  // La referencia en español es el manual; la inglesa, su traducción.
  const ref = site.dirs.reference ? collection(site.dirs.reference, site.reference, lang, leads) : reference()
  const kinds = lang === 'en' ? ['Guide', 'Tutorial', 'Reference'] : ['Guía', 'Tutorial', 'Referencia']
  // El índice del buscador: cada página y cada uno de sus títulos.
  const index = []
  for (const [kind, list] of [[kinds[0], docs], [kinds[1], tutorials], [kinds[2], ref]]) {
    for (const p of list) {
      index.push({ kind, title: p.title, url: p.url, text: p.summary })
      for (const h of p.toc) index.push({ kind, title: h.title, url: `${p.url}#${h.id}`, text: p.title })
    }
  }
  return { site, docs, tutorials, pages, ref, index }
}
