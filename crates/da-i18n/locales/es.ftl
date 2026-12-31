# Los textos en español de la interfaz. Cada mensaje de en.ftl también está aquí (lo
# comprueba una prueba). Donde el juego original tiene un término, se usa ese término (por
# ejemplo «Repetir Historia»).

language-automatic = Automático ({ $language })
language-name-en = English
language-name-es = Español

## Dialogs

dialog-new-game-title = ¿Nueva Partida?
dialog-new-game-body = Tu partida se guarda automáticamente. Para seguir con ella más tarde, usa Cargar Partida.
dialog-new-game-change = El juego cambia a { $new }. Tu partida de { $old } se guarda automáticamente. Para seguir con ella más tarde, usa Cargar Partida.
dialog-game = Juego
dialog-game-in-play = Es el juego actual
dialog-game-last-played = Última vez: { $day } { $month ->
    [1] ene
    [2] feb
    [3] mar
    [4] abr
    [5] may
    [6] jun
    [7] jul
    [8] ago
    [9] sept
    [10] oct
    [11] nov
   *[12] dic
}
dialog-world-size = Tamaño del mundo
dialog-seed = Semilla del mundo
dialog-seed-note = La misma semilla y el mismo tamaño crean el mismo mundo. Bórrala para tener un mundo como lo crea el juego original.
dialog-seed-empty = Ninguna
dialog-start-new-game = Empezar Nueva Partida
dialog-start-game = Empezar { $game }
dialog-cancel = Cancelar
dialog-close = Cerrar
dialog-save-link = Guardar Partida…
dialog-open-link = Cargar Partida…
dialog-save-title = Guardar Partida
dialog-save = Guardar
dialog-cannot-save = Ahora no puedes guardar. El juego solo guarda mientras el héroe está vivo y juega: no durante un texto, un cambio de zona ni el final de la partida. Cierra este diálogo e inténtalo más tarde.
dialog-open-title = Abrir Partida
dialog-no-journal-title = Diario no disponible
    .yoda = Holocrón de datos no disponible
dialog-no-journal-body = La partida se ha abierto. El archivo no tiene diario porque lo guardó el juego original. El diario empieza vacío.
    .yoda = La partida se ha abierto. El archivo no tiene holocrón de datos porque lo guardó el juego original. El holocrón empieza vacío.
dialog-continue = Continuar
dialog-story-complete-kicker = Historia completada
dialog-story-complete-title = ¡Enhorabuena!
dialog-score-note = Puntuación de esta partida
dialog-your-games = Tus partidas
dialog-games-won = Ganadas
dialog-games-lost = Perdidas
dialog-score = Puntuación
dialog-high-score = Mejor
dialog-last-score = Última
dialog-new-game = Nueva Partida
dialog-replay-story = Repetir Historia
dialog-game-over = Fin de la partida
dialog-game-over-title = El héroe ha muerto
dialog-game-over-body = Empieza una Nueva Partida o repite esta historia en un mundo nuevo con el mismo objetivo.
dialog-help = Ayuda
dialog-about = Acerca de
dialog-game-message = Mensaje del juego
dialog-paused = Pausa
dialog-resume = Reanudar
dialog-items = Objetos
dialog-map = Mapa
    .yoda = Localizador
dialog-journal = Diario
    .yoda = Holocrón de datos
dialog-options = Opciones
dialog-no-items = Aún no tienes ningún objeto.
dialog-quit-title = ¿Salir del Juego?
dialog-quit-body = Tu partida se guarda automáticamente. Sigue cuando abras la aplicación de nuevo.
dialog-quit = Salir
dialog-game-files = Archivos del juego
dialog-change-files = Cambiar archivos…
dialog-replay-title = ¿Repetir la Historia?
dialog-replay-body = Empieza un mundo nuevo con el mismo objetivo. Tu partida se guarda automáticamente. Para seguir con ella más tarde, usa Cargar Partida.
dialog-back-to-menu = Volver al menú
world-size-small = Pequeño
world-size-small-note = El mundo más pequeño
world-size-middle = Mediano
world-size-middle-note = El tamaño normal
world-size-large = Grande
world-size-large-note = El mundo más grande

## Options

options-title = Ajustes
options-language = Idioma
options-close = Cerrar los ajustes
options-tab-sound = Sonido
options-tab-game = Juego
options-tab-controls = Controles
options-volume-overall = Volumen general
options-volume-music = Música
options-volume-effects = Efectos
options-difficulty = Dificultad de los combates
options-difficulty-easy = Fácil
options-difficulty-hard = Difícil
options-speed = Velocidad del juego
options-speed-slow = Lento
options-speed-fast = Rápido
options-world = Mundo
options-copy-seed = Copiar semilla
options-seed-copied = Semilla copiada
options-seed-of-world = Semilla de este mundo: { $seed }
options-no-seed = Esta partida no tiene semilla: no empezó en un mundo nuevo.
options-changes = Mejoras
options-smooth-movement = Movimiento suave
options-smooth-movement-note = Mueve al héroe con suavidad de casilla en casilla, entre dos ticks. El original mueve al héroe por casillas enteras, así que el héroe se ve hasta un tick después del estado del juego.
options-complete-animations = Animaciones completas
options-complete-animations-note = Muestra un fotograma de andar en cada tick en el que el héroe avanza una casilla: los dos fotogramas de andar se alternan. El original muestra el fotograma de pie en uno de cada dos pasos.
options-cheats = Trucos
options-cheats-note = Úsalos aquí, o abre el localizador y escribe la palabra con un teclado.
options-cheat-goyoda-note = El héroe no puede sufrir daño, pero tampoco se puede curar. Sigue activo hasta que lo desactives o salgas del juego.
options-cheat-gojedi-note = Añade estos objetos al inventario: { $items }.
options-cheat-gojedi-use = Añadir objetos
options-link-save = Guardar…
options-link-open = Cargar…
options-link-quit = Salir
options-no-gamepad = Sin mando
options-unknown-gamepad = mando desconocido
options-connected = Conectado: { $name }
options-button-symbols = Botones
options-generic-gamepad = Genérico
options-same-control = El mismo control que: { $actions }
options-reset-all = Restablecer todo
options-soundfont-loading = Cargando la SoundFont…
options-soundfont-failed = No se puede cargar la SoundFont: { $error }
options-unknown-key = El juego no puede usar esta tecla. Pulsa otra tecla.
options-press-key = Pulsa una tecla…
options-press-button = Pulsa un botón…
options-wait-stop = Pulsa { $key } para parar.
options-wait-time = { $seconds ->
    [one] También se para sola en 1 segundo.
   *[other] También se para sola en { $seconds } segundos.
}
options-wait-keyboard = Usa un teclado conectado a este dispositivo.
options-wait-gamepad = Usa un mando conectado a este dispositivo.
options-add-key = Añadir una tecla
options-add-button = Añadir un botón
options-no-key = Sin tecla
options-no-button = Sin botón
options-lost-key = Sin tecla. Elige una aquí.
options-lost-button = Sin botón. Elige uno aquí.
options-lost-both = Sin tecla ni botón. Elígelos aquí.
options-still-gamepad = Todavía puedes { $purpose } con el mando.
options-still-keyboard = Todavía puedes { $purpose } con el teclado.
options-always = siempre
options-always-note = En los ajustes y en todos los menús, las flechas, { $enter }, { $escape }, la cruceta, { $ok } y { $back } funcionan siempre, aunque los cambies para el juego.
options-remove-control = Quitar { $control }
options-reset = Restablecer
options-done = Hecho
options-undo = Deshacer
options-other-use = { $control } ya tiene otro uso
options-other-use-key = También es la tecla para { $purpose }.
options-other-use-button = También es el botón para { $purpose }.
options-move-here = Mover aquí
options-another-key = Usar otra tecla
options-another-button = Usar otro botón
options-moved-key = { $control } es ahora la tecla para { $purpose }.
options-moved-button = { $control } es ahora el botón para { $purpose }.
options-reset-question = ¿Restablecer esta acción?
options-reset-controls = { $count ->
    [one] Su control original es { $controls }.
   *[other] Sus controles originales son { $controls }.
}
options-controls-and = { $first } y { $second }
options-reset-all-question = ¿Restablecer todos los controles?
options-reset-all-note = { $count ->
    [one] 1 acción recupera sus teclas y botones originales.
   *[other] { $count } acciones recuperan sus teclas y botones originales.
}
options-no-controls = { $count ->
    [one] 1 acción no tiene controles
   *[other] { $count } acciones no tienen controles
}
options-no-controls-note = { $count ->
    [one] No tiene tecla ni botón, así que no puedes hacerla en el juego.
   *[other] No tienen tecla ni botón, así que no puedes hacerlas en el juego.
}
options-keep-controls = { $count ->
    [one] Dejarla así
   *[other] Dejarlas así
}
options-remote-note = Los botones del Siri Remote no se pueden cambiar. Conecta un mando para elegir sus botones.
options-column-action = Acción
options-column-keyboard = Teclado
options-column-gamepad = Mando
options-binding-none = ninguno
common-back = Atrás

## The actions of the controls

action-walk = { $direction ->
    [up-right] andar arriba a la derecha
    [right] andar a la derecha
    [down-right] andar abajo a la derecha
    [down] andar hacia abajo
    [down-left] andar abajo a la izquierda
    [left] andar a la izquierda
    [up-left] andar arriba a la izquierda
   *[up] andar hacia arriba
}
action-select-item = elegir el objeto { $number } del inventario
action-interact = hablar, usar, siguiente texto
action-attack = atacar, coger un objeto encontrado
action-push = mantener para empujar y tirar
action-close-dialog = cerrar un texto o el diario
    .yoda = cerrar un texto o el holocrón de datos
action-journal = abrir el diario
    .yoda = abrir el holocrón de datos
action-map = abrir el mapa del diario
    .yoda = abrir el localizador del holocrón de datos
action-options = abrir los ajustes
action-help = abrir la ayuda
action-pause = pausar o seguir
action-previous-item = elegir el objeto anterior
action-next-item = elegir el objeto siguiente
action-use-item = usar en el héroe el objeto elegido
action-scroll-up = desplazar hacia arriba
action-scroll-down = desplazar hacia abajo
action-journal-previous-section = sección anterior del diario
    .yoda = sección anterior del holocrón de datos
action-journal-next-section = sección siguiente del diario
    .yoda = sección siguiente del holocrón de datos
action-journal-previous-page = página anterior del diario
    .yoda = página anterior del holocrón de datos
action-journal-next-page = página siguiente del diario
    .yoda = página siguiente del holocrón de datos
action-new-game = empezar una partida nueva
action-replay-story = repetir la historia
action-save-game = guardar la partida
action-open-game = cargar una partida guardada
action-sound = quitar o poner el sonido
action-music = quitar o poner la música
action-difficulty = cambiar la dificultad de los combates
action-speed = cambiar la velocidad del juego
action-world-size = elegir el tamaño del mundo de una partida nueva
action-about = mostrar Acerca de
action-minimize = minimizar la ventana
action-quit = salir del juego

## What a control does, in the middle of a sentence: "It is also the key to attack."

purpose-interact = hablar o usar algo
purpose-attack = atacar
purpose-push = empujar y tirar
purpose-pause = pausar
purpose-previous-section = ir a la sección anterior del diario
    .yoda = ir a la sección anterior del holocrón de datos
purpose-next-section = ir a la sección siguiente del diario
    .yoda = ir a la sección siguiente del holocrón de datos
purpose-previous-page = ir a la página anterior del diario
    .yoda = ir a la página anterior del holocrón de datos
purpose-next-page = ir a la página siguiente del diario
    .yoda = ir a la página siguiente del holocrón de datos

## HUD

hud-continue = Continuar
hud-game-text = Texto del juego
hud-map = Mapa
    .yoda = Localizador
hud-world-map = Mapa del mundo
    .yoda = Localizador
hud-journal = Diario
    .yoda = Holocrón
hud-health = Salud
hud-health-percent = Salud al { $percent } por ciento, { $state }
hud-healthy = Sano
hud-hurt = Herido
hud-badly-hurt = Malherido
hud-health-and-weapon = Salud y arma
hud-weapon = Arma
hud-weapon-named = Arma: { $name }
hud-weapon-none = Ninguna
hud-weapon-none-lower = ninguna
hud-weapon-drop = Arma · suelta para equipar
hud-weapon-dot = Arma ·
hud-weapon-use = Arma · usa para equipar
hud-weapon-drag = Arma · arrastra aquí para equipar
hud-to-equip = para equipar
hud-item = Objeto
hud-item-none = Ninguno
hud-item-number = Objeto { $number }
hud-items = Objetos
hud-inventory = Inventario
hud-select = Elegir
hud-pushing = Empujando · para y termina
hud-use-item = Usar objeto
hud-equip = Equipar
hud-take-it = Tomar
hud-use-it = Usar
hud-take = Tomar
hud-use = Usar
hud-paused = Pausa
hud-paused-resume = Pausa: reanudar
hud-saved = Partida guardada
hud-cheat-invincible = El héroe no puede sufrir daño
hud-cheat-items = Objetos añadidos
hud-play-area = Zona de juego
hud-play-area-note = Haz clic o toca un lugar para ir allí o para usar el objeto elegido
hud-options = Opciones
hud-title = Título
hud-mute = Silenciar el sonido
hud-unmute = Activar el sonido
hud-walk-pad = Control de movimiento
hud-make-larger = Agranda la ventana
hud-smaller-tiles = Usar casillas pequeñas
hud-window-size = Esta ventana mide { $width } × { $height } píxeles.
hud-window-needs = El juego necesita una ventana de al menos { $width } × { $height } píxeles con el zoom al 100 %. En un teléfono o una tableta, gira el dispositivo.

## Prompts and controls

prompt-walk = Andar
prompt-talk-use = Hablar, usar
prompt-attack = Atacar
prompt-push = Empujar
prompt-take = Tomar
prompt-menu = Menú
prompt-hold-walk = Mantén: anda hacia el puntero
prompt-hold = mantén { $control }
prompt-hold-tag = MANTÉN
prompt-controls = Controles
prompt-or = O
prompt-tile-walk = una casilla para ir allí
prompt-tap-tile-walk = O toca una casilla para ir allí
pad-cross = Equis
pad-circle = Círculo
pad-square = Cuadrado
pad-triangle = Triángulo
pad-view = Vista
pad-menu = Menú
pad-minus = Menos
pad-plus = Más
pad-back = Atrás
pad-bottom = Botón inferior
pad-right = Botón derecho
pad-left = Botón izquierdo
pad-top = Botón superior
pad-d-pad = Cruceta
pad-left-stick = Stick izquierdo
pad-right-stick = Stick derecho
remote-clickpad-edges = Bordes del clickpad
remote-thumb-edge = Pulgar cerca de un borde
remote-clickpad-press = Pulsar el clickpad
remote-touch-press = Pulsar la superficie táctil
remote-play-pause = Reproducir/Pausa
mouse-left = Botón izquierdo del ratón
mouse-right = Botón derecho del ratón
mouse-wheel = Rueda del ratón
key-home = Inicio
key-end = Fin
key-page-up = Re Pág
key-page-down = Av Pág
key-insert = Insert
key-delete = Supr
key-space = Espacio
key-enter = Intro
key-backspace = Retroceso
key-shift = Mayús
key-right-shift = Mayús dcha.
key-right-ctrl = Ctrl dcha.
key-right-alt = Alt Gr
key-right-meta = Meta dcha.
key-num-enter = Intro num.
hud-too-small-warning = Las ventanas más pequeñas no son compatibles, ni lo serán. Puedes continuar con casillas más pequeñas, pero el pixel art no se verá nítido y algunas partes pueden ser difíciles de leer o de usar.

## Journal and map

journal-people = Personas
journal-hints = Pistas
journal-map = Mapa
    .yoda = Localizador
journal-someone = Alguien
journal-something = Algo
journal-talk = Conversación { $number }
journal-left-page = Página izquierda
journal-right-page = Página derecha
journal-page = Página
journal-sections = Secciones del diario
    .yoda = Secciones del holocrón de datos
journal-title = Diario
    .yoda = Holocrón de datos
journal-close = Cerrar el diario y reanudar
    .yoda = Cerrar el holocrón de datos y reanudar
journal-scroll = Desplazar
journal-teleport-here = Teletransportarse aquí
journal-read-in-people = Leer en Personas
journal-close-details = Cerrar los detalles
journal-done-stamp = Hecho
journal-note-to-self = Nota personal
journal-then-inline = Después: { $then }
journal-then = Después
journal-open-requests = Encargos abiertos
journal-to-do = { $count } por hacer
journal-nobody-asks = Ahora nadie te pide nada.
journal-done-head = Completado
journal-done-count = { $count ->
    [one] { $count } completado
   *[other] { $count } completados
}
journal-no-request-done = Aún no has completado ningún encargo.
journal-requests = Encargos
journal-requests-count = { $open ->
    [one] { $open } abierto
   *[other] { $open } abiertos
} · { $done ->
    [one] { $done } completado
   *[other] { $done } completados
}
journal-requests-empty = Cuando alguien te pida algo, el encargo aparecerá aquí.
journal-hints-caption = Pistas · Encargos
journal-done-requests = Encargos completados
journal-pages-of = Páginas { $first }–{ $last } de { $count }
journal-page-of = Página { $page } de { $count }
journal-continued = continuación
journal-continues = continúa…
journal-no-talks = Aún no has hablado con nadie
journal-no-talks-note = Habla con las personas que encuentres. Lo que digan se anota en este diario.
    .yoda = Habla con las personas que encuentres. Lo que digan se guarda en este holocrón de datos.
journal-newer = Nuevas
journal-older = Anteriores
journal-talk-map = Mapa: dónde hablaste con { $who }
    .yoda = Localizador: dónde hablaste con { $who }
journal-talk-no-map-stamp = AÚN SIN MAPA
    .yoda = AÚN SIN MAPA
journal-talk-no-map = Aún no hay mapa: encuentra el mapa para ver dónde hablaste con { $who }
    .yoda = Aún no hay localizador: encuentra el localizador para ver dónde hablaste con { $who }
map-here = Estás aquí.
map-not-visited-yet = Aún sin visitar
map-way-opened = Paso abierto
map-blocked-way = Paso bloqueado
map-start-town = Pueblo inicial
map-done = Completado
map-something-to-do = Algo por hacer
map-passage = Pasadizo
map-goal-reached = Objetivo alcanzado
map-goal = Objetivo
map-teleporter = Teletransportador
map-visited-place = Lugar visitado
map-not-visited = Sin visitar
map-passage-closed = Pasadizo, cerrado
map-passage-open = Pasadizo, abierto
map-needs-item = Necesita un objeto
map-you-are-here = Estás aquí
map-place = { $place }, fila { $row }, columna { $column }
map-place-needs-item = { $place }, necesita un objeto
map-place-here = { $place }, estás aquí
map-close-details = Cerrar detalles
map-view-details = Ver detalles
map-select-place = Elegir un lugar
map-click-close = Haz clic en ✕ o fuera de la nota para cerrarla
map-click-place = Haz clic en un lugar para ver quién está allí
map-tap-close = Toca ✕ o fuera de la nota para cerrarla
map-tap-place = Toca un lugar para ver quién está allí
map-no-map = Aún no hay mapa
    .yoda = Aún no hay localizador
map-find-map = Encuentra el mapa: aquí se verá el mundo.
    .yoda = Encuentra el localizador: aquí se verá el mundo.
map-no-map-full = Aún no hay mapa. Encuentra el mapa: aquí se verá el mundo.
    .yoda = Aún no hay localizador. Encuentra el localizador: aquí se verá el mundo.
map-key = Leyenda
map-key-list = Leyenda del mapa
    .yoda = Leyenda del localizador
map-chart = Mapa del mundo: cada cuadro es una zona
    .yoda = Localizador: cada cuadro es una zona
journal-done-sentence = Completado.

## About, help and the seed pad

about-close = Cerrar Acerca de
about-summary = Desktop Stories es un nuevo motor para dos juegos de LucasArts: Indiana Jones y sus Aventuras de Despacho (1996) y Star Wars: Yoda Stories (1997). Juega con los archivos del juego original, que tú le das. No incluye ningún archivo de los juegos originales, y tus archivos se quedan en tu dispositivo.
about-license = Licencia:
about-license-line = Licencia: { $license }.
about-note = Este programa usa datos, fuentes y código de estos otros proyectos, bajo sus licencias.
about-notices = Avisos
help-close = Cerrar la ayuda
help-contents = Contenido
help-previous-topic = Tema anterior
help-next-topic = Tema siguiente
help-no-file = No hay archivo de ayuda
help-no-file-body = La página no recibió el archivo de ayuda del juego (*.HLP). Dáselo con los otros archivos del juego para leer la ayuda aquí.
help-close-note = Cerrar la nota
seed-digits = Dígitos de la semilla
seed-delete = Borrar el último dígito
seed-done = Hecho
hud-close-icon = el botón de cerrar

## The menus and the files screen of the Apple apps (Swift). `da-apple core` writes them to
## apple/Generated/Localizable.xcstrings: change them here. Only variables, no selects.
apple-about = Acerca de { $app }
apple-options = Opciones…
apple-hide = Ocultar { $app }
apple-hide-others = Ocultar otros
apple-show-all = Mostrar todo
apple-quit-app = Salir de { $app }
apple-game = Partida
apple-new-game = Nueva Partida…
apple-load-game = Cargar Partida…
apple-save-game = Guardar Partida…
apple-pause = Pausa
apple-resume = Reanudar
apple-view = Visualización
apple-full-screen = Entrar en pantalla completa
apple-window = Ventana
apple-minimize = Minimizar
apple-zoom = Zoom
apple-help = Ayuda
apple-ok = Aceptar
apple-app-help = Ayuda de { $app }
apple-files-title = Añade los archivos del juego
apple-files-intro-computer = La app usa los archivos del juego original. Se quedan en este ordenador.
apple-files-intro-device = La app usa los archivos del juego original. Se quedan en este dispositivo.
apple-files-optional-note = Los sonidos, la música y la ayuda son opcionales.
apple-files-data = Datos del juego
apple-files-program = Programa
apple-files-sounds = Sonidos
apple-files-music = Música
apple-files-help = Ayuda
apple-files-play = Jugar
apple-files-quit = Salir
apple-files-cancel = Cancelar
apple-files-change-title = Cambia los archivos del juego
apple-files-change-intro = Añade todos los archivos nuevos. Jugar empieza otra partida con ellos. La partida actual se guarda sola.
apple-files-choose = Elegir…
apple-files-choose-folder = Elige la carpeta del juego
apple-files-choose-prompt = Elige los archivos del juego o su carpeta.
apple-files-drop-folder = Suelta la carpeta del juego
apple-files-drop-from-files = o suelta aquí la carpeta desde Archivos
apple-files-drop-hint = o los archivos, aquí o en el icono de la app
apple-files-needed = Necesario
apple-files-optional = Opcional
apple-files-in-sounds = En los sonidos
apple-files-game-indy = Aventuras de Despacho
apple-files-game-yoda = Yoda Stories
apple-files-added = Añadido
apple-files-not-added = No añadido
apple-files-found = Encontrados: { $count }
apple-files-cannot-read = No se pueden leer los archivos del juego: { $error }
apple-files-none = Ahí no hay archivos del juego.
apple-files-refused = Estos archivos están dañados o no son del juego: { $files }
apple-files-mixed-title = Archivos de dos juegos
apple-files-mixed-intro = Los datos y el programa deben ser del mismo juego.
apple-files-mixed-drop = Suelta los archivos de un juego
apple-files-mixed-choose = Elige los archivos de un juego
apple-files-not-used = Sin usar: { $file }
apple-files-from-indy = Es de Aventuras de Despacho.
apple-files-from-yoda = Es de Yoda Stories.
apple-files-choice-title = Dos juegos encontrados
apple-files-choice-intro = La app guarda los dos. Elige con cuál jugar ahora.
apple-files-choice-needed = Datos, programa
apple-files-choice-sounds = sonidos: { $count }
apple-files-choice-music = música: { $count }
apple-files-choice-help = ayuda
apple-files-use = Usar este juego
apple-files-change-folder = Cambiar carpeta…
apple-files-receive = Recibir de un ordenador…
apple-receive-title = Recibe los archivos
apple-receive-intro = En un ordenador de la misma red wifi, abre la página de esta app y añade allí los archivos del juego.
apple-receive-send = Enviar el enlace…
apple-receive-send-note = Envíalo a tu Mac con AirDrop: la página se abre allí y no tienes que escribir el código.
apple-receive-scan = O abre esta dirección en el ordenador, o escanea el código QR con otro dispositivo:
apple-receive-note = Mantén esta ventana abierta hasta que el ordenador envíe todos los archivos.
apple-receive-failed = No se pueden recibir los archivos: { $error }
apple-receive-done = Listo

## The Apple TV app (apple/tvOS, Swift), as the other `apple-` texts.
apple-tv-missing-files = Faltan los archivos del juego. Añade desktop.daw y deskadv.exe, o yodesk.dta y yodesk.exe, con los sonidos y la ayuda de su carpeta.

## The files screen of the web page (web/). The page gets them from the WebAssembly module.
web-files-title = Añade los archivos del juego
web-files-intro = La página usa los archivos del juego original. Se quedan en este dispositivo: la página no los envía a ningún servidor.
web-files-drop-label = Archivos del juego
web-files-drop = Suelta aquí la carpeta del juego
web-files-drop-hint = o sus archivos, en cualquier parte de esta página
web-files-drop-hint-window = o sus archivos, en cualquier parte de esta ventana
web-files-drop-hint-touch = o elige sus archivos
web-files-choose-folder = Elegir carpeta…
web-files-choose-files = Elegir archivos
web-files-optional-note = Los sonidos, la música y la ayuda son opcionales.
web-files-play = Jugar
web-files-cancel = Cancelar
web-files-change-title = Cambia los archivos del juego
web-files-change-intro = Añade todos los archivos nuevos. Jugar empieza otra partida con ellos. La partida actual se guarda sola.
web-files-data = Datos del juego
web-files-program = Programa
web-files-sounds = Sonidos
web-files-music = Música
web-files-help = Ayuda
web-files-needed = Necesario
web-files-optional = Opcional
web-files-found = Encontrados: { $count }
web-files-none = Ahí no hay archivos del juego.
web-files-refused = Estos archivos están dañados o no son del juego: { $files }
web-files-error = El juego no puede usar estos archivos: { $error }

saves-new = Partida nueva
saves-new-file = Un archivo nuevo: { $file }
saves-when = { $day }/{ $month }/{ $year } { $hour }:{ $minute }
saves-autosave = Autoguardado
saves-autosave-when = Autoguardado · { $when }
saves-puzzles = { $solved } de { $puzzles } puzles
saves-world-small = Mundo pequeño
saves-world-middle = Mundo mediano
saves-world-large = Mundo grande
saves-files-missing = No se puede abrir: faltan archivos
saves-games = Juego
saves-show-hidden = Mostrar partidas que no se pueden abrir
saves-hidden-note = { $count } de { $game }: faltan los archivos del juego
saves-add-files = Añade los archivos de { $game } para abrir esta partida. Aun así, puedes exportarla o borrarla.
saves-add-files-share = Añade los archivos de { $game } para abrir esta partida. Aun así, puedes compartirla o borrarla.
saves-game-stays = Esta partida es de { $game }, el juego actual.
saves-game-changes = Esta partida es de { $game }: al abrirla, se cambia de juego.
saves-reading = Leyendo…
saves-broken = No es un archivo de partida
saves-empty = Aún no hay partidas guardadas.
saves-replace = Sustituir
saves-open = Abrir
saves-delete = Borrar
saves-delete-confirm = Borrar para siempre
saves-delete-title = ¿Borrar esta partida?
saves-delete-body = Esta partida se borrará para siempre. No se puede deshacer.
saves-download = Descargar
saves-share = Compartir…
saves-other-file = Otro archivo…
saves-show-finder = Mostrar en el Finder
saves-show-explorer = Mostrar en el explorador de archivos
saves-export = Exportar
share-files-title = Compartir archivos
share-files-body = En un teléfono o un ordenador de la misma red, escanea el código o abre esta dirección:
share-files-code = Código
share-files-address = Dirección
share-files-note = Allí puedes descargar, añadir y borrar partidas guardadas y archivos del juego. Se deja de compartir al cerrar esta ventana. Reinicia para jugar con archivos del juego nuevos: la partida en curso se conserva.
share-files-restart = Reiniciar
share-files-starting = Iniciando…
share-files-failed = No se pueden compartir los archivos: { $error }
share-files-no-network = este dispositivo no tiene red
share-link-body = Gestiona tus partidas guardadas y los archivos del juego desde un Mac u otro dispositivo de la misma red wifi.
share-link-send = Enviar el enlace…
share-link-send-note = Envíalo a tu Mac con AirDrop: la página se abre allí y no tienes que escribir el código.
share-link-scan = O escanea este código con la cámara del otro dispositivo. Toca el código para verlo más grande.
share-link-note = Mantén esta ventana abierta: se deja de compartir al cerrarla o al salir de la app.
share-code-title = Escanea el código
share-code-note = Usa la cámara del otro dispositivo, en la misma red wifi.
options-link-share-files = Compartir archivos…

## The choice of the app icon

app-icon-title = Icono de la app
app-icon-both = Los dos juegos
app-icon-name = { $group }, icono { $number }
apple-tv-share-missing = Los archivos del juego no están en este Apple TV. En un teléfono o un ordenador de la misma red, escanea el código o abre la dirección, y añade los archivos del juego original: desktop.daw y deskadv.exe, o yodesk.dta y yodesk.exe. Después pulsa Jugar.
apple-share-code = Código: { $code }
web-share-title = Archivos de Desktop Stories
web-share-intro = { $device ->
    [tv] Añade, descarga y borra los archivos de tu televisión. Deja de compartir cuando cierras allí la ventana.
   *[other] Añade, descarga y borra los archivos de tu iPhone o iPad. Deja de compartir cuando cierras allí la ventana.
}
web-share-code-prompt = { $device ->
    [tv] Escribe los 6 dígitos que muestra la televisión
   *[other] Escribe los 6 dígitos que muestra el iPhone o iPad
}
web-share-code-hint = { $device ->
    [tv] Puedes pegar el código. O escanea el código QR de la televisión con la cámara del teléfono: así no necesitas código.
   *[other] Puedes pegar el código. O escanea el código QR con la cámara de otro dispositivo: así no necesitas código.
}
web-share-code-wrong = El código no es correcto.
web-share-locked = { $device ->
    [tv] Demasiados códigos incorrectos. Abre otra vez la ventana en la televisión.
   *[other] Demasiados códigos incorrectos. Abre otra vez la ventana en el iPhone o iPad.
}
web-share-game-files = Archivos del juego
web-share-saves = Partidas guardadas
web-share-tab-saves = Partidas
web-share-tab-indy = Aventuras
web-share-tab-yoda = Yoda
web-share-add-saves = Añadir partidas…
web-share-add-folder = Añadir carpeta…
web-share-add-files = Añadir archivos…
web-share-show-files = Mostrar { $count } archivos
web-share-no-saves = No hay partidas guardadas. Añade una partida, o suéltala aquí.
web-share-playing = Jugando ahora
web-share-ready = Listo para jugar
web-share-incomplete = Faltan archivos
web-share-no-files = Sin archivos
web-share-download = Descargar
web-share-delete = Borrar
web-share-cancel = Cancelar
web-share-delete-ask = ¿Borrar { $file }?
web-share-sending = Enviando { $done } de { $count }…
web-share-sent = Archivos enviados: { $count }
web-share-nothing = Ahí no hay archivos del juego ni partidas guardadas.
web-share-refused = Estos archivos están dañados o no son del juego: { $files }
web-share-failed = No ha funcionado: { $files }
web-share-closed = { $device ->
    [tv] La televisión dejó de compartir. Abre otra vez la ventana en la televisión.
   *[other] El iPhone o iPad dejó de compartir. Abre otra vez allí la ventana.
}
web-share-in-app = En la app, solo lectura
