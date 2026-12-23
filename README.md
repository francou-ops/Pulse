# Pulse

Cliente de música nativo, minimalista y ultraligero para servidores **Navidrome / OpenSubsonic**, construido con **Tauri v2 + Rust + React (TypeScript, Vite, Tailwind CSS)**.

## Características

- **Bajo consumo de RAM:** usa el WebView nativo del sistema (WebKit en macOS / WebKitGTK en Linux) y ejecuta el audio, red, caché y credenciales en Rust.
- **Audio nativo en Rust (`rodio` + `symphonia`):** FLAC (16/24-bit), MP3, AAC/M4A, WAV y OGG Vorbis en un hilo dedicado fuera del WebView, con precarga *gapless*, seek preciso y selector rápido de calidad (`Original`, `MP3 320`, `MP3 192`, `MP3 128`) con opción **"Aplicar ahora"**.
- **Estética estilo Apple Music / Spotify:** modo oscuro profundo (`#0B0B0F`), barra de título integrada en macOS (`Overlay`), acento dinámico extraído de la portada actual, búsqueda instantánea (`Cmd+K` / `Ctrl+K`), menús contextuales (`...` / clic derecho) y navegación con botones laterales del mouse (`Atrás` / `Adelante`).
- **Letras sincronizadas `.lrc`:** vista full-screen con auto-scroll suave y clic en línea para hacer seek. Prioriza Navidrome (`getLyricsBySongId`) con fallback opcional a `lrclib.net`.
- **Seguridad y privacidad:** cero telemetría. Autenticación OpenSubsonic (`t=md5(password+salt)`, `v=1.16.1`, `f=json`) y contraseñas guardadas en el llavero nativo de macOS o Linux y en almacenamiento privado de la aplicación en Android.
- **Integración con el SO:** Now Playing y teclas multimedia nativas (`souvlaki`: Control Center en macOS + MPRIS en Linux) + *scrobbling* con *heartbeat* a Navidrome.
- **Pestaña "Pedir" (opcional, `music-req`):** si tienes un servicio REST compatible con `music-req`, puedes buscar canciones/álbumes, ver pistas, seguir descargas en vivo con ETA y borrar del servidor con PIN (el PIN nunca se guarda).

## Escuchar sin conexión y en otros dispositivos

En **Álbumes**, selecciona un género y abre el disco. La flecha de descarga guarda las canciones en orden. El indicador ✓ aparece tras guardarlas. En **Descargas** puedes elegir la calidad y dar prioridad a las copias locales. Si el servidor no responde y ya tienes una sesión guardada, Pulse abre las descargas de esa cuenta. Al actualizar se asocian los archivos de la versión anterior con la cuenta activa.

En Android, **Buscar** incluye canciones descargadas y permite llevar la consulta a **Pedir**. **Tu biblioteca** agrupa favoritos, álbumes, artistas, descargas y playlists. El botón + crea una playlist.

En **Pulse Connect**, «Traer aquí» abre la canción en la última posición comunicada por el otro dispositivo. Pulse solicita la pausa remota cuando comienza la reproducción local. Hace falta el servicio opcional `music-req` para esta función.

**Buscar en red local** descubre receptores Chromecast y UPnP AVTransport mediante mDNS y SSDP. Úsalo en una red de confianza. «Enviar canción» pide un MP3 a Navidrome y sirve esa canción por HTTP local al receptor seleccionado. La dirección temporal caduca en una hora. El receptor necesita conexión directa a Pulse. Puedes reproducir, pausar o detener el envío. Esta función experimental requiere que Pulse permanezca abierto.

El flujo de Android de GitHub Actions incorpora el servicio Kotlin de `src-tauri/android` al proyecto generado. Android Auto puede explorar hasta 100 pistas de la cola actual mientras Pulse está abierto. Inicia una cola desde el teléfono antes de conectar el coche.

## Cómo conectar Pulse

1. Al abrir Pulse por primera vez, ingresa:
   - **URL del servidor:** p. ej. `http://localhost:4533` o `https://navidrome.example.com`
   - **Usuario** y **Contraseña** de Navidrome / OpenSubsonic.
2. *(Opcional)* Para habilitar la pestaña **Pedir**, ve a **Ajustes → Servicio music-req**, ingresa la URL de tu servicio (p. ej. `http://localhost:5056`) y una API key opcional (se guarda en el Llavero del sistema).

## Descargas

Los instaladores se generan automáticamente en cada Release de [GitHub Releases](https://github.com/francou-ops/Pulse/releases):
- **macOS Apple Silicon (`aarch64`):** `.dmg`
- **Linux (`x86_64`):** `.AppImage` y `.deb`

> **Nota para macOS:** si la build no está notarizada por Apple Developer ID, la primera vez puedes abrirla desde **Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos**.

## Compilar desde el código fuente

### Requisitos previos
- Node.js 22+
- Rust (`rustup`)

### Desarrollo local
```bash
npm install
npm run tauri dev
```

### macOS Apple Silicon (`aarch64-apple-darwin`, `.dmg` / `.app`)
```bash
rustup target add aarch64-apple-darwin
npm install
npm run tauri build -- --target aarch64-apple-darwin
```

### Arch Linux / CachyOS (nativo, mínima RAM)
```bash
git clone https://github.com/francou-ops/Pulse.git
cd Pulse/packaging/arch
makepkg -si
```

O compilación manual / `.AppImage`:
```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool alsa-lib libsecret
npm install
npm run tauri build
```

## Licencia

[MIT](LICENSE)
