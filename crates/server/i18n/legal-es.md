## Qué es este servicio

Este servicio es un proyecto personal. Conecta a jugadores de juegos de código abierto:
salas, emparejamiento, marcadores, un archivo de mods y sincronización de ajustes y
partidas guardadas. Para usarlo no necesitas dirección de correo electrónico ni contraseña.

## Qué se almacena y por qué

| Qué | Por qué |
|---|---|
| Nombre de usuario, su fecha de creación, las claves públicas de tus dispositivos | para que puedas iniciar sesión y para mantener los nombres únicos |
| Puntuaciones, resultados de partidas, entradas en los marcadores | juego clasificatorio y marcadores |
| Mods que publicas, denuncias, notas de los moderadores | el archivo de mods y la moderación |
| Progreso, ajustes y partidas guardadas que sincronizan los juegos, con el nombre del dispositivo que los escribió | para que te acompañen en tus otros dispositivos |
| Amigos, solicitudes de amistad, jugadores que has bloqueado, tu código de amigo, tu opción de «Aparecer sin conexión» | la lista de amigos |
| Logros | tu perfil |
| Repeticiones que subes y qué cuentas jugaron en ellas | ver y compartir repeticiones |
| Comentarios e informes de fallos que decides enviar: el juego, tu texto, la versión y lo que el programa adjuntó, como tu sistema operativo, arquitectura y líneas recientes del registro | para corregir problemas. Se eliminan a los 180 días |

Quién está en línea, las salas en las que estás y tus direcciones de red para
conectarte se conservan en memoria mientras juegas y no se almacenan.

Este servidor no almacena: direcciones de correo electrónico, contraseñas, direcciones
IP (se usan en memoria para las conexiones y los límites de frecuencia), chat (no
existe) ni un registro de cuándo o durante cuánto tiempo juegas, aunque una partida
guardada o una repetición puede indicar cuánto duró. Esto tiene dos límites: el
servidor web situado delante de este servicio normalmente conserva registros de acceso
con direcciones IP, y los jugadores conectados directamente contigo pueden ver tu
dirección IP, como en cualquier juego entre pares.

## Quién puede ver qué

* **Todo el mundo**: nombres de usuario, puntuaciones, resultados de partidas, entradas
  en los marcadores, mods publicados, logros, salas públicas y repeticiones
  clasificatorias con los nombres de sus jugadores.
* **Tus amigos**: si estás en línea y a qué juegas, salvo que aparezcas sin conexión,
  y tus salas solo para amigos. Nadie más ve esa información, y una cuenta que hayas
  bloqueado no ve ninguna de las dos cosas.
* **Los jugadores de una partida y cualquiera con quien compartan un enlace**: una
  repetición no clasificatoria.
* **Los moderadores**: las denuncias y lo denunciado.
* **Los mantenedores de Warpzone, cuyas herramientas de IA pueden leerlos, y quien se
  ocupe de un juego**: los comentarios y los informes de fallos enviados sobre él.
* **Otros servidores**, si este colabora con ellos: las salas públicas y los nombres
  de sus anfitriones. Cuando te unes a una sala de otro servidor, este ve tu nombre de
  usuario y la clave pública de tu dispositivo.
* **Solo tú**: tu lista de amigos, solicitudes y bloqueos, y tus datos sincronizados.

Quien gestiona este servicio puede leer todo lo que almacena.

## Cómo eliminarlo

En el lanzador, *Jugadores* → *Eliminar cuenta*, o `wz delete-account`, o
`DELETE /api/v1/accounts/me`. Esto elimina la cuenta, sus dispositivos, puntuaciones,
marcas, datos sincronizados, amigos, solicitudes, bloqueos, logros, las repeticiones
que subió y los comentarios que enviaste con la sesión iniciada. En las repeticiones de
otros jugadores tu nombre pasa a ser «jugador eliminado». Los mods que publicaste se
conservan, sin propietario, porque otros mods pueden depender de ellos. Las partidas
pasadas y las denuncias que presentaste conservan un número en lugar de tu cuenta, que
ya no conduce a un nombre.

## Cómo denunciar contenido

No necesitas una cuenta. Escribe a la dirección de contacto que aparece al principio de
esta página, si esta instancia ha publicado una, e indica de qué se trata y dónde lo
viste. Con una cuenta, los moderadores también reciben denuncias mediante
`POST /api/v1/reports`.
