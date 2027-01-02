# El sitio de telesintesis

Fastify sirviendo páginas armadas en el servidor: el inicio, la descarga, la guía, los tutoriales y la
referencia completa. Sin base de datos ni paso de compilación.

```sh
cd website
npm install
npm start                  # http://localhost:3000
npm run dev                # lo mismo, reiniciando al cambiar el código
PORT=8080 HOST=0.0.0.0 NODE_ENV=production npm start
```

Fuera de producción el contenido se relee en cada pedido: se edita un Markdown y se recarga la página.

## Dónde está cada cosa

| Carpeta | Qué hay |
|---|---|
| `server.js` | las rutas |
| `src/content.js` | lee los Markdown, arma los índices y parte el manual en secciones |
| `src/views.js` | las páginas (HTML) |
| `public/` | estilos, el JavaScript del navegador, las capturas (`img/shots/`) y los videos (`video/`) |
| `films/` | los guiones de los videos |
| `content/docs/` | la guía: una página por archivo, en orden (`01-…`, `02-…`) |
| `content/tutoriales/` | los tutoriales, igual |
| `content/paginas/` | páginas sueltas (`01-acerca.md` → `/es/acerca`) |
| `content/en/` | todo lo anterior en inglés |
| `downloads/` | la imagen de disco que se arma acá para probarla (no va al repositorio) |
| `tools/` | las capturas y el empaquetado |

La **referencia completa** (`/referencia`) no se escribe acá: es `docs/MANUAL.md`, partido por sus
títulos `##`. Lo que se documenta ahí aparece en el sitio.

## Dos idiomas

El sitio está en inglés, que es el idioma por defecto (`/`, `/docs`, `/tutorials`, `/reference`, `/about`, `/contribute`, `/download`),
y en español (`/es`, `/es/docs`, `/es/tutoriales`, `/es/referencia`, `/es/acerca`, `/es/colaborar`, `/es/descargar`). Lo inglés vive en
`content/en/` (`docs/`, `tutorials/`, `pages/`, `reference/`) y sus capturas en `public/img/shots/en/`.

- Una página y su traducción se emparejan por **el número del archivo** (`04-patchera.md` ↔ `04-patch-bay.md`):
  de ahí sale el enlace «English / Español» de arriba. El nombre después del número es la dirección.
- Los textos de la interfaz del sitio (menú, inicio, descarga) están en `src/views.js`, en los dos idiomas.
- La referencia en español sale sola de `docs/MANUAL.md`. **La inglesa es una traducción a mano** en
  `content/en/reference/`, un archivo por sección: cuando cambia el manual hay que actualizarla.

## Escribir una página

Cada archivo empieza con sus datos y sigue en Markdown:

```md
---
title: La patchera
summary: Una línea que cuenta de qué va (sale en los índices y arriba de la página).
group: El composer
---

## Un título

Texto. Las teclas van como código: `Shift` + `Tab`.

![La leyenda de la captura, que también es su texto alternativo.](/img/shots/patchera.png)

> **Nota:** un aviso. También **Ojo:** (cuidado) e **Idea:** (un consejo).
```

- `group` agrupa las páginas de la guía en la barra de la izquierda.
- En los tutoriales, `time: 5 min` y `level: básico` salen como etiquetas, `cover:` es la imagen de su tarjeta y `video:` su video.
- Los títulos `##` y `###` arman el índice de la derecha y entran al buscador.
- Una imagen sola en su párrafo es una captura: se muestra con su leyenda y se agranda con un clic.

## Capturas

Salen del programa mismo, con `--snapshot`, sobre un proyecto de demostración con samples sintetizados
(no usa audio ni configuración de nadie: corre con un `HOME` propio en `.demo/`).

```sh
cargo build --release -p telecomposer     # en la raíz del repositorio
sh tools/demo.sh                           # arma .demo/ (una vez)
sh tools/shots.sh                          # todas las capturas del sitio
SHOT_LANG=en sh tools/shots.sh             # las mismas, con la interfaz en inglés → img/shots/en/
sh tools/shot.sh patchera --keys "S-tab"   # una sola → public/img/shots/patchera.png
```

`tools/shot.sh NOMBRE [proyecto.teleproj] [opciones]` acepta las opciones de `--snapshot`: `--machine 1`,
`--channel 3`, `--keys "tab S-tab M-d"` (`S-` shift, `M-` ⌘, `C-` control) y
`--mouse "down:x,y move:x,y up:x,y key:enter"`. Las capturas son de 1456×900.

## Videos

También salen del programa, con `--film`: sigue un guion con tiempos y deja los cuadros y el audio que suena. No abre
ventana ni interfaz de audio, así que se puede filmar mientras se usa la máquina para otra cosa. Hace falta `ffmpeg`.

```sh
sh tools/films.sh          # todos, en los dos idiomas → public/video/ y public/video/en/
sh tools/films.sh 02       # sólo el que empieza con 02
SHOT_LANG=en sh tools/films.sh hero
```

Los guiones están en `films/`, uno por video: las leyendas van en los dos idiomas en la misma línea
(`say Texto || Text`). Las órdenes están explicadas en `apps/telecomposer/src/film.rs`. Una página muestra su video con
`video: NOMBRE` en sus datos. El del inicio (`hero`) usa un proyecto propio, que arma `tools/film-project.py`.

## La imagen de disco

```sh
npm run dmg     # compila, arma telesintesis.app y deja downloads/telesintesis-<versión>-macos-arm64.dmg
```

La que se ofrece en el sitio es la del último [release](https://github.com/mxldyn/telesintesis/releases) de GitHub. Para
sacar una versión, se sube el número en `apps/telecomposer/Cargo.toml`, se cuenta lo que trae en `content/novedades.md` y
`content/en/changelog.md` (salen en la página de descarga y, el inglés, en el release; sin la versión ahí, no se publica), se
hace commit y se empuja su etiqueta:

```sh
git tag v0.2.0 && git push origin v0.2.0
```

`release.yml` arma la imagen, crea el release y vuelve a publicar el sitio, que toma de ahí la versión, el tamaño y el
enlace (`release.json`, que escribe el despliegue). GitHub cuenta las descargas de cada archivo:

```sh
gh api repos/mxldyn/telesintesis/releases -q '.[] | .tag_name as $v | .assets[] | "\($v) \(.name): \(.download_count)"'
```

No hay que reemplazar el archivo de un release ya publicado: su cuenta vuelve a cero.

La aplicación no está firmada ni notarizada: la página de descarga explica cómo abrirla la primera vez.
