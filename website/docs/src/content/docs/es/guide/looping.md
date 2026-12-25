---
title: Loops
---

Un loop repite un tramo de la pista una y otra vez, al beat, para que puedas
mantener un groove mientras preparas la siguiente pista, o alargar una intro
o un outro. Los loops caen sobre el beat grid, así que la pista necesita
primero un tempo (lo recibe la primera vez que se carga; mira
[When tracks are analysed](music.md#when-tracks-are-analysed)).

## Los controles de LOOP

En 2-Deck los controles de loop están bajo los pads, en una caja: IN y OUT,
y luego la duración del loop. La caja mantiene el mismo ancho sea cual sea la
duración.

- **La duración del loop**, a la derecha de la caja, por ejemplo **4**.
  Presiónala para empezar un loop de esa cantidad de beats desde donde suena
  la pista; se pone verde mientras suena el loop. Presiónala de nuevo para
  salir del loop y seguir.
- **‹** y **›**, a cada lado, dividen la duración a la mitad y la duplican,
  desde 1/32 de beat hasta 512 beats. Mientras suena un loop, también
  dividen o duplican ese loop.
- **IN** y **OUT** hacen un loop de cualquier duración. Presiona **IN** donde
  debe empezar (se ilumina en gris mientras la forma de onda marca el loop) y
  luego **OUT** donde debe terminar. El loop suena de inmediato, en lila.

En 4-Deck la barra de cada canal tiene el loop automático (‹ duración ›)
junto a PLAY, CUE y el cue de audífonos; IN y OUT están en los controladores
y en 2-Deck.

Con [quantize](decks.md#sync-y-quantize) activado, IN, OUT y el inicio de
un loop se ajustan al beat más cercano.

## Pads de beat loop

La página de pads **BEAT LOOP** tiene un loop de cada duración, como en el
DDJ-FLX4: **1/4**, **1/2**, **1**, **2**, **4**, **8**, **16** y **32** beats.
Presiona un pad para hacer el loop, y presiónalo de nuevo (u otro) para salir
o cambiarlo. Mira [Pads](pads.md) para saber cómo abrir una página.

## Loop rolls

Un loop roll solo repite mientras mantienes el pad presionado. Al soltarlo,
la pista sigue desde donde habría estado si nunca hubiera entrado en loop,
así que la mezcla se mantiene en frase. Haz clic derecho en una pestaña de
pads y elige **LOOP ROLL** para poner la página ahí. Sus pads van de **1/16**
a **8** beats; los rolls cortos hacen tartamudeos y subidas.

## Loops guardados

Un loop que traes de VirtualDJ, o uno guardado en un hot cue, se muestra en
su pad de hot cue con un signo de loop en lugar de la marca de play. Al
presionarlo, salta al loop y lo reproduce.

## Teclado y controladores

- openDJscript tiene `loop 4` (o cualquier duración) y `loop_exit`, así que
  puedes poner loops en teclas en **Ajustes › Controladores › Teclado** (mira
  [Keyboard shortcuts](shortcuts.md)).
- En un DDJ-FLX4, **LOOP IN** y **LOOP OUT** marcan un loop, **RELOOP/EXIT**
  empieza un loop de la duración actual o sale de uno, y los botones
  **CUE/LOOP CALL** lo dividen a la mitad y lo duplican. Mira
  [DDJ-FLX4](controllers/ddj-flx4.md).
