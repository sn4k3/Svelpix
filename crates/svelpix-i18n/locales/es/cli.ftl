cli-result-optimized = optimizado { $before } → { $after } (−{ $percent })
cli-result-would-optimize = previsión { $before } → { $after } (−{ $percent })
cli-result-skipped = omitido: { $reason }
cli-result-failed = error: { $reason }
cli-result-cancelled = cancelado
cli-summary = Procesados: { $processed }, optimizados: { $optimized }, omitidos: { $skipped }, errores: { $failed }.
cli-saved = Ahorro: { $saved } de { $original } ({ $percent }).
cli-would-save = Ahorro previsto: { $saved } de { $original } ({ $percent }).
cli-output-required = Indica el destino con --output salvo con --dry-run.
cli-inspect-format = Formato
cli-inspect-dimensions = Dimensiones
cli-inspect-hdr = Mapa de ganancia HDR
cli-inspect-motion = Foto con movimiento
cli-inspect-optimizable = Optimizable
cli-yes = sí
cli-no = no
cli-inspect-components = Componentes: { $count }
jpeg-coding-baseline = básico
jpeg-coding-extended-sequential = secuencial extendido
jpeg-coding-progressive = progresivo
jpeg-coding-lossless = sin pérdidas
jpeg-coding-hierarchical = jerárquico
jpeg-coding-arithmetic-sequential = secuencial aritmético
jpeg-coding-arithmetic-progressive = progresivo aritmético
jpeg-coding-arithmetic-lossless = aritmético sin pérdidas
cli-inspect-quality = Calidad original estimada
cli-inspect-quality-exact = { $quality } (tablas estándar)
cli-inspect-quality-approx = aprox. { $quality } (tablas propias)
cli-history-unavailable = Historial no disponible: { $error }
cli-history-empty = Historial vacío.
cli-history-stats = Entradas { $entries }, optimizados { $optimized }, omitidos { $skipped }, errores { $failed }. Ahorro { $saved } de { $original }.
cli-history-cleared = Entradas eliminadas: { $count }.
history-status-optimized = optimizado
history-status-converted = convertido
history-status-resized = redimensionado
history-status-skipped = omitido
history-status-failed = error
history-status-cancelled = cancelado
cli-help-heading-usage = Uso:
cli-help-heading-arguments = Argumentos
cli-help-heading-options = Opciones
cli-help-heading-commands = Comandos
cli-help-value-command = COMANDO
cli-help-flag-help = Mostrar ayuda
cli-help-flag-version = Mostrar versión
cli-help-subcommand-help = Mostrar este mensaje o la ayuda de los subcomandos indicados
cli-help-arg-language = Idioma de la interfaz: system o etiqueta BCP 47 (p. ej. es).
cli-help-inspect = Inspeccionar formato, HDR, movimiento y posibilidad de optimización sin escribir.
cli-help-inspect-arg-paths = Archivos que inspeccionar.
cli-help-inspect-arg-json = Mostrar JSON con versión.
cli-help-optimize = Optimizar fotos en otra carpeta o sustituir originales con --replace.
cli-help-optimize-arg-paths = Archivos o carpetas.
cli-help-optimize-arg-output = Destino obligatorio salvo con --dry-run o --replace. Conserva la estructura de carpetas.
cli-help-optimize-arg-profile = Perfil de optimización: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o el nombre de un perfil guardado en la aplicación.
cli-help-optimize-arg-recursive = Incluir subcarpetas por defecto.
cli-help-optimize-arg-no_recursive = Excluir subcarpetas.
cli-help-optimize-arg-dry_run = Evaluar en memoria sin escribir.
cli-help-optimize-arg-no_clobber_fail = Dar error si el destino existe, sin renombrar.
cli-help-optimize-arg-json = Mostrar un documento JSON con versión al finalizar.
cli-help-optimize-arg-jsonl = JSON Lines: un resultado por archivo y un resumen final.
cli-help-optimize-arg-workers = Hilos de trabajo (0 = automático).
cli-help-optimize-arg-quiet = Mostrar solo el resumen.
cli-help-optimize-arg-no_history = No leer ni escribir el historial local en esta ejecución.
cli-help-optimize-arg-max_size = Tamaño máximo de la copia, como 500KB o 2MB. Las copias aún mayores se codifican con menos calidad hasta que quepan. Incompatible con --replace.
cli-help-optimize-arg-name = Sufijo de las copias, como -web, o su nombre completo cuando contiene {"{name}"}. También {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. La extensión se añade.
cli-help-optimize-arg-unsigned_copies = Crear copias sin firma omitiendo las credenciales de contenido C2PA (firmas) compatibles. Incompatible con --replace.
cli-help-optimize-arg-unsigned_in_place = Con --replace: omite las credenciales de contenido C2PA (firmas) compatibles en los originales reemplazados. Solo una copia de seguridad conserva el archivo firmado.
cli-help-optimize-arg-memory_budget_mib = Memoria total en MiB (8192 por defecto). Fotos grandes reducen el paralelismo. Las que superen el límite se omiten con RESOURCE_LIMIT.
cli-help-history = Historial local (estadísticas, entradas recientes y borrado).
cli-help-history-stats = Totales del historial local.
cli-help-history-stats-arg-json = Mostrar JSON con versión.
cli-help-history-list = Entradas recientes, más nuevas primero.
cli-help-history-list-arg-limit = Número de entradas (máximo 10000).
cli-help-history-list-arg-json = Mostrar JSON con versión.
cli-help-history-clear = Eliminar todo el historial.
cli-help-mcp = Servidor local de Model Context Protocol.
cli-help-mcp-serve = Servir MCP por stdio. Acceso denegado por defecto.
cli-help-mcp-serve-arg-allow_read_all = Permitir leer cualquier ruta de entrada.
cli-help-mcp-serve-arg-allow_replace = Permitir reemplazar originales autorizados a petición expresa y con copia de seguridad.
cli-help-mcp-serve-arg-stdio = Usar stdio (obligatorio, sin escucha de red).
cli-help-mcp-serve-arg-allow_read = Carpeta de lectura permitida (repetible). Ninguna por defecto.
cli-help-mcp-serve-arg-allow_write = Carpeta para copias optimizadas (repetible). Ninguna por defecto.
cli-help-optimize-arg-replace = Reemplazar originales (requiere --yes). Se guarda una copia de seguridad verificada salvo con --no-backup.
cli-help-optimize-arg-no_backup = Con --replace, no guardar copias de seguridad.
cli-help-optimize-arg-yes = Confirmar --replace esta vez.
cli-help-journal = Registro de reemplazos: listar, recuperar, restaurar y purgar copias.
cli-help-journal-list = Reemplazos recientes, más nuevos primero.
cli-help-journal-list-arg-limit = Número de entradas.
cli-help-journal-list-arg-json = Mostrar JSON con versión.
cli-help-journal-recover = Resolver reemplazos interrumpidos por fallo o apagón.
cli-help-journal-restore = Restaurar el original desde la copia de seguridad.
cli-help-journal-restore-arg-id = Número de registro (ver journal list).
cli-help-journal-prune = Eliminar copias de reemplazos completados hace más de los días indicados.
cli-help-journal-prune-arg-older_than_days = Antigüedad mínima en días (0 = todos los completados).
cli-help-journal-prune-arg-yes = Confirmar eliminación de copias de seguridad.
cli-help-journal-prune-arg-json = Mostrar JSON con versión.
cli-replace-needs-yes = --replace modifica los originales. Confirma con --yes (hay copias de seguridad salvo con --no-backup) o usa --output para crear copias.
cli-replace-unavailable = Reemplazo no disponible: { $error }
cli-result-replaced = reemplazado { $before } → { $after } (−{ $percent })
cli-result-backup = copia de seguridad: { $path }
cli-journal-recovered = Reemplazos interrumpidos resueltos: { $count }.
cli-journal-empty = Sin reemplazos registrados.
cli-journal-nothing-to-recover = Nada que recuperar.
cli-journal-restored = Entrada #{ $id } restaurada: { $path }
cli-journal-restore-failed = Error al restaurar: { $error }
cli-journal-prune-needs-yes = La limpieza elimina definitivamente las copias de seguridad. Confirma con --yes.
cli-journal-pruned = Copias de seguridad eliminadas: { $count } ({ $size }).
cli-journal-prune-kept = Copias de seguridad conservadas por no coincidir con el original: { $count } ({ $ids }).
journal-state-prepared = preparado
journal-state-backed-up = copia guardada
journal-state-staged = listo para aplicar
journal-state-committing = aplicando
journal-state-committed = reemplazado
journal-state-rolled-back = revertido
journal-state-needs-attention = REQUIERE ATENCIÓN
journal-state-restored = restaurado

## Diagnóstico, exportación, validación, benchmark y carpetas vigiladas.
cli-help-arg-verbose = Mensajes de diagnóstico en stderr (sin rutas ni metadatos de las imágenes).
cli-help-common-arg-workers = Número máximo de hilos de trabajo (0 = lo decide --resource-mode).
cli-help-common-arg-disable_format = Omite los archivos de origen en este formato. Se puede repetir.
cli-help-validate-arg-strip_metadata = Verificar que se eliminaron los metadatos que se pueden quitar y se conservaron la orientación de visualización y el perfil de color.
cli-help-common-arg-resource_mode = Reparto del trabajo: quiet (menos hilos), balanced o maximum (todos los procesadores).
cli-help-common-arg-memory_budget_mib = Memoria de trabajo que todos los hilos pueden usar a la vez, en MiB (predeterminado 8192).
cli-help-common-arg-exclude = Omitir archivos que coincidan con un patrón (repetible). Use *, ** y ?; un patrón con / coincide con la ruta dentro de la carpeta añadida.
cli-help-common-arg-min_savings_percent = Ahorro mínimo, en porcentaje, para conservar un archivo (predeterminado 1).
cli-help-common-arg-min_savings_kib = Ahorro mínimo, en KiB, para conservar un archivo (predeterminado 0).
cli-help-common-arg-csv = Escribir también un informe CSV de todos los archivos en esta ruta.
cli-help-common-arg-quiet = Mostrar solo el resumen.
cli-help-export = Guarda copias redimensionadas o convertidas en una carpeta separada.
cli-help-export-arg-paths = Archivos y/o carpetas.
cli-help-export-arg-output = Carpeta de salida (obligatoria). Se conserva la estructura relativa de carpetas.
cli-help-export-arg-preset = Ajuste de exportación: web (2560 px), email (1600 px), original-size o custom.
cli-help-export-arg-format = Convierte a JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO o ICNS. Usa auto para guardar la copia más pequeña, excluidos TIFF, BMP, ICO e ICNS. Omite esta opción para conservar el formato original. Los archivos SVG se dibujan al tamaño pedido, que puede ser mayor que el documento. Sin un tamaño definido, un icono de Windows se dibuja a 256 píxeles en su lado largo y uno de macOS a 1024.
cli-help-export-arg-lossless = Exige conversión sin pérdida. Disponible para PNG, WebP, JPEG XL, TIFF, BMP, ICO e ICNS. Para imágenes fijas, con auto, solo se prueban PNG, WebP y JPEG XL. También se puede generar GIF animado si conserva los píxeles exactos.
cli-help-export-arg-max_width = Anchura máxima en píxeles (0 = sin límite). Nunca amplía.
cli-help-export-arg-max_height = Altura máxima en píxeles (0 = sin límite). Nunca amplía.
cli-help-export-arg-min_score = Puntuación SSIMULACRA2 mínima de la codificación frente a la imagen redimensionada (50–100).
cli-help-export-arg-no_recursive = No recorrer subcarpetas.
cli-help-export-arg-max_size = Tamaño máximo de la copia, como 500KB o 2MB. Se reduce la calidad hasta que la copia quepa; las dimensiones no.
cli-help-export-arg-name = Sufijo de las copias, como -web, o su nombre completo cuando contiene {"{name}"}. También {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. La extensión se añade.
cli-help-export-arg-dry_run = Evaluar en memoria; no escribir nada.
cli-help-export-arg-json = Imprimir un único documento JSON versionado al final.
cli-help-export-arg-jsonl = Emitir JSON Lines: un resultado por archivo y después una línea de resumen.
cli-help-validate = Comparar un candidato optimizado con su original según un perfil. Código de salida 3 si la validación falla.
cli-help-validate-arg-original = Archivo original.
cli-help-validate-arg-candidate = Candidato que se compara con el original.
cli-help-validate-arg-profile = Perfil cuyos umbrales se aplican: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o el nombre de un perfil guardado en la aplicación.
cli-help-validate-arg-unsigned_copies = Aceptar un candidato sin la credencial de contenido C2PA (firma) del original.
cli-help-validate-arg-json = Imprimir JSON versionado.
cli-help-benchmark = Medir ahorro, puntuaciones y velocidad en un conjunto de fotos sin escribir imágenes.
cli-help-benchmark-arg-paths = Carpetas o archivos que medir (nunca se modifican).
cli-help-benchmark-arg-output = Carpeta para benchmark.json y benchmark.csv.
cli-help-benchmark-arg-profile = Perfil que medir: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o el nombre de un perfil guardado en la aplicación.
cli-help-watch = Optimizar las fotos a medida que llegan a las carpetas vigiladas, en una carpeta de salida aparte.
cli-help-watch-arg-paths = Carpetas que vigilar.
cli-help-watch-arg-output = Carpeta de salida de las copias optimizadas (los originales nunca se reemplazan).
cli-help-watch-arg-profile = Perfil de optimización: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o el nombre de un perfil guardado en la aplicación.
cli-help-watch-arg-no_recursive = No vigilar subcarpetas.
cli-help-watch-arg-settle_ms = Milisegundos que un archivo debe permanecer sin cambios antes de optimizarlo.
cli-help-watch-arg-initial_scan = Optimizar también las fotos que ya están en las carpetas al empezar a vigilar.
cli-help-watch-arg-stop_after_secs = Detenerse tras estos segundos (0 = hasta que se interrumpa).
cli-help-watch-arg-jsonl = Imprimir JSON Lines (un resultado por archivo).
cli-result-exported = exportado { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = se exportaría { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } archivo procesado
       *[other] { $processed } archivos procesados
    }: { $exported } exportados, { $skipped } omitidos, { $failed } con error. Exportado { $output } a partir de { $original }.
cli-export-format-unsupported = La exportación a { $format } no está disponible en esta versión.
cli-exclude-invalid = Los patrones de exclusión no pueden estar vacíos ni tener más de 256 caracteres.
cli-csv-failed = No se pudo escribir el informe CSV: { $error }
cli-validate-read-failed = No se pudieron leer los archivos: { $error }
cli-validate-passed = Validación superada.
cli-validate-failed = La validación falló: { $reason }
cli-validate-secondary = Métrica secundaria (informativa) { $metric }: { $value }
cli-check-passed = { "[" }superada]
cli-check-failed = { "[" }FALLIDA]
cli-check-not-applicable = { "[" }n/a]
cli-check-not-evaluated = { "[" }sin evaluar]
cli-benchmark-done =
    { $count ->
        [one] { $count } archivo medido
       *[other] { $count } archivos medidos
    }: ahorraría { $saved } de { $original }, { $rate } archivos por minuto. Informe: { $path }
cli-watch-started =
    { $count ->
        [one] Vigilando { $count } carpeta. Las copias optimizadas van a { $output }. Pulse Ctrl+C para detener.
       *[other] Vigilando { $count } carpetas. Las copias optimizadas van a { $output }. Pulse Ctrl+C para detener.
    }

cli-help-export-arg-resize = Reglas de redimensionado incluidas: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 o print-3-2. Sustituye el tamaño del ajuste predefinido; --max-width y --max-height siguen aplicándose.
cli-help-export-arg-long_edge = Longitud máxima del lado mayor en píxeles. Nunca amplía.
cli-help-export-arg-max_megapixels = Número máximo de píxeles en megapíxeles, por ejemplo 12. Nunca amplía.
cli-help-export-arg-aspect = Recorta el centro a una relación como 1:1, 4:5 o 16:9.
cli-help-export-arg-fixed_orientation = Aplica --aspect y la caja de tamaño tal cual, sin girarlos con la foto.
cli-help-common-arg-strip_metadata = Elimina metadatos de los archivos generados (EXIF, XMP, IPTC, comentarios); se conservan el perfil ICC, la orientación y la estructura del mapa de ganancia HDR o del Motion Photo.
cli-help-common-arg-strip_location = Eliminar solo el lugar donde se tomó la foto (GPS y campos de lugar). Se omiten los archivos cuya ubicación no se pueda eliminar.
cli-help-common-arg-keep_debug_data = Conserva los datos de depuración de la cámara (como los registros de depuración de Qualcomm), que se eliminan de forma predeterminada; se ignora con --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Vuelve a optimizar copias de { $app } si se pueden comprimir más, eliminar HDR o metadatos, o cambiar su tamaño. Desactivado de forma predeterminada.
cli-help-common-arg-include_externally_optimized = Procesa también las fotos que otro optimizador (JPEGmini, jpeg-recompress) ya comprimió; de forma predeterminada se omiten. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = No añade el comentario de optimización ({ $app }, versión y perfil) a las copias JPEG, PNG y GIF.
cli-help-common-arg-discard_hdr = Quita los mapas de ganancia compatibles de las copias Ultra HDR JPEG y Apple HEIC. Se omiten las fotos en movimiento HDR.

## update

cli-help-update = Buscar una versión más reciente e instalarla.
cli-help-update-arg-check = Solo comprobar; no descargar ni instalar.
cli-help-update-arg-yes = Descargar e instalar sin preguntar.
cli-help-update-arg-prerelease = Incluir versiones preliminares.
cli-update-up-to-date = { $app } { $version } es la versión más reciente.
cli-update-available = { $app } { $version } está disponible (instalada: { $current }). Página de la versión: { $url }
cli-update-needs-yes = Añade --yes para descargarla, verificarla e instalarla.
cli-update-downloading = Descargando { $name } ({ $size })…
cli-update-after-exit = El instalador se inicia cuando termina este comando.
cli-update-installed = { $app } { $version } instalado.
cli-update-failed = La actualización falló: { $error }

cli-help-common-arg-png_level = PNG · Nivel de optimización (0–6, Predeterminado 2)
cli-help-common-arg-avif_speed = AVIF · Velocidad del codificador (0–10, Predeterminado 8)
cli-help-common-arg-jxl_effort = JPEG XL · Esfuerzo del codificador (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Sustituir la transparencia por este color, escrito como #RRGGBB. Requiere --format.
cli-help-export-arg-drop_unknown_metadata = Quitar los datos no reconocidos, como segmentos privados de la cámara, en lugar de omitir el archivo. Los datos tras la imagen siguen omitiéndose. Requiere --format.
cli-profile-unknown = Perfil desconocido “{ $name }”. Perfiles disponibles: { $ids }.
