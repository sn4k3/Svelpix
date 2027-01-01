app-tagline = Menos tamaño. El mismo brillo.
image-filter = Imágenes
replace-originals = Reemplazar originales
copy-destination-folder = En una carpeta a elegir
copy-name-example = Ejemplo: { $name }
copy-name = Nombre o sufijo
copy-name-hint = Un texto sin {"{name}"} se añade al nombre original: _web → IMG_1234_web.jpg. Con {"{name}"}, es el nombre completo: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Ambos pueden usar {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} es el ancho y el alto, como 1920x1080. {"{profile}"} es el perfil, como web-sharing. De {"{camera}"} a {"{focal}"} describen la toma y dan unknown cuando la foto no lo indica. La fecha es la de la toma o, si falta, la que aparece en el nombre o la del último cambio del archivo. {"{phone_name}"} también es un nombre completo: IMG_20260714_183005. No se repite una fecha, carpeta, cámara, lente o tamaño que ya esté en el nombre original. La extensión se añade y un nombre ya usado recibe un número. Déjalo vacío para el nombre habitual.
copy-name-invalid = Usa solo los marcadores indicados, sin \ / : * ? " < > | y sin espacio ni punto al final
copy-name-presets = Nombres predefinidos
copy-name-preset-default = Predeterminado
copy-name-preset-profile = Perfil
copy-name-preset-profile-quality = Perfil y calidad
copy-name-preset-profile-score = Perfil y puntuación
copy-name-preset-size = Dimensiones
copy-name-preset-date = Fecha y nombre
copy-name-preset-date-time = Fecha, hora y nombre
copy-name-preset-phone = Estilo de móvil
copy-name-preset-folder = Carpeta y nombre
copy-name-preset-camera = Cámara y nombre
copy-limit = Tamaño máximo del archivo
copy-limit-hint = Una copia que siga siendo mayor se codifica de nuevo con menos calidad hasta que quepa. Sus dimensiones no cambian. Se omite una foto que quedaría claramente dañada con ese tamaño o que no tiene calidad que reducir.
copy-limit-none = Sin límite
copy-limit-custom = Personalizado…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Tamaño en MB
copy-limit-invalid = Escribe un tamaño entre { $low } y { $high } MB. Se sigue usando el último tamaño válido.
copy-limit-needs-copies = El límite de tamaño se aplica a las copias, no a los originales reemplazados.
replace-hint = La optimización automática inicia la cola de inmediato. Se guarda una copia de seguridad antes de cada reemplazo.
backup-folder = Copia en una carpeta
backup-trash = Copia en la papelera
backup-none = Sin copia de seguridad
backup-default = Elegir carpeta…
backup-trash-hint = La copia se conserva hasta que se vacíe la papelera.
backup-none-hint = El reemplazo es irreversible. La optimización automática inicia la cola de inmediato.
backup-trash-error = No se pudo confirmar el envío a la papelera. Revisa la copia en { $path }.
action-replace = Optimizar y reemplazar
replace-store-required = Se necesita una carpeta de configuración local para guardar las copias de seguridad.
app-provisional-name = Nombre provisional
drop-title = Suelta aquí fotos o carpetas
drop-hint = Optimiza imágenes sin alterar los originales.
drop-quick-toggles = Ajustes rápidos: SDR, metadatos y más
notice-dismiss = Cerrar aviso
drop-active = Suelta para añadir
action-add-files = Añadir archivos…
action-add-folder = Añadir carpeta…
action-optimize = Optimizar
action-preview-savings = Previsualizar ahorro
action-preview-savings-tooltip = Prueba los archivos en espera sin escribir nada. Tarda casi lo mismo que la ejecución real. Desactiva la optimización automática para comprobar los archivos antes de que empiecen.
estimate-running = Comprobando { $done } de { $total }…
estimate-saved = Ahorrarías { $saved } ({ $percent })
estimate-none = Aquí no hay nada que ahorrar.
estimate-larger = Las copias ocuparían { $size } más que los originales.
estimate-files = Archivos con resultado: { $count } de { $total }
action-cancel = Cancelar
action-pause = Pausar
action-resume = Reanudar
action-stop = Detener
stop-title = ¿Detener el trabajo?
stop-detail-batch = Los archivos terminados se conservan. Los que se están procesando ahora no se escriben y los que esperan no se procesan.
stop-detail-preview = La previsualización del ahorro se detiene. No se escribe ningún archivo.
stop-detail-watched = Solo se detiene el lote actual. Los archivos terminados se conservan y los que se están procesando ahora no se escriben. Las carpetas siguen vigiladas y los archivos en espera se procesan a continuación.
stop-detail-update = La descarga se detiene y no se instala nada.
notice-batch-crashed = El proceso se detuvo de forma inesperada. Lo que no se terminó vuelve a estar en espera.
notice-watch-crashed = El proceso se detuvo de forma inesperada. La vigilancia está en pausa; reanúdala para intentarlo de nuevo.
action-open-output = Abrir carpeta
action-change-output = Cambiar…
action-clear = Vaciar lista
action-choose-output = Elegir carpeta de destino…
action-settings = Ajustes
action-close = Cerrar
action-done = Listo
label-profile = Perfil de optimización
profile-show-list = Mostrar los perfiles en una lista
option-changed = Distinto del valor predeterminado
label-output = Destino
label-output-not-set = Sin definir
label-auto-optimize = Optimización automática
label-recursive = Incluir subcarpetas
label-preservation = Protección estricta de HDR y metadatos
profile-lossless = Sin pérdidas
profile-lossless-desc = Conserva cada píxel. El ahorro suele ser menor.
profile-maximum-quality = Calidad máxima
profile-maximum-quality-desc = Prioriza los detalles finos aunque el archivo ocupe más espacio.
profile-balanced = Equilibrado
profile-balanced-desc = Recomendado para la mayoría de las fotos. Reduce el tamaño y conserva los detalles.
profile-high-compression = Compresión alta
profile-high-compression-desc = Archivos bastante más pequeños que siguen pareciéndose al original.
profile-maximum-compression = Compresión máxima
profile-maximum-compression-desc = Prioriza archivos más pequeños. Puede perderse algo de detalle.
profile-web-sharing = Web y compartir
profile-web-sharing-desc = Archivos mucho más pequeños para compartir. Puede perderse detalle fino, así que conserva los originales.
profile-tip-custom-desc = Usa los ajustes elegidos, con una codificación o una búsqueda adaptativa.
summary-original = Tamaño original
summary-output = Tamaño final
summary-saved = Espacio ahorrado
summary-none = —
session-title = Resumen de sesión
session-optimized = Archivos optimizados: { $count }
profile-new = Nuevo…
profile-edit = Editar…
profile-default-name = Personalizado { $count }
profile-editor = Perfil personalizado
profile-name = Nombre del perfil
profile-name-help = Elige un nombre único de 1 a 48 caracteres para identificar el perfil en la lista.
profile-quality-help = De 1 a 100. Los valores altos conservan más detalles, pero suelen generar archivos más grandes. Incluso con 100 puede haber pérdidas.
profile-score-help = Compara la imagen optimizada con la original. Se omiten las fotos que no alcanzan este valor. Un mínimo más alto exige mayor similitud.
profile-sampling-help = Original conserva el muestreo de la foto. 4:4:4 mantiene toda la resolución de color. 4:2:2 la reduce a la mitad en horizontal y 4:2:0 en ambos ejes.
profile-tables-help = Determinan qué detalles descarta JPEG. Empieza con Robidoux. El anexo K es la opción clásica y MS-SSIM prioriza la similitud visual.
profile-coding-help = El JPEG progresivo muestra una vista previa que gana nitidez durante la carga. Desactívalo para cargar la imagen de arriba abajo.
profile-help = Este perfil codifica una vez con tus ajustes o, si lo activas, busca de forma adaptativa. Las fotos se omiten si la calidad o el ahorro no alcanzan. Se conservan los mapas de ganancia HDR compatibles.
profile-invalid-name = Usa entre 1 y 48 caracteres.
profile-duplicate = Ese nombre ya existe. Elige otro.
profile-quality = Calidad
profile-score = SSIMULACRA2 mínimo
profile-sampling = Submuestreo de color
profile-source = Origen
profile-tables = Tablas de cuantificación
profile-annex = Anexo K
profile-coding = Codificación
profile-progressive = JPEG progresivo
profile-confirm-delete = Confirmar eliminación
profile-delete = Eliminar perfil
profile-save = Guardar y usar
profile-summary = Un intento · Calidad { $quality } · SSIMULACRA2 mínimo { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = JPEG secuencial
profile-tip-adaptive = Calidad JPEG adaptativa · { $low }–{ $high }
    Hasta { $count } recodificaciones y 2 pruebas sin pérdidas
    Submuestreo original · Tablas Robidoux
    JPEG secuencial y progresivo
profile-tip-lossless = Píxeles idénticos · Sin recuantificar
    Submuestreo y tablas originales
    2 pruebas · JPEG secuencial y progresivo
profile-tip-custom = Calidad fija · { $quality }
    Submuestreo · { $sampling }
    Tablas · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Regiones ≥ { $region }
profile-tip-savings = Ahorro mínimo · { $percent }% y { $kib } KiB
profile-tip-savings-percent = Ahorro mínimo · { $percent }%
summary-files = Archivos: { $count }
onboarding-title = Te damos la bienvenida a { $app }
onboarding-body = Elige dónde guardar las copias optimizadas. { $app } conserva la estructura de carpetas.
onboarding-choose = Elegir carpeta de destino
onboarding-later = Más tarde
notice-output-required = Elige una carpeta de destino antes de optimizar.
session-counts = Optimizados { $optimized } · Omitidos { $skipped } · Cancelados { $cancelled } · Errores { $failed }
notice-settings-recovered = No se pudo leer la configuración. Se usan los valores predeterminados. Si es posible, el archivo dañado se guarda como settings.invalid.toml en la misma carpeta.
notice-dialog-failed = No se pudo abrir el selector de archivos.
close-busy-title = ¿Detener el trabajo y cerrar?
close-busy-detail = { $app } todavía está procesando imágenes. Si cierras ahora, el trabajo se detiene: los archivos terminados se conservan, los inacabados no se escriben y los originales nunca se modifican.
close-busy-close = Cerrar de todos modos
close-busy-keep = Seguir trabajando
notice-closing = Deteniendo el trabajo en curso antes de cerrar…
about-title = Acerca de { $app }
about-version = Versión { $version }
about-provisional = «{ $app }» es un nombre provisional.
about-copyright = Copyright { $years } © { $publisher }
about-author = Autor: { $author }
about-license = Bajo licencia Apache 2.0.
about-description = { $app } optimiza y convierte imágenes de forma local y guarda copias de manera predeterminada.
about-section-system = Sistema
about-section-components = Componentes
about-version-label = Versión
about-build-release = Compilación de lanzamiento
about-build-debug = Compilación de depuración
about-os = Sistema operativo
about-target = Plataforma de compilación
about-cpu = Procesador
about-cpu-threads =
    { $count ->
        [one] { $count } hilo
       *[other] { $count } hilos
    }
about-memory = Memoria
about-graphics = Gráficos
about-graphics-software = renderizado por software
about-unknown = Desconocido
about-displays = Pantallas
about-display-primary = principal
about-display-current = esta ventana
about-data-folder = Carpeta de datos
about-data-folder-none = No disponible
about-ui = Interfaz
about-decoder = Decodificador JPEG
about-encoder = Codificador JPEG
about-transcoder = Transcodificador JPEG sin pérdidas
about-metric = Métrica de calidad
about-schema = Esquema de resultados
about-copy = Copiar información
about-copied = Información copiada al portapapeles.
about-open-data = Abrir carpeta de datos
notice-history-unavailable = Lote terminado. No se pudo actualizar el historial local: { $error }
preview-before = Original · { $size }
preview-after = Copia optimizada · { $size }
preview-after-convert = Copia convertida · { $size }
preview-loading = Cargando vista previa…
preview-failed = Vista previa no disponible: { $error }
preview-icon-no-picture = Este icono solo tiene imágenes JPEG 2000 o de formatos antiguos, que no se pueden mostrar.
preview-note = Vista SDR, colores sRGB
preview-gestures = Vista sincronizada · Rueda para acercar, arrastra para mover
preview-slider-gestures = Usa la rueda para ampliar y arrastra para mover · Arrastra el divisor para comparar
preview-slider = Comparar con un divisor deslizante
preview-divider = Divisor de la comparación
quick-toggles-title = Ajustes rápidos
quick-toggles-hint = Ctrl dos veces o Esc para cerrar
preview-zoom-in = Acercar
preview-zoom-out = Alejar
preview-fit = Ajustar
preview-fit-hint = Ajustar la foto completa al panel
preview-native = 1:1
preview-size-mismatch = El original y la copia tienen dimensiones distintas.
preview-native-hint = Tamaño real · Un píxel por píxel de pantalla
preview-zoom = { $percent }%
preview-close = Cerrar vista previa
preview-open-row = Comparar { $name } antes y después
settings-section-history = Historial
settings-history-enabled = Guardar historial local (detecta copias de { $app })
settings-history-privacy = Privacidad: no guardar rutas
settings-history-retention = Conservar durante
settings-history-days = { $days } días
settings-history-forever = Siempre
settings-history-loading = Cargando historial…
settings-history-unavailable = Historial no disponible: { $error }
settings-history-empty = Historial vacío.
settings-history-recent = Entradas recientes (más nuevas primero, hora local)
settings-history-search = Buscar nombres o rutas de archivos
settings-history-matches = Se muestran { $count } de { $total } resultados
action-history-load-more = Cargar más
settings-history-stats = Entradas: { $entries } · Optimizados: { $optimized } · Ahorro total: { $saved }
action-clear-history = Borrar historial
action-clear-history-confirm = Vuelve a pulsar para borrar todo
notice-history-cleared = Entradas eliminadas: { $count }.
action-restore-original = Restaurar original
action-restore-original-for = Restaurar el original de { $name }
history-restore-title = ¿Restaurar el original?
history-restore-detail = La versión optimizada de { $name } se reemplazará por el original de la copia de seguridad.
history-restore-done = Se ha restaurado el original de { $name }.
history-restore-failed = No se ha restaurado { $name }. { $reason }
history-restore-already = Este original ya se ha restaurado.
history-restore-replaced-again = El archivo se volvió a reemplazar después. Restaura primero ese reemplazo más reciente.
history-restore-no-backup = No hay copia de seguridad de este original.
history-restore-backup-missing = Falta el archivo de la copia de seguridad.
history-restore-file-missing = El archivo ya no está donde se reemplazó.
history-restore-changed = El archivo cambió después de reemplazarlo, así que se deja como está. Su original sigue en la copia de seguridad.
history-restore-busy = Espera a que termine el procesamiento actual.

## Help menu

help-menu = Ayuda
help-about = Acerca de { $app }
help-user-guide = Guía del usuario
help-whats-new = Novedades
help-check-updates = Buscar actualizaciones
help-report-issue = Informar de un problema
help-ask-question = Hacer una pregunta
help-suggest = Sugerir una mejora o una nueva función
help-report-compatibility = Informar sobre un archivo HDR o Motion Photo
help-report-security = Informar de una vulnerabilidad de seguridad
help-copy-system-info = Copiar información del sistema
help-open-settings-folder = Abrir carpeta de configuración
help-website = Sitio web (GitHub)
help-donate = Donar
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compresión
profile-mode-help = La compresión adaptativa busca la calidad más baja, hasta tu máximo, que aún cumple la puntuación SSIMULACRA2 mínima. Desactivada, la foto se codifica una vez con la calidad elegida.
profile-adaptive = Compresión adaptativa
profile-group-all = Todos los formatos
profile-group-formats = Calidad por formato
profile-group-formats-help = Cada codificador tiene su propia escala de calidad, así que el mismo número da resultados distintos. Activa un formato para darle una calidad propia. Los demás usan la calidad de arriba.
profile-format-shared = Usa la calidad de arriba
profile-quality-range = Rango de calidad
profile-quality-range-help = La búsqueda empieza arriba y baja mientras la foto cumpla la puntuación mínima, nunca por debajo del límite inferior. Un límite inferior más alto garantiza más detalle.
profile-summary-adaptive = Adaptativo · Calidad { $min }–{ $quality } · SSIMULACRA2 mínimo { $score }
profile-tip-custom-adaptive = Calidad adaptativa · { $min }–{ $quality }
    Submuestreo · { $sampling }
    Tablas · { $tables } · { $coding }
label-resize = Redimensionar
resize-none = Sin redimensionar
resize-none-desc = Las copias conservan sus dimensiones originales.
resize-needs-copies = El redimensionado solo se aplica a copias. Desactiva la sustitución de originales para usarlo.
resize-default-name = Redimensionar { $count }
resize-unlimited = Sin límite
resize-editor = Perfil de redimensionado
resize-help = Estas reglas solo se aplican a copias. Las fotos nunca se amplían, y las que ya están dentro de los límites se optimizan como siempre.
resize-long-edge = Lado mayor
resize-long-edge-help = Limita el lado más largo, sea cual sea la orientación. Déjalo vacío para no limitar.
resize-box = Caja delimitadora
resize-box-help = Ancho y alto máximos. Cualquiera puede quedar vacío. La caja gira con la foto salvo con orientación fija.
resize-box-width = Ancho máximo
resize-box-height = Alto máximo
resize-megapixels = Megapíxeles
resize-megapixels-help = Limita el total de píxeles, por ejemplo 12 para 12 MP. Déjalo vacío para no limitar.
resize-aspect = Relación de aspecto
resize-aspect-help = Recorta el centro de la foto a esta relación antes de redimensionar. Original conserva la foto entera.
resize-aspect-original = Original
resize-aspect-custom = Personalizada
resize-orientation = Orientación
resize-orientation-help = De forma predeterminada, la relación y la caja siguen a la foto: 4:5 pasa a 5:4 en una foto horizontal. Fija la orientación para aplicarlas tal como las escribiste.
resize-fixed-orientation = Orientación fija
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Escribe píxeles enteros hasta 65 535 y megapíxeles hasta 1000, o deja el campo vacío.
resize-invalid-aspect = Escribe la relación como ancho:alto, por ejemplo 3:4.
resize-empty = Define al menos una regla.
resize-rule-long-edge = Lado mayor ≤ { $px } px
resize-rule-width = Ancho ≤ { $px } px
resize-rule-height = Alto ≤ { $px } px
resize-rule-box = Dentro de { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Recorte { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = Correo (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapíxeles
resize-preset-square = Cuadrado 1:1 (1080 px)
resize-preset-portrait-4-5 = Retrato 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Fondo de pantalla 16:9 (4K)
resize-preset-print-3-2 = Impresión 3:2

## Updates

update-check-now = Buscar actualizaciones
update-checking = Buscando actualizaciones…
update-up-to-date = { $app } está actualizado ({ $version }).
update-current = Tienes la versión { $version }.
update-available-title = { $app } { $version } está disponible
update-badge = Actualización disponible
update-badge-progress = Actualizando…
update-whats-new = Novedades
update-install = Instalar y reiniciar
update-skip = Omitir esta versión
update-later = Más tarde
update-close = Cerrar
update-cancel = Cancelar
update-retry = Reintentar
update-release-page = Página de la versión
update-downloading = Descargando { $done } de { $total }
update-installing = Instalando. { $app } se reinicia solo al terminar.
update-cancelled = Se canceló la descarga.
update-manual = Esta copia no puede actualizarse sola. Descarga la versión { $version } desde la página de la versión.
update-admin-prompt = El sistema pedirá la contraseña de administrador para instalar el paquete.
update-wait-batch = Termina o detén la optimización en curso antes de actualizar.
update-error-network = No se pudo conectar con GitHub. Comprueba la conexión e inténtalo más tarde.
update-error-unsupported = Esta copia no puede actualizarse sola. Descarga la nueva versión desde la página de la versión.
update-error-checksum = No se pudo verificar la descarga, así que no se instaló.
update-error-not-writable = No se puede escribir en { $path }. Mueve { $app } a una carpeta con permiso de escritura o actualiza desde la página de la versión.
update-error-elevation = Se necesitan permisos de administrador y no hay forma de pedir la contraseña. Instala el paquete desde la página de la versión.
update-error-install = La instalación falló ({ $detail }). La versión actual no ha cambiado.
profile-formats =
    La calidad y la búsqueda adaptativa se aplican a AVIF, HEIC, JPEG, JPEG XL con pérdidas y WebP con pérdidas.
    GIF, JPEG XL sin pérdidas, ICNS, ICO, PNG, TIFF y WebP sin pérdidas se mantienen sin pérdidas.
    SVG se mantiene exacto con Sin pérdida; los demás perfiles pueden redondear sus números.

nav-convert = Convertir
convert-files = Archivos para convertir ({ $count })
convert-drop-hint = Convierte imágenes a otro formato y conserva los originales.
convert-status-running = Convirtiendo…
convert-status-done = Convertida
convert-output-required = Elige una carpeta de destino antes de convertir.
convert-copy-queue-files = Copiar archivos de «{ nav-queue }»
convert-use-queue-quality = Usar el perfil de «{ nav-queue }»
convert-retry-skipped = Reintentar omitidos
convert-retry-skipped-tooltip = Devolver los archivos omitidos a la lista de conversión ({ $count })
convert-discard-hdr = Convertir HDR a SDR
convert-drop-unknown-metadata = Quitar metadatos no reconocidos
convert-drop-unknown-metadata-hint = Quita datos privados de la cámara y otros metadatos no reconocidos en lugar de omitir la foto. Los datos tras la imagen siguen omitiéndose.
convert-only-smaller = Conservar solo archivos más pequeños
convert-only-smaller-hint = Omite una copia que no sea más pequeña que el original o que no alcance la puntuación mínima. Desactivado, todas las fotos se convierten, con la calidad máxima si la puntuación es inalcanzable.
convert-replace-transparency = Sustituir la transparencia por un color
convert-background-colour = Color de fondo
convert-same-folder = Misma carpeta
convert-another-folder = Otra carpeta
convert-heic-unavailable = HEIC requiere las Extensiones de imagen HEIF y las Extensiones de vídeo HEVC en Windows, ImageIO en macOS o libheif con libde265 y x265 en Linux.
settings-format-heic = HEIC
settings-format-auto = Automático (el más pequeño)
convert-auto-hint = Prueba formatos compatibles que conservan la imagen, incluida su transparencia, y guarda la copia más pequeña. El modo automático tarda más que elegir un solo formato.
convert-gif-hint = GIF guarda hasta 256 colores por fotograma y admite píxeles transparentes u opacos. La transparencia parcial requiere un fondo. GIF conserva XMP. Activa «{ settings-strip-metadata }» para archivos con EXIF.
convert-target-format = Formato de destino
convert-target-format-hint =
    El tipo de archivo de las copias. Para qué sirve cada uno:
    Automático: la copia más pequeña entre los formatos adecuados para la imagen.
    AVIF: fotos pequeñas para la web.
    BMP: programas antiguos de Windows; sin compresión y grande.
    GIF: gráficos sencillos y animaciones, hasta 256 colores.
    HEIC: fotos para dispositivos Apple.
    ICNS: iconos para apps y carpetas de macOS.
    ICO: iconos para programas, sitios web y accesos directos.
    JPEG: fotos que se abren en cualquier sitio.
    JPEG XL: la mejor calidad para su tamaño; aún pocas aplicaciones lo abren.
    PNG: capturas de pantalla, logotipos y transparencia, sin pérdida.
    TIFF: impresión, edición y archivo, sin pérdida.
    WebP: Para páginas web, con transparencia y animaciones GIF o APNG.
convert-profile = Perfil
convert-profile-hint = Los mismos perfiles que en «{ nav-queue }», incluidos los personalizados. Cada copia usa el archivo más pequeño que aún alcanza la puntuación SSIMULACRA2 mínima del perfil: desde unos 90 cuesta notar la diferencia y 70 se ve bien a tamaño normal. Un perfil personalizado también fija la calidad, o el rango que busca, y sus ajustes JPEG se aplican a las copias JPEG. Sin pérdida conserva cada píxel, en los formatos que lo permiten.
convert-quality-range = Calidad adaptativa · { $low }–{ $high }
convert-png-lossless = PNG siempre es sin pérdida. Las animaciones GIF y WebP se convierten en APNG con los mismos píxeles y el tamaño original.
convert-tiff-lossless = TIFF siempre es sin pérdida.
convert-bmp-lossless = BMP usa RGB de 8 bits sin compresión y puede conservar la transparencia.
convert-ico-hint = Los iconos reciben cada uno de los tamaños 256, 128, 64, 48, 32, 24 y 16 para los que la imagen es lo bastante grande. Una imagen que no sea cuadrada se centra en un cuadrado transparente. Activa «{ settings-strip-metadata }» para archivos con EXIF o XMP.
convert-icns-hint = Los iconos reciben cada uno de los tamaños 16, 32, 64, 128, 256, 512 y 1024 para los que la imagen es lo bastante grande, con las entradas para pantallas Retina. Una imagen que no sea cuadrada se centra en un cuadrado transparente. Activa «{ settings-strip-metadata }» para archivos con EXIF o XMP.
convert-svg-hint = Los archivos SVG se dibujan al tamaño que indican los ajustes de redimensionado y pueden ampliarse. El texto usa las fuentes instaladas en este equipo; se omite un archivo que necesite una fuente que falta. Sin un tamaño definido, un icono de Windows se dibuja a 256 píxeles en su lado largo y uno de macOS a 1024.
convert-alpha-hint = Se omitirán las imágenes con transparencia.
convert-discard-hdr-hint = Usa la base SDR de las fotos Ultra HDR JPEG y Apple HEIF con mapa de ganancia compatibles y descarta el mapa de ganancia. Si está desactivado, estas fotos se omiten.
convert-replace-transparency-hint = Rellena las zonas transparentes con el color que elijas para que la copia sea totalmente opaca. Si está desactivado, la transparencia se conserva cuando el formato de destino la admite; si no, la imagen se omite.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Deja fuera de las copias los datos EXIF y XMP (cámara, fecha y ubicación). Se conserva el perfil de color y la orientación ya se aplica a los píxeles.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Elimina de las copias el lugar donde se tomaron las fotos y conserva los demás metadatos. Se omite una foto cuya ubicación no se pueda eliminar de forma segura. No se comprueban textos como descripciones y palabras clave.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Añade a las copias JPEG, PNG y GIF un breve comentario que indica que se convirtieron con { $app }, con su versión, el formato de destino y el tamaño. Ayuda a identificar las copias convertidas, también en otras herramientas. El comentario ocupa unos 60 bytes. Las copias WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO e ICNS no lo reciben.

statistics-conversions = Conversiones
statistics-conversions-none = Aún no hay conversiones de formato.
statistics-converted-files = Archivos convertidos
statistics-conversions-size = Tamaño de entrada → salida
statistics-conversions-change = Cambio de tamaño
settings-section-watched = Carpetas supervisadas
watch-description = Las imágenes nuevas se optimizan mientras { $app } esté abierto, aunque esté minimizado u oculto en la bandeja. Cada carpeta guarda copias en una carpeta de salida o reemplaza los originales.
watch-enable-path = Supervisar { $path }
watch-off = Supervisión desactivada
watch-active = Esperando imágenes nuevas
watch-paused = Supervisión en pausa
watch-waiting = Esperando a que termine el lote actual
watch-starting = Iniciando la supervisión…
watch-folder-unavailable = Carpeta no disponible
watch-folders-required = Añade una carpeta para empezar a supervisarla.
watch-output-required = Elige una carpeta de salida antes de iniciar la supervisión.
watch-output-unavailable = La carpeta de salida no está disponible.
watch-output-contains-source = La carpeta de salida no puede ser una carpeta supervisada ni contenerla.
watch-output-changed = La carpeta de salida ha cambiado de ubicación. Vuelve a seleccionarla en los ajustes.
watch-start-failed = No se ha podido iniciar la supervisión. Comprueba que se pueda acceder a las carpetas.
watch-source-folders = Carpetas que se van a supervisar
watch-output-folder = Carpeta de salida de las imágenes supervisadas
watch-recursive = Incluir subcarpetas
watch-initial = Procesar también las imágenes que ya están en la carpeta
watch-remove-path = Quitar la carpeta supervisada { $path }
watch-open-path = Abrir la carpeta supervisada { $path }
watch-open-output = Abrir la carpeta de salida { $path }
watch-edit-path = Editar la carpeta supervisada { $path }
watch-editor = Carpeta supervisada
watch-editor-new = Añadir una carpeta supervisada
watch-editor-help = Estos ajustes se aplican solo a esta carpeta y parten de los ajustes de Optimizar.
watch-formats-all = Seleccionar todos
watch-formats-none = Desmarcar todos
watch-format-disabled = Desactivado en Ajustes.
watch-formats-empty = Esta carpeta no hará nada hasta que selecciones un formato activado en Ajustes.
watch-source-no-backup = Los archivos SVG, ICO e ICNS suelen ser archivos fuente. Al reescribirlos aquí, no se guarda una copia de seguridad.
watch-replace-hint = Cada imagen nueva se reemplaza cuando su versión optimizada ocupa menos. Antes se guarda una copia de seguridad.
watch-replace-no-backup = Cada imagen nueva se reemplaza sin preguntar cuando su versión optimizada ocupa menos. No se puede deshacer.
watch-replace-unavailable = El registro de reemplazos no está disponible. Los originales no se han modificado.
watch-save = Guardar
watch-remove-title = ¿Dejar de supervisar esta carpeta?
watch-remove-note = { $path } y sus ajustes se quitarán de la lista. No se elimina ningún archivo.
watch-cancel-batch = Cancelar el lote actual
watch-indicator = Carpetas supervisadas · { $state } · { $count } procesadas
watch-recent = Resultados recientes
watch-no-results = No se han procesado imágenes supervisadas en esta sesión.
compare-formats = Comparar formatos
compare-close = Cerrar comparación
compare-profile = Perfil de conversión
compare-waiting = Esperando a que termine el lote de carpetas supervisadas…
compare-reading = Leyendo el original…
compare-original = Original
compare-original-format = Formato original
compare-picture = Imagen original: { $name }
compare-queued = En cola
compare-running = Convirtiendo…
compare-column-size = Tamaño final
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, orden ascendente
       *[descending] { $label }, orden descendente
    }
compare-saving =
    { $direction ->
        [larger] { $change } más grande
        [smaller] { $change } más pequeño
       *[same] Mismo tamaño
    }
compare-exact = Píxeles idénticos
compare-below-target = Por debajo del objetivo de { $score }
compare-heic-colour-warning = Los colores pueden variar en otras aplicaciones
compare-smallest = Copia más pequeña
compare-preview = Vista previa
compare-preview-format = Ver vista previa de { $format }
compare-preview-unavailable = No se pudo decodificar la imagen para la vista previa.
compare-use-format = Convertir a este formato
compare-convert-format = Convertir a { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Abrir { $app }
tray-watch = Supervisar carpetas
tray-quit = Salir de { $app }
