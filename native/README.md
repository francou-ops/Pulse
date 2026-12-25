# Pulse Native

Cliente de escritorio en desarrollo para macOS y Linux. Slint se compila como paquete Rust independiente y no enlaza Tauri, WebKit ni un motor JavaScript. La versión estable sigue disponible durante la migración.

Para generar el binario, ejecuta **cargo build --manifest-path native/Cargo.toml --locked --release**. En Debian y Ubuntu, la compilación requiere pkg-config, libasound2-dev y libdbus-1-dev. El workflow de vista previa compila y verifica las dependencias dinámicas en macOS ARM64. El binario experimental usa su propio directorio de datos y guarda las credenciales en el llavero.

## Vista previa de macOS

GitHub Actions genera un DMG para Apple Silicon. Arrastra **Pulse Native.app** a Aplicaciones. Su identificador es **cl.pulse.native.preview**. La base de datos, caché y descargas quedan en **~/Library/Application Support/PulseNative** y las credenciales usan un servicio propio en el llavero. La vista previa se firma ad hoc para pruebas y no se notariza.

## Implementación actual

- Inicio recupera las tarjetas de continuación y solicitudes, y las secciones «Escuchados recientemente», «Añadidos hace poco» y «Más escuchados» en Navidrome. Plex muestra los álbumes añadidos recientemente mientras se integra la lectura de su historial.
- La biblioteca usa filas y cuadrículas virtualizadas, de tres a seis columnas según el ancho. Las carátulas se solicitan al entrar en el área visible, con hasta tres cargas simultáneas, a 260 px para la cuadrícula y 96 px para el reproductor. Se retienen hasta 36 carátulas de cuadrícula en Inicio o 24 en una página de biblioteca. La caché de disco conserva su límite de 250 MB.
- Las carátulas llevan una máscara alfa porque el renderizador por software de Slint 1.13 recorta elementos hijos en rectángulo. El fondo replica los dos degradados elípticos de React en una máscara de alfa fija con el acento de la pista. En macOS, Winit integra los botones nativos en la franja superior y Slint usa Helvetica Neue como tipografía del sistema.
- La barra lateral y el reproductor usan las proporciones y los iconos Lucide del escritorio original. El progreso se dibuja desde el borde izquierdo y permite buscar con clic o arrastre. El control de volumen admite arrastre, rueda y silencio.
- La biblioteca conserva la búsqueda de canciones, los favoritos, la lectura de playlists y la paginación de álbumes, junto con el motor Rodio, la integración multimedia y el cliente OpenSubsonic.
- SQLite guarda el servidor elegido y, por cuenta, la cola, el índice y la posición. Al abrir Pulse, restaura en pausa.
- El motor lee las descargas existentes desde archivos. Las transferencias se escriben por fragmentos en un archivo temporal. Para FLAC original con el tipo MIME correspondiente, el decodificador empieza al recibir el primer tramo. Los demás formatos esperan el archivo completo en disco. Falta validar la recuperación ante pérdidas de red durante FLAC.
- La cola local de descargas en calidad original se persiste en SQLite. El botón de servidor permite ignorar las copias locales y Descargas lee solo la copia local si se elige esa fuente.
- La vista de solicitudes reutiliza Music Request para consultar trabajos y pedir pistas ausentes. Indica el endpoint mediante PULSE_MUSIC_REQ_URL. La app nativa mantiene una carátula activa en pantalla.

## Plex

La API oficial documenta bibliotecas y metadatos en /library/sections y /library/metadata, lectura de playlists en /playlists, valoración en /:/rate, registro de reproducción en /:/scrobble y pistas sónicamente cercanas en /library/metadata/{ids}/nearest. El cliente envía el token en X-Plex-Token y selecciona la primera biblioteca musical accesible. Las recomendaciones dependen del análisis sónico y de los permisos del usuario.

El historial se registra al terminar una pista. Queda integrar la lectura del historial y reconciliar sus permisos con /status/sessions/history/all. También quedan la selección de biblioteca y la edición de playlists desde la app. La compatibilidad con un Plex real requiere una prueba de integración. [Referencia oficial de Plex Media Server](https://developer.plex.tv/pms/)

## Pendiente antes de reemplazar Pulse estable

- Comparar la vista previa con Pulse original en un Mac real. Quedan por comprobar la tipografía, la integración de los controles de ventana y las interacciones con Plex, Navidrome y Music Request. La vista de solicitudes todavía usa el resumen y el listado nativos.
- Completar los menús contextuales de las carátulas, el reproductor ampliado, las letras y Pulse Connect.
- Completar Opus configurable, la gestión de trabajos fallidos en la interfaz y las operaciones de escritura de playlists que faltan.
- Validar el binario de release con bibliotecas de 1.000 y 10.000 pistas. Registrar todos los procesos asociados después de abrir, tras recorrer la biblioteca y después de reproducir FLAC al menos cinco minutos. En Linux registrar PSS y RSS por separado. En macOS registrar la memoria de Monitor de Actividad y describir cómo se identificaron los procesos.
- Comparar reposo, reproducción y el máximo durante navegación. El presupuesto de 100 MB para el conjunto de procesos sigue pendiente de mediciones reales.
