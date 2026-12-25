---
title: Tu biblioteca
---

Tu **biblioteca** es cada pista que openDJ conoce, con todo lo que sabe de
ella: un solo archivo de base de datos con las etiquetas, la valoración, el
color, los cues, los loops y el beat grid de cada pista, tus playlists, smart
lists y carpetas, y el historial de lo que tocaste. Apunta a tus archivos de
audio donde están, y solo los mueve entre las carpetas de tus etapas cuando
lo activas (mira [Etapas](#etapas-inbox-in-prep-y-play-ready)).

**Todas las pistas** es lo primero del árbol de la izquierda, bajo
**Biblioteca**, la primera fuente de la barra lateral. Junto con Archivos y
los servicios de streaming forma el **navegador**, la mitad inferior de la
pantalla.

## Navegar con el teclado

El navegador tiene tres partes que reciben las teclas por turno: la barra de
fuentes, el árbol de carpetas y la lista de pistas. La que tiene las teclas
muestra la selección brillante; las selecciones de las otras se atenúan. Haz
clic en una, o presiona <kbd>Tab</kbd> (<kbd>Shift</kbd> <kbd>Tab</kbd> para
volver) para pasar de una a otra.

- <kbd>↑</kbd> y <kbd>↓</kbd> recorren las fuentes, las carpetas o las pistas.
- En el árbol, <kbd>→</kbd> abre una carpeta y luego entra en ella; en una
  playlist o un crate pasa a sus pistas. <kbd>←</kbd> cierra una carpeta,
  luego sube a la de arriba, y desde lo más alto pasa a la barra lateral.
- En la lista de pistas, <kbd>←</kbd> vuelve al árbol.
- <kbd>Shift</kbd> <kbd>←</kbd> y <kbd>Shift</kbd> <kbd>→</kbd> cargan la
  pista elegida en el deck 1 o el deck 2.
- <kbd>Esc</kbd> devuelve las teclas a los decks, donde <kbd>←</kbd> y
  <kbd>→</kbd> hacen bend en el deck que iniciaste último.

El árbol y los instrumentos de Jam funcionan igual. En el diseño Prep,
<kbd>Tab</kbd> y <kbd>←</kbd> <kbd>→</kbd> conservan sus funciones de Prep
(frase por frase, y saltos de beats).

La perilla **BROWSE** de un controlador hace lo mismo: gírala para moverte,
presiónala para avanzar a la derecha, y mantén **SHIFT** mientras la
presionas para ir a la izquierda. En la lista de pistas, presionarla vuelve
al árbol, así que un controlador que solo tiene la pulsación igual pasa de
una parte a la otra.

## Fuentes

La barra lateral del extremo izquierdo elige de dónde vienen el árbol y la
lista de pistas:

- **Biblioteca**: todas tus pistas, con sus etapas, crates, sets, playlists
  e historial.
- **Archivos**: cualquier carpeta de tu equipo, tal como está en el disco.
- **Spotify**, **TIDAL**, **Apple Music**, **SoundCloud** y
  **Mixcloud**: tus playlists y pistas guardadas en esos servicios, para
  explorarlas (mira [Servicios de streaming](#servicios-de-streaming)).
- **Jam**: el Groove Box, tus plugins de instrumentos, el Mic y el
  Mixer (tus entradas auxiliares), que se arrastran a un deck para tocarlos
  ahí en lugar de una pista (mira
  [Jam en un deck](decks.md#jam-en-un-deck)).
- **Plex**, **Navidrome** y **Jellyfin**: tu propio servidor de música, que
  se busca desde openDJ y cuyas pistas se descargan a tu biblioteca (mira
  [Tu propio servidor de música](#tu-propio-servidor-de-música)).
- **Bandcamp**, **Beatport** y **OneLibrary**: próximamente.

**Ajustes › Fuentes** muestra todas las fuentes por tipo (servicios de
streaming, tiendas, tus propios servidores, música gratuita, complementos y
las integradas). Cada fila dice si la fuente tiene la sesión iniciada o está
configurada, y su interruptor **In rail** la muestra o la oculta en la barra
lateral, igual que el clic derecho en la barra. Haz clic en una fuente para
abrir sus ajustes: su servidor e inicio de sesión, la carpeta a la que van
sus descargas, o **Cerrar sesión** en un servicio de streaming. La caché de
las pistas reproducidas desde tus propios servidores está arriba en la
página: un solo tamaño para todos (10 GB si no eliges otro); **Administrar**
en **Ajustes › Biblioteca › Almacenamiento** la vacía.

### Servicios de streaming

openDJ muestra lo que guardaste en un servicio de streaming, pero no
reproduce su audio: una pista suena en un deck cuando tu biblioteca tiene la
misma pista, y las demás aparecen en gris. Haz doble clic en una para abrirla
en el sitio del servicio o, cuando hay instalado un complemento que
reproduce las pistas de ese servicio, para descargarla con el complemento y
cargarla en un deck. Arrastrarla a un deck, o **Descargar** al hacerle clic
derecho, hace lo mismo. El deck muestra el título y el artista de la pista
con el avance de la descarga sobre su forma de onda hasta que carga. El
archivo entra a tu biblioteca en el **Inbox** y toma el lugar de la pista de
streaming en todas las listas donde estaba. Las pistas de SoundCloud y los
shows de Mixcloud también tienen un botón **▶** (y **Reproducir en…** al
hacer clic derecho) que los reproduce allá, en tu navegador web. Las pistas
se asocian por ISRC cuando ambos lados lo tienen, y luego por artista y
título. Si una asociación está mal, haz clic derecho en la pista y elige
**Cambiar asociación…**.

Para llevar la cuenta de las canciones que quieres conseguir, haz clic
derecho en una pista en gris (o en varias seleccionadas) y elige **Agregar a
Buscadas**. Haz clic derecho en una playlist y elige **Agregar a Buscadas**
para usarla como lista de compras: las pistas que no tienes van a la lista
Buscadas, y también todo lo que le agregues después, cada vez que openDJ
inicia sesión o la abres. Las pistas que quitas de Buscadas se quedan fuera.
**Dejar de agregar a Buscadas** deja lo que ya está. Con un complemento de
descargas instalado, como el de Soulseek, **Agregar a Descargas** aparece al
lado y busca cada pista en el complemento.

El panel de un complemento de descargas muestra tus **Búsquedas**, luego
**Descargas** (todo lo que está bajando y lo que ya bajó, con cancelar,
reintentar y limpiar), y luego las páginas propias del complemento, como
**Sharing** en el de Soulseek: lo que compartes, y las subidas en curso, en
espera y recientes.

Bajo las playlists, **Sesión iniciada como** muestra tu cuenta; haz clic
ahí para **Cerrar sesión**.

En cada servicio se inicia sesión con tu propia app, así que openDJ no
incluye claves:

- **Spotify**: crea una app en developer.spotify.com con el URI de
  redirección `http://127.0.0.1:8898/callback` y pega su client ID.
- **TIDAL**: crea una app en developer.tidal.com con el mismo URI de
  redirección y los scopes `user.read`, `playlists.read`, `collection.read`
  y `search.read`, y pega su client ID. Si iniciaste sesión antes de que
  llegara la búsqueda, inicia sesión de nuevo. Con un complemento que
  explora TIDAL instalado, la fuente TIDAL inicia sesión a través del
  complemento, así que un solo inicio de sesión muestra tus playlists, busca
  y reproduce.

  En la fuente TIDAL, escribir en el cuadro de búsqueda abre debajo una
  lista de artistas, álbumes y pistas que coinciden. Haz clic en un artista
  para ver sus pistas más populares y sus álbumes (‹ vuelve atrás), en un
  álbum para ver sus pistas, o en una pista para cargarla en un deck;
  presiona ↵ para ver todas las pistas encontradas. **Descargar** en el clic
  derecho de una pista (o de varias seleccionadas) la descarga a tu Inbox
  sin cargarla: su fila muestra el avance en el lugar de la forma de onda, y
  se analiza al entrar. Borra el cuadro para volver a ver la playlist. Las
  pistas de TIDAL muestran el BPM y la tonalidad que les da TIDAL antes de
  descargarse; cuando una pista ya está en la biblioteca, manda el análisis
  de openDJ.
- **Apple Music**: necesita una cuenta de Apple Developer. En
  **Certificates, Identifiers & Profiles › Keys**, crea una clave con
  **MusicKit** y descarga su archivo `.p8`. Ingresa tu Team ID, el Key ID de
  la clave y la ruta del archivo, y luego inicia sesión con tu Apple ID en
  la página que se abre. Verás las canciones y playlists de tu biblioteca.
- **SoundCloud**: registra una app en soundcloud.com/you/apps con el mismo
  URI de redirección y pega su client ID y su secret. Verás tus Likes, tus
  propias pistas y tus playlists.
- **Mixcloud**: solo escribe tu nombre de usuario. Verás tus shows,
  favoritos, historial de escucha y playlists; los shows se reproducen en
  mixcloud.com.

openDJ guarda tus playlists y las pistas de las que abriste, así que después
de reiniciar aparecen de inmediato. Una playlist que abres se revisa de
nuevo en segundo plano y se actualiza si cambió (Spotify, TIDAL, SoundCloud
y Apple Music avisan cuándo cambió una playlist, así que las que no
cambiaron no se vuelven a traer). El botón de actualizar, arriba a la
derecha del panel lateral junto al nombre del servicio, trae de nuevo la
lista de playlists. Cerrar sesión olvida lo que se guardó.

### Tu propio servidor de música

Si tu música vive en un **Plex Media Server**, en **Jellyfin** (o Emby), o
en **Navidrome** (o cualquier otro servidor que hable la API de Subsonic,
como Gonic, Airsonic, Ampache o LMS), openDJ puede buscar en él y traer
pistas a tu biblioteca. Son tus propios archivos, así que, a diferencia de
los servicios de streaming, suenan en los decks.

Elige la fuente en la barra lateral: hasta que esté configurada, su panel
pide el servidor y el inicio de sesión, y **Conectar** los guarda. También
puedes completarlos más tarde en **Ajustes › Fuentes**: haz clic en
**Plex**, **Jellyfin** o **Navidrome** para abrir sus ajustes.

- **Navidrome**: la dirección del servidor (por ejemplo
  `http://192.168.1.20:4533`), tu nombre de usuario y tu contraseña. La
  contraseña solo se envía como un token con sal.
- **Jellyfin** (o Emby): la dirección del servidor (por ejemplo
  `http://192.168.1.20:8096`), tu nombre de usuario y tu contraseña. openDJ
  inicia sesión una vez y después usa el token de acceso del servidor.
- **Plex**: la dirección del servidor (por ejemplo
  `http://192.168.1.20:32400`) y tu token de Plex. Para encontrar el token,
  abre el menú **⋯** de cualquier pista en Plex Web, elige **Get Info › View
  XML** y copia el `X-Plex-Token` al final de la dirección que se abre.

Luego elige la fuente en la barra lateral, escribe en la barra de búsqueda
de arriba y presiona Return. El engranaje de al lado define qué buscar:
**Auto** encuentra álbumes y canciones, **Pista**, **Álbum** y **Artista**
lo acotan (Artista muestra los álbumes de ese artista), y **Playlist**
muestra las playlists de tu servidor cuyo nombre contiene el texto (déjalo
en `*` para verlas todas). Abre un álbum o una playlist para ver sus
canciones.

Cada canción, álbum y playlist ofrece dos formas de traerlo:

- **Reproducir** (doble clic en una canción, o su **▶**) la carga en un deck
  que no está sonando, trayéndola primero a la caché. Un FLAC en tu red
  doméstica tarda uno o dos segundos.
- La **nube** la descarga a la caché, para tocarla más tarde o sin conexión.
  Una nube rellena significa que ya está ahí. Las pistas en caché quedan
  fuera de tu biblioteca, y las más antiguas se van cuando la caché se llena
  (10 GB para todas las fuentes juntas si no eliges otro tamaño en
  **Ajustes › Fuentes**). Su forma de onda, tempo y tonalidad se conservan
  mientras el archivo siga en la caché.
- **+ Biblioteca** (o **+ Álbum**) la trae a tu biblioteca para siempre:
  `Downloaded/Plex`, `Downloaded/Jellyfin` o `Downloaded/Navidrome` en tu
  carpeta de música, una carpeta por artista y álbum con su portada, o la
  **Library folder** definida para la fuente en **Ajustes › Fuentes**. Una
  canción que ya está en la caché se mueve desde ahí en vez de descargarse
  otra vez.

Marca varias filas para **Descargar** todas a la caché o **Agregar a la
biblioteca** juntas. openDJ trae los archivos originales, así que un FLAC
sigue siendo un FLAC.

## Cómo entran las pistas

Las pistas entran a tu biblioteca de tres formas:

- **Tus carpetas de música.** openDJ las recorre cada vez que inicia, y
  cuando presionas las flechas en círculo arriba a la derecha de la barra de
  la Biblioteca. Los archivos nuevos se agregan, y a los que cambiaron se
  les leen las etiquetas de nuevo. Agrega todas las carpetas que quieras en
  **Carpetas de música** en **Ajustes › Biblioteca** con **+** (elige la
  carpeta en Finder o en tu administrador de archivos), y quita una
  seleccionándola y presionando **−**, o inicia openDJ con la variable de
  entorno `OPENDJ_MUSIC` apuntando a una. No hay carpeta predeterminada:
  `~/Music` es donde Ableton, GarageBand y otras apps guardan sus samples,
  así que openDJ solo busca ahí si la agregas. Cuando una carpeta deja de
  recorrerse, sus pistas salen de tu biblioteca, salvo las que valoraste,
  tocaste, pusiste en una etapa o en una lista. Los archivos se quedan donde
  están.
- **Archivos.** La fuente **Archivos** de la barra lateral explora cualquier
  carpeta de tu equipo. Carga o arrastra una pista desde ahí para agregarla.
- **Otra app de DJ.** openDJ puede traer tu biblioteca de VirtualDJ (mira
  más abajo).

Traer una pista solo lee sus etiquetas: título, artista, álbum, género, año,
tonalidad, BPM, valoración, comentario y portada. Es rápido, y todavía no se
reproduce ni se analiza nada.

## Etapas: Inbox, In Prep y Play Ready

Las etapas llevan la música nueva desde donde cae hasta pistas listas para
tocar. Configúralas en **Ajustes › Biblioteca › Etapas**:

- **Inbox**: la carpeta donde llega la música nueva, como Descargas, una
  carpeta de Soulseek, o donde caen tus compras.
- **In Prep**: donde se guardan las pistas que estás preparando.
- **Play Ready**: donde se guardan las pistas preparadas. Sus subcarpetas
  (como `Albums`) se quedan como están.

Cada pista recibe la etapa de la carpeta en la que está. Lo que falta por
hacer está en **Ingreso** en [Salud de la biblioteca](library-health.md):
**Buscadas**, **Inbox** e **In Prep**, cada una con su número de pistas.
Para ver una sola etapa en cualquier lista, usa el chip **Etapa** de la
barra de filtros: ponlo en **Play Ready** para una fecha y se queda así,
incluso después de reiniciar.

Haz clic derecho en las pistas y ve a **Preparar** para avanzarlas: **A
Inbox**, **A Prep** o **A Play Ready**. Las páginas de Ingreso tienen lo
mismo como botones para todas las pistas de la lista, y ahí puedes arrastrar
pistas sobre una etapa.

1. **A Prep** para las pistas del inbox que vale la pena conservar. Las que
   no quieres van a [Cuarentena](library-health.md#quarantine).
2. En In Prep, prepara cada pista: etiquetas, portada, valoración, tempo y
   tonalidad. Muestra la columna **Prep** (clic derecho en un encabezado de
   columna) para ver un punto por las etiquetas, otro por la valoración y
   otro por tempo y tonalidad; las pistas en In Prep se analizan en segundo
   plano, así que el tempo y la tonalidad se completan solos. La lista In
   Prep tiene sus propias columnas, para ver qué le falta a cada pista:
   **Grid** (✓ bloqueado, ✓ editado, ? revisar cuando el análisis no estuvo
   seguro, el número de secciones de tempo, o detectado), **Cues** (cuántos
   hot cues), **Etiquetas** (✓ con un género y al menos una de tus
   etiquetas) y **Portada**. Elige otras columnas en el menú del encabezado
   como en cualquier lista; In Prep guarda su propio conjunto.
3. **A Play Ready** cuando está lista.

**A Prep** y **A Inbox** también devuelven una pista a la etapa anterior, y
**⌘Z** (Ctrl+Z en Windows y Linux), o **Editar › Deshacer** en una Mac,
deshace el último cambio.

Los archivos solo se mueven entre las carpetas cuando **Mover archivos**
está activado. Déjalo desactivado mientras otra app, como VirtualDJ, todavía
los usa: las pistas cambian de etapa en openDJ de inmediato, sus movimientos
esperan, y se hacen cuando lo activas. Los archivos que pasan del inbox a In
Prep se renombran `Artista - Título (Remix)` a partir de sus etiquetas,
salvo que desactives **Renombrar archivos**. Un archivo nunca se mueve
encima de otro.

Busca con `stage:inbox`, `stage:prep` o `stage:playready` (los antiguos
`stage:triage` y `stage:collection` también funcionan), y con `is:prepped`
las pistas con etiquetas, valoración, tempo y tonalidad.

## Cuándo se analizan las pistas

Las pistas en In Prep se analizan en segundo plano. Cualquier otra pista se
analiza la primera vez que se carga en un deck: su forma de onda, tempo y
beat grid, y su tonalidad cuando las etiquetas no la traen. Suena mientras
eso ocurre, y la forma de onda se va completando. El resultado se guarda,
así que la próxima vez la pista carga al instante.

**Detección de tonalidad** en **Ajustes › Biblioteca › Análisis** elige cómo
se encuentran las tonalidades. **Compacta**, la predeterminada, es una red
neuronal pequeña: casi tan precisa como **Neuronal** en un tercio del
tiempo, y más precisa que **Estándar**. Cuando una versión nueva cambia la
predeterminada, las tonalidades que encontró el análisis se buscan de nuevo
en segundo plano, una sola vez; las que vienen de etiquetas, importaciones y
tus propias ediciones se quedan. Si eliges tú otro detector, la tonalidad de
cada pista se busca de nuevo la próxima vez que se carga o se analiza.

**Ajustes › Biblioteca › Almacenamiento** muestra cómo se usa el disco donde
está tu música: tu música, los resultados del análisis, los stems de alta
calidad, las pistas reproducidas desde tus servidores, todo lo demás, y
cuánto queda libre. **Administrar** borra los resultados del análisis, los
stems o las pistas reproducidas, cada uno después de decir lo que cuesta, y
**Mostrar carpeta de caché** abre la carpeta donde se guardan.

**Caché de análisis** en **Ajustes › Biblioteca › Análisis** elige cuánto de
cada análisis se guarda en el disco. **Carga rápida** guarda la forma de
onda detallada. **Ahorrar espacio** guarda una forma de onda más pequeña con
el mismo tempo, grid, tonalidad, volumen y beats, cerca de 85% menos disco,
y reconstruye el detalle en un segundo más o menos cuando carga una pista;
el deck muestra la forma de onda pequeña hasta entonces. **Compactar las
existentes** reduce las pistas analizadas antes; se detiene mientras suena
un deck y sigue donde quedó al ejecutarlo de nuevo. Las versiones anteriores
de openDJ analizan de nuevo las pistas compactas cuando las cargan. Los
stems tienen su propio ajuste de almacenamiento.

Los grids, tonalidades y cues traídos de VirtualDJ se usan tal cual, así que
esas pistas no esperan el análisis.

El beat grid se mantiene en un tempo estable salvo que la pista de verdad
varíe, como pasa con baterías en vivo y grabaciones antiguas; solo entonces
recibe secciones de tempo, y su BPM en la lista muestra un ~ (como en
VirtualDJ). Con **Detección de beats** en **Neuronal** (la predeterminada,
en **Ajustes › Biblioteca › Análisis**), openDJ escucha además cada beat y
cada primer tiempo con Beat This!, así que el compás 1 empieza en un primer
tiempo. Eso toma unos segundos más, después de que aparece la forma de onda:
mientras tanto la pista suena con su primer grid. La primera vez, openDJ
descarga el modelo (unos 11 MB).

Beat This! también define el tempo, a partir de los beats que oye, lo que le
va mucho mejor a la música lenta y suave (ambient, acústica) que el detector
estándar. Los tempos se mantienen dentro del **Rango de BPM** (**Ajustes ›
Biblioteca › Análisis**, de 60 a 180 BPM si no lo cambias): una lectura más
rápida se divide por dos, una más lenta se duplica.

### Modos de grid

El grid de cada pista sigue su tempo de una de tres formas:

- **Auto** (el predeterminado): un tempo estable salvo que la pista de
  verdad varíe por un rato, como se describe arriba.
- **Fijo**: un solo tempo para toda la pista, siempre. Úsalo cuando Auto
  dividió una pista estable en secciones.
- **Flexible**: el grid sigue los beats compás a compás, así que se mantiene
  sobre un baterista en vivo que acelera y frena el tempo.

Elige el modo de una pista en la ventanita **Editar grid** o en el menú del
grid (**Fijo · Auto · Flexible**), o haz clic derecho en pistas de la lista
y elige **Grid**. El grid cambia de inmediato: openDJ conserva los beats que
oyó, así que no necesita escuchar de nuevo, y **Deshacer** trae de vuelta el
grid anterior. Las pistas sin un modo propio usan **Grids** en **Ajustes ›
Biblioteca › Análisis**. Un grid bloqueado conserva su grid sea cual sea el
modo. Busca `grid:fixed` o `grid:flexible` para ver las pistas puestas en un
modo.

Donde cambia el tempo, la forma de onda en movimiento lo rotula: una
pestaña gris con el nuevo BPM, en números enteros. Un rótulo solo aparece
cuando cambia el número entero y al menos 16 compases después del anterior,
así que una pista que varía muestra unos pocos rótulos, no docenas; el
primer tempo también se rotula, para que veas desde dónde partió. Cuando el
cambio cae sobre una marca de frase o a 2 beats de ella, el BPM se suma a la
marca (**DROP · 124**). La vista general marca cada rótulo con una rayita
en su borde superior. Mientras editas el grid, cada cambio de tempo se
rotula, con una décima de BPM. Desactívalos con **BPM labels** en el menú
desplegable del botón de formas de onda.

**Bloquear** (tecla **L** en Prep) deja un grid como está: un grid bloqueado
no se puede editar, y analizar la pista de nuevo no lo toca. Los grids
importados de otra app llegan bloqueados (de Mixxx, solo los que bloqueaste
allá); **Desbloquear** en la ventanita Editar grid libera uno, y empezar a
editarlo también. **Restablecer** descarta tus ediciones o el grid importado
y usa el de openDJ. Para muchas pistas a la vez, haz clic derecho en ellas y
elige **Grid › Usar el grid de openDJ**: openDJ las analiza de nuevo y
reemplaza los grids importados o editados por el suyo, bloqueado para que la
próxima sincronización de la importación no los toque. Un grid detectado que
coincide mal con los beats dice **Revisar de oído** en la ventanita Editar
grid.

Para revisar un grid de oído, activa el clic (tecla **M** en Prep): el deck
hace clic en cada beat del grid, más agudo en el tiempo 1 del compás, y pasa
por el fader y el cue del deck igual que la música. Si los clics se
desfasan de la música, corrige el grid mientras suena.

### Editar grid

La forma más rápida de corregir un grid es el lápiz en la esquina inferior
de la forma de onda grande de cada deck (izquierda en los decks 1 y 3,
derecha en el 2 y el 4). Se queda atenuado hasta que le acercas el puntero.
Haz clic en él, o presiona **G** para el deck master, para empezar a editar:
las líneas de beat cruzan la forma de onda, las de compás en lila, y el
lápiz se enciende. Mientras editas:

- **Arrastra la forma de onda** para mover el grid bajo la música; el audio
  se desliza y las líneas de beat se quedan quietas hasta que sueltas.
  Mantén **Alt** (⌥) para hacer scrub como siempre.
- **Fijar primer tiempo** en la ventanita Editar grid hace que el beat en la
  línea de reproducción sea el tiempo 1 del compás, y las dos flechas de
  abajo lo mueven un beat antes o después (los beats se quedan donde están).
- **Restablecer** vuelve al grid detectado.
- **Mostrar editor** abre el editor de grid; **Ocultar editor** lo cierra.
  El último botón de la píldora de vistas de la barra superior hace lo mismo
  (su flecha elige Stems o el editor de grid en 2-Deck).

### Editor de grid

El editor de grid aparece bajo la barra de FX, en el espacio que comparte
con la [barra de Stems](stems.md#stems-bar). En 2-Deck tiene las
herramientas del deck 1 a la izquierda y las del deck 2 a la derecha, con el
selector **Stems | Grid** entre ambas; en 4-Deck muestra el deck cuyo lápiz
lo abrió, y Prep muestra el del deck 1. En cada borde exterior están el
**Tipo** de grid (haz clic para elegir **Auto**, **Fijo** o **Flexible**) y
**Restablecer**. Luego cuatro grupos:

- **BPM**: el tempo con **Tap** al lado (marca el beat para definirlo), y
  **½** y **×2**.
- **Primer tiempo**: **Fijar** hace que el beat en la línea de reproducción
  sea el tiempo 1 del compás; las flechas lo mueven un beat hacia cada lado.
- **Anclaje**: un anclaje es donde cambia el tempo, para una pista en vivo
  que acelera o frena. **Poner** pone uno en el beat de la línea de
  reproducción, el pin tachado quita el que está ahí, y las flechas mueven
  el más cercano un poco antes o después: los beats de cada lado se estiran
  para alcanzarlo.
- **Grid**: **Fijar** pone un beat en la línea de reproducción, **Sacar**
  quita el grid (para una pista sin beat estable; Deshacer o
  **Restablecer** lo trae de vuelta), las flechas corren todo el grid un
  poco antes o después, y **½** entre ellas lo mueve medio beat, para un
  grid que quedó sobre los hi-hats a contratiempo en vez del bombo.

Acerca el puntero a un botón para ver qué hace, y su tecla.

Haz clic en el lápiz otra vez o presiona **Esc** para terminar de editar.
Editar conserva el zoom que tenga la forma de onda, y cargar otra pista
termina la edición. En el [diseño Prep](layouts.md) el grid siempre está
abierto para editar mientras está desbloqueado, y el metrónomo se enciende
solo ahí y se apaga cuando el grid se bloquea. El grupo **Metrónomo** de
Prep lo enciende y lo apaga (**M**), lo hace sonar en cada beat o solo en el
tiempo 1, y ajusta su nivel. Haz clic en el BPM del grupo **BPM** para
escribir el tempo tú mismo, y luego presiona **Return**. Cargar una pista en
Prep siempre reemplaza la que está en su deck, incluso mientras suena. Los
controladores y los atajos de teclado pueden usar `edit_grid` (el control
`beats_edit`), y definir el modo de grid con `beats_mode` (0 Auto, 1 Fijo, 2
Flexible).

Para analizar pistas tú mismo, haz clic derecho en ellas y elige **Analizar
pista** (o **Analizar 12 pistas** cuando elegiste varias), o haz clic
derecho en una lista, carpeta o etapa y elige **Analizar todo**. **Analizar
pista** analiza las pistas de nuevo desde cero en segundo plano, una a la
vez: tempo, beat grid, tonalidad, volumen, mini forma de onda y frases.
**Analizar todo** se salta ese trabajo en las pistas ya analizadas, que
conservan su análisis, así que ejecutarlo de nuevo en una carpeta solo
analiza lo nuevo. Un grid que editaste y una tonalidad que escribiste o que
vino de las etiquetas se quedan como están. Mientras corre, cada pista en
espera tiene un punto gris junto a su título (lila y pulsante mientras se
analiza), y el anillo del pie de la ventana muestra cuánto lleva (mira
[Trabajo en segundo plano](#trabajo-en-segundo-plano)).

Una pista sin portada también recibe una: openDJ toma la primera portada que
encuentra en línea, si tiene al menos 600 píxeles, y la guarda en las
etiquetas del archivo. Cuando la primera es más pequeña la pista se queda
sin portada, para que elijas una tú desde el diálogo de portada en **Info**.

Una pista sin letra recibe la más cercana de
[LRCLIB](https://lrclib.net), guardada como archivo `.lrc` a su lado (mira
[Letras](lyrics.md#when-tracks-are-analyzed)). Elige otra con **Buscar…** en
la pestaña Letra.

## Frases

Cuando una pista tiene beat grid, openDJ la divide en frases de compases
completos: intro, build (subida), drop (clímax), chorus (groove principal),
verse, break y outro. La vista general de cada deck las muestra como una
barra bajo los puntos de minutos: azul profundo para intro y outro, violeta
para un build, rosa para un drop, verde para un chorus, dorado para un verse
y mandarina para un break. Las frases duran de 8 a 32 compases, así que un
relleno corto nunca recibe una propia. openDJ escucha los cambios en el
bajo, el nivel y los acordes, así que una parte nueva empieza donde cambia
la música aunque no suba el volumen, y reconoce las partes que vuelven: un
segundo verse también es un verse. Se guardan en tu biblioteca con la pista,
y se mueven con el grid cuando lo editas.

Deja el puntero sobre la vista general de un deck para ver la frase que hay
debajo: su tipo, cuántos compases dura y dónde empieza y termina.

Las formas de onda en movimiento marcan dónde empieza cada frase: una línea
del color de la frase y una pestañita con su nombre (INTRO, BUILD, DROP,
etc.) justo bajo los números de compás. Entre marcas la forma de onda queda
como está. En 4-Deck, donde las formas de onda son delgadas, solo se ven las
líneas.

Elige cuáles se ven con **Frases** en el menú desplegable del botón de
formas de onda de la barra superior: **Resumen** para las barras, **Onda**
para las marcas, **Ambos** o **Desactivado**. Vale para todos los decks.

## Traer una biblioteca de VirtualDJ

Abre **Ajustes › Biblioteca › Importar**. Muestra las importaciones que
configuraste, una por línea. Presiona **Agregar importación…** y elige
**VirtualDJ** (las apps encontradas en este equipo van primero). Su página
se abre ahí mismo, con **‹ Importaciones** para volver:

- **Biblioteca de VirtualDJ.** openDJ busca `database.xml` en
  `~/Library/Application Support/VirtualDJ` (o `~/.vdj` en Linux). Elige
  otro archivo si el tuyo está en otra parte.
- **Traer.** **Todo**; **Pistas y listas**, que deja fuera cues, loops y
  grids para prepararlos de nuevo aquí; o **Solo preparación**, que pone
  cues, loops y grids en las pistas que ya tienes y no agrega pistas ni
  listas. Cuando lo que marcaste en Qué entra no coincide con ninguna, no queda
  ninguna elegida y Qué entra dice **Personalizado**.
- **Qué entra** abre una página con un interruptor para cada parte que
  guarda VirtualDJ: pistas nuevas, hot cues, loops guardados, beat grids,
  colores, valoraciones y reproducciones (rekordbox suma memory cues y
  frases). Una parte que desactivas más tarde deja como está lo que ya
  entró.
- **Listas › Elegir…** Cada playlist, carpeta virtual, carpeta de filtro
  (como smart list) y sesión de historial está en un árbol con una casilla.
  Marcar una carpeta marca todo lo que contiene, y **Todas las listas**
  arriba lo marca todo. El historial se agrupa por año. Todo empieza marcado
  salvo las carpetas de filtro, cuyas búsquedas pueden no significar
  exactamente lo mismo aquí. Las listas que agregues después en VirtualDJ
  entran marcadas.
- **Actualizaciones.** **Mantener sincronizado** lee la biblioteca de
  VirtualDJ de nuevo cada vez que openDJ inicia después de que cambió.
  **Importar una vez** la lee ahora, y de nuevo solo cuando presionas
  **Importar de nuevo**, para cuando te cambias definitivamente.
- **Cuando ambos cambiaron** abre una página para las pistas que cambiaron
  en las dos apps:
  - **Cuando las etiquetas difieren:** ganan los títulos, valoraciones y
    colores de VirtualDJ mientras todavía lo usas, o los de openDJ.
  - **Cues:** **Combinar** conserva los cues que pusiste en openDJ y toma
    los de VirtualDJ en el resto. **VirtualDJ** reemplaza los tuyos.
    **openDJ** solo toma los de VirtualDJ en pistas sin cues.
  - **Beat grids:** los de VirtualDJ salvo que hayas editado el grid aquí, u
    **openDJ**, que solo toma los de VirtualDJ en pistas sin grid.

Presiona **Importar**. Cada pista conserva de VirtualDJ sus etiquetas,
estrellas, color, comentario, número de reproducciones, fechas, BPM, beat
grid, tonalidad, hot cues con sus nombres y colores, loops guardados, gain,
y sus puntos de remix y automix. Lo que VirtualDJ deja vacío se completa con
las etiquetas del propio archivo. Las listas van a una carpeta
**VirtualDJ**, y el historial a la pestaña Historial. Una carpeta de
VirtualDJ que contiene canciones directamente se convierte en una carpeta
cuya primera lista, con el mismo nombre, tiene esas canciones.

openDJ solo lee los archivos de VirtualDJ, nunca los cambia. Con **Mantener
sincronizado**, openDJ revisa sus archivos cada vez que inicia y trae lo que
cambió. Las pistas se asocian por su archivo, así que nada se agrega dos
veces. Los grids y cues que editaste en openDJ se conservan. La carpeta
VirtualDJ se arma de nuevo cada vez, así que cambia esas listas en
VirtualDJ, o copia una fuera de la carpeta para seguir editándola en openDJ.

Una vez activada, el interruptor de VirtualDJ en la lista queda encendido y
sus opciones siguen ahí para cambiarlas; cada cambio la trae de nuevo. El
interruptor, o **Detener**, deja lo que entró pero deja de actualizarlo.
**Quitar…** saca la carpeta VirtualDJ y el historial, los cues, grids y
marcadores de VirtualDJ, y las pistas que solo tenía VirtualDJ. Las pistas
que están en tus propias listas o en tu carpeta de música se quedan.

### Listas de pistas en línea

Las pistas de streaming (TIDAL y los otros catálogos en línea de VirtualDJ,
o TIDAL, Spotify y los demás servicios de streaming en rekordbox) no tienen
un archivo que reproducir, así que se quedan en sus listas como marcadores
de posición, en su lugar. Un marcador aparece en gris y muestra su servicio
(**TIDAL**) donde iría el álbum. Conserva el artista, el título y la
duración que guardó la app, y el id de pista del propio servicio. Haz doble
clic en uno para abrirlo en el sitio del servicio, o para descargarlo y
cargarlo en un deck con un complemento que reproduce las pistas de ese
servicio (arrastrarlo a un deck también funciona). La descarga toma su lugar
en la lista. Las listas hechas solo de pistas de streaming también entran,
marcadas **solo en línea** en el selector de listas.

Cuando la canción llega después a tu biblioteca (la compras y cae en el
inbox, o un escaneo encuentra el archivo), el marcador se convierte en esa
pista, en el mismo lugar. openDJ asocia por ISRC cuando ambos lados lo
tienen, y luego por artista y título con la misma duración (con 2 segundos
de margen). Mientras tienes la sesión iniciada en TIDAL o Spotify, openDJ le
pide al servicio los ISRC de sus pistas, así que la asociación es segura. Si
una asociación está mal, o falta una, haz clic derecho en la pista y elige
**Cambiar asociación…**.

Los marcadores no se ponen solos en la lista **Buscadas**: haz clic derecho
en uno (o en varios) para **Agregar a Buscadas** o **Agregar a Descargas**,
o haz clic derecho en la lista en el árbol para agregar todos sus
marcadores. Para que todas las pistas de streaming de las playlists de la
app vayan a Buscadas, activa **Agregar pistas de streaming a Buscadas** en
esa app en Ajustes › Biblioteca › Importar. Las nuevas se suman en cada
importación; las que quitas se quedan fuera. El historial nunca se agrega:
lo que tocaste no siempre es lo que quieres conservar.

La lista Buscadas solo tiene lo que tú pusiste: las pistas en las que
hiciste clic en Comprar y las que agregaste con **Agregar a Buscadas**. Está
en **Ingreso** en Salud de la biblioteca, y en el árbol de las tiendas
mientras las tiendas están activadas. El cuadro de búsqueda la acota. Una
pista sale de la lista cuando tu biblioteca ya la tiene; para quitar pistas
a mano, selecciónalas (⌘A selecciona todas) y haz clic derecho para **Quitar
de Buscadas**.

### Descargar pistas Buscadas

Con el complemento de TIDAL instalado, haz clic derecho en pistas de la
lista Buscadas y elige **Descargar de TIDAL**. openDJ busca cada una en
TIDAL por su ISRC, o si no por su título y una duración con 3 segundos de
margen, y descarga solo la misma grabación: no toma un remix o un radio edit
en su lugar. La fila muestra cuánto lleva, luego la pista pasa a la etapa
**Inbox** y sale de la lista Buscadas. Una pista que TIDAL no tiene dice
**No está en TIDAL** y se queda en la lista. **Descargar de** una fuente de
descargas (Soulseek, yt-dlp) busca en esa fuente. **Abrir en Spotify** (o en
la tienda de la pista) abre su página.

### Comprar pistas Buscadas

Selecciona pistas en la lista Buscadas, haz clic derecho y elige **Comprar
pista** (o **Comprar N pistas**). openDJ busca cada pista en las tiendas que
conoce: el sitio del propio artista y Bandcamp, Mirlo, iTunes Store, Qobuz,
Bleep, Boomkat, Beatport, Juno Download, Traxsource y Amazon Music.
Encuentra las pistas por su ISRC en MusicBrainz, con la búsqueda de Bandcamp
y de iTunes Store, y abre una búsqueda en las tiendas a las que no puede
preguntar.

Para cada pista elige una tienda que la tenga, prefiriendo el sitio del
propio artista, Bandcamp y Mirlo, donde la mayor parte del dinero va al
artista, luego la tienda cuyos archivos llegan más rápido a tu biblioteca, y
luego los archivos sin pérdida. Una tienda que no tiene la pista solo
aparece como **Probar**, para buscar ahí. Haz clic en la tienda de una pista
para elegir otra donde se vende.

Las pistas se agrupan por tienda. **Abrir** abre la página de la primera
pista: agrégala al carrito de la tienda, y luego presiona **Siguiente** para
la próxima. Haz clic en una pista para abrir solo su página. Paga una sola
vez en esa tienda cuando estén todas en el carrito. openDJ nunca ve tu pago,
y sus enlaces no llevan códigos de referido. Las pistas que abriste muestran
**Comprando en …** durante una semana.

Activa **Traer las compras a Inbox** y lo que descargues a Descargas desde
entonces se archiva en tu carpeta de música, pasa a la etapa **Inbox** y
sale de la lista Buscadas, asociado por ISRC o por artista, título y
duración. Los zip se descomprimen. Solo toma archivos que llegan después de
activarlo. En una Mac, **Traer también las compras de la app Música** hace
lo mismo con las compras de iTunes Store que descarga la app Música, tomando
solo las pistas que estás comprando y dejándolas donde la app Música las
guarda.

## Traer una biblioteca de rekordbox

**Importar desde rekordbox** funciona igual. openDJ lee la base de datos
propia de rekordbox 6 y 7, `master.db`, que encuentra donde rekordbox la
guarda (`~/Library/Pioneer/rekordbox` en una Mac,
`AppData\Roaming\Pioneer\rekordbox` en Windows). Para rekordbox 5, o si la
base de datos no se puede abrir, exporta tu biblioteca desde rekordbox
(**File › Export Collection in xml format**) y elige ese archivo en el
primer paso.

Desde `master.db` cada pista conserva sus etiquetas, estrellas, color,
comentario, número de reproducciones, fecha de ingreso, tonalidad, My Tags
(cada categoría como un grupo de etiquetas, mira
[Tus etiquetas](#tus-etiquetas)), hot cues A a H con sus nombres y colores,
memory cues, loops guardados, su beat grid con todos los cambios de tempo, y
las frases de rekordbox (Intro, Verse, Chorus, etc., que se muestran en la
forma de onda igual que las frases de openDJ). Las playlists entran en sus
carpetas, las playlists inteligentes como smart lists cuando la búsqueda de
openDJ puede decir lo mismo, y el historial en la pestaña Historial. Una
exportación XML tiene pistas, grids, cues y playlists, pero no frases,
historial ni playlists inteligentes.

## Traer una biblioteca de Mixxx

**Importar desde Mixxx** funciona igual. openDJ lee el `mixxxdb.sqlite` de
Mixxx (solo lo lee, así que Mixxx puede seguir abierto), que encuentra donde
Mixxx lo guarda:
`~/Library/Containers/org.mixxx.mixxx/Data/Library/Application Support/Mixxx`
o `~/Library/Application Support/Mixxx` en una Mac, `~/.mixxx` en Linux y
`AppData\Local\Mixxx` en Windows.

Cada pista conserva sus etiquetas, estrellas, color, comentario, número de
reproducciones, fechas, tonalidad, hot cues con sus nombres y colores, loops
guardados, el cue principal (como memory cue), intro y outro (como
secciones) y su beat grid, sea un grid estable o un mapa de beats con
cambios de tempo. Las playlists entran en una carpeta **Playlists**, los
crates en una carpeta **Crates**, y las sesiones de historial van a la
pestaña Historial. La cola de Auto DJ se queda en Mixxx.

## Traer una biblioteca de Traktor

**Importar desde Traktor** funciona igual. openDJ lee el `collection.nml` de
Traktor (solo lo lee), que encuentra en la carpeta
`Documents/Native Instruments/Traktor x.y.z` más nueva en una Mac o en
Windows. Si el tuyo está en otra parte, elige el archivo en el primer paso.

Cada pista conserva sus etiquetas, estrellas, color, comentario, número de
reproducciones, fechas, tonalidad, hot cues 1 a 8 con sus nombres, loops
guardados, su beat grid, otros cues (como memory cues) y fade in y fade out
(como puntos de Automix). Las playlists entran en sus carpetas, con carpetas
dentro de carpetas tal como las muestra Traktor. Las listas propias de
Traktor `_LOOPS` y `_RECORDINGS` y sus smart lists quedan fuera.

## Traer una biblioteca de djay Pro

**Importar desde djay Pro** funciona igual. openDJ lee una copia del
`MediaLibrary.db` de djay, así que djay puede seguir abierto y su biblioteca
nunca se modifica. La encuentra en
`Music/djay/djay Media Library.djayMediaLibrary` en una Mac o en
`Music/djay/djay Media Library` en Windows. Si la tuya está en otra parte,
elige el archivo en el primer paso.

Cada pista que es un archivo en este equipo conserva su título, artista,
álbum, género, BPM, tonalidad, valoración, año, comentario, hot cues 1 a 8
con sus nombres y colores, loops guardados (como memory cues), inicio y fin
de Automix (como puntos de Automix), número de reproducciones y color.
Cuando fijaste el primer tiempo en djay, el grid empieza ahí. Las playlists
entran en una carpeta **djay Pro**, en el orden de djay y con las carpetas
de djay, y el historial de djay entra como una sesión por set. Las pistas de
streaming de TIDAL, Beatport, SoundCloud o Spotify aparecen en sus listas
como pistas de streaming, con su artista, título y duración.

## Traer una biblioteca de Serato DJ

**Importar desde Serato DJ** funciona igual para Serato DJ Pro y Serato DJ
Lite 4 y 5. openDJ lee una copia de la biblioteca de Serato, `master.sqlite`
en `Library/Application Support/Serato/Library` en tu carpeta de inicio, así
que Serato puede seguir abierto y su biblioteca nunca se modifica. Una
biblioteca de Serato 3 o anterior necesita abrirse una vez en Serato 4 o 5
primero, lo que la actualiza.

Cada pista conserva sus etiquetas, BPM, tonalidad, valoración, color, número
de reproducciones y la fecha en que se agregó. Los hot cues 1 a 8 (con sus
nombres y los colores que muestra Serato), los loops guardados (en los pads
9 a 16, en el orden de loops de Serato), el beat grid y su bloqueo, y el
gain de la pista vienen de las etiquetas Serato del propio archivo, las
mismas que lee Serato. Los crates entran con sus subcrates en carpetas, los
smart crates (desactivados al principio) como las pistas que tenían la
última vez, y cada sesión de History como un día de historial. Las pistas de
streaming de Spotify, TIDAL y otros servicios aparecen en sus listas como
pistas de streaming.

Cuando `master.sqlite` no se puede leer, openDJ lee los archivos antiguos
que Serato todavía escribe al cerrarse: `database V2` y los crates en
`Music/_Serato_` y en la carpeta `_Serato_` de cada disco conectado. Esos no
tienen History, y la línea de vista previa lo dice.

## Traer una biblioteca de iTunes o Música

**Importar desde iTunes** funciona igual para iTunes y la app Música en una
Mac, e iTunes en Windows. openDJ lee el archivo XML de la biblioteca (solo
lo lee):

- **App Música:** elige **Música › Ajustes › Avanzado** y activa
  **Compartir XML de la biblioteca con otras aplicaciones**, para que Música
  mantenga `Music/Music/Library.xml` al día. O elige **Archivo › Biblioteca
  › Exportar biblioteca…** una vez y guarda `Library.xml`.
- **iTunes:** mantiene `iTunes Library.xml` (o `iTunes Music Library.xml`)
  en su carpeta `Music/iTunes` por sí solo.

openDJ busca en esos lugares, y un `Library.xml` exportado en tu carpeta
Música o en el Escritorio. Si el tuyo está en otra parte, elige el archivo
en el primer paso. Cuando el archivo de Música cambia, openDJ lo lee de
nuevo en su próximo inicio.

Cada pista conserva su título, artista, álbum, género, agrupación,
compositor, comentarios, año, número de pista y de disco, BPM, estrellas (no
las que Música calculó a partir del álbum), número de reproducciones, fecha
de ingreso y cuándo se tocó por última vez. El archivo no tiene cues ni beat
grids, así que openDJ analiza las pistas como siempre. Las playlists entran
en sus carpetas, con carpetas dentro de carpetas. Las listas propias de
Música (Biblioteca, Música, Compras, Genius y similares) quedan fuera. Las
playlists inteligentes empiezan desactivadas; si las marcas, cada una entra
como una lista simple de las pistas que tenía cuando Música escribió el
archivo por última vez. Los podcasts, audiolibros, videos y notas de voz
quedan fuera. Las canciones de Apple Music que agregaste pero no tienes como
archivos (y las descargas protegidas, que openDJ no puede reproducir)
aparecen en sus listas como pistas de streaming, con su artista, título y
duración.

### La misma canción desde dos apps

Cuando la biblioteca de una segunda app tiene otro archivo de una canción
que ya tienes (el mismo artista y título, sin contar mayúsculas ni
puntuación, y una duración con dos segundos de margen), openDJ no la agrega
dos veces. La copia que ya está en tu biblioteca se queda, y la segunda app
solo completa lo que estaba vacío. Sus listas apuntan a esa copia. Su grid
solo se usa cuando la pista no tiene uno de otra app, y sus hot cues entran
como memory cues cuando la pista ya tiene hot cues, así que no se pierde
nada. Quitar la segunda importación saca lo que agregó y deja la pista como
estaba.

## El árbol

El árbol de la biblioteca tiene estas partes:

- **Todas las pistas**, con cuántas pistas tienes. El chip **Etapa** de la
  barra de filtros la acota (a ella o a cualquier lista) a Inbox, In Prep,
  Play Ready o pistas sin etapa; **Buscadas** y las listas de pendientes de
  las etapas están en Ingreso en
  [Salud de la biblioteca](library-health.md).
- **Crates**: listas para ordenar tu música, como Yoga, Viajes, Baile o un
  estilo. Un crate no tiene un orden propio (se ordena como Todas las
  pistas) y tiene cada pista una sola vez. El **+** junto al título agrega
  un crate o una **Carpeta de crates**; los crates tienen un ícono de caja,
  o el que tú elijas.
- **Playlists**: órdenes de reproducción, para fechas o lo que sea. Una
  playlist conserva el orden en que agregas las pistas, y una pista puede
  estar dos veces. Su ícono siempre es unas líneas con una nota. El **+**
  junto al título agrega una playlist, una smart playlist o una carpeta. Tus
  smart lists también están aquí.

Haz clic derecho en cualquier carpeta para **Nuevo crate**, **Nueva
playlist** o **Nueva carpeta**, así que las carpetas pueden contener
carpetas y una carpeta puede tener ambos. Haz clic derecho en una lista para
**Make It a Crate** o **Convertir en playlist** (una playlist que se
convierte en crate conserva cada pista una sola vez).

Los crates, playlists y carpetas se quedan en el orden en que los pones.
Arrastra uno y una línea lila muestra dónde va a caer: suéltalo en el borde
superior o inferior de una fila para ponerlo antes o después de esa fila, o
en el medio de una carpeta (contorneada en lila) para ponerlo primero
adentro. Mantenlo un momento sobre una carpeta cerrada y la carpeta se abre;
cerca del borde superior o inferior del árbol, el árbol se desplaza. Suéltalo
sobre el título **Crates** o **Playlists** para devolverlo al nivel superior
(el de un crate es Crates, el de una playlist es Playlists; una carpeta
puede ir bajo cualquiera). La lista queda seleccionada donde cayó. Sin
arrastrar, presiona ⌥⌘↑ / ⌥⌘↓ (Ctrl+Alt+↑ / ↓ en Windows y Linux) mientras
el árbol tiene las teclas para subir o bajar una lista. Con Shift-clic o
⌘-clic (Ctrl-clic) eliges más listas; al arrastrar o usar esas teclas se
mueven todas juntas. Un crate, una playlist o una carpeta nuevos empiezan
arriba de la carpeta o sección donde los creas, con el nombre listo para
escribir encima. **Eliminar…** en el menú de una lista pregunta primero y
dice qué se va con ella; las pistas se quedan en tu biblioteca.
- **Importadas**: las listas de otras apps (una carpeta por app) y
  **Etiquetas** (una lista por cada hashtag que traen los archivos). Son de
  solo lectura, porque la próxima importación de la app las arma de nuevo,
  así que muestran un candado y nombres más tenues. Para quedarte con las
  listas de una app como tuyas (por ejemplo, cuando dejas de usar esa app),
  haz clic derecho en cualquiera y elige **Hacer mías estas listas**: pasan
  a Playlists y se pueden cambiar, y esa importación sigue trayendo pistas,
  cues y grids pero no más listas. Desactivar la importación y activarla de
  nuevo trae sus listas de vuelta.

Todo empieza cerrado, y el árbol recuerda qué carpetas dejaste abiertas.
Arrastra pistas a un crate o una playlist para agregarlas. O haz clic
derecho en las pistas y ve a **Agregar a playlist**: se abre un panel junto
al menú con las listas a las que agregaste más recientemente arriba. Escribe
para encontrar una, o elige **Nuevo crate** para crear uno con las pistas
adentro. **Mostrar en la playlist** muestra los crates y playlists donde
está una pista y abre el que elijas.

Mantén <kbd>⌥</kbd> (Alt en Windows y Linux) al soltar pistas arrastradas
desde la lista abierta o la pestaña Listas para **moverlas**: entran a la
lista donde las sueltas y salen de la que venían. La fila sobre la que pasas
dice **Agregar 3** o **Mover 3**. Una playlist deja fuera las pistas que ya
tiene; la nota que lo dice tiene **Agregarlas de nuevo** para agregarlas de
todos modos.

Para sacar pistas del crate o la playlist abiertos, selecciónalas y
presiona Suprimir, o haz clic derecho en ellas para **Quitar de esta
lista**. Una playlist ordenada por **#** (haz clic en el encabezado), sin
búsqueda ni filtro, también se puede reordenar arrastrando sus filas hacia
arriba o abajo.

Después de cada agregado, movimiento o retiro, una nota al pie de la lista
dice qué pasó, con **Deshacer**; ⌘Z (Ctrl+Z) también lo deshace.

**Ir al artista** e **Ir al álbum** en el menú de la pista muestran toda la
biblioteca acotada a ese artista (cualquier pista donde aparece) o álbum,
con un chip en la barra de filtros; borra el chip para ver todo de nuevo.

Una pista puede estar en todos los crates que quieras, y la columna
**Crates** (clic derecho en un encabezado) muestra en cuáles está. Busca con
`crate:yoga` las pistas en un crate con "yoga" en su nombre, con
`crate:=yoga` solo ese crate, y con `crate:""` las pistas que aún no están
en ningún crate.

### El panel lateral

El panel a la derecha de la lista de pistas tiene pestañas. **Cola**,
**Listas**, **Info** y **Etiquetas** se ven al principio; haz clic derecho
en los títulos de las pestañas para activar **Compatibles**, **Esta noche**,
**Notas**, **Pedidos** y **Letra**, desactivar cualquiera, o arrastrarlas a
otro orden.

- **Cola** es la lista que toca [Automix](automix.md).
- **Listas** tiene una lista junto a la lista de pistas, para que la armes
  mientras exploras en cualquier otra parte (mira más abajo).
- **Info** muestra los campos de la pista seleccionada (**Pista**) y su
  archivo (**Archivo**); **Etiquetas** su etapa, crates y etiquetas, para
  etiquetar pistas rápido.
- **Compatibles** trata de la pista que suena ahora (o, con
  **Seleccionada**, de la pista seleccionada en la lista): sus versiones,
  las pistas que tocaste junto a ella, y las 30 pistas de tu biblioteca que
  mejor mezclan con ella, por tonalidad y tempo. Las pistas en un deck y las
  tocadas esta noche quedan fuera. Suelta una pista encima para enlazar las
  dos como versiones.
- **Esta noche** muestra las pistas tocadas en esta sesión de
  [Historial](#historial), la última primero, con la hora en que se tocó
  cada una.
- **Notas** es un bloc de texto para la fecha, que se guarda mientras
  escribes.
- **Pedidos** es una sola lista de pedidos para la fecha: lo que piden los
  invitados (**INVITADO**), canciones que tienen que sonar (**OBLIGADA**),
  canciones que no deben sonar (**NUNCA**) y cantantes de karaoke
  (**CANTA**). Presiona **+ Agregar**, escribe "Artista - Título" (en
  cualquier orden, o solo el título), elige el tipo y agrega quién lo pidió
  o cuándo. Cada línea dice si tu biblioteca lo tiene: arrastra uno
  encontrado a un deck o haz doble clic para cargarlo; haz clic derecho en
  uno que falta para buscarlo o ponerlo en Buscadas. Un pedido se tacha
  cuando su pista ya sonó, o cuando lo marcas como tocado. Un deck que carga
  una pista de una línea **NUNCA** dice **En No tocar**.

### Pestaña Listas

La pestaña **Listas** muestra **Sugerencias** o una de tus playlists; el
botón de arriba elige cuál.

**Sugerencias** es una lista borrador, que se conserva hasta que la vacías,
incluso después de cerrar la app. Arrastra pistas a ella, o selecciona
pistas y presiona <kbd>S</kbd>; arrastra sus filas para cambiar el orden, y
Suprimir saca las seleccionadas. **Borrar** la vacía, y **Guardar** la
conserva como una playlist llamada Sugerencias arriba de Playlists, la muestra en
la pestaña y empieza unas Sugerencias nuevas y vacías.

Elige una playlist con el botón de arriba, arrástrala desde el árbol a la
pestaña Listas, o haz clic derecho en ella y elige **Mostrar en la pestaña
Listas**. Lo que sueltes, reordenes o saques ahí cambia esa playlist de
inmediato. Sacar todas las pistas pregunta primero; todo lo demás tiene
**Deshacer** y ⌘Z (Ctrl+Z).

Suelta pistas sobre el título de la pestaña **Cola** o **Listas** para
agregarlas al final de su lista. Mantenlas un momento sobre el título y la
pestaña se abre, para que puedas soltarlas en un punto de la lista.

### Historial

Cada pista que suena en un deck durante 30 segundos entra a la sesión de
historial de esa noche, que lleva el nombre de cuándo empezó (como "Sat 31
Oct 2026, 22:15"), en la pestaña Historial junto al árbol. Una sesión se
abre en el orden en que la tocaste: la columna **#** es el orden de
reproducción y **Tocada a las** la hora en que sonó cada pista. Haz clic en
cualquier encabezado para ordenar por él, y en **#** para volver al orden
tocado. Las sesiones de historial tienen sus propias columnas, así que
cambiarlas no cambia tus otras listas. Las playlists y los crates también se
abren en su propio orden, y la biblioteca conserva el suyo.

Haz clic derecho en una sesión, playlist o crate y elige **Export to Spotify
Playlist** para crear una playlist privada de Spotify con ella en ese orden.
openDJ encuentra cada pista en Spotify por su ISRC, y luego por artista,
título y duración; el encabezado de la lista dice cuántas entraron y nombra
las que Spotify no tiene, y la nueva playlist se abre en tu navegador web.
Si iniciaste sesión en Spotify antes de que existiera esto, cierra la sesión
e iníciala de nuevo para que openDJ pueda crear playlists.

Elige una sesión y **Archivo › Exportar › Capítulos de YouTube…** para
guardar su tracklist como capítulos para la descripción de un video, como un
set que transmitiste o grabaste: una línea `0:00 Artista - Título` por
pista, con el tiempo desde que sonó cada una, la primera en 0:00. openDJ
sigue las reglas de YouTube: una pista que sonó menos de 10 segundos se une
a la anterior, y el mensaje bajo el encabezado de la lista avisa cuando un
set tiene menos de los tres capítulos que YouTube necesita. Una grabación
elegida en **Mixed Sets** obtiene sus capítulos de su tracklist, guardado a
su lado.

### Archivos de playlist

Haz clic derecho en una playlist, crate, carpeta, sesión de historial, álbum
o mixed set y elige **Export as M3U8…**, y luego la carpeta donde guardarlo.
Una lista se convierte en un archivo `.m3u8` con su nombre; una carpeta se
convierte en una carpeta de ellos, con sus carpetas adentro. Las pistas que
están en la carpeta del archivo o más abajo se escriben con rutas desde ahí,
así que una memoria USB con la música junto a la lista funciona en cualquier
equipo; el resto se escribe con la ruta completa. Las pistas en línea de una
lista no tienen archivo, así que van como una nota con su nombre y servicio.

Para traer una lista desde otra app, elige **Importar archivo de playlist…**
en el **+** junto a Playlists. openDJ lee M3U, M3U8, PLS y XSPF (de VLC,
foobar2000, Winamp, Serato y otros), crea una playlist con el nombre del
archivo y busca cada pista en tu biblioteca: por su ruta, por su ruta desde
la carpeta del archivo, y luego por su nombre de archivo. Los archivos del
disco que aún no están en tu biblioteca se suman a ella. El encabezado de la
lista nombra las pistas que no pudo encontrar.

### Llevar tu biblioteca a otra app

**Archivo › Exportar › XML de rekordbox…** (o clic derecho en **Todas las
pistas** y **Export as rekordbox XML…**) guarda toda tu biblioteca como un
archivo `rekordbox.xml`: cada pista con sus etiquetas, valoración, color,
comentario, fecha de ingreso y número de reproducciones, su beat grid (un
marcador por cambio de tempo, así que un grid que cambia de tempo se
traspasa), hot cues con sus números y colores, memory cues y loops
guardados, y cada crate, playlist y carpeta en su árbol. Haz clic derecho en
una sola lista o carpeta para guardar solo esa.

Para abrirlo en rekordbox, elige el archivo en **Preferences › Advanced ›
Database › rekordbox xml**, activa **rekordbox xml** en **Preferences › View
› Layout**, y aparece como un nodo en el árbol de rekordbox. Herramientas de
biblioteca como Lexicon y Rekord Buddy también lo leen y lo convierten a
Serato, Traktor, Engine DJ y VirtualDJ. Algunas cosas no caben en el
formato:

- Tus etiquetas van en el comentario como `/* Tag / Tag */`, igual que
  rekordbox escribe ahí sus propios My Tags.
- rekordbox tiene ocho hot cues (A a H) y ocho colores de pista: los pads 9
  en adelante pasan como memory cues, y el color de una pista como el más
  cercano de los ocho.
- Las frases, los stems, las etapas y las pistas en línea sin archivo quedan
  fuera.

## Salud de la biblioteca

[Salud de la biblioteca](library-health.md), la cruz bajo Biblioteca en la
barra lateral, encuentra lo que hay que arreglar en tu biblioteca:
duplicados, basura en los nombres, etiquetas faltantes o pobres, portadas,
bitrates bajos, archivos que se perdieron, y más.

## Búsqueda y filtros

La búsqueda, la barra de filtros y las smart lists tienen su propia página:
[Filtrar pistas](filtering.md).

## Elegir varias pistas

Haz clic en una pista para elegirla, **Shift-clic** en otra para elegir
todas las que están entre medio, y **⌘-clic** (Ctrl-clic en Windows y
Linux) para sumar o quitar una pista a la vez; ⌘A elige toda la lista. Haz
clic derecho, arrastra, valora o agrega a una playlist y se aplica a todas
las pistas elegidas. Ordenar o actualizar la lista mantiene elegidas las
mismas pistas. Con varias elegidas, el encabezado de la lista dice cuántas
son y su duración total ("12 seleccionadas · 1h 14m") en lugar de la duración de
toda la lista.

Las filas **Valoración** y **Color** del menú de la pista se aplican a todas
las pistas elegidas a la vez; los colores son los que buscan `color:red`,
`color:blue`, etc.

El color de una pista se ve como un punto en la columna **Color** (con el
encabezado ●, ordenada rojo, naranja, amarillo, verde, cian, azul, morado,
rosa). **Ajustes › Biblioteca › Color de la pista** lo cambia por una franja
en el borde izquierdo de la fila o un tinte suave de toda la fila, o lo
desactiva; las búsquedas por color funcionan igual.

## Info de la pista

La pestaña **Info** a la derecha del navegador muestra la pista elegida (o
la pista de un deck) y te deja editarla ahí mismo. La valoración está bajo
el título. Debajo, tres pestañas mantienen todo a la vista sin desplazarse:

- **Pista**: pista, artista, remix, álbum y género, luego año y número de
  pista, BPM y tonalidad, gain y duración, de a dos por línea.
- **Etiquetas**: tus grupos de etiquetas, la agrupación y el comentario.
  Cada etiqueta es un chip: **×** la quita, y el cuadro **+ etiqueta** agrega una
  (o varias, separadas por comas), sugiriendo etiquetas que ya usas.
- **Archivo**: formato, audio, tamaño, el archivo (con Mostrar en Finder),
  su carpeta, reproducciones, cuándo se agregó y cuándo se tocó por última
  vez.

openDJ recuerda la pestaña en la que estabas. Las etiquetas van al archivo
además de a tu biblioteca.

La lupa de arriba a la derecha busca la pista en línea. Se convierte en un
indicador giratorio, y una línea sobre los campos dice lo que está haciendo
(escuchando la pista, buscando en MusicBrainz, revisando Discogs, buscando
el género), y luego lo que encontró. Los campos que cambiaría se marcan con
● y esperan **Aplicar**. Necesita un artista y un título para buscar, salvo
que agregues una clave de AcoustID en **Ajustes › Biblioteca** para que
pueda reconocer la pista por su sonido.

Elige varias pistas e **Info** las edita juntas. Un campo que comparten
muestra su valor; uno que difiere dice cuántos valores tiene. Escribe un
valor para dárselo a todas, o haz clic en **▾** para elegir uno de los
valores que tienen (con cuántas pistas lo tienen), conservar el de cada
pista, o borrarlo en todas. Los campos cambiados se marcan en lila (una
pestaña con cambios recibe un punto) y esperan **Aplicar** (o
**Descartar**). Aplicar los escribe en tu biblioteca y en las etiquetas de
los archivos de una vez, y ⌘Z deshace todo el cambio. Limpiar y Buscar en
línea no tocan los campos que escribiste así. Las estrellas ponen la
valoración de todas las pistas elegidas a la vez.

Las etiquetas actúan sobre todas las pistas elegidas a la vez, sin Aplicar.
Una etiqueta que solo tienen algunas muestra cuántas la tienen ("dreamy
5/12"): haz clic en ella para ponerla en todas. **×** quita una etiqueta de
todas, y **+ etiqueta** agrega una a todas. ⌘Z deshace un cambio de etiquetas.
También puedes hacer clic derecho en las pistas y elegir **Agregar
etiqueta**: muestra las etiquetas que agregaste últimamente, luego las que
más usas, y puedes escribir para encontrar una o crear una nueva.

## Corregir nombres

Haz clic derecho en una o más pistas y elige **Corregir nombres…** para
ordenar sus nombres de una vez. Elige una herramienta, elige **In**: todos
los nombres (pista, artista, remix y álbum) o un campo como Género o
Comentario, y mira la vista previa:

- **Buscar y reemplazar**: qué buscar y qué poner en su lugar (déjalo vacío
  para quitarlo). **Distinguir mayúsculas**, **Palabras completas**, y
  **Patrón** para una expresión regular, donde `$1` en el reemplazo vuelve a
  poner lo que encontró el primer paréntesis.
- **Cambiar mayúsculas**: Mayúscula En Cada Palabra (las palabras cortas
  como "of" y "the" quedan en minúscula, DJ, MC y UK quedan en mayúsculas, y
  nombres como McCartney se respetan), Mayúscula inicial, MAYÚSCULAS o
  minúsculas.
- **Quitar paréntesis**: saca lo que está entre paréntesis (redondos) y
  [corchetes].
- **Intercambiar artista y título**: para pistas que los tienen al revés.

**Revisar** abre la tabla de revisión: desmarca lo que prefieres conservar,
y luego **Aplicar**. Deshacer revierte todo el cambio. El nombre de una
pista o de un artista nunca se deja vacío.

## Columnas

Haz clic derecho en cualquier encabezado de columna para elegir qué columnas
muestra la lista, incluidos tus grupos de etiquetas, o **Restablecer
columnas** para volver a las predeterminadas. Arrastra el divisor del borde
derecho de un encabezado para hacer esa columna más ancha o más angosta (las
columnas siguientes se corren y conservan su ancho), y arrastra el
encabezado mismo para moverla. Haz clic en un encabezado para ordenar por
él. openDJ recuerda tus columnas.

## Tus etiquetas

Las etiquetas viven en grupos que creas en **Ajustes › Biblioteca ›
Etiquetas**, por ejemplo Mood, Instrumentos o Vibe: agrega los que
necesites, cámbiales el nombre, y define en cada uno **Varias** etiquetas
por pista o **Una**. Una etiqueta es un nombre propio, con espacios
incluidos ("Peak Time"), y no necesita `#`. Quitar un grupo saca sus
etiquetas de todas las pistas (openDJ pregunta primero cuando hay pistas que
lo usan), y **↑** sube un grupo.

**Etiquetas** en la fila de un grupo muestra sus etiquetas con cuántas
pistas tiene cada una. Dale un color a una etiqueta (se ve como un punto en
su chip), o escribe un nombre nuevo y presiona Return para renombrarla en
todas las pistas: un nombre que el grupo ya tiene junta las dos en una.
**×** elimina una etiqueta de todas las pistas.

El nombre de cada grupo sirve como palabra de búsqueda (`mood:uplifting`,
`vibe:"peak time"`), y también su posición (`tag1:uplifting` para el primer
grupo); `tag:` busca en todos los grupos. El `#` delante de una etiqueta es
opcional al buscar. La agrupación es un campo de texto simple como el
comentario (`grouping:`).

Las etiquetas de otras apps entran a tus grupos: User 1 y User 2 de
VirtualDJ llenan un grupo cada uno (cada palabra una etiqueta, sin el `#`),
y cada categoría de My Tag de rekordbox se convierte en un grupo con el
mismo nombre. Un grupo que ya tienes con ese nombre las recibe. Si cambias
el nombre de un grupo creado así, las importaciones siguientes igual entran
en él.

## Respaldos

openDJ respalda tu biblioteca (cues, etiquetas, crates, playlists e
historial) y tus ajustes una vez al día, en **Respaldos** en **Ajustes ›
Biblioteca › General**. **Respaldar** define cada cuánto: **Desactivado**,
**Diario** (el predeterminado) o **Semanal**. Se conservan los 10 respaldos
más nuevos. Cada uno es un archivo `.opendjbackup`, que también contiene tus
propios mapeos de controladores. Los inicios de sesión de los servicios de
streaming quedan fuera.

La **Carpeta de respaldos** es una carpeta `Backups` junto a los ajustes de
openDJ hasta que elijas otra; una carpeta en la nube (iCloud Drive, Dropbox)
mantiene tus respaldos fuera del equipo. **Respaldar ahora** hace uno de
inmediato.

**Restaurar…** elige un respaldo. Entra cuando openDJ inicia la próxima vez,
así que ciérralo y ábrelo de nuevo. Cómo estaba todo antes se guarda
primero, como un respaldo "Before restore" en la carpeta de respaldos, y tus
sesiones en los servicios siguen iniciadas. **Cancelar** descarta una
restauración que todavía no ocurrió. La música y los archivos de samples no
son parte de un respaldo.

Un respaldo de otro equipo también sirve, incluso de otro sistema (de
Windows a Linux o a una Mac, y de vuelta). Configura primero tus carpetas de
música en el equipo nuevo. Cuando las carpetas del respaldo no existen,
openDJ conserva las de este equipo: la carpeta de música del mismo nombre, y
el mismo ajuste para Albums, Mixed Sets y las otras carpetas. Las pistas
bajo las carpetas antiguas se mueven con ellas, así que
`D:\Music\House\Song.mp3` pasa a ser `/home/you/Music/House/Song.mp3`. Las
pistas que todavía no encuentra aparecen en **Archivos faltantes** en Salud
de la biblioteca, donde **Buscar en una carpeta…** las encuentra por nombre.

## Trabajo en segundo plano

Mientras openDJ trabaja en segundo plano (analizando pistas, preparando
stems de alta calidad, sincronizando letras, o Salud de la biblioteca
escuchando y revisando tus archivos) aparece un anillo pequeño en el pie de
la ventana, que se llena a medida que avanza el trabajo. Haz clic en él para
ver el panel **Fondo**: cada tipo de trabajo con cuántas de cuántas, una
barra, el tiempo que falta y la pista en la que va. **Pausar** lo detiene en
la próxima pista (los stems de alta calidad y las letras, en segundos),
**✕** lo detiene, y **Hacer primero** pasa una pista en espera al frente,
para el pedido que necesitas listo ahora. **Pausar todo** pausa todo, y
sigue en pausa después de reiniciar hasta que lo reanudes. El anillo se pone
ámbar mientras todo está en pausa y muestra una marca de verificación verde cuando todo
terminó.

**Mientras suena un deck**, al pie del panel, dice qué hace el trabajo en
segundo plano durante un set: **Ir más lento** (un núcleo, descansando entre
pistas; los stems de alta calidad descansan entre partes de una pista, salvo
que un deck los esté esperando), **Pausar** (espera hasta que los decks se
detengan) o **Seguir**.

En la lista de pistas, un anillo pequeño **HQ** a la izquierda del título
muestra los stems de alta calidad de una pista: gris y llenándose mientras
se generan, cerrado cuando están listos (el punto gris del análisis toma su
lugar mientras la pista espera ser analizada). Una pista aún sin analizar
muestra una línea punteada tenue donde irá su mini forma de onda. La columna
**Stems** (clic derecho en el encabezado para mostrarla) dice en palabras
dónde están los stems de alta calidad de cada pista: **En espera**, el
porcentaje listo, **En pausa**, **Listos** o **Falló**.
