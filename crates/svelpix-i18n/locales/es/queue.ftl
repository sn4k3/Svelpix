queue-title = Cola de optimización ({ $count })
queue-discovering = Buscando fotos…
queue-pending = En espera · { $count }
queue-empty = Sin fotos.
queue-col-file = Archivo
queue-col-format = Formato
queue-col-type = Tipo
queue-col-size = Antes / Después
queue-col-status = Estado
queue-progress = { $done } de { $total }
status-discovered = En espera
status-optimizing = Optimizando…
status-optimized = Ahorro { $percent } ({ $saved })
status-would-optimize = Ahorro previsto { $percent } ({ $saved })
status-larger = { $percent } más grande
convert-status-larger = Convertida · { $percent } más grande
status-skipped = Omitido
status-failed = Error
status-cancelled = Cancelado
badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Movimiento

queue-search = Buscar archivos
queue-no-match = Ningún archivo coincide con la búsqueda o el filtro.
queue-filter-all = Todos
queue-filter-active = En curso
queue-filter-optimized = Optimizados
queue-filter-skipped = Omitidos
queue-filter-failed = Con error
history-filter-converted = Convertidos
history-filter-resized = Redimensionados
queue-sort-added = Añadido
queue-sort-name = Nombre
queue-sort-format = Formato
queue-sort-size = Tamaño
queue-sort-savings = Ahorro
queue-selected =
    { $count ->
        [one] { $count } archivo seleccionado
       *[other] { $count } archivos seleccionados
    }
action-retry = Reintentar
action-remove = Quitar de la lista
remove-confirm-title = ¿Quitar de la lista?
remove-confirm-queue =
    { $count ->
        [one] ¿Seguro que quieres quitar la imagen seleccionada de la cola?
       *[other] ¿Seguro que quieres quitar las { $count } imágenes seleccionadas de la cola?
    }
remove-confirm-convert =
    { $count ->
        [one] ¿Seguro que quieres quitar la imagen seleccionada de la lista de conversión?
       *[other] ¿Seguro que quieres quitar las { $count } imágenes seleccionadas de la lista de conversión?
    }
remove-confirm-note = Los archivos del disco no cambian.
action-show-in-folder = Mostrar en la carpeta
action-copy-path = Copiar ruta
action-clear-selection = Borrar selección
notice-queue-restored =
    { $count ->
        [one] Se restauró { $count } elemento de la última sesión. Empiece cuando quiera.
       *[other] Se restauraron { $count } elementos de la última sesión. Empiece cuando quiera.
    }
action-open-default = Abrir con la aplicación predeterminada
badge-resized = { $width } × { $height }
badge-not-resized = Sin redimensionar
queue-not-resized = Sin redimensionar: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Sin pérdida
queue-compression = Calidad { $quality } · puntuación SSIMULACRA2 { $score }
queue-compression-lossless = Sin pérdida: los mismos píxeles, archivo más pequeño
