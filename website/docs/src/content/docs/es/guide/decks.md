---
title: Decks y mixer
---

Arrastra una pista del navegador a un deck para cargarla, o selecciónala y
presiona el botón **LOAD** de un controlador. También puedes arrastrar un
archivo de audio directamente desde Finder, el Explorador o tu gestor de
archivos a un deck: se carga ahí y se suma a tu biblioteca. (En Linux hace
falta una sesión X11; Wayland todavía no le pasa a openDJ los archivos
soltados.)

## Decks

En 2-Deck cada deck tiene, desde el borde exterior hacia adentro:

- **La columna de tempo**: arriba el % de tempo (haz clic para abrir el
  [panel de tempo](#panel-de-tempo-y-rango), con pasos finos), el fader de
  tempo y un **SYNC** angosto justo debajo. La marca 0 del lado exterior del
  fader lleva el tempo de vuelta al propio de la pista. El candado del lado
  interior es el [key lock](#tonalidades): lila mientras está activo, y un
  clic lo cambia.
- **Los pads**, con sus pestañas arriba (mira [Pads](pads.md)), y la caja de
  loop debajo (mira [Loops](looping.md)). En una ventana ancha cada deck
  muestra dos páginas de pads lado a lado.
- **El jog**, con **CUE** y **PLAY** debajo, junto al mixer. Arrastra por su
  borde para hacer bend del tempo, y desplaza sobre él para dar un empujón.
  Muestra el % de tempo, el BPM y el tiempo reproducido y restante. Haz clic
  derecho para **Vinyl**, **Slip** (mira
  [Slip, bend y censor](#slip-bend-y-censor)) y un **Editar BPM** rápido (/2,
  el BPM, ×2, Tap y el tipo de grid, que se guardan con **Aplicar**); mientras
  Slip está activo, su palabra aparece en la esquina superior derecha del jog.

Encima, la cabecera del deck muestra la portada, el título y el artista, el
tiempo restante y la tonalidad, con la forma de onda general de toda la
pista. Su altura es el pico de cada momento, con los agudos dibujados más
bajos, así que el bajo y los bombos destacan y el siseo y los hats quedan
pequeños. Haz clic en la vista general para saltar; al arrastrarla te mueves
sin reproducir lo que pasa.

Para vaciar un deck, apunta a su portada y haz clic en el pequeño **⏏** de la
esquina (el Mixer lo tiene al final de su barra de título). Funciona con lo
que tenga el deck: una pista, la Groove Box, el Looper, una entrada o el
Mixer. Solo se muestra cuando el deck no está sonando. El clic derecho en la
portada también tiene **Vaciar deck**, y <kbd>⇧</kbd> <kbd>⌥</kbd>
<kbd>←</kbd> / <kbd>→</kbd> vacían los decks 1 y 2. Si fue un error, haz
clic en **↺ Devolver** en el deck vacío: la pista vuelve donde estaba.

### Aspecto de la forma de onda

Haz clic derecho en el icono de forma de onda de la barra superior, o elige
**Ver › Apariencia de ondas…**. Arriba hay dos deslizadores: la
**Altura** de las formas de onda y su **Zoom** (cuántos segundos se ven a lo
ancho); haz doble clic en uno para volver a su valor predeterminado.
Debajo, las opciones de cada fila están lado a lado, a un clic cada una:

- **Tamaño**: **Completo** (el predeterminado) refleja las formas de onda
  respecto a su centro; **Mitad** las hace crecer desde el borde inferior,
  como en rekordbox. Se aplica tanto a las formas de onda grandes como a las
  vistas generales bajo los decks.
- **Estilo**:
  - **RGB** (el predeterminado): una sola forma, coloreada según dónde el
    sonido es más fuerte. Una fila **Color** debajo elige **Rojo-Ámbar** (el
    predeterminado: bajos rojo intenso, medios ámbar, agudos azul hielo) o
    **Rojo-Verde-Azul**. En las formas de onda grandes, un golpe destella en
    blanco cuando suena en todo el rango (el clic de un bombo), y el color se
    apaga hacia el gris a medida que el sonido se extingue, así cada golpe
    se distingue de su cola.
  - **3 bandas**: bajos, medios y agudos apilados en sus propios colores, con
    los bajos más anchos, como en rekordbox. Una fila **Color** debajo elige
    **Azul-Naranja** (los colores de rekordbox) o **Lila-Cian**.
  - **Stems**: cada stem (bombo, hi-hats, bajo, instrumentos, voces) en el
    color de su pad de stem, para que veas dónde entran las voces o dónde se
    va el bajo. Una fila **Diseño** debajo elige **En capas** (la
    predeterminada: la forma de onda de la pista cortada en una capa por
    stem, bombo y bajo al centro, voces y hi-hats por fuera) o **Dividido**
    (tres formas de onda pequeñas en las grandes: batería, música y voces;
    las vistas generales siguen apiladas). Una pista se muestra en RGB hasta
    que sus stems están listos.
  - **Mono**: un solo color, más tenue donde la pista es suave y más claro
    donde los agudos son fuertes (hi-hats, el chasquido de una caja), así
    lees el sonido solo por el brillo. Una fila **Color** debajo elige
    **Acento** (el predeterminado: tu color de acento, de Ajustes ›
    Apariencia), **Blanco** (de gris a blanco) o **Personalizado** (una de
    las muestras de acento, elegida en una fila de puntos debajo).
- **Aguja**: dónde queda la línea de reproducción en las formas de onda
  grandes. **Centro** (la predeterminada) muestra tanto de lo que ya sonó
  como de lo que viene; **Izquierda** la pone a un cuarto del ancho, así
  tres cuartos de la forma de onda muestran lo que viene.
- **Frases**: un interruptor para la barra de frases de colores a lo largo
  del borde inferior de las vistas generales y las banderas de frase en las
  formas de onda grandes (activado al principio). Es el mismo interruptor
  que **Ajustes › Apariencia › Frases**.
- **Letra**: un interruptor para la letra sincronizada de la pista, en cian,
  a lo largo del borde inferior de las formas de onda grandes (activado al
  principio).
- **EQ**: un interruptor (desactivado al principio) que hace que la forma de
  onda grande de cada deck siga sus perillas de EQ y sus botones de kill. Al
  bajar una perilla su banda se encoge en la forma de onda, y al subirla la
  banda crece; un kill quita la banda. Un contorno gris tenue conserva detrás
  la forma completa, para que veas dónde vuelve el bajo. La vista general
  conserva toda la pista. Con un mixer externo, las formas de onda se quedan
  como están.

En un grid cuyo tempo se mueve (Flexible, o con secciones de tempo), las
formas de onda grandes muestran el BPM donde cambia.

Los cambios se ven de inmediato y el menú sigue abierto, así que puedes
probarlos.

**Ajustes › Apariencia › Onda** tiene las mismas opciones de
**Estilo**, **Forma**, **Tamaño** y **Aguja** que el menú; los colores de
cada estilo se eligen en el menú.

**Ajustes › Apariencia › Onda › El tamaño sigue al gain**,
activado al principio, hace que la forma de onda grande de un deck sea más
alta o más baja cuando giras su perilla de ganancia. La vista general
conserva su altura.

**Ajustes › Apariencia › Onda › Calidad** está en **Auto** al
principio. **Baja** dibuja menos, para equipos cuyas formas de onda van a
saltos (casi siempre los que dibujan sin una tarjeta gráfica que funcione):

- sin la onda de cerca tomada del audio al acercar mucho el zoom,
- sin destellos blancos en los golpes en RGB,
- las formas de onda grandes a resolución estándar en pantallas de alta
  resolución,
- como máximo 60 cuadros por segundo en pantallas más rápidas.

**Auto** empieza en **Alta** y mide los cuadros de la ventana durante los
primeros diez segundos en que suena un deck. Si más de un cuadro de cada
veinte tarda más que un cuadro de 60 Hz (16.7 ms), cambia a **Baja** y desde
entonces empieza en **Baja** en ese equipo. En un equipo sin tarjeta gráfica
empieza en **Baja**. La **i** de la fila dice qué eligió Auto. Elige **Auto**
de nuevo para que vuelva a medir los cuadros, o **Alta** para dibujar siempre
todo.

### Zoom de la forma de onda

Las formas de onda grandes que se desplazan tienen veinte pasos de zoom de
5%, desde **5%** (unos 75 segundos a lo ancho, lo que dura una mezcla larga)
hasta **100%** (alrededor de un tercio de segundo, donde se ve cada ciclo del
bajo de un bombo). Empiezan en **40%**, diez segundos a lo ancho. Todas las
formas de onda grandes hacen zoom juntas, en todos los diseños, así los
beats quedan a la misma distancia en cada deck; las vistas generales bajo los
decks siempre muestran toda la pista.

- Gira la rueda del mouse o desliza en el trackpad sobre una forma de onda
  grande: hacia arriba acerca, hacia abajo aleja. El zoom sigue con suavidad
  y se asienta en el paso más cercano cuando paras.
- Usa la barra del borde de la forma de onda bajo el puntero (el lado
  opuesto al lápiz del grid), más ancha arriba: haz clic en el riel gris para
  llevar ahí el marcador lila, o arrastra el marcador hacia arriba y abajo.
- **⌘=** y **⌘−** (**Ctrl** en Windows y Linux) acercan y alejan un paso,
  **⌘0** vuelve a 40%. También están en **Ver** y en el menú de clic derecho
  de una forma de onda grande.
- En un controlador, mapea **Zoom waveform in**, **Zoom waveform out**,
  **Reset waveform zoom** o **Waveform zoom** (1 a 20).

El paso se muestra un momento sobre la forma de onda bajo el puntero (o la de
arriba). openDJ lo recuerda para la próxima vez. Los decks que tocan una
entrada, un instrumento o la Groove Box mantienen diez segundos a lo ancho.

### Altura de la forma de onda

Las formas de onda grandes tienen diez alturas, de **1** a **10**; **3** es
la habitual. Cada diseño recuerda la suya, así que unas formas de onda
altas en 2-Deck no hacen más alto 4-Deck.

- Arrastra la línea bajo las formas de onda: aparece un agarre lila cuando el
  puntero está sobre ella. Las formas de onda se estiran con el puntero y se
  asientan en la altura más cercana al soltar, con el número en el centro.
  Haz doble clic en la línea para volver a 3.
- Haz clic derecho en el icono de forma de onda de la barra superior y
  arrastra el deslizador **Altura de la forma de onda**: las formas de onda
  cambian de tamaño mientras arrastras y se asientan en la altura más cercana
  al soltar. Las teclas de flecha la mueven de a una altura.
- Haz clic derecho en una forma de onda grande y usa **−** y **+** bajo
  Altura.
- **⌥⌘↑** y **⌥⌘↓** (**Ctrl+Alt** en Windows y Linux) las hacen más altas o
  más bajas. También están en **Ver**.
- En un controlador, mapea **Taller waveforms**, **Shorter waveforms**,
  **Reset waveform height** o **Waveform height** (1 a 10).

La biblioteca siempre conserva espacio para unas cinco pistas. Cuando la
ventana es demasiado baja para la altura que elegiste, las formas de onda
muestran la más alta que quepa, y vuelven a crecer cuando crece la ventana.
Los decks nunca se encogen.

### Contador de beats

Junto al título, cuatro cuadrados se encienden de a un beat, para que veas
dónde va el compás: el primer beat de cada compás se enciende en blanco, los
demás en el color del deck. Las barras finas bajo ellos se llenan a lo largo
de cada grupo de cuatro compases, y las cuatro se ponen lilas en el último
compás antes de que empiece una frase nueva, así sabes que el cambio está a
un compás.

Junto a los cuadrados, la cuenta dice **frase.compás.beat** (por ejemplo
**3.2.1**: frase 3, compás 2, beat 1), y debajo **↓ 6 › DROP** dice que la
siguiente frase, un drop, empieza en 6 compases. Las frases salen del
[análisis de frases](music.md#phrases) de la pista; una pista sin frases se
cuenta en frases de ocho compases desde su primer compás. Si el beat 1 no cae
en el primer tiempo, el beat grid está corrido: haz clic en el lápiz de la
forma de onda y elige **Fijar primer tiempo** sobre un primer tiempo (mira
[Beat grids](music.md)).

Elige **Desactivado**, **Beats** (solo los cuadrados) o **Beats y frases** en
**Ajustes › Decks › Contador de beats**. Los canales de 4-Deck no lo
muestran.

En **2-Deck** el contador de frases está en la cabecera, entre el tiempo
restante y la tonalidad: los compases que faltan para la siguiente frase y
cuál es, en su color (por ejemplo **↓ 10 DROP**), sobre cuatro cuadrados que
se encienden de a un beat (el primer beat de cada compás en blanco, los
demás en el color de la frase que suena), con el número de beat al lado. Con
el contador en Beats, la cuenta regresiva se oculta. El contador se muestra y
se oculta junto con las frases de la vista general (**Mostrar/Ocultar** en
los colores de frase).

Bajo cada vista general de 2-Deck, la barra de frases nombra cada frase
(INTRO, DROP, BREAK…) en su color donde cabe el nombre; pasa el puntero por
la vista general para ver las demás. **Ajustes › Apariencia › Frases ›
Etiquetas de frases** elige qué dice cada bloque: **Desactivado**, **Tipo**
(el predeterminado, por ejemplo DROP), **Tipo + duración** (DROP 16, la
duración en compases; solo DROP donde no caben los dos) o **Duración** (16).
Las banderas en las formas de onda grandes siempre nombran la siguiente
frase. La frase que suena está rellena, y las que ya sonaron se atenúan.
Apunta a una frase para iluminarla, y haz clic para saltar a su inicio. En
un deck en pausa, mantén presionada una frase para oírla desde su inicio:
suena hasta que sueltas y luego vuelve al inicio, como al mantener un hot
cue.

### Medidor de fase

El medidor de fase está desactivado de forma predeterminada: actívalo en
**Ajustes › Decks › Medidor de fase**. Una franja fina bajo la vista general
muestra entonces qué tan alineados están los beats del deck con los del deck
master (mira **SYNC** más abajo para saber cuál es), como el medidor de fase
de un reproductor de club:

- La línea va de medio beat **EARLY** a medio beat **LATE**, con un marcador
  en los beats de este deck: a la derecha del centro cuando caen tarde (dale
  un empujón al jog hacia adelante), a la izquierda cuando caen antes. Su
  color dice qué tan cerca: verde ajustado (dentro de 10 ms), amarillo cerca
  (dentro de 35 ms), naranja corrido.
- **+1 BEAT** o **−1 BEAT** significa que los beats se alinean pero en el
  beat equivocado del compás: el primer tiempo del deck cae en el segundo
  beat del master, o en el cuarto.
- Las dos flechas son la guía de tempo: la encendida indica hacia dónde mover
  el fader de tempo del deck hasta que su BPM iguale al del master, y las dos
  se apagan cuando lo hace. Siguen el ajuste de dirección del fader de tempo.
- Una pista a la mitad o al doble del tempo del master cuenta como igualada.
- En el propio deck master la línea es gris y dice **MASTER**.

Con **SYNC** activado, el deck se queda en 0 ms; el medidor es para mezclar
de oído.

**PLAY**, **CUE** y **SYNC** muestran un contorno en el color del deck
mientras están activos. Haz **Shift-clic** y mantén PLAY mientras el deck
suena para el [censor](#slip-bend-y-censor).

Los efectos de los decks están en la [barra de FX](fx.md#the-fx-bar) bajo
ellos.

### Jam en un deck

Un deck puede tocar algo en vivo en lugar de una pista. Haz clic en **Jam**
en la barra lateral del extremo izquierdo (el icono de teclado) y arrastra
uno a un deck:

- Un kit de **Groove Box**: una caja de ritmos a tiempo con la mezcla (mira
  [Groove Box](groove-box.md)).
- Un **plugin de instrumento** que marcaste en **Ajustes › Instrumentos y
  plugins**, tocado con un teclado MIDI o con los pads **Teclado**. **ABRIR**
  en el deck abre su propia ventana para sus sonidos y presets (mira
  [Instruments](fx.md#instruments)).
- El **Looper**: cuatro capas que grabas a tiempo con la mezcla y reproduces
  (mira [Looper](#looper)).
- El **Micrófono**, de la entrada elegida en **Ajustes › Audio**.
- El **Mixer**: hasta ocho entradas aux de **Ajustes › Audio** (tocadiscos,
  una caja de ritmos, un teléfono, el mixer de otro DJ) sumadas en un solo
  deck. Los números del deck activan y desactivan cada entrada; una entrada
  nueva empieza desactivada. El fader del deck es el master del Mixer, y solo
  un deck a la vez tiene el Mixer.

Suena por el canal de ese deck, así que el EQ, el filtro, los efectos, el
fader y el crossfader funcionan sobre él. Si el deck tenía una pista, primero
se detiene y se saca. Una entrada suena en un deck a la vez: al soltarla
en otro deck se mueve ahí, y mientras un deck la tiene, su propio canal en el
panel MIC queda en silencio. La página Jam muestra en qué deck está cada uno.

La forma de onda que se desplaza dibuja lo que el deck toca mientras lo toca:
el sonido entra en la línea de reproducción y se aleja hacia la izquierda,
sin nada por delante. Las líneas de beat y los números de compás son los de
la pista que guía la mezcla (el líder de sync, o si no el primer deck que
toca una pista), así ves tu parte caer en sus beats. También se muestran las
frases de la pista que guía: una franja fina arriba en el color de cada
frase, que se adelanta a la línea de reproducción, y una bandera en cada
frase nueva, para que veas venir el drop y entres con tu parte en él.

En un deck que toca un plugin de instrumento, las notas que tocas se muestran
como barras en un rollo de notas sobre una copia tenue del sonido: una fila
por nota, ajustada a las notas tocadas a la vista, con las notas que siguen
sostenidas iluminadas hasta la línea de reproducción. Las filas de la escala
en la que toca el instrumento (su ajuste Scale, Auto o una escala elegida)
están teñidas.

En un deck de Groove Box, la forma de onda muestra ocho carriles de pasos,
con el bombo arriba, sobre una copia tenue del sonido. Los golpes que tocó se
alejan hacia la izquierda, y los que vienen se dibujan por delante de la
línea de reproducción como contornos, para que veas los siguientes compases
antes de que suenen. Los fills se dibujan en lila, y un groove que pones en
cola se muestra desde el siguiente compás.

En un deck de instrumento, el pequeño botón de deslizadores arriba a la
derecha de la forma de onda cambia a carriles de macros: las perillas de la
página que muestra el deck, dibujadas como líneas hasta la línea de
reproducción en toda la altura de la forma de onda, cada una en su color,
para que veas el movimiento de filtro que hiciste hace unos compases. Solo
las perillas que se movieron a la vista tienen línea. La lista justo después
de la línea de reproducción nombra las ocho con sus valores y colores, y
atenúa las que no se tocaron. Haz clic de nuevo en el botón para volver al
rollo de notas. Los carriles de macros solo están en 2-Deck; un deck de
Groove Box siempre muestra sus carriles de pasos.

Para volver a un deck de pistas, carga una pista en él, o presiona EJECT
mientras está detenido. openDJ recuerda qué toca cada deck para la próxima
vez.

### Looper

Arrastra **Looper** desde la lista **Jam** a un deck. En 2-Deck el deck
muestra cuatro capas, de dos en dos, con **▶ PLAY** y cuatro luces de beat
debajo. La cabecera muestra el tempo al que toca el Looper, y si está a
tiempo con la mezcla.

- **Desde** elige qué graba: **Mezcla** (la mezcla principal), **Mic**, **Aux**,
  **Instrumento** (el plugin de instrumento), **Aux 2** o **Aux 3**.
- **Compases** define cuánto dura una capa nueva: 1, 2, 4, 8 o 16 compases.
- Toca **● REC** en una capa para grabarla. Muestra **Próximo compás** hasta que
  empieza el siguiente compás, luego **Grabando**, y luego **▶ PLAY** con su
  duración cuando se completan los compases. Tocar una capa en un deck
  detenido inicia el deck.
- Toca una capa que suena para **Sobregrabar**: lo que entra se suma
  encima. Tócala de nuevo para volver a reproducir. Con **Luego sobregrabar**
  activado, una capa pasa directo a overdub cuando termina de grabar.
- **Capturar** pone los compases recién oídos en la primera capa vacía, aunque
  no estuvieras grabando. **Último** elige cuántos: 1, 2, 4 u 8 compases.
- Cada capa tiene **M** para silenciarla, una perilla de nivel y **×** para
  borrarla.
- **Deshacer** deshace la última grabación u overdub, y **Rehacer** la trae de
  vuelta. Mientras una capa espera el compás o graba, **Deshacer** la cancela.
- **▶ PLAY** bajo las capas las inicia todas juntas, y **■ STOP** las
  detiene.

Una capa guarda hasta unos 48 segundos, 16 compases a 80 BPM. Si lo que
eliges es más largo, el deck dice **Demasiado largo: elige menos compases.** Para
volver a un deck de pistas, suelta una pista en él.

## Slip, bend y censor

**SLIP** mantiene la pista a tiempo mientras juegas con ella. Haz clic
derecho en el jog y activa **Slip** (solo en 2-Deck): la palabra Slip aparece
entonces en lila en la esquina superior derecha del jog; haz clic en ella
para desactivar Slip. Mientras está activo, un scratch, un loop, un hot cue
mantenido, el reverse o una pausa se llevan el sonido, pero un cabezal
silencioso sigue avanzando, dibujado como una línea lila discontinua en las
formas de onda. Cuando el truco termina (sueltas el jog o el pad, terminas el
loop, apagas el reverse o presionas PLAY) la pista sigue desde esa línea, en
el beat y en la frase, como si hubiera seguido sonando. En modo slip, un hot
cue suena solo mientras lo mantienes. SLIP parpadea mientras la pista está
retenida en otro punto; desactivarlo entonces también trae la pista de
vuelta. Slip solo funciona en un deck que está sonando: en un deck en pausa,
el scratch busca un punto como siempre. Suelta un jog que gira en modo slip
(un back-spin) y el deck sigue al jog hasta que deja de girar, y luego sigue
desde la línea.

El **scratch** sigue tu mano de cerca. openDJ suaviza el jog de un
controlador como lo hace Mixxx cuando sostienes el disco o lo empujas a
velocidad constante, para que el sonido no tiemble. Cuando tu mano cambia de
velocidad rápido, como en un baby scratch, toma el control un filtro más
rápido, para que el disco no se quede atrás: unos 10 ms detrás de tu mano,
donde el suavizado de Mixxx por sí solo queda unos 26 ms detrás. El búfer de
audio (Ajustes › Audio) se suma a eso, así que un búfer más pequeño se siente
todavía más ajustado.

El **modo Vinyl** (Ajustes › Decks) decide qué hace tocar la parte superior
del jog de un controlador. Activado (el predeterminado), agarra el disco para
que puedas hacer scratch. Desactivado, la parte superior hace bend del tempo
como el borde, así que rozar el jog no detiene la pista, como el modo CDJ en
un reproductor Pioneer. El DDJ-400, DDJ-FLX4, DDJ-FLX6 y DDJ-FLX10 lo siguen,
y el botón VINYL propio de un controlador lo sigue cambiando para su deck.

El **pitch bend** alinea de oído el beat de un deck: suena un poco más rápido
o más lento mientras haces bend y vuelve cuando paras. Gira el borde del jog
de un controlador, o arrastra por el borde del jog en pantalla. En el
teclado, mantén <kbd>W</kbd> o <kbd>E</kbd> para hacer bend del deck 1 más
lento o más rápido, y <kbd>U</kbd> o <kbd>I</kbd> para el deck 2.
<kbd>←</kbd> y <kbd>→</kbd> hacen bend del deck que iniciaste último, el que
estás mezclando, mientras el navegador no tenga las teclas (presiona
<kbd>Esc</kbd> para quitárselas). El borde de todos los controladores hace
bend del tempo así, incluidos los mapeos que vienen de Mixxx, y **SHIFT** +
jog busca dentro de la pista.

La **sensación del jog** se ajusta para cada controlador en las **Opciones**
del [Editor de controladores](controllers.md): **Pitch bend** (Fine, Normal,
Strong) define cuánto cambia el tempo el borde, y **Scratch** (Loose, Normal,
Tight) qué tan de cerca sigue el disco a tu mano. Tight responde antes en
cortes rápidos; Loose es más suave en empujes largos.

El **censor** reproduce el deck hacia atrás mientras lo mantienes, y luego
sigue como si hubiera sonado hacia adelante, para tapar una palabra. Haz
Shift-clic y mantén PLAY mientras el deck suena, o mantén SHIFT y PLAY en el
DDJ-FLX4.

## Panel de tempo y rango

Haz clic en el % de tempo de un deck (sobre el fader de tempo en 2-Deck,
junto a SYNC en 2 decks básico, bajo el BPM en un canal de 4-Deck) para abrir
su menú de tempo. En 2-Deck y 2 decks básico tiene dos lados:

- **Tempo**: el BPM y el % de tempo, el fader de tempo de lado con **−** y
  **+** finos, **Key lock**, **Rango** y **Restablecer** (de vuelta al tempo propio
  de la pista).
- **Editar BPM**: el BPM propio de la pista, para cuando el beat grid está mal.
  **/2** y **×2** lo dividen a la mitad o lo duplican, haz clic en el número
  para escribir uno, y **Tap** lo fija mientras marcas el pulso (la tecla T
  también). **Grid** elige **Auto** (sigue la música donde su tempo deriva),
  **Fijo** (un solo BPM) o **Flexible** (conserva cada ancla). Los cambios
  esperan a **Aplicar**; **Restablecer** vuelve a poner el grid que encontró el
  análisis. Los mapeos de controlador personalizados pueden fijar el BPM de
  una pista con **beats_set_bpm** (por ejemplo `124`).

En 4-Deck el menú tiene **KEY LOCK**, **QUANTIZE** y **Restablecer**.

**Rango** muestra cuánto llega el fader de tempo hacia cada lado, y un clic
lista los rangos: **4%**, **6%**, **8%**, **10%**, **16%**, **24%**, **50%** y
**100%**, con el actual marcado. El rango nuevo se aplica a ese deck de
inmediato y el tempo se queda donde está: el fader se mueve para coincidir, o
va a su extremo cuando el tempo no cabe en el rango nuevo. **Ajustes › Decks
› Rango del fader de tempo** define el rango con el que empieza cada deck, y
cambiarlo ahí también cambia igual el rango de todos los decks. Los mapeos de
controlador personalizados pueden fijar el rango de un deck del mismo modo
con **rate_range_set** (por ejemplo `0.16` para 16%); **rateRange** sigue
siendo el control de rango sin procesar de Mixxx.

## Sync y quantize

**SYNC** está bajo el fader de tempo. Se queda activo mientras está
encendido: el deck sigue el tempo del deck **master** y mantiene sus beats al
paso, a la mitad o al doble del tempo cuando eso queda más cerca. Presiónalo
de nuevo para soltarlo. Haz **Shift-clic** en SYNC para igualar el tempo y el
beat una vez, sin quedar sincronizado, como hace SYNC en VirtualDJ.

openDJ elige el deck master que siguen los decks sincronizados; no hay un
botón para eso:

- **Un deck sonando:** ese deck es el master. SYNC en otro deck lo fija al
  que suena.
- **Dos decks sonando:** el deck en el que presionas SYNC sigue, y el otro
  pasa a ser el master.
- **Ningún deck sonando:** presionar SYNC en un deck hace master al otro.
- **El master se detiene:** el master pasa a un deck que sigue sonando, o a
  un deck que empieza o carga una pista.

El **☰** de la esquina sobre la columna lateral de los pads tiene
**Quantize** (mira más abajo) y las ayudas de **Igualar**, que cambian para
todos los decks:

- **Igualar BPM** iguala el tempo de una pista nueva al del deck que suena
  cuando se carga.
- **Igualar tonalidad** iguala su tonalidad al cargar.
- **Sync al reproducir** sincroniza un deck una vez cuando presionas play, si no
  está ya sincronizado.

Los mismos interruptores están en **Ajustes › Decks**, junto con **Key lock
activo al inicio**, que activa el key lock en cada pista que cargas.

Haz **clic derecho en SYNC**, o abre el **☰** de los pads, para el
**quantize**. Mientras está activo, los cues y loops se marcan en el beat, y
play, CUE, los hot cues y los saltos caen al paso del otro deck que suena. El
mismo menú define el paso: **1/16**, **1/8**, **1/4**, **1/2** o **1** beat,
o **4** para caer en el mismo beat del compás. Los cues y loops se ajustan
como máximo a un beat. Un pad de hot cue o de loop guardado presionado más
cerca del paso que viene lo espera en lugar de adelantarse al master; el
audio actual sigue sonando hasta entonces. **Ajustes › Decks › Quantize**
define si el quantize empieza activado en todos los decks.

## Tonalidades

El **key lock** es el candado junto al fader de tempo: mientras está lila,
mover el fader conserva la tonalidad de la pista. Está activado desde el
inicio; haz clic en el candado (o clic derecho en el fader de tempo) para
desactivarlo y activarlo (**Ajustes › Decks › Key lock activo al inicio**
define cómo empiezan los decks). Bajo la tonalidad del deck, **‹** y **›** la
desplazan de a un semitono, y hacer clic en la tonalidad cambia todas las
tonalidades de openDJ entre números Camelot (8A) y notas (Am).

**KEY**, entre las flechas, desplaza el deck hasta dos semitonos para que
mezcle con el otro deck, con el key lock activado: la misma tonalidad si
puede, si no su relativa o un número vecino con la misma letra, si no un
número vecino con la otra letra (8A con 9B), primero el desplazamiento más
pequeño. Una pista que ya mezcla se queda como está. KEY se queda lila
mientras dura el desplazamiento; presiónalo de nuevo para volver a la
tonalidad propia de la pista.

La lista de pistas muestra en lila las tonalidades que mezclan con la pista
que suena. **Ajustes › Decks › Mezcla por tonalidad** elige cuáles cuentan:

- **Armónica** (4 tonalidades): el mismo número Camelot, o el número
  siguiente hacia arriba o abajo con la misma letra. 8A mezcla con 8A, 8B, 7A
  y 9A.
- **Aproximada** (6 tonalidades): la letra no importa, así que 7B y 9B también
  mezclan con 8A. Esto es
  [fuzzy keymixing](https://www.digitaldjtips.com/fuzzy-keymixing-the-new-way-to-dj/).

Una tonalidad a un semitono de mezclar lleva un pequeño **+1** o **−1** en un
lila más tenue. Con **Igualar tonalidad al cargar** (Desactivado, ±1 o ±2
semitonos, ±1 de forma predeterminada), una pista cargada mientras otro deck
suena se desplaza esa cantidad, con el key lock activado, para que mezcle. En
±2, las tonalidades a dos semitonos se marcan **+2** o **−2** en gris.

Un deck que suena en una tonalidad desplazada muestra una etiqueta rellena
junto a su tonalidad: **+1** o **+2** naranja cuando sube, **−1** o **−2**
azul cuando baja.

## Restablecer al cargar

Cargar una pista devuelve su deck a lo normal, para que los ajustes de la
pista anterior no se arrastren. En **Ajustes › Decks**, bajo **Restablecer al
cargar**, cada uno de estos se puede desactivar (todos empiezan activados):

- **Efectos**: los efectos del deck se apagan. Sus beats y su dry/wet quedan
  como los dejaste. Un efecto que también suena en la mezcla principal o en
  otro deck que suena, como un Beat FX compartido, sigue.
- **EQ y filtro**: EQ, kills, filtro y sculpt vuelven al centro.
- **Gain**: la perilla de ganancia vuelve a 0 dB (o a la ganancia propia
  de la pista, si su información define una). La ganancia automática sigue
  nivelando cada pista.
- **Tempo**: el fader de tempo vuelve a 0%, así la pista empieza a su propio
  BPM. Un deck sincronizado igual toma el tempo que sigue.

Una perilla o un fader de un controlador no puede volver solo. **Controller
Mode**, en el mismo lugar, dice qué hace el restablecimiento con la ganancia,
el EQ, el filtro y el tempo cuando tu controlador tiene uno para ellos:

- **Follow** (al empezar): el control toma la posición de la perilla o del
  fader, así responde en cuanto lo tocas y la pantalla muestra lo que pusieron
  tus manos. Los controles que tu controlador no tiene se restablecen igual.
- **Reset**: el control vuelve a lo normal en pantalla, y la perilla no hace
  nada hasta que la giras pasando por ese punto. Una marca pequeña en la
  pantalla muestra dónde está la perilla mientras tanto.

openDJ sabe dónde está una perilla una vez que se movió desde que conectaste
el controlador; hasta entonces se restablece.

## Preguntar antes de salir

Cerrar la ventana de openDJ, o elegir **Salir** en el menú o con su tecla,
pregunta primero cuando salir detendría algo: un deck sonando, o una
grabación o transmisión en curso. **Cancelar** es la opción predeterminada,
así que presionar Retorno o Esc por error mantiene el set en marcha.

Elige cuándo pregunta en **Ajustes › Ayuda y privacidad**, bajo **Preguntar
antes de salir**: **Mientras suena o al aire** (al principio), **Siempre** o
**Nunca**.

## Mixer

Entre los decks, cada canal tiene cuatro perillas por su lado exterior, su
ganancia, y un fader de canal junto al medidor de nivel principal. Bajo los
faders están los botones **CUE** de audífonos y el crossfader.

El menú sobre los medidores elige qué hacen las cuatro perillas:

- **EQ**: agudos, medios y bajos, y la perilla de filtro de
  [Color FX](fx.md#color-fx), en la que haces clic derecho para elegir el
  Color FX.
- **STEMS**: el nivel de cada [stem](stems.md).
- **Esculpir**: un pasa-bajos, una banda de sculpt con su frecuencia y su corte
  o realce, y un pasa-altos, al estilo del Model 1 de PlayDifferently.

Las perillas de EQ de un controlador siguen la misma elección.

Deja el puntero sobre una perilla de EQ, ganancia o stem y su etiqueta
muestra el nivel en dB, en el color de la banda. Sobre la perilla de filtro
muestra el lado y cuánto está girada, como **LP 38%** (pasa-bajos) o **HP
20%** (pasa-altos).

**Curva del crossfader** (Ajustes › Mixer): **Suave** para mezclas,
**Lineal**, o **Scratch**, donde los dos lados suenan a nivel completo hasta
el final mismo. Con Scratch, **Punto de corte** define qué tan cerca del extremo se
abre del todo un lado: 0.5%, 1%, 2% (el predeterminado, menos de un milímetro
en la mayoría de los controladores) o 5% del recorrido del crossfader.

**El crossfader** se puede desactivar, para que ya no atenúe ningún lado: haz
clic derecho en él, o usa **Ajustes › Mixer**.

## Master, audífonos y micrófono

La perilla a la derecha de la barra superior es el nivel master, con los
medidores izquierdo y derecho al lado; el reloj tiene su propia píldora
después. Haz clic en el ▾ al final de la píldora del master, o clic derecho
en la perilla, para abrir los niveles de salida: **Master**, **Phones**,
**Booth** y **Cue / Mix**, que mezcla el cue y la salida principal en los
audífonos. **Room EQ** muestra su preset mientras hay uno activo, y **Configuración**
lo abre. El interruptor **Link** se describe en [Ableton Link](link.md).
**Ajustes de audio…** abre las salidas en Ajustes. Los niveles se conservan
entre sesiones.

Haz clic en **Mic** para activar el micrófono. Haz clic derecho para abrir el
panel del micrófono, con **ON**, un nivel y una ranura **MIC FX** propia, que
los efectos de los decks nunca tocan. Las entradas auxiliares suenan en un
deck desde la fuente **Jam**. Elige las entradas en **Ajustes › Audio**:
**+** bajo las entradas agrega una segunda y una tercera entrada auxiliar, y
cada entrada auxiliar toma un par de canales (estéreo) o uno (mono).

**Si el dispositivo de sonido desaparece** (una interfaz de audio
desconectada, o un dock desenchufado), los decks se detienen donde están y
siguen utilizables: puedes cargar, poner cue y buscar, y un mensaje dice qué
pasó. openDJ vuelve a sonar por ese dispositivo en cuanto regresa, o elige
otro en **Ajustes › Audio**.
