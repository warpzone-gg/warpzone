### La interfaz del sitio web. Los documentos largos siguen en inglés; /legal es legal-<lang>.md.
### Cada idioma tiene todas las claves (una prueba lo comprueba). Los valores pueden contener HTML; los marcadores se dejan tal cual.

web-legal = Legal y contacto
web-nav-games = Juegos
web-nav-baseline = Funciones recomendadas
web-nav-rooms = Salas abiertas
web-nav-launcher = Lanzador
web-for-agents = Para agentes de IA
web-word-online = en línea
web-word-ranked = clasificatoria
web-word-leaderboards = marcadores
web-word-mods = mods
web-badge-lobby = sala en el lanzador
web-badge-coming = Compatibilidad con Warpzone próximamente
web-badge-third-party = de terceros
web-open-rooms =
    { $count ->
        [one] { $count } sala abierta
       *[other] { $count } salas abiertas
    }
web-cap-single = Un jugador en una pantalla
web-cap-local = Hasta { $count } jugadores en una pantalla, cada uno con un mando
web-cap-online = En línea con hasta { $count } jugadores
web-cap-online-soon = Juego en línea (hasta { $count }) próximamente
web-cap-mods = Mods del archivo
web-cap-mods-soon = Compatibilidad con mods próximamente
web-cap-ladder = Ranking con temporadas
web-cap-ladder-soon = Partidas clasificatorias próximamente
web-no-release-page = Aún sin publicar · página del proyecto
web-no-release = Aún sin publicar
web-preview = vista previa
web-release-notes = notas de la versión
web-any-language = cualquier idioma
web-skill-beginners = apto para principiantes
web-skill-mixed = nivel mixto
web-skill-experienced = con experiencia
web-style-casual = casual
web-style-serious = en serio
web-style-learning = para aprender
web-rooms-none = No hay salas abiertas ahora mismo. Crea una desde un juego o desde el lanzador.
web-th-game = Juego
web-th-room = Sala
web-th-players = Jugadores
web-th-for = Para
web-th-details = Detalles
web-room-approves = el anfitrión aprueba
web-room-code = código
web-join = Unirse
web-needs = Necesita: { $what }
web-plays = Motor para los archivos de juego de { $what }
web-deck = <b>Steam Deck:</b> en el modo Escritorio, descarga { $file } y ábrelo: instala el lanzador y lo añade a Steam con sus imágenes, listo para el modo Juego.
web-launcher-github = Compilaciones del lanzador en GitHub
web-launcher-source = Warpzone es de código abierto (MIT): código fuente y todas las versiones en GitHub
web-open-source = Warpzone es de código abierto (MIT)
web-launcher-soon = La primera versión del lanzador está en camino; hasta entonces, los juegos funcionan por sí solos.
web-hero-1 = Juega en compañía.
web-hero-2 = En todos los juegos.
web-lead = Warpzone conecta directamente a los jugadores de juegos independientes, mediante perforación de NAT y con un servidor de retransmisión si eso falla, y añade salas, partidas privadas, rankings con temporadas, marcadores y un archivo de mods moderado. Los juegos integran una pequeña biblioteca; el lanzador lo muestra todo en un solo lugar. Nunca lo necesitas para jugar.
web-browse = Explorar juegos
web-get-launcher = Consigue el lanzador
web-stat-games = juegos
web-stat-rooms = salas abiertas
web-stat-players = jugadores en salas
web-stat-mods = mods
web-games-sub = Algunos juegos de aquí son motores nuevos para clásicos. Leen los archivos de tu propia copia del original y nunca la modifican. El lanzador solo instala y actualiza los motores.
web-rooms-sub = Salas públicas en este momento. Las partidas privadas usan un código o un enlace de invitación y nunca aparecen en la lista.
web-how = Cómo funciona
web-how-sub = Sin cuentas con contraseña, sin correo electrónico, sin chat: solo jugar.
web-step-1 = Consigue un juego
web-step-1-text = Descárgalo aquí o instálalo con el lanzador, que lo mantiene actualizado y muestra qué ha cambiado.
web-step-2 = Encuentra o crea una sala
web-step-2-text = Explora las salas abiertas por idioma, nivel y estilo, o crea una privada y comparte su código de 6 letras o su enlace de invitación.
web-step-3 = Conéctate directamente
web-step-3-text = Los jugadores se conectan de igual a igual (primero IPv6, luego perforación de NAT por IPv4). Si eso falla, el servidor de retransmisión lleva el tráfico, cifrado de extremo a extremo.
web-step-4 = Compite y crea
web-step-4-text = Colas clasificatorias opcionales con temporadas trimestrales y marcadores. Los mods se sincronizan automáticamente al unirte a una sala con mods.
web-launcher-title = Lanzador de Warpzone
web-launcher-sub = Una pequeña aplicación para todos los juegos de Warpzone: instala y actualiza juegos, explora las salas de todos los juegos sin iniciarlos, únete con un clic y gestiona mods. Para Linux, Windows y Steam Deck, y para Android con los juegos que funcionan allí.
web-description = Juega en compañía a juegos independientes: salas, perforación de NAT con retransmisión de respaldo, rankings, marcadores y mods.
web-project-page = Página del proyecto
web-you-need = Necesitas: { $what }
web-ladder = Ranking
web-ladder-sub = El juego clasificatorio es opcional. Las temporadas siguen el calendario; las puntuaciones se conservan con un reinicio suave.
web-season = Temporada { $season }
web-placing = {" · "}{ $count } en posicionamiento
web-th-player = Jugador
web-th-rating = Puntuación
web-th-games = Partidas
web-season-empty = La temporada { $season } aún no tiene jugadores clasificados.
web-season-placing = {" "}{ $count } en posicionamiento.
web-unavailable = No disponible.
web-leaderboards = Marcadores
web-th-record = Marca
web-th-board = Tabla
web-board-players = { $count ->
    [one] 1 jugador
   *[other] { $count } jugadores
}
web-no-records = Aún no hay marcas.
web-mods = Mods
web-mods-sub = Categorías: { $categories }. Un moderador revisa cada versión de un mod antes de publicarla.
web-mods-code-short = {" "}Los mods de este juego pueden contener código.
web-mods-none = Aún no hay mods publicados.
web-th-mod = Mod
web-th-category = Categoría
web-th-author = Autor
web-th-version = Versión
web-th-downloads = Descargas
web-whats-new = Novedades
web-whats-new-sub = Extraído de las notas de versión del proyecto. Los juegos y el lanzador las muestran tras cada actualización.
web-on-github = en GitHub
web-mod-by = de { $author } · { $license } · { $count } descargas
web-homepage = Sitio web
web-mods-code = Los mods de este juego pueden contener código. Instala solo mods de autores de confianza.
web-th-dependencies = Dependencias
web-th-size = Tamaño
web-th-published = Publicado
web-yanked = retirado
web-download = Descargar
web-mods-auto = El lanzador y los juegos que usan Warpzone instalan automáticamente los mods con sus dependencias.
web-join-title = Unirse a una partida
web-join-looking = Buscando la sala…
web-join-open = Abrir en el lanzador de Warpzone
web-join-own-menu = Los juegos que integran Warpzone también pueden unirse desde su propio menú en línea con el código de la sala.
web-join-how = Cómo unirse
web-join-private = Esta sala es privada o ya no está abierta. Si tienes un enlace de invitación, ábrelo en el lanzador.
web-join-line = { $game } · { $players }/{ $max } jugadores · versión { $version }
web-join-description = Únete a una sala de Warpzone
web-not-found = No encontrado
web-not-found-text = Esa página no existe. <a href="/">Volver a la página de inicio</a>.
web-tip-yes = sí
web-tip-partly = en parte
web-tip-no = aún no compatible
web-tip-na = no se aplica
web-badges-label = Funciones de Warpzone que este juego aún no admite
web-features = Funciones de Warpzone
web-features-unstated = Este juego aún no ha indicado cuáles de las <a href="/warpzone-game">funciones recomendadas</a> admite.
web-features-sub = Las <a href="/warpzone-game">funciones recomendadas</a> que este juego admite hoy. Las que aún no admite se marcan en su imagen, aquí y en el lanzador.
web-status-yes = Sí
web-status-partly = En parte
web-status-no = Aún no
web-status-na = No se aplica
web-status-unstated = Sin indicar
web-baseline-title = Funciones recomendadas
web-baseline-sub = Lo que recomendamos que admita un juego en Warpzone y lo que hace la biblioteca en cada función. Los juegos marcan lo que aún no admiten con estos iconos, tachados, en su imagen.
web-baseline-agents = Para agentes de IA: añadir Warpzone a un juego
web-tip-unstated = { $feature }: sin indicar
web-chip-singleplayer = Jugar solo
web-chip-bots = Jugadores de la computadora
web-chip-local_players = Hasta { $n } en una pantalla
web-chip-local_modes = Juego en el sofá
web-chip-online_players = Hasta { $n } en línea
web-chip-coop_campaign = Campaña juntos
web-chip-archon = Compartir un bando
web-chip-resilient = Entrar y salir en cualquier momento
web-chip-input = Controles
web-chip-ladder = Partidas clasificatorias
web-chip-leaderboards = Tablas de récords
web-chip-achievements = Logros
web-chip-mods = Mods
web-chip-replays = Repeticiones
web-chip-spectators = Ver partidas
web-chip-sync = Sincronización en la nube
web-chip-offline = Se juega sin conexión
web-chip-translations = Idiomas
web-chips-partly = En parte:
web-chips-not-yet = Todavía no:
web-chips-all = Todas las funciones
web-how-to-play = Cómo jugar: <a href="/download">consigue Warpzone</a>, pulsa Instalar en este juego y listo.
web-how-to-play-data = Cómo jugar: <a href="/download">consigue Warpzone</a>, pulsa Instalar en este juego y el lanzador encuentra solo tus propios archivos del juego.
web-how-to-play-data-optional = Cómo jugar: <a href="/download">consigue Warpzone</a>, pulsa Instalar en este juego y el lanzador encuentra solo tus propios archivos del juego, si los tienes.
web-matrix-legend = { $yes } sí · { $partly } en parte · { $no } aún no · { $na } no se aplica · ? sin indicar. Pasa el cursor sobre una marca para ver los detalles.
web-glance = De un vistazo
web-glance-sub = Las funciones que recomendamos para un juego en { $name }. Un juego marca lo que aún no admite: el mismo icono, tachado, en su imagen en el lanzador y aquí.
web-which = Qué tiene cada juego
web-developers = Para desarrolladores: el <a href="{ $src }/blob/main/docs/descriptors.md#features"><code>[features]</code></a> del descriptor, la <a href="{ $src }/blob/main/docs/integration.md">guía de integración</a> y <a href="/for-ai-agents">las instrucciones para agentes de IA</a>.
web-baseline-description = Las funciones que recomendamos para un juego en Warpzone, lo que hace la biblioteca en cada una y qué admite cada juego.
web-english-only = Este documento solo está disponible en inglés.
web-agents-formats = Lo mismo en Markdown: <a href="/for-ai-agents.md">/for-ai-agents.md</a> · para rastreadores y agentes: <a href="/llms.txt">/llms.txt</a>
web-agents-description = Si te han pedido convertir un juego en un juego de warpzone.gg: los pasos y la lista de comprobación.
web-legal-contact = Contacto: { $link }
web-legal-no-contact = Esta instancia no ha publicado ninguna dirección de contacto.
web-legal-description = Qué guarda este servicio, quién puede verlo y cómo eliminarlo.
web-download-none = Aquí todavía no hay ningún lanzador publicado.
web-download-sub = El lanzador de este servidor: instala y actualiza todos los juegos de aquí, y también a sí mismo.
web-download-android = En Android: abre esta página en el teléfono, toca Android y permite que el navegador instale aplicaciones cuando lo pida.

# The public start page (X-Warpzone-View: public).
web-pub-nav-offers = Qué ofrece
web-pub-nav-features = Funciones recomendadas
web-pub-sign-in = Iniciar sesión
web-pub-hero-1 = Una biblioteca.
web-pub-hero-2 = Cada juego en línea.
web-pub-lead = Warpzone es una biblioteca que los juegos enlazan —como crate de Rust o pequeña biblioteca de C— y un servidor que hace el resto: salas y partidas privadas, conexiones directas con un relé cuando fallan, clasificaciones, marcadores, sincronización en la nube, repeticiones y mods. Un lanzador instala y actualiza cada juego basado en ella.
web-pub-description = Warpzone es una biblioteca que pone los juegos en línea: salas, conexiones directas con relé, clasificaciones, marcadores, sincronización, repeticiones, mods y un lanzador.
web-pub-offers-sub = Un servidor pequeño y una biblioteca. Cada juego usa lo que necesita y deja el resto.
web-pub-o-rooms = Salas y partidas privadas
web-pub-o-rooms-text = Salas públicas por idioma, nivel y estilo; partidas privadas con un código de seis letras o un enlace de invitación.
web-pub-o-net = Conexiones directas
web-pub-o-net-text = De igual a igual, primero IPv6 y luego perforación NAT en IPv4. Si nada pasa, un relé lleva el tráfico, cifrado de extremo a extremo.
web-pub-o-ranked = Clasificaciones y marcadores
web-pub-o-ranked-text = Emparejamiento clasificatorio con valoraciones OpenSkill y temporadas; puntuaciones y tiempos comparados por tabla y nivel.
web-pub-o-accounts = Cuentas y amigos
web-pub-o-accounts-text = Cuentas sin contraseña ni correo, una por mando, con amigos, grupos, presencia y logros.
web-pub-o-sync = Sincronización en la nube
web-pub-o-sync-text = Ajustes, progreso y partidas guardadas siguen a cada jugador a todos sus dispositivos, y todo funciona sin conexión.
web-pub-o-replays = Repeticiones y espectadores
web-pub-o-replays-text = Las partidas se graban, se ven en directo o más tarde y se pueden continuar desde cualquier punto.
web-pub-o-mods = Archivo de mods
web-pub-o-mods-text = Mods moderados por juego, instalados con sus dependencias cuando alguien entra en una sala con mods.
web-pub-o-launcher = Lanzador y actualizaciones
web-pub-o-launcher-text = Una sola app para Linux, Windows, Steam Deck y Android instala y actualiza los juegos, muestra las novedades y entra en salas con un clic.
web-pub-features-sub = Lo que recomendamos que admita cada juego basado en Warpzone. Cada juego indica lo que tiene; lo que le falta queda marcado.
web-pub-games-sub = Juegos basados en Warpzone y qué funciones recomendadas implementa cada uno.
web-pub-games-none = Aún no hay juegos en la lista.

# The private beta (2026-12-21): /beta, where the beta key is entered.
web-beta-link = Clave beta
web-beta-title = Beta privada
web-beta-text = Algunos juegos siguen en una beta privada. La clave beta los desbloquea en este sitio; introdúcela en el lanzador (Ajustes) para instalarlos y jugarlos.
web-beta-placeholder = Clave beta
web-beta-submit = Desbloquear
web-beta-wrong = Esa clave no es correcta.
web-beta-on = Este navegador está en la beta privada: se muestran todos los juegos.
web-beta-leave = Salir de la beta
