---
title: Instalar
---

Descarga openDJ desde la [página de descargas](https://opendj.app/#download) o
desde la [última versión en GitHub](https://github.com/openwave-studio/opendj/releases/latest).
Esa es la versión **estable**, y se actualiza sola.

Para probar correcciones antes de que lleguen a una versión, la
[compilación nightly](https://github.com/openwave-studio/opendj/releases/tag/nightly)
se genera cada noche con el código más nuevo. Está menos probada y no se
actualiza sola: descárgala de nuevo para tener una más reciente.

openDJ se muestra en el idioma de tu equipo cuando hay una traducción. Para
elegirlo tú, ve a **Ajustes › Apariencia › Tema › Idioma**.

## macOS

Apple Silicon e Intel, macOS 11 o posterior.

1. Descarga `openDJ-…-macos.zip`.
2. Descomprímelo y mueve **openDJ** a Aplicaciones.

La app está firmada y notarizada por Apple, así que se abre como cualquier
otra, y ofrece las versiones nuevas al iniciar.

## Linux

x86_64, o ARM64 (experimental), con glibc 2.36 o posterior (Debian 12+,
Ubuntu 24.04+, Mint 22+, Fedora 37+). openDJ necesita la biblioteca cliente
de PipeWire, ALSA y un controlador Vulkan, que la mayoría de los escritorios
ya tienen. Donde corre PipeWire, Ajustes › Audio lista cada una de sus
salidas y entradas por nombre, compartidas con tus otras apps; las tarjetas
de sonido directas aparecen después bajo **ALSA:**, para cuando openDJ debe
tener una tarjeta para sí solo.

- **.deb o .rpm:** descarga `opendj_…_amd64.deb` (Debian, Ubuntu, Mint,
  Pop!_OS) u `opendj-…x86_64.rpm` (Fedora, openSUSE) y ábrelo con tu centro
  de software, o ejecuta `sudo apt install ./opendj_…_amd64.deb` /
  `sudo dnf install ./opendj-…x86_64.rpm`. Los controladores Traktor Kontrol
  funcionan entonces sin configuración extra, y openDJ ofrece cada paquete
  nuevo.
- **AppImage:** descarga `openDJ-…-x86_64.AppImage`, hazlo ejecutable con
  `chmod +x` y ejecútalo.
- **Tarball:** descarga `opendj-…-linux-x86_64.tar.gz`, descomprímelo donde
  quieras y ejecuta `bin/opendj`.

En un equipo ARM64 (Asahi Linux en un Mac con Apple Silicon, una Raspberry
Pi 5, una laptop ARM), usa los mismos archivos con `arm64` o `aarch64` en
lugar de `amd64` o `x86_64`. Son experimentales: se compilan igual pero aún
no se probaron en hardware, así que por favor
[cuéntanos](https://github.com/openwave-studio/opendj/issues) cómo funcionan.

## Windows

Windows está en vista previa desde openDJ 0.4: Windows 10 u 11 de 64 bits.

- **Instalador:** descarga `openDJ-…-windows-x64-setup.exe` y ejecútalo.
  Instala openDJ solo para tu usuario (no requiere administrador), lo agrega
  al menú Inicio, y desde entonces openDJ se actualiza solo.
- **Portable:** descarga `opendj-…-windows-x64.zip`, descomprímelo donde
  quieras y ejecuta `openDJ.exe`. No se actualiza solo.

Las compilaciones aún no están firmadas, así que en el primer inicio Windows
muestra "Windows protegió su PC". Haz clic en **Más información** y luego en
**Ejecutar de todas formas**.

En Ajustes › Audio, elige un controlador **ASIO** si tu controlador o
interfaz de audio tiene uno, para la menor latencia. Un dispositivo ASIO
conectado después de iniciar openDJ aparece cuando presionas **Actualizar
dispositivos** ahí. Windows deja que solo una app use un controlador MIDI a
la vez, así que cierra cualquier otra app de DJ antes de iniciar openDJ.

## Primer inicio: el recorrido guiado

La primera vez que openDJ se abre, un recorrido guiado corto lo configura
contigo. Puedes saltarte cualquier paso.

1. **Sonido:** elige dónde suenan el master (tus altavoces) y los audífonos,
   y reproduce un tono de prueba en cada uno. Un controlador con tarjeta de
   sonido propia, como el DDJ-FLX4, es un dispositivo aparte: elígelo para
   ambos, en los canales 1 y 2, y 3 y 4.
2. **Controlador** (solo cuando hay uno conectado): openDJ muestra qué mapeo
   usa. Presiona un botón o mueve una perilla y el recorrido avisa que lo
   escuchó.
3. **Tu música:** agrega tus carpetas de música. Si openDJ encuentra la
   biblioteca de otra app de DJ, como la de VirtualDJ, ofrece traerla.
4. **Tu primera mezcla:** una lección práctica con dos pistas de
   demostración. Cambia al diseño de 2 decks, marca cada control por turno y
   espera a que lo uses, en pantalla o en tu controlador: cargar, play y
   cue, escuchar en los audífonos, sync, entrar con la segunda pista usando
   su fader y su EQ, y luego un cambio de bajos.

**Ayuda › Hacer el recorrido** lo ejecuta de nuevo, y **Ayuda › Parte del
recorrido**, una de sus partes. Si usaste openDJ antes de que existiera el
recorrido, se ofrece una vez en un aviso bajo la barra superior.

## Tutoriales

**Ayuda › Tutoriales** tiene lecciones prácticas cortas que funcionan igual,
de unos minutos cada una: **Loops**, **Usar FX**, **Filtrar pistas**,
**Automix** y, con uno conectado, el **DDJ-FLX4**. Cada una marca los
controles reales y espera a que los uses; la ✕ del aviso sale en cualquier
paso y devuelve el diseño. Una ✓ marca las que terminaste, y el último aviso
enlaza a esa parte de esta guía.
