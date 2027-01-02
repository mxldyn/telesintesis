---
title: Patterns y bancos
summary: La vista PATTERNS de teletrack, donde se tocan, encadenan, copian y nombran los patterns, y se manejan los bancos.
group: teletrack
---

## Cómo se organiza un tema

En teletrack, la música se guarda en tres niveles:

- Un **pattern** es una secuencia: los trigs de las dieciséis pistas, con sus p-locks.
- Un **banco** junta **16 patterns** y **4 parts**. Los bancos se nombran con letras (A, B, C…) y los patterns con letra y número: `A01`, `B07`.
- Una **part** es el sonido: los samples de cada pista, sus perillas, sus efectos y sus scenes. Cada pattern usa una de las cuatro parts de su banco.

Dicho de otra forma: el pattern dice **cuándo** suena cada cosa, y la part dice **con qué**. Varios patterns pueden compartir la misma part.

## La vista PATTERNS

Desde la ventana de teletrack, `Tab` abre la vista PATTERNS, y otro `Tab` vuelve. También sirve el botón `patterns` de la barra de título.

![La vista PATTERNS: una fila por banco y dieciséis patterns en cada una. Los que tienen contenido muestran su nombre, su color y su part.](/img/shots/patterns.png)

Cada casillero es un pattern. Los vacíos se ven apagados; los que tienen algo muestran su nombre y su part (`p1`…`p4`). El pattern actual lleva una raya verde debajo.

| Tecla | Qué hace |
|---|---|
| flechas | mover el cursor |
| `Enter` o doble clic | tocar ese pattern (o encolarlo, si está sonando otro) |
| `{` `}` | pattern anterior / siguiente |
| `f` o un clic | abrir la ficha del pattern |
| `r` | ponerle nombre |
| `1`–`4` | elegir su part |
| `⌘C` `⌘V` | copiar / pegar |
| `Shift` + `Supr` | vaciarlo |

## Tocar y encolar

Con el transporte detenido, `Enter` elige el pattern que va a sonar. **Con la música andando, el cambio se encola**: el pattern nuevo espera su turno y titila mientras tanto.

Cuánto espera lo decide la fila **cambia** de la ficha (o la tecla `c`):

| Regla | Cuándo entra el pattern en cola |
|---|---|
| **fin** | al terminar el pattern actual |
| **compás** | en el próximo compás |
| **negra** | en la próxima negra |
| **ya** | en el acto |
| **jump** | en la próxima negra, y sin volver al paso 1: sigue por donde venía |

Con todas menos `jump`, el pattern que entra arranca desde el paso 1.

> **Idea:** `jump` es ideal para variaciones. Pasás del pattern base a un fill y volvés sin perder el lugar en el compás.

## La ficha del pattern

Un clic en un pattern (o `f`) abre un cajón al costado con todo lo suyo. Los cambios se aplican al hacerlos; `guardar` o `Esc` lo cierran.

![La ficha del pattern A02 abierta a la derecha: nombre, part, largo, velocidad, escala, cuándo cambia, retrig quant, color y cadena.](/img/shots/patterns-ficha.png)

- **nombre**: un campo para escribir.
- **part**: cuál de las cuatro usa.
- **largo**: `auto`, 16, 32, 64 o 128 pasos, y `-` `+` para afinarlo de a uno.
- **velocidad** y **escala**: a qué velocidad corre, y si cada pista lleva su largo propio o todas siguen al pattern.
- **cambia**: la regla de la tabla de arriba.
- **retrig quant**: cuánto espera `RETRIG` para volver a empezar el pattern.
- **color**: una paleta para pintar el casillero y reconocerlo de un vistazo.

La misma ficha se abre desde la ventana principal, haciendo clic en la leyenda `A01` de la barra de título.

## Copiar y pegar

`⌘C` copia el pattern del cursor y `⌘V` lo pega donde estés. Es la forma más rápida de armar variaciones: copiás la base, la pegás al lado y cambiás dos o tres trigs.

La celda se enciende en verde un momento con la palabra `pegado`, para que veas dónde quedó.

Como el sonido vive en la part, **copiar un pattern lleva también su part**:

- **En el mismo banco**, la copia comparte la part con el original. Si cambiás un sample, cambia en los dos.
- **En otro banco**, la part se copia a ese banco, a un lugar que no use ningún otro pattern.
- **En otra teletrack** viajan también los samples, con sus slices, los VST y las perillas de la miniatura: `⌘C` en PATTERNS de una, `⌘V` en PATTERNS de la otra.

> **Ojo:** si las cuatro parts del banco de destino ya están en uso, no se pisa ninguna: el pattern se pega sin su part y un mensaje lo avisa.

### Un banco entero

Hacé clic en la letra del banco (o `Shift` + `B`): su fila queda marcada. `⌘C` lo copia, y `⌘V` lo pega sobre otro banco, en la misma teletrack o en otra. Van los 16 patterns, las 4 parts, los samples y los VST.

Si el banco de destino no está vacío, `⌘V` pide que lo aprietes otra vez antes de reemplazarlo.

## Elegir varios a la vez

`Shift` + clic elige el rango desde el último pattern que tocaste, y `⌘` + clic suma o saca uno. Siempre dentro de un mismo banco.

![Cuatro patterns elegidos con Shift+clic: la ficha se titula «patterns a01-a04» y aparece el botón «encadenar elegidos».](/img/shots/patterns-varios.png)

Con varios elegidos, lo que cambies en la ficha va a todos: la part, el largo, la regla de cambio, el color. El nombre es la excepción: es sólo del pattern del cursor. Un clic solo, las flechas o `Esc` vuelven a dejar uno.

## Cadenas

Una **cadena** es una lista de patterns que se tocan en orden y vuelven a empezar: la forma de dejar andando la estructura de un tema.

| Tecla | Qué hace |
|---|---|
| `Shift` + `Enter` | agrega el pattern del cursor a la cadena |
| `⌫` | quita el último |
| `Shift` + `⌫` | vacía la cadena |
| `x` | prende o apaga la cadena |

El atajo más cómodo: elegí varios patterns y apretá `Shift` + `Enter` (o el botón `ENCADENAR ELEGIDOS`). Arma la cadena con ellos, una vuelta cada uno, la enciende y la arranca desde el primero.

![Una cadena de cuatro patterns: cada casillero lleva su número de orden (#1 a #4) y la ficha muestra la lista, con la llave en ON.](/img/shots/patterns-cadena.png)

Con la llave en `ON`, la lista se toca en bucle. En `OFF` la cadena queda guardada, pero suena un pattern solo. Si elegís a mano un pattern que está en la cadena, la cadena sigue desde él.

## Cambiar de banco

Para ir a otro banco, mové el cursor a su fila y tocá uno de sus patterns. Hay un detalle a tener en cuenta:

> **Nota:** al pasar a un pattern de **otro banco**, las pistas de audio que venían sonando se cortan, porque las parts son de cada banco. Dentro del mismo banco, lo que sonaba termina de sonar.

Por eso conviene armar cada sección de un tema dentro de un mismo banco, y usar los bancos para separar temas o momentos bien distintos.

Desde la miniatura del lienzo también se cambia: `BANK` convierte las dieciséis teclas en los bancos y `PTN`, en los patterns del banco.

## Nombres de banco

Además de su letra, un banco puede llevar un nombre de hasta 8 letras. Hacé doble clic en la letra, a la izquierda de la fila (o `Shift` + `R`), escribilo y confirmá con `Enter`. Vacío, vuelve a ser sólo la letra. En la captura de arriba los bancos A y B se llaman «demo» y «live».

Para **cambiar el orden**, arrastrá un banco de su letra hacia arriba o abajo: toda la fila pasa al lugar donde la soltás. Las letras son del lugar, así que siguen en orden.

## Agregar, eliminar, exportar e importar bancos

Los botones del pie de la vista actúan sobre el banco donde está el cursor:

| Botón | Tecla | Qué hace |
|---|---|---|
| agregar banco | `b` | suma una fila nueva al final |
| importar banco | `Shift` + `I` | trae un banco desde una carpeta con su archivo `.telebank` |
| exportar banco | `Shift` + `E` | guarda el banco en una carpeta propia |
| eliminar banco | `Shift` + `D` | borra sus 16 patterns, sus 4 parts y su nombre |

Eliminar pide apretar `Shift` + `D` dos veces seguidas, y `⌘Z` lo trae de vuelta. Nunca quedan menos de 16 bancos.

![La pantalla de exportar un banco: se elige la carpeta de destino, y la tecla S decide si los samples se copian o quedan donde están.](/img/shots/patterns-exportar.png)

Al exportar e importar, la tecla `S` decide qué pasa con los **samples**: copiarlos junto al banco (con sus slices) o usarlos desde donde están. Un banco importado va al banco del cursor si está vacío y, si no, al primero vacío: **nunca reemplaza nada**.

Es una buena manera de llevar un banco de un proyecto a otro, o de guardar un kit armado para reutilizarlo.

## Para seguir

- El detalle completo está en [Bancos: eliminar, exportar e importar](/es/referencia/bancos-eliminar-exportar-e-importar-teletrack) y en la [referencia de teclas](/es/referencia/teclas).
- Los dos botones de la derecha, para proyectos del Octatrack, tienen [su propia página](/es/docs/octatrack).
- El tutorial [Crear un pattern](/es/tutoriales/crear-un-pattern) lo recorre paso a paso.
