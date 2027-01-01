---
title: Cómo colaborar
summary: telesintesis es software libre y está abierto a todos. Dónde está el código, dónde hace más falta ayuda y cómo mandar un pull request que se pueda aceptar.
---

<p class="actions"><a class="cta" href="https://github.com/mxldyn/telesintesis">El repositorio en GitHub</a> <a class="ghost" href="https://github.com/mxldyn/telesintesis/issues">Abrir un issue</a></p>

No hace falta ser experto en Rust ni en audio. Probarlo en tu sistema, avisar de un error con los pasos para repetirlo o contar dónde te trabó mientras hacías música ya ayuda. Si escribís código, empezá por acá.

## Dónde hace más falta ayuda

### Linux y Windows

Hoy telesintesis se desarrolla y se publica sólo para macOS en Apple Silicon. Lo que falta en los demás:

- **Linux**: compila y cada cambio corre los tests ahí, pero nadie lo usó en serio. Hace falta gente que lo toque, cuente qué falla y lo arregle.
- **Windows**: sin probar. El primer paso es compilarlo y contar qué pasa.
- **Los VST**: cargar plugins y mostrar sus ventanas sólo funciona en macOS. Está en `crates/tele-vst`.
- **La prioridad de tiempo real** del hilo de MIDI: sólo está hecha en macOS, en `crates/tele-core/src/thread.rs`.
- **Paquetes** para descargar, como la imagen de disco de macOS.

### Máquinas

Hay tres que ya están en el código pero todavía no en el menú, porque no están terminadas: **teledrumz** (caja de ritmos), **telefemme** (sintetizador FM de cuatro operadores) y **teletaur** (sintetizador de bajos). Podés ayudar a terminar una o proponer otra. El README explica [cómo escribir una máquina](https://github.com/mxldyn/telesintesis#write-a-machine) (en inglés).

### Efectos

La forma más fácil de entrar al código: un efecto es un archivo chico y el anfitrión le dibuja las perillas. También podés publicarlo como plugin tuyo, sin pull request. Mirá [cómo escribir un efecto](https://github.com/mxldyn/telesintesis#write-an-effect) (en inglés).

### Y además

- Soporte para **otros controladores**, además del APC40 mkII.
- **Documentación, tutoriales y traducciones**.

## Antes de escribir código

| Tu cambio | Qué hacer primero |
|---|---|
| arreglar un error, un test, una corrección de la documentación | mandá el pull request |
| un efecto nuevo para los que vienen con el programa | abrí un issue que diga qué agrega |
| una tecla, un gesto, una pantalla o cómo suena algo | abrí un issue y esperá la respuesta |
| una máquina nueva, una dependencia, el formato de archivo, un refactor grande | abrí un issue y acordemos el diseño |

El issue te evita escribir algo que después no se pueda aceptar.

## Mandar un pull request

1. **Hacé un fork** del [repositorio](https://github.com/mxldyn/telesintesis) y creá una rama desde `main`.
2. **Un solo cambio.** Un arreglo y una función nueva son dos pull requests. No corras `cargo fmt` sobre el repositorio: reescribe miles de líneas.
3. **Agregá tests**, y actualizá el manual si alguien que usa el programa notaría el cambio.
4. **Corré las dos comprobaciones** que va a correr GitHub. Tienen que pasar las dos:

```sh
rustup target add wasm32-unknown-unknown   # una sola vez
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

5. **Firmá los commits** con `git commit -s`, que certifica que tenés derecho a mandar ese cambio.
6. **Abrí el pull request** y completá la plantilla: qué cambia, por qué y cómo lo probaste. Abrilo como borrador si querés comentarios temprano.

Los issues, los pull requests y los commits van en inglés.

## Qué miramos

Hay gente que toca en vivo con este programa y guarda su música en sus archivos. Por eso la revisión mira, en este orden:

1. **El tiempo real va primero.** El hilo de audio nunca pide memoria, ni espera, ni toca el disco.
2. **Los proyectos viejos se siguen abriendo** y suenan igual.
3. **Lo que las manos ya saben no se mueve.** Las teclas, los gestos y los valores de fábrica no cambian sin acordarlo antes.
4. **El código es simple** y está donde corresponde.

> **Nota:** esto es un resumen. Antes de mandar código, leé [CONTRIBUTING.md](https://github.com/mxldyn/telesintesis/blob/main/CONTRIBUTING.md) (en inglés), que tiene todas las reglas.

## Licencia

telesintesis tiene licencia GPL, versión 3 o posterior. Tu aporte se publica con la misma licencia y conservás tus derechos de autor.
