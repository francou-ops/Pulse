# Pulse

Cliente de música nativo, minimalista y ultraligero para servidores **Navidrome / OpenSubsonic**, construido con **Tauri v2 + Rust + React (TypeScript, Vite, Tailwind CSS)**.

- **Bajo consumo de RAM:** usa el WebView nativo del sistema (WebKit en macOS / WebKitGTK en Linux) y ejecuta todo el audio, red, caché y credenciales en Rust.
- **Sin telemetría:** solo habla con tu servidor Navidrome y, opcionalmente, con `https://lrclib.net/api/get` para letras sincronizadas.
- **Credenciales seguras:** autenticación OpenSubsonic (`md5(password + salt)`, `v=1.16.1`, `f=json`) y contraseña guardada únicamente en el **Llavero nativo** (macOS Keychain / Linux Secret Service).
- **Audio nativo:** `rodio` + `symphonia` en hilo dedicado (FLAC 16/24-bit, MP3, Opus, AAC), precarga *gapless*, seek preciso, scrobbling y teclas multimedia nativas (`souvlaki`: macOS Now Playing + Linux MPRIS).

## Desarrollo local

```bash
npm install
npm run tauri dev
```

## Compilar versión release

### macOS Apple Silicon (`aarch64-apple-darwin`, `.dmg` / `.app`)

Requisitos: Xcode Command Line Tools, Node.js 22+, Rust con target `aarch64-apple-darwin`.

```bash
rustup target add aarch64-apple-darwin
npm install
npm run tauri build -- --target aarch64-apple-darwin
```

El instalador nativo (sin Rosetta) se genera en:
- `src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/Pulse_*.dmg`
- `src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Pulse.app`

### Arch Linux / CachyOS (nativo, mínima RAM)

**Opción recomendada (paquete nativo con `PKGBUILD`, sin overhead de AppImage):**

```bash
git clone https://github.com/francou-ops/Pulse.git
cd Pulse/packaging/arch
makepkg -si
```

**O compilación manual / `.AppImage`:**

```bash
sudo pacman -S --needed webkit2gtk-4.1 base-devel curl wget file openssl appmenu-gtk-module libappindicator-gtk3 librsvg xdotool alsa-lib libsecret
npm install
npm run tauri build
```

Los artefactos quedan en `src-tauri/target/release/bundle/`.

## CI/CD automático (macOS arm64 + Linux)

El workflow `.github/workflows/build.yml` compila automáticamente en cada push a `main` o tag `v*` usando `macos-14` (Apple Silicon nativo) y `ubuntu-22.04`. Puedes descargar el `.dmg` directamente desde la pestaña **Actions** de GitHub.
