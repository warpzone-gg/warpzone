# Text warpzone-kit draws or labels: the warp menu, seat tiles, the pause screen,
# the account picker and the sync prompts. Every file has the same keys, and a
# test checks that. Corrections are welcome: these are ordinary files.

## Menú warp

wz-menu-resume = Continuar
wz-menu-change-mode = Cambiar de modo
wz-menu-switch-game = Cambiar de juego
wz-menu-players = Jugadores
wz-menu-quit = Volver al menú
wz-menu-hold = Mantén pulsado para salir

## Cambiar de juego

wz-switch-title = Cambiar de juego
wz-switch-install = Se instalará primero
wz-switch-none = No hay ningún otro juego al que puedan jugar todos.

## Seamless switching (status line of the other game)

wz-seamless-starting = { $game } se está iniciando en segundo plano …
wz-seamless-waiting-save = { $game } espera a que termine de guardarse su última partida …
wz-seamless-loading = { $game } está cargando la partida …
wz-seamless-connecting = { $game } está conectando a los jugadores …
wz-seamless-waiting-players = { $game } espera a los demás jugadores …
wz-seamless-waiting-machines = { $game } está listo, esperando { $count ->
    [one] a un jugador más
   *[other] a { $count } jugadores más
} …
wz-seamless-ready = { $game } está listo
wz-seamless-saving = { $game } está guardando …
wz-seamless-saved = { $game } está guardado
wz-seamless-failed = No se pudo cambiar a { $game }: { $reason }
wz-seamless-seconds = { $seconds } s

## Fichas de jugador

wz-tile-keyboard = Teclado
wz-tile-touch = Pantalla táctil
wz-tile-controller = Mando
wz-tile-remote = En línea
wz-tile-seat = Puesto { $seat }
wz-tile-seat-shared = Puesto { $seat } (compartido)
wz-tile-spectating = Espectador
wz-tile-disconnected = Sin conexión
wz-tile-ai = Ordenador, nivel { $level }
wz-tile-idle = Libre

## Pantalla de pausa

wz-pause-title = Pausa
wz-pause-menu = Pausado por { $player }
wz-pause-controller = Mando desconectado: { $player }
wz-pause-peer = Conexión perdida: { $players }
wz-pause-joining = Se está uniendo un jugador…

## Selección de cuenta

wz-account-guest = Invitado
wz-account-link = Introducir código de vinculación
wz-account-new = Cuenta nueva

## Preguntas de sincronización

wz-sync-newer-title = Progreso más reciente
wz-sync-newer = ¿Usar el progreso más reciente?
wz-sync-newer-from = ¿Usar el progreso más reciente ({ $source })?
wz-sync-conflict = El progreso ha cambiado aquí y en otro dispositivo. ¿Usar el del otro dispositivo en lugar de este?
wz-sync-conflict-from = El progreso ha cambiado aquí y en otro dispositivo. ¿Usar el del otro dispositivo ({ $source }) en lugar de este?
wz-sync-use = Usarlo
wz-sync-keep = Conservar este
wz-sync-always-newest = Usar siempre el más reciente
wz-sync-upload-title = Subir el progreso
wz-sync-upload = ¿Subir tu progreso a tu cuenta de Warpzone?
wz-sync-upload-yes = Subir
wz-sync-not-now = Ahora no
wz-sync-always = Siempre
wz-sync-save-title = Subir la partida guardada
wz-sync-save-one = ¿Subir «{ $title }» a tu cuenta de Warpzone para continuar en otros dispositivos?
wz-sync-save-many = ¿Subir { $count } partidas guardadas a tu cuenta de Warpzone para continuar en otros dispositivos?

## Fechas

wz-ago-now = ahora mismo
wz-ago-minutes = { $count ->
    [one] hace un minuto
   *[other] hace { $count } minutos
}
wz-ago-hours = { $count ->
    [one] hace una hora
   *[other] hace { $count } horas
}
wz-ago-yesterday = ayer
wz-ago-days = hace { $count } días

## Bots

wz-bot-beginner = Principiante
wz-bot-easy = Fácil
wz-bot-normal = Normal
wz-bot-tricky = Astuto
wz-bot-hard = Difícil
wz-bot-expert = Experto
wz-bot-master = Maestro

## Menú Warp (docs/warp-menu.md)

wz-pause-devices = Mandos cambiados: { $players }
wz-ui-tab-players = Jugadores
wz-ui-tab-mode = Modo de juego
wz-ui-tab-saves = Partidas guardadas
wz-ui-tab-switch = Cambiar de juego
wz-ui-sum-players = { $n ->
    [one] { $n } jugador
   *[other] { $n } jugadores
}
wz-ui-sum-players-ai = { $n ->
    [one] { $n } jugador
   *[other] { $n } jugadores
} · { $ai } IA
wz-ui-sum-saves = { $n ->
    [one] { $n } partida guardada
   *[other] { $n } partidas guardadas
}
wz-ui-sum-switch = { $n ->
    [one] { $n } juego encaja
   *[other] { $n } juegos encajan
}
wz-ui-resume = Continuar
wz-ui-restart = Reiniciar
wz-ui-main-menu = Menú principal
wz-ui-quit = Salir del juego
wz-ui-cancel = Cancelar
wz-ui-hint-move = Mover
wz-ui-hint-select = Elegir
wz-ui-hint-back = Atrás
wz-ui-hint-tab = Pestaña
wz-ui-hint-row-buttons = Botones de la fila
wz-ui-hint-row-value = Fila / valor
wz-ui-hint-list = Lista · abrir
wz-ui-hint-back-done = Atrás · listo
wz-ui-hint-figure = Personaje
wz-ui-confirm-restart = ¿Empezar una partida nueva con los mismos jugadores y ajustes?
wz-ui-confirm-main-menu = ¿Ir al menú principal?
wz-ui-confirm-quit = ¿Salir del juego?
wz-ui-confirm-load = ¿Cargar esta partida guardada?
wz-ui-confirm-delete = ¿Borrar esta partida guardada?
wz-ui-confirm-remove = ¿Quitar este personaje? El jugador solo mirará, y la lista de juegos que encajan cambiará en consecuencia.
wz-ui-confirm-autosave = Antes se guarda automáticamente el estado actual.
wz-ui-load = Cargar
wz-ui-delete = Borrar
wz-ui-remove = Quitar
wz-ui-add-player = + Jugador
wz-ui-add-ai = + IA
wz-ui-edit-figures = Configurar personajes
wz-ui-invite = Invitar en línea
wz-ui-free-slots = { $n ->
    [one] + { $n } plaza libre
   *[other] + { $n } plazas libres
}
wz-ui-main-input = control principal
wz-ui-remembered = recordado
wz-ui-remapped = botones propios
wz-ui-unplugged = desconectado · esperando
wz-ui-no-controller = sin mando
wz-ui-main-badge = Cuenta principal · progreso
wz-ui-figures-n = { $n } personajes
wz-ui-guest = invitado
wz-ui-ai = IA
wz-ui-ai-like-all = IA · como todas
wz-ui-nobody = Nadie
wz-ui-nobody-steers = nadie lo controla
wz-ui-stands-still = se queda quieto
wz-ui-ai-takes-over = la IA toma el control
wz-ui-who-plays = ¿Quién juega?
wz-ui-give-figure = + Dar un personaje
wz-ui-own-rules = { $n ->
    [one] { $n } regla propia
   *[other] { $n } reglas propias
}
wz-ui-seat = Plaza { $n }
wz-ui-account = Cuenta de Warpzone
wz-ui-guest-note = Invitado · las opciones duran hasta que termine la sesión
wz-ui-who-title = { $input }: ¿quién juega?
wz-ui-who-text = El color, el personaje y las opciones de jugador vienen al instante de la cuenta. La asignación se recuerda en este dispositivo hasta que alguien la cambie, entre warps y reinicios.
wz-ui-who-text-taken = Ahora { $player }. Quien coja el mando juega con las opciones de su propia cuenta; { $player } pasa a mirar. La asignación se recuerda en este dispositivo hasta que alguien la cambie.
wz-ui-who-holds = lo tiene ahora
wz-ui-who-new = + Crear una cuenta nueva
wz-ui-who-link = Conectar tu propia cuenta con un código de enlace
wz-ui-who-guest = Jugar como invitado
wz-ui-who-nobody = Nadie · dejar el mando libre
wz-ui-who-remap = Reasignar los botones de este mando
wz-ui-steer-title = ¿Quién controla a { $figure }?
wz-ui-steer-text = Se aplica al instante, en plena partida. Quien tome el control sigue con este personaje y su estado; su cuenta no cambia.
wz-ui-steers-n = { $n ->
    [one] controla { $n } personaje
   *[other] controla { $n } personajes
}
wz-ui-no-figure = no tiene personaje
wz-ui-details = Detalles
wz-ui-take-over = Tomar el control de { $figure }
wz-ui-let-go = Soltar a { $figure }
wz-ui-make-main = Hacer cuenta principal
wz-ui-ai-opponent = Rival de IA
wz-ui-add-player-title = ¿Quién recibe la plaza nueva?
wz-ui-main-title = Cuenta principal: { $from } → { $to }
wz-ui-main-copy = Copiar el progreso de { $from } a { $to }
wz-ui-main-copy-detail = Sigues jugando donde estás. Antes se hace una copia del progreso propio de la otra cuenta.
wz-ui-main-load = Cargar el progreso de { $to }
wz-ui-main-load-detail = El juego salta allí al instante. Antes se guarda automáticamente el estado actual.
wz-ui-main-load-fresh = Aún no hay progreso: empieza desde el principio. Antes se guarda automáticamente el estado actual.
wz-ui-applies-now = { $option }: { $value } – se aplica ahora
wz-ui-applies-next = { $option }: { $value } – se aplica desde la próxima ronda
wz-ui-map-pending = { $option }: { $value } …
wz-ui-help-next-round = Se aplica desde la próxima ronda.
wz-ui-help-at-start = Surte efecto al inicio de una ronda: desde la próxima ronda o al reiniciar.
wz-ui-per-player = opcionalmente también por jugador
wz-ui-deviating = { $n } distintos
wz-ui-sub-default = Predeterminado
wz-ui-sub-changed = { $n } cambiados
wz-ui-sub-mods = { $on } de { $of } activados
wz-ui-on = Sí
wz-ui-off = No
wz-ui-ai-opponents = Rivales de IA
wz-ui-ai-count = Número de rivales de IA
wz-ui-ai-all = Nivel de todas las IA
wz-ui-save = Guardar
wz-ui-save-name-hint = Nombre (opcional)
wz-ui-rename = Renombrar
wz-ui-save-players = { $players ->
    [one] { $players } jugador
   *[other] { $players } jugadores
}
wz-ui-save-players-ai = { $players ->
    [one] { $players } jugador
   *[other] { $players } jugadores
} + { $ai } IA
wz-ui-save-round = ronda { $round }
wz-ui-auto-warp = automático · al hacer warp a { $game }
wz-ui-auto-map = automático · antes de cambiar de mapa
wz-ui-auto-restart = automático · antes de reiniciar
wz-ui-auto-main-menu = automático · antes del menú principal
wz-ui-auto-quit = automático · al salir
wz-ui-auto-load = automático · antes de cargar una partida
wz-ui-auto-main-account = automático · antes de cambiar la cuenta principal
wz-ui-switch-recent = Última partida justo contigo
wz-ui-switch-others = Todos los demás
wz-ui-switch-hidden = { $n } ocultos (no encajan en esta ronda)
wz-ui-unfit-players = solo hasta { $max } jugadores
wz-ui-unfit-local = solo { $max } jugadores por dispositivo
wz-ui-unfit-missing = a { $players } les falta el juego
wz-ui-unfit-online = no se puede jugar en línea
wz-ui-unfit-here = no se puede jugar en este dispositivo
wz-ui-control = Control
wz-ui-card-rules = Reglas del juego
wz-ui-card-look = Aspecto
wz-ui-card-seat = Plaza
wz-ui-when-idle = Cuando nadie lo controla
wz-ui-add-seat-for = + Otra plaza para { $player }
wz-ui-remove-seat = Quitar plaza
wz-ui-like-game = como el juego: { $value }
wz-ui-like-game-short = como el juego
wz-ui-own-n = { $n } propios
wz-ui-overview = ‹ Resumen
wz-ui-remap-saved = Nueva disposición de botones guardada
wz-ui-remap-kept = Sin confirmar · se mantiene la disposición anterior
wz-ui-remap-duplicate = Ya es { $function } · pulsa otro botón
wz-ui-remap-skipped = { $function } omitido, se queda como estaba
