# Pulse — Ideas y Backlog (Standby)

## Menú contextual (`...` y clic derecho) estilo Spotify

> Mantener los botones rápidos en *hover* de las canciones (**Añadir a la cola** y **Me gusta / ❤️**), y sumar un botón `...` más soporte de clic derecho tanto en **canciones** como en **álbumes**.

### Opciones propuestas — Canción
- **Reproducir ahora**
- **Reproducir siguiente** (*Play next* en la cola)
- **Añadir a la cola**
- **Añadir a playlist…** (existente o crear nueva vía OpenSubsonic `createPlaylist` / `updatePlaylist`)
- **Añadir / quitar de favoritos**
- **Ir al álbum** / **Ir al artista**
- **Ver letras**
- **Copiar “Artista - Título”**
- **Info de audio** (codec, bitrate, bit depth, sample rate, duración, año)

### Opciones propuestas — Álbum
- **Reproducir álbum**
- **Reproducir en aleatorio**
- **Reproducir siguiente** / **Añadir álbum a la cola**
- **Añadir / quitar de favoritos** (`star.view` / `unstar.view` con `albumId`)
- **Añadir álbum a playlist…**
- **Ir al artista**
- **Copiar “Artista - Álbum”**

## Plataformas

- **macOS Apple Silicon (`aarch64-apple-darwin`):** `.dmg` nativo en cada Release.
- **Arch Linux / CachyOS (`x86_64` / `aarch64`):** binario nativo con WebKitGTK del sistema (`packaging/arch/PKGBUILD` + `AppImage` / `.deb` en cada Release).
- **Android (Play Store, planificado):** Tauri v2 Mobile (`npx tauri android init` + `build --aab`) firmado con keystore de Google Play Developer para publicación en Play Store.

