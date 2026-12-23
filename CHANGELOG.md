# Changelog

Todos los cambios notables de **Pulse** se documentan en este archivo.

## [v0.2.0] - 2026-12-23

### Nuevas funciones
- **Nueva pestaña "Pedir" (estilo Seerr / Discover) integrada con `music-req`:**
  - Búsqueda con *debounce* (300 ms) y filtro **Canciones / Álbumes**.
  - Tarjetas con portada, título, artista, álbum, año, duración y botón **Descargar** (muestra el estado si ya está en cola o descargada para evitar duplicados).
  - Panel **Descargas** en vivo con polling cada 2 s **solo mientras hay trabajos activos**, barra de progreso (`0–100%`), velocidad, estado (`Buscando → Descargando → Etiquetando + letra → Listo en Navidrome`), reintentos y botón cancelar/limpiar.
  - Al pasar un trabajo a `done`, refresca automáticamente la biblioteca de Navidrome.
  - Toda la red corre desde Rust (`src-tauri/src/music_req.rs`); las portadas remotas se proxean y cachean en disco manteniendo la CSP estricta.
- **Ajustes `music-req`:** URL configurable (por defecto `http://192.168.10.26:5056`) y API key opcional guardada exclusivamente en el **Llavero nativo** (sin claves hardcodeadas de `slskd`).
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
