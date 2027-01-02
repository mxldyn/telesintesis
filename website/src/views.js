// Las páginas del sitio, como funciones que devuelven HTML. Cada una recibe
// `site` (dónde vive cada cosa en su idioma) y `alt` (la misma página en el
// otro idioma).

import { createHash } from 'node:crypto'
import { readFileSync, statSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { changelog } from './content.js'

const pub = fileURLToPath(new URL('../public', import.meta.url))
const versions = new Map()

/** La dirección de un archivo de `public/` con la versión de su contenido:
 * el navegador los guarda un rato, y sin esto una página nueva se vería con
 * los estilos o el código de antes. */
function asset(path) {
  const { mtimeMs } = statSync(pub + path)
  let known = versions.get(path)
  if (known?.mtimeMs !== mtimeMs) {
    known = { mtimeMs, v: createHash('sha256').update(readFileSync(pub + path)).digest('hex').slice(0, 10) }
    versions.set(path, known)
  }
  return `${path}?v=${known.v}`
}

const esc = (s = '') => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

/** El repositorio público. */
const REPO = 'https://github.com/mxldyn/telesintesis'
/** La última versión publicada, en GitHub. */
export const RELEASES = `${REPO}/releases/latest`

const TEXT = {
  es: {
    other: 'English',
    otherLang: 'en',
    nav: ['Inicio', 'Guía', 'Tutoriales', 'Referencia', 'El proyecto', 'Colaborar'],
    title: 'telesintesis · máquinas musicales en Rust',
    description: 'telesintesis: una suite de máquinas musicales (sampler, secuenciador, mixer y patchera) con alma de hardware.',
    skip: 'Saltar al contenido',
    brand: 'telesintesis, inicio',
    menu: 'menú',
    main: 'Principal',
    searchOpen: 'Buscar en el sitio',
    search: 'buscar',
    download: 'descargar',
    tagline: 'Máquinas musicales con alma de hardware, escritas en Rust.',
    footNav: 'Pie',
    credits: (spleen) => `Software libre, con licencia GPL v3 o posterior. Leyendas chicas en ${spleen} (BSD de 2 cláusulas).`,
    searchLabel: 'Buscar',
    searchPlaceholder: 'buscar: patchera, p-locks, crossfader…',
    searchHint: '<kbd>↑</kbd><kbd>↓</kbd> elegir · <kbd>enter</kbd> ir · <kbd>esc</kbd> cerrar',
    searchEmpty: 'Escribí para buscar.',
    searchNone: 'Nada con eso. Probá con otra palabra.',
    lightbox: 'Captura agrandada',
    inSection: 'En esta sección',
    onPage: 'En esta página',
    keepReading: 'Seguir leyendo',
    videoOf: (title) => `Video: ${title}`,
    videoNote: 'El tutorial entero en video. Abajo está paso a paso, para seguirlo a tu ritmo.',
    prev: '← anterior',
    next: 'siguiente →',
    guide: 'Guía',
    tutorials: 'Tutoriales',
    tutorialOf: (i, n) => `Tutorial ${i} de ${n}`,
    reference: 'Referencia',
    guideTitle: 'La guía',
    guideLead: 'Cada parte de telesintesis explicada de a una, con capturas. Para el detalle de cada tecla está la referencia completa.',
    tutorialsLead: 'Lo básico, paso a paso, con un video y una captura de cada cosa. En orden se va de un proyecto vacío a un tema con patterns.',
    referenceTitle: 'Referencia completa',
    referenceLead: 'Cada tecla, cada botón y cada comportamiento, sin resumir. Es el manual del repositorio, sección por sección: si algo no está en la guía, está acá.',
    notFound: 'No encontrada',
    notFoundTitle: 'Esa página no está',
    notFoundLead: (home) => `Puede que haya cambiado de lugar. Probá con el buscador (<kbd>/</kbd>) o volvé al <a href="${home}">inicio</a>.`,
  },
  en: {
    other: 'Español',
    otherLang: 'es',
    nav: ['Home', 'Guide', 'Tutorials', 'Reference', 'The project', 'Contribute'],
    title: 'telesintesis · music machines in Rust',
    description: 'telesintesis: a suite of music machines (sampler, sequencer, mixer and patch bay) with the soul of hardware.',
    skip: 'Skip to content',
    brand: 'telesintesis, home',
    menu: 'menu',
    main: 'Main',
    searchOpen: 'Search the site',
    search: 'search',
    download: 'download',
    tagline: 'Music machines with the soul of hardware, written in Rust.',
    footNav: 'Footer',
    credits: (spleen) => `Free software, licensed under the GPL v3 or later. Small legends set in ${spleen} (2-clause BSD).`,
    searchLabel: 'Search',
    searchPlaceholder: 'search: patch bay, p-locks, crossfader…',
    searchHint: '<kbd>↑</kbd><kbd>↓</kbd> choose · <kbd>enter</kbd> go · <kbd>esc</kbd> close',
    searchEmpty: 'Type to search.',
    searchNone: 'Nothing for that. Try another word.',
    lightbox: 'Enlarged screenshot',
    inSection: 'In this section',
    onPage: 'On this page',
    keepReading: 'Keep reading',
    videoOf: (title) => `Video: ${title}`,
    videoNote: 'The whole tutorial on video. Below it is step by step, to follow at your own pace.',
    prev: '← previous',
    next: 'next →',
    guide: 'Guide',
    tutorials: 'Tutorials',
    tutorialOf: (i, n) => `Tutorial ${i} of ${n}`,
    reference: 'Reference',
    guideTitle: 'The guide',
    guideLead: 'Every part of telesintesis explained one at a time, with screenshots. For the detail of every key there is the full reference.',
    tutorialsLead: 'The basics, step by step, with a video and a screenshot of each thing. In order they take you from an empty project to a tune with patterns.',
    referenceTitle: 'Full reference',
    referenceLead: 'Every key, every button and every behaviour, unabridged. It is the manual from the repository, section by section: if something is not in the guide, it is here.',
    notFound: 'Not found',
    notFoundTitle: 'That page is not here',
    notFoundLead: (home) => `It may have moved. Try the search (<kbd>/</kbd>) or go back <a href="${home}">home</a>.`,
  },
}

function layout({ site, alt, title, description, path, body, wide = false }) {
  const t = TEXT[site.lang]
  const nav = [site.home, site.docs, site.tutorials, site.reference, site.about, site.contribute]
  const current = (href) => (href === site.home ? path === site.home : path === href || path.startsWith(`${href}/`))
  const links = nav.map((href, i) => `<a href="${href}"${current(href) ? ' aria-current="page"' : ''}>${t.nav[i]}</a>`).join('')
  const full = title ? `${title} · telesintesis` : t.title
  const other = alt ?? (site.lang === 'es' ? '/' : '/es')
  const [es, en] = site.lang === 'es' ? [path, other] : [other, path]
  return `<!doctype html>
<html lang="${site.lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${esc(full)}</title>
<meta name="description" content="${esc(description || t.description)}">
<meta name="theme-color" content="#121314">
<link rel="alternate" hreflang="es" href="${esc(es)}">
<link rel="alternate" hreflang="en" href="${esc(en)}">
<link rel="icon" href="/img/favicon.svg" type="image/svg+xml">
<link rel="stylesheet" href="${asset('/css/site.css')}">
</head>
<body>
<a class="skip" href="#contenido">${t.skip}</a>
<header class="top">
  <a class="brand" href="${site.home}" aria-label="${t.brand}"><span class="lamp"></span>telesintesis</a>
  <button class="menu" aria-expanded="false" aria-controls="nav">${t.menu}</button>
  <nav id="nav" aria-label="${t.main}">${links}</nav>
  <button class="search-open" type="button" aria-label="${t.searchOpen}"><span>${t.search}</span><kbd>/</kbd></button>
  <a class="lang" href="${other}" hreflang="${t.otherLang}" lang="${t.otherLang}">${t.other}</a>
  <a class="cta small" href="${site.download}">${t.download}</a>
</header>
<main id="contenido" class="${wide ? 'wide' : ''}">
${body}
</main>
<footer class="foot">
  <div>
    <strong>telesintesis</strong>
    <p>${t.tagline}</p>
  </div>
  <nav aria-label="${t.footNav}">
    <a href="${site.docs}">${t.nav[1]}</a><a href="${site.tutorials}">${t.nav[2]}</a><a href="${site.reference}">${t.nav[3]}</a><a href="${site.download}">${t.download}</a><a href="${site.about}">${t.nav[4]}</a><a href="${site.contribute}">${t.nav[5]}</a><a href="${REPO}">GitHub</a>
  </nav>
  <p class="credits">${t.credits('<a href="https://github.com/fcambus/spleen">Spleen</a>')}</p>
</footer>
<dialog class="search" aria-label="${t.searchLabel}" data-index="${site.search}" data-empty="${t.searchEmpty}" data-none="${t.searchNone}">
  <input type="search" placeholder="${t.searchPlaceholder}" autocomplete="off" spellcheck="false">
  <ol></ol>
  <p class="hint">${t.searchHint}</p>
</dialog>
<dialog class="lightbox" aria-label="${t.lightbox}"><img alt=""><p></p></dialog>
<script src="${asset('/js/site.js')}" defer></script>
</body>
</html>`
}

const card = (p, extra = '') => `<a class="card" href="${p.url}">
  ${p.cover ? `<img src="${esc(p.cover)}" alt="" loading="lazy">` : ''}
  <div><h3>${esc(p.title)}</h3><p>${esc(p.summary)}</p>${extra}</div>
</a>`

const HOME = {
  es: {
    eyebrow: 'sampler · secuenciador · mixer · patchera',
    h1: 'Un estudio de máquinas<br>que se toca con las manos.',
    lead: 'telesintesis es una suite de máquinas musicales con alma de hardware: teclas grandes, pantallas encendidas, cables que cuelgan. Se maneja con el teclado tan rápido como con el ratón y guarda tus proyectos en texto que podés leer.',
    cta: 'Descargar para macOS',
    ghost: 'Empezar con un tutorial',
    fine: (d) => (d ? `Versión ${esc(d.version)} · ${esc(d.size)} · Apple Silicon` : 'macOS en Apple Silicon · gratis'),
    heroAlt: 'telesintesis en uso: un crossfader entre dos escenas, un break cortado en slices, cables en la patchera y el mixer.',
    sound: ['con sonido', 'sin sonido'],
    play: ['reproducir', 'pausa'],
    what: 'Qué trae',
    features: [
      ['El composer', 'Un lienzo con tus máquinas y, abajo, un mixer de 16 canales con envíos, ecualizador y efectos.', 'composer', 'composer'],
      ['teletrack', 'Sampler y secuenciador de 8 pistas de audio y 8 MIDI: slices, p-locks, scenes y crossfader.', 'teletrack', 'teletrack'],
      ['La patchera', 'La parte de atrás del rack: cables de audio y MIDI que se arrastran de un jack a otro.', 'patchera', 'patchera'],
      ['Patterns y bancos', 'Dieciséis patterns por banco, cadenas, parts y proyectos del Octatrack que entran y salen.', 'patterns', 'patterns'],
      ['Efectos y VST', 'Cadenas de efectos por pista y por canal, plugins propios y tus VST como una máquina más.', 'efectos', 'efectos'],
      ['MIDI y controladores', 'Clock, Ableton Link, MIDI por la red local, máquinas externas y el APC40 mkII como superficie.', 'midi', 'canal'],
    ],
    instrument: 'Pensado como un instrumento',
    instrumentText: 'Cada cosa está donde la esperarías en una máquina de verdad: los trigs son dieciséis teclas, el crossfader mueve escenas enteras y la patchera tiene jacks. No hay menús de menús: lo que se puede hacer se ve.',
    ticks: [
      'Todo se deshace: <kbd>⌘Z</kbd> vale para el mixer, las rutas, el tempo y cada máquina.',
      'Los proyectos son texto (TOML): se pueden leer, comparar y versionar.',
      'Un solo proceso y un solo callback de audio: timing con precisión de sample entre máquinas.',
      'Trae y lleva proyectos del Octatrack.',
    ],
    why: 'Por qué existe telesintesis →',
    patchAlt: 'La patchera, con cables de audio y MIDI entre las máquinas y el mixer.',
    learn: 'Aprender haciendo',
    learnSub: 'Cinco tutoriales cortos, con video y capturas de cada paso.',
    guide: 'La guía',
    guideSub: 'Cada parte del programa, explicada de a una.',
    join: 'Hacelo con nosotros',
    joinSub: 'telesintesis es software libre. Buscamos gente que quiera terminar las versiones de Linux y Windows, agregar máquinas y efectos, o probarlo y contar qué falla.',
    joinCta: 'Cómo colaborar',
    joinRepo: 'Ver el código en GitHub',
  },
  en: {
    eyebrow: 'sampler · sequencer · mixer · patch bay',
    h1: 'A studio of machines<br>you play with your hands.',
    lead: 'telesintesis is a suite of music machines with the soul of hardware: big keys, lit displays, cables that hang. It is as fast from the keyboard as with the mouse, and it saves your projects as text you can read.',
    cta: 'Download for macOS',
    ghost: 'Start with a tutorial',
    fine: (d) => (d ? `Version ${esc(d.version)} · ${esc(d.size)} · Apple Silicon` : 'macOS on Apple Silicon · free'),
    heroAlt: 'telesintesis in use: a crossfader between two scenes, a break cut into slices, cables in the patch bay and the mixer.',
    sound: ['sound on', 'sound off'],
    play: ['play', 'pause'],
    what: 'What is inside',
    features: [
      ['The composer', 'A canvas with your machines and, below, a 16-channel mixer with sends, EQ and effects.', 'composer', 'composer'],
      ['teletrack', 'Sampler and sequencer with 8 audio and 8 MIDI tracks: slices, p-locks, scenes and a crossfader.', 'teletrack', 'teletrack'],
      ['The patch bay', 'The back of the rack: audio and MIDI cables you drag from one jack to another.', 'patch-bay', 'patchera'],
      ['Patterns and banks', 'Sixteen patterns per bank, chains, parts, and Octatrack projects that come in and go out.', 'patterns', 'patterns'],
      ['Effects and VST', 'Effect chains per track and per channel, native plugins, and your VSTs as one more machine.', 'effects', 'efectos'],
      ['MIDI and controllers', 'Clock, Ableton Link, MIDI over the local network, external machines and the APC40 mkII as a control surface.', 'midi', 'canal'],
    ],
    instrument: 'Designed as an instrument',
    instrumentText: 'Everything is where you would expect it on a real machine: the trigs are sixteen keys, the crossfader moves whole scenes and the patch bay has jacks. No menus inside menus: what you can do is in plain sight.',
    ticks: [
      'Everything can be undone: <kbd>⌘Z</kbd> works for the mixer, the routing, the tempo and every machine.',
      'Projects are text (TOML): you can read them, diff them and version them.',
      'One process and one audio callback: sample-accurate timing between machines.',
      'Imports and exports Octatrack projects.',
    ],
    why: 'Why telesintesis exists →',
    patchAlt: 'The patch bay, with audio and MIDI cables between the machines and the mixer.',
    learn: 'Learn by doing',
    learnSub: 'Five short tutorials, with video and a screenshot of every step.',
    guide: 'The guide',
    guideSub: 'Every part of the program, explained one at a time.',
    join: 'Build it with us',
    joinSub: 'telesintesis is free software. We are looking for people to finish the Linux and Windows versions, add machines and effects, or try it and tell us what breaks.',
    joinCta: 'How to contribute',
    joinRepo: 'See the code on GitHub',
  },
}

export function home({ site, alt, docs, tutorials, download }) {
  const h = HOME[site.lang]
  const shot = (name) => `${site.shots}/${name}.png`
  const body = `
<section class="hero">
  <div class="hero-text">
    <p class="eyebrow">${h.eyebrow}</p>
    <h1>${h.h1}</h1>
  </div>
  <div>
    <p class="lead">${h.lead}</p>
    <p class="actions">
      <a class="cta" href="${site.download}">${h.cta}</a>
      <a class="ghost" href="${site.tutorials}">${h.ghost}</a>
    </p>
    <p class="fine">${h.fine(download)}</p>
  </div>
  <figure class="hero-film">
    <video src="${asset(`${site.video}/hero.mp4`)}" poster="${asset(`${site.video}/hero.jpg`)}" width="1456" height="900" muted loop playsinline preload="metadata" aria-label="${h.heroAlt}"></video>
    <div class="film-keys">
      <button type="button" data-film="play" data-on="${h.play[1]}" data-off="${h.play[0]}">${h.play[0]}</button>
      <button type="button" data-film="sound" data-on="${h.sound[1]}" data-off="${h.sound[0]}">${h.sound[0]}</button>
    </div>
  </figure>
</section>

<section class="band">
  <h2>${h.what}</h2>
  <div class="grid features">
    ${h.features.map(([title, text, slug, img]) => `<a class="card" href="${site.docs}/${slug}"><img src="${shot(img)}" alt="" loading="lazy"><div><h3>${title}</h3><p>${text}</p></div></a>`).join('')}
  </div>
</section>

<section class="band split">
  <div>
    <h2>${h.instrument}</h2>
    <p>${h.instrumentText}</p>
    <ul class="ticks">
      ${h.ticks.map((x) => `<li>${x}</li>`).join('')}
    </ul>
    <p><a class="more" href="${site.about}">${h.why}</a></p>
  </div>
  <a class="zoom" href="${shot('patchera')}"><img src="${shot('patchera')}" alt="${h.patchAlt}" loading="lazy"></a>
</section>

<section class="band">
  <h2>${h.learn}</h2>
  <p class="sub">${h.learnSub}</p>
  <div class="grid">
    ${tutorials.map((t, i) => card(t, `<span class="meta">${String(i + 1).padStart(2, '0')}${t.time ? ` · ${esc(t.time)}` : ''}${t.video ? ' · ▶ video' : ''}</span>`)).join('')}
  </div>
</section>

<section class="band">
  <h2>${h.guide}</h2>
  <p class="sub">${h.guideSub}</p>
  <ul class="index">
    ${docs.map((d) => `<li><a href="${d.url}"><strong>${esc(d.title)}</strong><span>${esc(d.summary)}</span></a></li>`).join('')}
  </ul>
</section>

<section class="band">
  <h2>${h.join}</h2>
  <p class="sub">${h.joinSub}</p>
  <p class="actions"><a class="cta" href="${site.contribute}">${h.joinCta}</a> <a class="ghost" href="${REPO}">${h.joinRepo}</a></p>
</section>`
  return layout({ site, alt, path: site.home, body, wide: true })
}

function sidebar(groups, path, t) {
  return `<aside class="side" aria-label="${t.inSection}">
  ${groups
    .map(
      ([name, list]) => `<div><p>${esc(name)}</p><ul>${list
        .map((p) => `<li><a href="${p.url}"${p.url === path ? ' aria-current="page"' : ''}>${esc(p.title)}</a></li>`)
        .join('')}</ul></div>`,
    )
    .join('')}
</aside>`
}

function toc(page, t) {
  const items = page.toc.filter((h) => h.level === 2 || page.toc.length < 40)
  if (items.length < 2) return '<aside class="toc"></aside>'
  return `<aside class="toc" aria-label="${t.onPage}"><p>${t.onPage}</p><ul>${items
    .map((h) => `<li class="l${h.level}"><a href="#${h.id}">${esc(h.title)}</a></li>`)
    .join('')}</ul></aside>`
}

/** El video de una página (`video:` en sus datos): se carga recién al tocarlo. */
const film = (site, page, t) => `<figure class="film">
      <video src="${asset(`${site.video}/${page.video}.mp4`)}" poster="${asset(`${site.video}/${page.video}.jpg`)}" width="1456" height="972" controls playsinline preload="none" aria-label="${esc(t.videoOf(page.title))}"></video>
      <figcaption>${t.videoNote}</figcaption>
    </figure>`

/** Una página de la guía, de un tutorial o de la referencia. */
export function article({ site, alt, page, groups, path, kind, prev, next }) {
  const t = TEXT[site.lang]
  const pager = `<nav class="pager" aria-label="${t.keepReading}">
    ${prev ? `<a class="prev" href="${prev.url}"><span>${t.prev}</span>${esc(prev.title)}</a>` : '<span></span>'}
    ${next ? `<a class="next" href="${next.url}"><span>${t.next}</span>${esc(next.title)}</a>` : '<span></span>'}
  </nav>`
  const badge = [page.level, page.time].filter(Boolean).map((b) => `<span>${esc(b)}</span>`).join('')
  const body = `<div class="doc">
  ${sidebar(groups, path, t)}
  <article>
    <p class="eyebrow">${esc(kind)}</p>
    <h1>${esc(page.title)}</h1>
    ${page.summary ? `<p class="lead">${esc(page.summary)}</p>` : ''}
    ${badge ? `<p class="badges">${badge}</p>` : ''}
    ${page.video ? film(site, page, t) : ''}
    ${page.html}
    ${pager}
  </article>
  ${toc(page, t)}
</div>`
  return layout({ site, alt, title: page.title, description: page.summary, path, body, wide: true })
}

export function listing({ site, alt, title, lead, path, items, numbered = false }) {
  const body = `<section class="listing">
  <p class="eyebrow">telesintesis</p>
  <h1>${esc(title)}</h1>
  <p class="lead">${esc(lead)}</p>
  <div class="grid">
    ${items.map((p, i) => card(p, numbered ? `<span class="meta">${String(i + 1).padStart(2, '0')}${p.time ? ` · ${esc(p.time)}` : ''}${p.level ? ` · ${esc(p.level)}` : ''}${p.video ? ' · ▶ video' : ''}</span>` : '')).join('')}
  </div>
</section>`
  return layout({ site, alt, title, description: lead, path, body, wide: true })
}

export function referenceIndex({ site, alt, ref, path }) {
  const t = TEXT[site.lang]
  const body = `<section class="listing">
  <p class="eyebrow">telesintesis</p>
  <h1>${t.referenceTitle}</h1>
  <p class="lead">${t.referenceLead}</p>
  <ul class="index">
    ${ref.map((p) => `<li><a href="${p.url}"><strong>${esc(p.title)}</strong><span>${p.toc.filter((h) => h.level === 3).slice(0, 6).map((h) => esc(h.title)).join(' · ')}</span></a></li>`).join('')}
  </ul>
</section>`
  return layout({ site, alt, title: t.referenceTitle, description: t.referenceLead, path, body, wide: true })
}

export function page({ site, alt, page: p, path }) {
  const body = `<article class="prose">
  <p class="eyebrow">telesintesis</p>
  <h1>${esc(p.title)}</h1>
  ${p.summary ? `<p class="lead">${esc(p.summary)}</p>` : ''}
  ${p.html}
</article>`
  return layout({ site, alt, title: p.title, description: p.summary, path, body })
}

const DOWNLOAD = {
  es: (site, file) => `
  <p class="eyebrow">descargar</p>
  <h1>telesintesis para macOS</h1>
  <p class="lead">Una imagen de disco con la aplicación. Por ahora sólo para macOS en Apple Silicon (M1 en adelante).</p>
  ${
    file
      ? `<p class="actions"><a class="cta big" href="${esc(file.url)}">Descargar ${esc(file.name)}</a></p>
  <p class="fine">Versión ${esc(file.version)} · ${esc(file.size)} · ${esc(file.date)} · <a href="#novedades">Qué trae</a></p>
  <p class="fine sum">SHA-256 <code>${esc(file.sha256)}</code></p>`
      : `<p class="actions"><a class="cta big" href="${RELEASES}">Descargar desde GitHub</a></p>`
  }
  <h2 id="instalar">Instalar</h2>
  <ol>
    <li>Abrí el archivo <code>.dmg</code> que bajaste.</li>
    <li>Arrastrá <strong>telesintesis</strong> a la carpeta <strong>Aplicaciones</strong>.</li>
    <li>La primera vez, abrila con clic derecho → <strong>Abrir</strong> (ver abajo).</li>
  </ol>
  <h2 id="primera-vez">La primera vez que se abre</h2>
  <p>La aplicación todavía no está firmada con una cuenta de desarrollador de Apple, así que macOS avisa que no puede verificar quién la hizo. Para abrirla igual:</p>
  <ol>
    <li>En <strong>Aplicaciones</strong>, clic derecho (o <kbd>Control</kbd> + clic) sobre telesintesis y elegí <strong>Abrir</strong>.</li>
    <li>Si el aviso no ofrece abrirla, andá a <strong>Ajustes del Sistema → Privacidad y seguridad</strong> y, abajo, tocá <strong>Abrir igualmente</strong>.</li>
  </ol>
  <p>Hace falta una sola vez. macOS también va a preguntar si puede usar el micrófono: es para las entradas de la interfaz de audio (grabar, o pasar un sinte externo por el mixer).</p>
  <h2 id="requisitos">Qué hace falta</h2>
  <ul>
    <li>Una Mac con Apple Silicon y macOS 12 o posterior.</li>
    <li>Cualquier salida de audio. Una interfaz con varias entradas y salidas se aprovecha entera desde <a href="${site.docs}/patchera">la patchera</a>.</li>
    <li>Opcional: controladores y aparatos MIDI, un APC40 mkII, tus plugins VST2 y VST3.</li>
  </ul>
  <h2 id="otros">Otros sistemas</h2>
  <p>Por ahora sólo se publica el binario de macOS. En Linux se compila desde el código, pero casi no se usó, y en Windows está sin probar. Si querés ayudar a terminarlos, mirá <a href="${site.contribute}">cómo colaborar</a>.</p>
  <h2 id="y-ahora">¿Y ahora?</h2>
  <p>Seguí con <a href="${site.docs}/primeros-pasos">los primeros pasos</a> o andá directo al primer tutorial: <a href="${site.tutorials}/crear-un-teletrack">crear un teletrack</a>.</p>
  <h2 id="novedades">Novedades de cada versión</h2>
  ${changelog('es')}`,
  en: (site, file) => `
  <p class="eyebrow">download</p>
  <h1>telesintesis for macOS</h1>
  <p class="lead">A disk image with the application. For now, only for macOS on Apple Silicon (M1 and later).</p>
  ${
    file
      ? `<p class="actions"><a class="cta big" href="${esc(file.url)}">Download ${esc(file.name)}</a></p>
  <p class="fine">Version ${esc(file.version)} · ${esc(file.size)} · ${esc(file.date)} · <a href="#changelog">What's new</a></p>
  <p class="fine sum">SHA-256 <code>${esc(file.sha256)}</code></p>`
      : `<p class="actions"><a class="cta big" href="${RELEASES}">Download from GitHub</a></p>`
  }
  <h2 id="install">Install</h2>
  <ol>
    <li>Open the <code>.dmg</code> file you downloaded.</li>
    <li>Drag <strong>telesintesis</strong> to the <strong>Applications</strong> folder.</li>
    <li>The first time, open it with right-click → <strong>Open</strong> (see below).</li>
  </ol>
  <h2 id="first-launch">The first launch</h2>
  <p>The application is not yet signed with an Apple developer account, so macOS warns that it cannot verify who made it. To open it anyway:</p>
  <ol>
    <li>In <strong>Applications</strong>, right-click (or <kbd>Control</kbd> + click) telesintesis and choose <strong>Open</strong>.</li>
    <li>If the warning does not offer to open it, go to <strong>System Settings → Privacy &amp; Security</strong> and, at the bottom, click <strong>Open Anyway</strong>.</li>
  </ol>
  <p>You only need to do this once. macOS will also ask whether it may use the microphone: that is for the inputs of your audio interface (recording, or running an external synth through the mixer).</p>
  <h2 id="requirements">What you need</h2>
  <ul>
    <li>A Mac with Apple Silicon and macOS 12 or later.</li>
    <li>Any audio output. An interface with several inputs and outputs can be used in full from <a href="${site.docs}/patch-bay">the patch bay</a>.</li>
    <li>Optional: MIDI controllers and gear, an APC40 mkII, your VST2 and VST3 plugins.</li>
  </ul>
  <h2 id="other-systems">Other systems</h2>
  <p>For now only the macOS binary is published. On Linux it builds from source but has barely been used, and Windows is untested. If you want to help finish them, see <a href="${site.contribute}">how to contribute</a>.</p>
  <h2 id="what-next">What next?</h2>
  <p>Continue with <a href="${site.docs}/getting-started">getting started</a> or go straight to the first tutorial: <a href="${site.tutorials}/create-a-teletrack">create a teletrack</a>.</p>
  <h2 id="changelog">What's new in each version</h2>
  ${changelog('en')}`,
}

export function download({ site, alt, file, path }) {
  const en = site.lang === 'en'
  const body = `<article class="prose download">${DOWNLOAD[site.lang](site, file)}
</article>`
  return layout({ site, alt, title: en ? 'Download' : 'Descargar', description: en ? 'Download telesintesis for macOS (Apple Silicon) as a disk image.' : 'Descargá telesintesis para macOS (Apple Silicon) como imagen de disco.', path, body })
}

export function notFound({ site, path }) {
  const t = TEXT[site.lang]
  const body = `<article class="prose">
  <p class="eyebrow">404</p>
  <h1>${t.notFoundTitle}</h1>
  <p class="lead">${t.notFoundLead(site.home)}</p>
</article>`
  return layout({ site, title: t.notFound, path, body })
}

export const text = (lang) => TEXT[lang]
