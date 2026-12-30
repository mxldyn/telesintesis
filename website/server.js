// El sitio de telesintesis: qué es, la descarga, la guía, los tutoriales y
// la referencia completa (que sale de `docs/MANUAL.md`).
//
//   npm start            → http://localhost:3000
//   PORT=8080 HOST=0.0.0.0 npm start

import Fastify from 'fastify'
import fastifyStatic from '@fastify/static'
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, SITES } from './src/content.js'
import * as views from './src/views.js'

const root = dirname(fileURLToPath(import.meta.url))
const production = process.env.NODE_ENV === 'production'

/** La imagen de disco publicada (la más nueva de `downloads/`), si hay. */
function latestDownload() {
  const dir = join(root, 'downloads')
  if (!existsSync(dir)) return null
  const files = readdirSync(dir)
    .filter((f) => f.endsWith('.dmg'))
    .map((name) => ({ name, stat: statSync(join(dir, name)) }))
    .sort((a, b) => b.stat.mtimeMs - a.stat.mtimeMs)
  if (!files.length) return null
  const { name, stat } = files[0]
  const version = /(\d+\.\d+\.\d+)/.exec(name)?.[1] ?? '—'
  const sha256 = createHash('sha256').update(readFileSync(join(dir, name))).digest('hex')
  return { name, version, sha256, size: `${(stat.size / 1048576).toFixed(1)} MB`, date: stat.mtime.toISOString().slice(0, 10) }
}

export function build() {
  const app = Fastify({ logger: production })
  let sites = { es: load('es'), en: load('en') }
  let file = latestDownload()
  // Mientras se escribe, cada pedido relee el contenido.
  const fresh = (lang) => {
    if (!production) {
      sites = { es: load('es'), en: load('en') }
      file = latestDownload()
    }
    return sites[lang]
  }

  app.register(fastifyStatic, { root: join(root, 'public'), prefix: '/', maxAge: production ? '1h' : 0 })
  app.register(fastifyStatic, { root: join(root, 'downloads'), prefix: '/files/', decorateReply: false, maxAge: production ? '1h' : 0 })

  const html = (reply, body, status = 200) => reply.code(status).type('text/html; charset=utf-8').send(body)
  const around = (list, i) => ({ prev: list[i - 1], next: list[i + 1] })
  const langOf = (url) => (url === '/es' || url.startsWith('/es/') ? 'es' : 'en')

  /** Las páginas de la guía, agrupadas como dice cada una (`group:`). */
  const docGroups = (docs, fallback) => {
    const groups = []
    for (const d of docs) {
      const name = d.group || fallback
      const at = groups.find((g) => g[0] === name)
      if (at) at[1].push(d)
      else groups.push([name, [d]])
    }
    return groups
  }

  // Las mismas rutas en cada idioma, cada una con sus direcciones.
  for (const lang of ['en', 'es']) {
    const site = SITES[lang]
    const other = lang === 'es' ? 'en' : 'es'
    const there = SITES[other]
    const t = views.text(lang)
    /** La misma página en el otro idioma: la del mismo número. */
    const twin = (kind, page) => sites[other][kind].find((x) => x.n === page.n)?.url ?? there[kind === 'ref' ? 'reference' : kind]
    const missing = (req, reply) => html(reply, views.notFound({ site, path: req.url }), 404)

    app.get(site.home, (req, reply) => {
      const { docs, tutorials } = fresh(lang)
      return html(reply, views.home({ site, alt: there.home, docs, tutorials, download: file }))
    })

    app.get(site.download, (req, reply) => {
      fresh(lang)
      return html(reply, views.download({ site, alt: there.download, file, path: site.download }))
    })

    app.get(site.docs, (req, reply) => {
      const { docs } = fresh(lang)
      return html(reply, views.listing({ site, alt: there.docs, title: t.guideTitle, lead: t.guideLead, path: site.docs, items: docs }))
    })

    app.get(`${site.docs}/:slug`, (req, reply) => {
      const { docs } = fresh(lang)
      const i = docs.findIndex((d) => d.slug === req.params.slug)
      if (i < 0) return missing(req, reply)
      return html(reply, views.article({ site, alt: twin('docs', docs[i]), page: docs[i], groups: docGroups(docs, t.guide), path: docs[i].url, kind: t.guide, ...around(docs, i) }))
    })

    app.get(site.tutorials, (req, reply) => {
      const { tutorials } = fresh(lang)
      return html(reply, views.listing({ site, alt: there.tutorials, title: t.tutorials, lead: t.tutorialsLead, path: site.tutorials, items: tutorials, numbered: true }))
    })

    app.get(`${site.tutorials}/:slug`, (req, reply) => {
      const { tutorials } = fresh(lang)
      const i = tutorials.findIndex((d) => d.slug === req.params.slug)
      if (i < 0) return missing(req, reply)
      return html(reply, views.article({ site, alt: twin('tutorials', tutorials[i]), page: tutorials[i], groups: [[t.tutorials, tutorials]], path: tutorials[i].url, kind: t.tutorialOf(i + 1, tutorials.length), ...around(tutorials, i) }))
    })

    app.get(site.reference, (req, reply) => {
      const { ref } = fresh(lang)
      return html(reply, views.referenceIndex({ site, alt: there.reference, ref, path: site.reference }))
    })

    app.get(`${site.reference}/:slug`, (req, reply) => {
      const { ref } = fresh(lang)
      const i = ref.findIndex((d) => d.slug === req.params.slug)
      if (i < 0) return missing(req, reply)
      return html(reply, views.article({ site, alt: twin('ref', ref[i]), page: ref[i], groups: [[t.reference, ref]], path: ref[i].url, kind: t.reference, ...around(ref, i) }))
    })

    app.get(site.search, (req, reply) => reply.send(fresh(lang).index))

    // Las páginas sueltas (`content/paginas/acerca.md` → `/acerca`).
    app.get(`${site.pages}/:slug`, (req, reply) => {
      const { pages } = fresh(lang)
      const p = pages.find((x) => x.slug === req.params.slug)
      if (!p) return missing(req, reply)
      return html(reply, views.page({ site, alt: twin('pages', p), page: p, path: p.url }))
    })
  }

  app.get('/salud', () => ({ ok: true }))

  // El inglés vivió un rato en `/en`: esas direcciones siguen andando.
  app.get('/en', (req, reply) => reply.redirect('/', 301))
  app.get('/en/*', (req, reply) => reply.redirect(`/${req.params['*']}`, 301))

  app.setNotFoundHandler((req, reply) => html(reply, views.notFound({ site: SITES[langOf(req.url)], path: req.url }), 404))
  return app
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const app = build()
  const port = Number(process.env.PORT ?? 3000)
  const host = process.env.HOST ?? '127.0.0.1'
  app.listen({ port, host }).then(() => console.log(`telesintesis · http://${host === '0.0.0.0' ? 'localhost' : host}:${port}`))
}
