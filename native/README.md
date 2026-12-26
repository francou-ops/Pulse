# Pulse Native

Cliente de escritorio en desarrollo para macOS y Linux. Slint se compila como paquete Rust independiente y no enlaza Tauri, WebKit ni un motor JavaScript. La versión estable sigue disponible durante la migración.

Para generar el binario, ejecuta **cargo build --manifest-path native/Cargo.toml --locked --release**. En Debian y Ubuntu, la compilación requiere pkg-config, libasound2-dev y libdbus-1-dev. El workflow de vista previa compila y verifica las dependencias dinámicas en macOS ARM64. El binario experimental usa su propio directorio de datos y guarda las credenciales en el llavero.

## Vista previa de macOS

GitHub Actions genera un DMG para Apple Silicon. Arrastra **Pulse Native.app** a Aplicaciones. Su identificador es **cl.pulse.native.preview**. La base de datos, caché y descargas quedan en **~/Library/Application Support/PulseNative** y las credenciales usan un servicio propio en el llavero. La vista previa se firma ad hoc para pruebas y no se notariza.

## Implementación actual

- Inicio incluye la tarjeta de continuación y la pila de actividad. Al abrirla se ven las descargas locales y las solicitudes de Music Request, con filtros, progreso y acciones sobre las solicitudes. Configura la URL y, si corresponde, la clave en Ajustes. También se admite `PULSE_MUSIC_REQ_URL`.
- Las cuadrículas y listas virtualizadas cargan carátulas según la visibilidad. Las cuadrículas piden imágenes de 512 px y conservan hasta 16 carátulas de 420 px. Las filas mantienen hasta 40 de 96 px. Las listas de canciones muestran la carátula, la duración y las acciones al pasar el cursor. Favoritos incluye filtros de género y «Reproducir todo». Las playlists tienen carátulas en cuadrícula y una cabecera en el detalle. Navidrome permite crearlas y añadir pistas.
- El acento toma su color de la carátula actual y lo aplica a los controles, Favoritos y Descargas.
- El renderizador por software aplica bordes redondeados mediante máscaras alfa. La app incorpora cuatro pesos de Inter 4.1 con licencia SIL OFL. La cuadrícula calcula las posiciones antes de cargar carátulas y actualiza las imágenes sin cambiar las dimensiones de las filas.
- El reproductor mantiene el valor elegido hasta que el motor confirma el volumen o el salto de posición. La insignia de calidad permite seleccionar Original, MP3 320, 192 o 128 en Navidrome y aplicar el cambio a la pista actual o a la siguiente. Plex reproduce el archivo original.
- El micrófono abre las letras proporcionadas por Navidrome. Si desplazas las letras a mano, el seguimiento solo se recupera cuando la línea activa vuelve al centro. Pulsar una línea permite reproducir desde su marca, incluso después de terminar la pista. La cola de reproducción también se puede abrir desde la barra.
- Descargas muestra el espacio utilizado y permite escoger la calidad por defecto en Navidrome y preferir la copia local. Las transferencias se guardan por fragmentos y la cola se persiste en SQLite. La restauración de sesión conserva la cola y la posición en pausa.

- Ajustes reúne las preferencias de reproducción, la conexión a la biblioteca, Music Request y el tamaño de la caché. Cerrar sesión conserva las descargas y la posición guardada por cuenta.

- Pistas permite filtrar por título y cambiar el orden. Plex ordena en el servidor y Navidrome ordena cada página de búsqueda. ⌘K abre la búsqueda rápida de artistas, álbumes y pistas y Espacio controla la reproducción fuera de los campos de texto.

- Pedir busca canciones y álbumes en Music Request con carátulas, vista de pistas por álbum y acceso al catálogo por artista. Distingue las copias locales de los elementos presentes en la biblioteca del servicio y muestra el avance, la velocidad y el tiempo restante cuando la API los comunica.

## Plex

Desde **Ajustes → Servidor y servicios → Cambiar servidor**, elige una de estas opciones.

- **Cuenta de Plex** abre la página de autorización de Plex en el navegador. Al volver a Pulse Native, selecciona el servidor de tu cuenta. La conexión automática utiliza las direcciones HTTPS facilitadas por Plex.
- **Plex por dirección** acepta una IP con puerto o una URL y el token del servidor. Al escribir solo una IP o un nombre de host se usa el puerto 32400. El usuario o alias es opcional.

Pulse Native guarda la credencial del servidor en el llavero del sistema. Puedes cambiar de biblioteca conservando la cola y la posición guardadas por cuenta.

La API oficial documenta bibliotecas y metadatos en /library/sections y /library/metadata, lectura de playlists en /playlists, valoración en /:/rate, registro de reproducción en /:/scrobble y pistas sónicamente cercanas en /library/metadata/{ids}/nearest. El cliente envía el token en X-Plex-Token y selecciona la primera biblioteca musical accesible. Las recomendaciones dependen del análisis sónico y de los permisos del usuario.

Pulse Native envía el estado y la posición a Plex mediante /:/timeline. También lee las letras LRC o de texto que Plex expone como streams de letras para la pista. El historial se registra de acuerdo con el ajuste de registro de reproducciones. Queda integrar la lectura del historial y reconciliar sus permisos con /status/sessions/history/all. También quedan la selección de biblioteca y la edición de playlists desde la app. La compatibilidad con un Plex real requiere una prueba de integración. [Referencia oficial de Plex Media Server](https://developer.plex.tv/pms/)

## Pendiente antes de reemplazar Pulse estable

- Comparar la vista previa con Pulse original en un Mac real. Quedan por comprobar la tipografía, la integración de los controles de ventana y las interacciones con Plex, Navidrome y Music Request. Comprobar en particular el arrastre del progreso y el volumen, la nueva tipografía y el seguimiento de letras.
- Completar los menús contextuales de álbumes, el reproductor ampliado y Pulse Connect.
- Completar Opus configurable y las operaciones de edición de playlists que faltan.
- Validar el binario de release con bibliotecas de 1.000 y 10.000 pistas. Registrar todos los procesos asociados después de abrir, tras recorrer la biblioteca y después de reproducir FLAC al menos cinco minutos. En Linux registrar PSS y RSS por separado. En macOS registrar la memoria de Monitor de Actividad y describir cómo se identificaron los procesos.
- Comparar reposo, reproducción y el máximo durante navegación. El presupuesto de 100 MB para el conjunto de procesos sigue pendiente de mediciones reales.
