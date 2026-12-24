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

En **Pulse Connect**, abre Pulse en ambos equipos y configura el mismo servicio `music-req` y la misma biblioteca Navidrome. Mientras escuchas, toca un dispositivo de la lista para enviarle la canción y la posición actual. El receptor necesita una versión de Pulse compatible con el traspaso. El origen se pausa cuando el destino informa que empezó a reproducir. «Traer aquí» recupera la canción del equipo indicado. Pulse anuncia el nombre configurado en el sistema y permite cambiarlo desde el selector. El reproductor muestra la canción y el progreso del equipo que está sonando. Sus controles de reproducción, pista, posición y volumen actúan sobre ese equipo. En Android, el motor de audio y la conexión siguen activos durante la reproducción en segundo plano. Ambos equipos necesitan una versión de Pulse que entienda el traspaso. Si music-req conserva la extensión de cola, Pulse envía hasta doce pistas siguientes.

**TV y altavoces en tu red** busca receptores Google Cast y UPnP AVTransport por mDNS y SSDP. Los dos equipos deben compartir una red que permita el descubrimiento local. La TV necesita anunciar uno de esos protocolos. Pulse envía una canción por vez mediante una dirección HTTP temporal, accesible al receptor elegido. Mantén Pulse abierto durante el envío.

### Probar Android Auto

El APK de GitHub incluye el servicio multimedia. Con el coche estacionado, abre Pulse, inicia sesión y prepara una cola o descarga canciones. Android Auto ofrece **Cola actual** y **Descargas**. Desde la pantalla del coche puedes elegir una pista y usar los controles de reproducción. El coche recibe audio del teléfono mediante Android Auto.

Para el APK instalado fuera de Google Play, activa el modo desarrollador de Android Auto tocando varias veces la versión en sus ajustes. En el menú de desarrollador, habilita **Fuentes desconocidas** si está disponible y vuelve a conectar el teléfono al coche. Consulta también el selector **Personalizar menú de apps** de Android Auto. Si el dispositivo filtra el APK según su origen de instalación, usa una prueba interna de Google Play Console.

## Cómo conectar Pulse

1. Al abrir Pulse por primera vez, puedes probar **Buscar servidores en mi red**. Pulse verifica los servicios de audio anunciados por mDNS y el nombre local `navidrome.local`. Si tu servidor no se anuncia, ingresa la dirección manualmente:
   - **URL del servidor:** p. ej. `http://localhost:4533` o `https://navidrome.example.com`
   - **Usuario** y **Contraseña** de Navidrome / OpenSubsonic.
2. *(Opcional)* Para habilitar la pestaña **Pedir**, ve a **Ajustes → Servicio music-req**, ingresa la URL de tu servicio (p. ej. `http://localhost:5056`) y una API key opcional (se guarda en el Llavero del sistema).

## Descargas

Los instaladores se generan automáticamente en cada Release de [GitHub Releases](https://github.com/francou-ops/Pulse/releases):
- **macOS Apple Silicon (`aarch64`):** `.dmg`
- **Linux (`x86_64`):** `.AppImage` y `.deb`

> **Nota para macOS:** si la build no está notarizada por Apple Developer ID, la primera vez puedes abrirla desde **Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos**.

### Instalar en Linux x86_64

En Debian o Ubuntu, descarga el archivo `.deb` desde GitHub Releases. Instálalo usando la ruta al archivo para que APT pueda resolver las dependencias declaradas:

```bash
sudo apt install ./Pulse_*_amd64.deb
```

En otras distribuciones puedes probar el `.AppImage` de la misma release:

```bash
chmod +x Pulse_*_amd64.AppImage
./Pulse_*_amd64.AppImage
```

El AppImage normalmente necesita FUSE 2. Si falta, usa el paquete FUSE 2 de tu distribución o añade `--appimage-extract-and-run` al comando. Pulse usa GTK y WebKitGTK 4.1 en Linux. Si una distribución antigua no ofrece las dependencias del `.deb`, prueba el AppImage antes de instalar paquetes de otra distribución.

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

### Arch Linux / CachyOS (paquete nativo)
```bash
git clone https://github.com/francou-ops/Pulse.git
cd Pulse/packaging/arch
makepkg -si
```

O compilación manual desde el código fuente:
```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool alsa-lib libsecret
npm install
npm run tauri build
```

## Licencia

[MIT](LICENSE)
