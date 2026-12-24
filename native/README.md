# Pulse Native

Cliente de escritorio en desarrollo para macOS y Linux. Slint se compila como paquete Rust independiente y no enlaza Tauri, WebKit ni un motor JavaScript. La versión estable sigue disponible durante la migración.

Para generar el binario, ejecuta **cargo build --manifest-path native/Cargo.toml --locked --release**. En Debian y Ubuntu, la compilación requiere pkg-config, libasound2-dev y libdbus-1-dev. GitHub Actions genera binarios de prueba y comprueba sus dependencias dinámicas. El binario experimental usa su propio directorio de datos y guarda las credenciales en el llavero.

## Vista previa de macOS

GitHub Actions genera un DMG para Apple Silicon. Arrastra **Pulse Native.app** a Aplicaciones. Su identificador es **cl.pulse.native.preview**. La base de datos, caché y descargas quedan en **~/Library/Application Support/PulseNative** y las credenciales usan un servicio propio en el llavero. La vista previa se firma ad hoc para pruebas y no se notariza.

## Implementación actual

- Biblioteca Slint con filas virtualizadas, álbumes paginados, búsqueda de canciones, favoritos y lectura de playlists. Se reutilizan los modelos, el motor Rodio, la integración multimedia, la caché de disco y el cliente OpenSubsonic.
- SQLite guarda el servidor elegido y, por cuenta, la cola, el índice y la posición. Al abrir Pulse, restaura en pausa.
- El motor lee las descargas existentes desde archivos. Las transferencias se escriben por fragmentos en un archivo temporal. Para FLAC original con el tipo MIME correspondiente, el decodificador empieza al recibir el primer tramo. Los demás formatos esperan el archivo completo en disco. Falta validar la recuperación ante pérdidas de red durante FLAC.
- La cola local de descargas en calidad original se persiste en SQLite. El botón de servidor permite ignorar las copias locales y Descargas lee solo la copia local si se elige esa fuente.
- La vista de solicitudes reutiliza Music Request para consultar trabajos y pedir pistas ausentes. Indica el endpoint mediante PULSE_MUSIC_REQ_URL. La app nativa mantiene una carátula activa en pantalla.

## Plex

La API oficial documenta bibliotecas y metadatos en /library/sections y /library/metadata, lectura de playlists en /playlists, valoración en /:/rate, registro de reproducción en /:/scrobble y pistas sónicamente cercanas en /library/metadata/{ids}/nearest. El cliente envía el token en X-Plex-Token y selecciona la primera biblioteca musical accesible. Las recomendaciones dependen del análisis sónico y de los permisos del usuario.

El historial se registra al terminar una pista. Queda integrar la lectura del historial y reconciliar sus permisos con /status/sessions/history/all. También quedan la selección de biblioteca y la edición de playlists desde la app. La compatibilidad con un Plex real requiere una prueba de integración. [Referencia oficial de Plex Media Server](https://developer.plex.tv/pms/)

## Pendiente antes de reemplazar Pulse estable

- Portar el resto de la interfaz con paridad visual y de comportamiento, incluidas las cuadrículas con carátulas, el reproductor ampliado, las letras y Pulse Connect.
- Completar la reproducción y codificación Opus, la gestión de trabajos fallidos en la interfaz y las operaciones de escritura de playlists que faltan.
- Validar el binario de release con bibliotecas de 1.000 y 10.000 pistas. Registrar todos los procesos asociados después de abrir, tras recorrer la biblioteca y después de reproducir FLAC al menos cinco minutos. En Linux registrar PSS y RSS por separado. En macOS registrar la memoria de Monitor de Actividad y describir cómo se identificaron los procesos.
- Comparar reposo, reproducción y el máximo durante navegación. El presupuesto de 100 MB para el conjunto de procesos sigue pendiente de mediciones reales.
