# Changelog

Todos los cambios notables de **Pulse** se documentan en este archivo.

## [v0.3.30]

- Android adapta el margen superior a la barra de estado y al recorte de cada pantalla.
- Álbumes permite marcar varios elementos, un género o toda la biblioteca para reproducir a continuación, añadir a favoritos o descargar.
- Descargas informa el progreso, la velocidad y el tiempo estimado de la pista activa cuando el servidor indica el tamaño. Solicitudes alterna entre KB/s y MB/s.
- Las portadas fuera de pantalla se cargan al acercarse al listado visible.
- Android usa el código de versión 3030.

## [v0.3.29]

- Inicio de Android mantiene las tarjetas dentro de sus márgenes con nombres largos. El reproductor expandido usa un fondo opaco con el color de acento de la portada.
- Pulse Connect envía las nuevas pistas a la salida seleccionada y sincroniza el progreso con más frecuencia.
- Buscar destaca artistas y álbumes de la biblioteca. Buscar y Solicitudes muestran las portadas del catálogo cuando están disponibles.
- Android usa el código de versión 3029.

## [v0.3.28]

- Paquetes de Android, macOS y Linux reunidos en la misma publicación.
- Android usa el código 3028. El flujo de publicación comprueba la versión y el código del APK y el AAB antes de adjuntarlos.

## [v0.3.27]

- Inicio de Android adopta Tinta con el encabezado Pulse, los álbumes en dos columnas y la barra inferior con Descargas.
- Inicio también muestra Continuar y Solicitudes en escritorio. Pulse ofrece continuar la canción reportada por otro dispositivo.
- Las solicitudes activas se pueden cancelar y los pedidos finalizados se pueden quitar del historial.
- La conexión inicial puede buscar servidores que anuncian Navidrome u OpenSubsonic en la red local.
- El traspaso entre equipos exige un cliente actualizado y mantiene la salida anterior si el destino no confirma la canción y la posición.

- Controles Tinta para álbumes y reproductor móvil, letras en la pantalla expandida y navegación hacia álbumes y artistas.
- Buscar conserva las búsquedas recientes y permite pedir canciones o álbumes que faltan.
- Inicio de Android muestra «Continuar» y la pila de Solicitudes. El panel indica porcentaje, velocidad y tiempo restante cuando music-req dispone de esos datos.
- Pulse Connect recibe comandos desde Rust y muestra la salida y el progreso remoto en el reproductor.

## [v0.3.26]

- Android solicita permiso de red al buscar televisores y usa Atrás para cerrar paneles y volver por el historial.
- DLNA envía metadatos compatibles y muestra los códigos de error del televisor. Si Cast falla y la misma TV anuncia DLNA, Pulse intenta esa salida.

## [v0.3.25]

- Pulse Connect permite elegir la salida, transferir la canción y su posición y controlar otro equipo desde el selector.
- La búsqueda local comienza al abrir el selector y consulta más tipos de receptores UPnP.
- Android Auto muestra la cola y las descargas disponibles en el teléfono.

## [v0.3.24]

- El reproductor móvil se abre y se cierra con animación. El indicador de posición sigue el dedo y envía un solo salto al soltar.
- La búsqueda combina la biblioteca con solicitudes directas al catálogo y evita abrir el teclado automáticamente en Android.
- Descargas muestra el número de canciones y el espacio ocupado. Pulse pide confirmación antes de vaciar la lista.
- Ajustes muestra la versión instalada junto a las actualizaciones.

## [v0.3.23]

- Pulse recupera la canción, la cola y la posición en pausa al volver a abrirlo.

- Filtro por género en Álbumes, controles adaptables y nueva navegación para móvil y escritorio.
- Descargas por cuenta, cola con velocidad y tiempo estimado cuando el servidor indica el tamaño, preferencias persistentes y reproducción local con precarga.
- Transferencia de canción y posición en Pulse Connect, intervalos estables y controles de reproducción y pausa independientes.
- Servicio de reproducción en Android y exploración de la cola actual desde Android Auto. Compatibilidad experimental con Chromecast y DLNA.
- Portadas locales en los metadatos de escritorio y comprobaciones de alineación de 16 KB en Android.

## [v0.3.22] - 2026-12-23

### Nuevas funciones
- **Pulse Connect completo:** botón visible de dispositivos (`MonitorSpeaker`) en `PlayerBar` y `MobileNowPlaying`, `deviceId` persistente en `localStorage`, heartbeat cada 5s, polling de comandos cada 2s (`play`/`pause`/`toggle`/`next`/`prev`/`seek`/`volume`), barra de seek, volumen y botón **Traer aquí** en `ConnectModal`.
- **Filtro por género:** agregado campo `genre` a `Song` (Rust + TypeScript) y chips dinámicos por género en **Favoritos**.
- **Pulido móvil:** animación real de swipe (`translate3d` + opacidad) en el mini-player, gesto **deslizar hacia arriba** para abrir `MobileNowPlaying` y **deslizar hacia abajo** para cerrarlo.

### Correcciones
- **TypeScript:** corregidos `playback.repeat` en `MobileNowPlaying.tsx` y `onOpenConnect` en `PlayerBar.tsx`.

## [v0.3.21] - 2026-12-23

### Nuevas funciones
- **MobileNowPlaying conectado:** al tocar el mini-player inferior en Android se abre el reproductor a pantalla completa con portada grande, barra de progreso, controles, **selector de calidad**, **letras**, **descargar (`↓`)** y **favoritos (`♥`)**.
- **ConnectModal conectado:** estado y render listos en `App.tsx` y `PlayerBar.tsx`.

## [v0.3.20] - 2026-12-23

### Nuevas funciones
- **Now Playing expandido móvil (`MobileNowPlaying.tsx`):** hoja a pantalla completa con portada grande, barra de progreso, controles completos, selector de calidad, letras, descargar y favoritos.
- **Pulse Connect UI (`ConnectModal.tsx`):** modal para ver dispositivos activos (Mac ↔ Android) y enviar comandos remotos (`play`, `pause`, `next`, `prev`).
- **Android Auto metadata:** añadido `res/xml/automotive_app_desc.xml` y `<meta-data android:name="com.google.android.gms.car.application">` en `AndroidManifest.xml`.

## [v0.3.19] - 2026-12-23

### Nuevas funciones
- **Swipe izquierda/derecha en mini-player móvil (Android):** desliza a la izquierda para **Siguiente** y a la derecha para **Anterior**.
- **Botón Descargar álbum (`↓`) en la vista de Álbum:** junto a *Reproducir*, *Aleatorio* y *3 puntos (`⋮`)*, baja todas las pistas del álbum offline con la calidad seleccionada.

### Correcciones
- **Seek desde la letra tras terminar la canción:** en `audio.rs`, `AudioCommand::Seek` ahora verifica `!s.empty()` antes de `try_seek`, recreando el decodificador desde `current_bytes` si la pista ya había finalizado (macOS + Linux + Android).
- **CI sin duplicados:** `build.yml` ahora se ejecuta solo en tags `v*`, PRs o `workflow_dispatch` (ya no duplica builds al hacer push a `main`).

## [v0.3.17] - 2026-12-23

### Nuevas funciones
- **Pestaña `Descargas` conectada (macOS + Linux + Android):** añadida a la barra lateral de escritorio y a la barra inferior móvil, con selector de calidad offline (`Original (FLAC)`, `MP3 320`, `MP3 192`, `MP3 128`) y botón `FLAC` para reproducir desde el servidor.
- **Portada en Now Playing (macOS + Linux):** `media.rs` y `audio.rs` ahora envían `cover_url` real a `souvlaki` desde `SubsonicClient::cover_art_url` para mostrar la carátula en la barra de sonido / Centro de Control.
- **Pulse Connect (backend + API):** integrados los 4 endpoints del relay (`connect_post_state`, `connect_get_devices`, `connect_send_command`, `connect_poll_commands`).
- **Portadas en Favoritos:** muestra la foto del álbum a la izquierda en lugar del número de pista.

## [v0.3.15] - 2026-12-23

### Correcciones
- **Android — Inicio de sesión funcionando:** `config::set_config_dir(app_data_dir)` corrige el error *"No se pudo determinar el directorio de configuración del sistema"* al conectar con Navidrome en Android.
- **Onboarding:** mensaje de seguridad actualizado para escritorio (llavero del sistema) y Android (almacenamiento privado).
- **Android — Crash `SIGSEGV` resuelto (`v0.3.14`):** enlace dinámico de `libc.so` (`.../aarch64-linux-android/24`) + `libc++_shared.so` con `NDK 27.2.12479018`.

## [v0.3.13] - 2026-12-23

### Nuevas funciones
- **Portadas en Favoritos (macOS + Linux + Android):** las canciones favoritas ahora muestran la foto del álbum a la izquierda en lugar del número de pista.

### Correcciones
- **Android:** forzado enlace dinámico de `libc.so` (`dylib=c`) y `libc++_shared.so` junto a `NDK 27.2.12479018` para eliminar `libc.a` estática (`__libc_shared_globals` / `getauxval` SIGSEGV) en Android 17.
- **CI / Auto-updater:** `build.yml` genera y sube `latest.json` junto a los archivos firmados `.app.tar.gz` / `.AppImage.sig` en cada release.

## [v0.3.5] - 2026-12-23

### Nuevas funciones
- **Base de Descargas offline (estilo Symfonium):** nuevo módulo `downloads.rs`, comandos Tauri (`list_downloads`, `download_song`, `delete_download`, `clear_downloads`) y vista `DownloadsView.tsx` con selector de calidad (`Original (FLAC)`, `MP3 320`, `MP3 192`, `MP3 128`).
- **Ícono oscuro oficial:** `pulse.svg` actualizado al cuadrado negro redondeado con onda blanca nítida.

### Correcciones
- **Audio `MP3 128` (reemplaza `OGG 160`):** `format=mp3&maxBitRate=128` universal, compatible con cualquier servidor Navidrome y decodificación nativa en macOS, Linux y Android.
- **Android — fix de cierre al abrir:** `DiskCache` ahora usa `app.path().app_cache_dir()` (con fallback a `temp_dir`) en lugar de `dirs::cache_dir()`, evitando el fallo en `setup()`.

## [v0.3.4] - 2026-12-23

### Nuevas funciones
- **Auto-actualizador nativo (`tauri-plugin-updater` + Minisign):** configurado apuntando a `latest.json` de GitHub Releases (`francou-ops/Pulse`). Incluye verificación silenciosa en segundo plano (aviso discreto en la barra superior si hay versión nueva) y botón **"Buscar actualizaciones"** en **Ajustes** con descarga e instalación directa.
- **Repositorio listo para público:** eliminadas IPs privadas por defecto (ahora `http://localhost:4533` / `music-req` opcional), `.gitignore` reforzado, `README.md` actualizado y licencia `MIT` agregada.

### Correcciones
- **Audio `OGG 160` (reemplaza `Opus 160`):** `rodio` + `symphonia` 0.5 no incluye decodificador Opus, por lo que ahora usa `ogg` Vorbis 160 kbps (nativo en `symphonia-codec-vorbis`) sin errores de formato.
- **Botones semáforo en macOS:** el sidebar colapsado ahora mide `78px` y el botón de expandir baja con `pt-10` para nunca chocar con los botones de ventana de macOS.

## [v0.3.3] - 2026-12-23

### Nuevas funciones
- **Navegación Atrás / Adelante (macOS + Linux):** soporte para botones laterales del mouse (`button 3` / `button 4`), atajos de teclado (`Cmd+[` / `Cmd+]` en macOS y `Alt+←` / `Alt+→` en Linux/macOS), historial `forwardHistory` completo y botón de flecha adelante en la barra superior.

## [v0.3.2] - 2026-12-23

### Correcciones
- **Modal de pistas de álbum centrado siempre en pantalla:** los modales de **Pedir** (*tracklist* de álbum y confirmación de reemplazo seguro) ahora se renderizan vía `createPortal(..., document.body)` y cambiamos `.animate-fade-in` a `fill-mode: backwards`. Así dejan de quedar desplazados hacia abajo por el `transform` del contenedor animado.
- **Scroll bloqueado dentro del modal:** añadido `overscroll-contain` para que hacer scroll en la lista de pistas del álbum nunca mueva ni rebote la página de atrás.

### Linux / CachyOS
- **Paquete nativo Arch / CachyOS (`packaging/arch/PKGBUILD`):** compila e instala `pulse-music` usando el **WebKitGTK 4.1 del sistema** (sin overhead de AppImage, mínimo consumo de RAM) junto a su entrada de escritorio e iconos (`makepkg -si`).
- **Roadmap actualizado:** documentado el plan de soporte simultáneo **macOS + Arch/CachyOS** y futuro port a **Android (Tauri v2 + Google Play Store)**.

## [v0.3.1] - 2026-12-23

### Novedades en la pestaña "Pedir" (`music-req`)
- **Resultados navegables — Álbum:** hacer clic en el nombre del álbum (o su portada) desde una canción o un álbum abre el modal con su *tracklist* vía `GET /api/album/:id/tracks`. Si la canción no trae `albumId`, busca automáticamente `GET /api/search?q=<artist> <album>&type=album` y abre el primer resultado.
- **Resultados navegables — Artista:** hacer clic en el nombre del artista (en tarjetas, descargas o cabecera del modal) cambia automáticamente el filtro a **Álbumes** y busca `GET /api/search?q=<artista>&type=album`.
- **Estado `inLibrary` + reemplazo seguro:** las pistas o álbumes que ya están en tu biblioteca muestran un botón verde suave **"Ya está ✓"**. Al pulsarlo, abre un modal de confirmación que muestra `libraryPath` y envía `POST /api/request` con `replace: true, replacePath`.
- **Mantiene ETA (`etaSec`)** junto a `speedBytesSec` en Descargas y `year: Option<u32>` seguro.

## [v0.3.0] - 2026-12-23

### Nuevas funciones
- **ETA en vivo en la pestaña "Pedir" (`music-req`):** muestra el tiempo estimado restante (`etaSec`) junto a la velocidad mientras descarga (ej. `3.2 MB/s · ~12s` o `~2m 15s`). Compatibilidad segura con `year: Option<u32>` (`number | null`).
- **Ver pistas de un álbum en "Pedir":** al hacer clic en un álbum en la pestaña **Pedir**, se abre un modal con su *tracklist* (`GET /api/album/:id/tracks`), botón **"Descargar álbum completo"** y botón **"Descargar"** individual por pista.
- **Borrar del servidor con PIN:** desde el menú de álbumes (`...` / clic derecho → **Borrar del servidor…**), consulta `GET /api/library`, permite elegir la carpeta exacta y envía `DELETE /api/library` con `{ pin, path }`. El PIN **nunca** se guarda en disco ni en el Llavero. Maneja `403` (*"PIN incorrecto"*) y refresca Navidrome al borrar.
- **Menús contextuales (`...` y clic derecho) estilo Spotify:**
  - En **canciones** (manteniendo los botones rápidos de Cola y ❤️ en *hover*): *Reproducir ahora, Reproducir siguiente, Añadir a la cola, Añadir a playlist… (existente o nueva), Favoritos, Ir al álbum, Ir al artista, Ver letras, Copiar Artista - Título* e **Info de audio**.
  - En **álbumes**: *Reproducir álbum, Aleatorio, Reproducir siguiente, Añadir álbum a la cola, Añadir álbum a playlist…, Favoritos, Ir al artista, Copiar Artista - Álbum* y *Borrar del servidor…*.
- **Selector rápido de calidad en el badge `FLAC`:** clic en el badge de la barra inferior para abrir un popover estilo Apple Music con las 4 calidades y el toggle **"Aplicar ahora"** (descarga en segundo plano y hace *swap* en el mismo segundo exacto).
- **Navegación desde la barra inferior:** clic en portada/título → **álbum**, clic en artista → **artista**.

### Correcciones y mejoras
- **Opus 160 en Ajustes:** corregido el alias serde (`opus_160`) en Rust para que se guarde sin error.
- **Barra de progreso sin retraso ni teletransporte:** relleno GPU `scaleX` + `origin-left`, `translate3d` en el círculo blanco y *lock* temporal de seek (`pendingSeekRef`) para eliminar el *snap-back*.
- **Color del badge `FLAC` fijo a la canción actual:** explorar álbumes de otros colores ya no cambia el color de acento de lo que está sonando.
- **Navidrome Now Playing:** `scrobble.view` ahora envía `time=<epoch_ms>` al iniciar, reanudar y cada 25 s como *heartbeat* para que aparezca **`admin (Pulse)`** como reproductor activo.
- **Badge de calidad honesto + nota en Ajustes:** el badge refleja siempre la calidad real de la pista que está sonando.

## [v0.2.0] - 2026-12-23

### Nuevas funciones
- **Nueva pestaña "Pedir" (estilo Seerr / Discover) integrada con `music-req`:**
  - Búsqueda con *debounce* (300 ms) y filtro **Canciones / Álbumes**.
  - Tarjetas con portada, título, artista, álbum, año, duración y botón **Descargar** (muestra el estado si ya está en cola o descargada para evitar duplicados).
  - Panel **Descargas** en vivo con polling cada 2 s **solo mientras hay trabajos activos**, barra de progreso (`0–100%`), velocidad, estado (`Buscando → Descargando → Etiquetando + letra → Listo en Navidrome`), reintentos y botón cancelar/limpiar.
  - Al pasar un trabajo a `done`, refresca automáticamente la biblioteca de Navidrome.
  - Toda la red corre desde Rust (`src-tauri/src/music_req.rs`); las portadas remotas se proxean y cachean en disco manteniendo la CSP estricta.
- **Ajustes `music-req`:** URL configurable (opcional, ej. `http://localhost:5056`) y API key opcional guardada exclusivamente en el **Llavero nativo** (sin claves hardcodeadas de `slskd`).
- **Volumen con la rueda del ratón:** desplaza la rueda sobre el control de volumen en la barra inferior para subir o bajar de forma suave.
- **Calidad de audio confirmada siempre visible:** el badge (`FLAC 16b · 44.1kHz`, `MP3 320kbps`, etc.) ahora aparece junto al título de la canción sin ocultarse en ventanas de 1220 px.

### Correcciones y rendimiento
- **Seek / adelantar canción corregido:** ahora intenta `sink.try_seek` en vivo, luego `decoder.try_seek`, y si el formato no soporta seek nativo usa `decoder.skip_duration` para no volver jamás a `0:00`.
- **Barra de progreso rediseñada:** reemplaza el input nativo con `opacity-0` por una barra interactiva con Pointer Events que se sincroniza fluidamente con la reproducción y permite hacer clic/arrastrar con precisión.
- **Letras sin recorte:** añadido `origin-left` y padding horizontal al contenedor de letras para que la línea activa escalada nunca corte la primera letra (p. ej. la `F`).
- **Menor consumo de RAM en WebKit:** caché de portadas en memoria reducido (`64 → 24`) y miniaturas optimizadas (`260 px` en grillas, `96 px` en la barra inferior) para reducir el uso de `Pulse Graphics and Media`.

## [v0.1.1] - 2026-12-23

### Mejoras
- **Firma de código ad-hoc en macOS Apple Silicon (`aarch64`):** `Pulse.app` ahora se firma automáticamente con `APPLE_SIGNING_IDENTITY="-"` y se verifica con `codesign --verify --deep --strict` antes de empaquetar el `.dmg`. Esto evita el error de *"la app está dañada"* al descargarla.
- **Soporte listo para Developer ID y notarización:** el workflow `build.yml` ya acepta los secrets de Apple (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`) para firmar y notarizar automáticamente sin cambios de código.

> **Nota para macOS:** al no contar aún con certificado Apple Developer ID (notarización), la primera vez que abras la app puedes autorizarla desde **Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos**.

## [v0.1.0] - 2026-12-23

### Descargas
- **macOS Apple Silicon (`arm64`, nativo sin Rosetta):** `Pulse_0.1.0_aarch64.dmg` (~3.1 MB)
- **Linux (`.deb`):** `Pulse_0.1.0_amd64.deb` (~3.4 MB)
- **Linux (`.AppImage`):** `Pulse_0.1.0_amd64.AppImage`

> **Nota para macOS:** Como la app no está notarizada por Apple todavía, si Gatekeeper muestra un aviso al abrirla por primera vez, ejecuta:
> ```bash
> xattr -cr /Applications/Pulse.app
> ```

### Novedades
- **Motor de audio nativo en Rust (`rodio` + `symphonia`):** decodifica FLAC (16/24-bit), MP3, Opus y AAC en un hilo dedicado fuera del WebView, con precarga *gapless*, seek preciso y eventos throttled para mínimo consumo de RAM/CPU.
- **Autenticación segura OpenSubsonic:** `t=md5(password+salt)`, `v=1.16.1`, `f=json`. La contraseña se guarda exclusivamente en el **Llavero nativo** (macOS Keychain / Linux Secret Service).
- **Interfaz estilo Apple Music / Spotify:**
  - Modo oscuro profundo (`#0B0B0F`), barra de título `Overlay` en macOS, tipografía SF Pro / Inter con `tabular-nums`.
  - **Acento dinámico:** extracción del color dominante de la portada actual en Rust.
  - Layout de 3 zonas: sidebar colapsable (Inicio, Buscar `Cmd+K`, Álbumes, Artistas, Favoritos, Playlists), vista principal fluida y barra inferior de reproducción con badge de formato (`FLAC`/`MP3` + `kHz`/`kbps`).
- **Letras sincronizadas `.lrc`:** vista full-screen con auto-scroll suave y click en línea para hacer seek. Prioriza Navidrome (`getLyricsBySongId`) con fallback opcional a `lrclib.net`.
- **Integración con el SO:** controles multimedia y Now Playing nativos (`souvlaki`: Control Center en macOS + MPRIS en Linux).
- **Caché LRU en disco (máx. 250 MB)** para portadas y letras, con estadísticas y botón de limpieza en Ajustes.
- **Calidad adaptable:** `Original`, `MP3 320`, `MP3 192` o `Opus 160` (ideal fuera de casa / Tailscale).
- **Scrobbling** (`scrobble.view`) hacia Navidrome.
- **Sin telemetría.**
