app-tagline = Meno spazio. Stesso splendore.
image-filter = Immagini
replace-originals = Sostituisci originali
copy-destination-folder = In una cartella a scelta
copy-name-example = Esempio: { $name }
copy-name = Nome o suffisso
copy-name-hint = Un testo senza {"{name}"} viene aggiunto al nome originale: _web → IMG_1234_web.jpg. Con {"{name}"} è il nome completo: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Entrambi possono usare {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} è larghezza e altezza, ad esempio 1920x1080. {"{profile}"} è il profilo, ad esempio web-sharing. Da {"{camera}"} a {"{focal}"} descrivono lo scatto e danno unknown quando la foto non lo indica. La data è quella dello scatto o, se manca, quella nel nome o dell’ultima modifica del file. Anche {"{phone_name}"} è un nome completo: IMG_20260714_183005. Data, cartella, fotocamera, obiettivo o dimensioni già presenti nel nome originale non vengono ripetuti. L’estensione viene aggiunta e un nome già usato riceve un numero. Lascia vuoto per il nome abituale.
copy-name-invalid = Usa solo i segnaposto indicati, senza \ / : * ? " < > | e senza spazio o punto alla fine
copy-name-presets = Nomi predefiniti
copy-name-preset-default = Predefinito
copy-name-preset-profile = Profilo
copy-name-preset-profile-quality = Profilo e qualità
copy-name-preset-profile-score = Profilo e punteggio
copy-name-preset-size = Dimensioni
copy-name-preset-date = Data e nome
copy-name-preset-date-time = Data, ora e nome
copy-name-preset-phone = Stile telefono
copy-name-preset-folder = Cartella e nome
copy-name-preset-camera = Fotocamera e nome
copy-limit = Dimensione massima del file
copy-limit-hint = Una copia ancora più grande viene codificata di nuovo con qualità inferiore finché non rientra nel limite. Le dimensioni in pixel non cambiano. Una foto che risulterebbe chiaramente rovinata, o senza qualità da ridurre, viene saltata.
copy-limit-none = Nessun limite
copy-limit-custom = Personalizzata…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Dimensione in MB
copy-limit-invalid = Inserisci una dimensione da { $low } a { $high } MB. Resta in uso l’ultima dimensione valida.
copy-limit-needs-copies = Il limite vale per le copie, non per gli originali sostituiti.
replace-hint = L’ottimizzazione automatica avvia subito la coda. Prima di ogni sostituzione viene salvato un backup.
backup-folder = Backup in una cartella
backup-trash = Copia nel cestino
backup-none = Nessun backup
backup-default = Scegli cartella…
backup-trash-hint = La copia rimane nel cestino finché non viene svuotato.
backup-none-hint = La sostituzione è irreversibile. L’ottimizzazione automatica avvia subito la coda.
backup-trash-error = Impossibile confermare lo spostamento nel cestino. Controlla la copia in { $path }.
action-replace = Ottimizza e sostituisci
replace-store-required = Per i backup serve una cartella locale delle impostazioni.
app-provisional-name = Nome provvisorio
drop-title = Trascina qui foto o cartelle
drop-hint = Ottimizza le immagini conservando gli originali.
drop-quick-toggles = Impostazioni rapide: SDR, metadati e altro
notice-dismiss = Chiudi avviso
drop-active = Rilascia per aggiungere
action-add-files = Aggiungi file…
action-add-folder = Aggiungi cartella…
action-optimize = Ottimizza
action-preview-savings = Anteprima risparmio
action-preview-savings-tooltip = Prova i file in attesa senza scrivere nulla. Richiede quasi lo stesso tempo dell’esecuzione reale. Disattiva l’ottimizzazione automatica per controllare i file prima che inizino.
estimate-running = Controllo { $done } di { $total }…
estimate-saved = Risparmieresti { $saved } ({ $percent })
estimate-none = Qui non c’è nulla da risparmiare.
estimate-larger = Le copie occuperebbero { $size } in più degli originali.
estimate-files = File con un risultato: { $count } di { $total }
action-cancel = Annulla
action-pause = Pausa
action-resume = Riprendi
action-stop = Interrompi
stop-title = Interrompere il lavoro?
stop-detail-batch = I file completati vengono mantenuti. I file in elaborazione non vengono scritti e quelli in attesa non vengono elaborati.
stop-detail-preview = L’anteprima del risparmio si interrompe. Nessun file viene scritto.
stop-detail-watched = Si interrompe solo l’elaborazione in corso. I file completati vengono mantenuti e quelli in elaborazione non vengono scritti. Le cartelle restano monitorate e i file in attesa vengono elaborati subito dopo.
stop-detail-update = Il download si interrompe e non viene installato nulla.
notice-batch-crashed = L’elaborazione si è interrotta in modo imprevisto. Ciò che non è stato completato è di nuovo in attesa.
notice-watch-crashed = L’elaborazione si è interrotta in modo imprevisto. Il monitoraggio è in pausa; riprendilo per riprovare.
action-open-output = Apri cartella
action-change-output = Modifica…
action-clear = Svuota elenco
action-choose-output = Scegli cartella di destinazione…
action-settings = Impostazioni
action-close = Chiudi
action-done = Fine
label-profile = Profilo di ottimizzazione
profile-show-list = Mostra i profili in un elenco
option-changed = Diverso dal valore predefinito
label-output = Destinazione
label-output-not-set = Non impostata
label-auto-optimize = Ottimizza automaticamente
label-recursive = Includi sottocartelle
label-preservation = Protezione rigorosa di HDR e metadati
profile-lossless = Senza perdita
profile-lossless-desc = Mantiene invariato ogni pixel. Il risparmio è in genere minore.
profile-maximum-quality = Qualità massima
profile-maximum-quality-desc = Privilegia i dettagli fini, anche se il file resta più grande.
profile-balanced = Bilanciato
profile-balanced-desc = Consigliato per la maggior parte delle foto. Riduce le dimensioni e conserva i dettagli.
profile-high-compression = Compressione elevata
profile-high-compression-desc = File molto più piccoli che restano vicini all’originale.
profile-maximum-compression = Compressione massima
profile-maximum-compression-desc = Privilegia file più piccoli. Alcuni dettagli possono andare persi.
profile-web-sharing = Web e condivisione
profile-web-sharing-desc = File molto più piccoli da condividere. I dettagli fini possono andare persi: conserva gli originali.
profile-tip-custom-desc = Usa le impostazioni scelte, con una codifica o una ricerca adattiva.
summary-original = Dimensione originale
summary-output = Dimensione finale
summary-saved = Spazio risparmiato
summary-none = —
session-title = Riepilogo sessione
session-optimized = File ottimizzati: { $count }
profile-new = Nuovo…
profile-edit = Modifica…
profile-default-name = Personalizzato { $count }
profile-editor = Profilo personalizzato
profile-name = Nome profilo
profile-name-help = Scegli un nome univoco da 1 a 48 caratteri per riconoscere il profilo nell’elenco.
profile-quality-help = Da 1 a 100. Valori più alti conservano più dettagli ma di solito producono file più grandi. Anche a 100 si possono perdere dettagli.
profile-score-help = Confronta l’immagine ottimizzata con l’originale. Le foto sotto questa soglia vengono ignorate. Alzala per richiedere una maggiore somiglianza.
profile-sampling-help = Originale mantiene il campionamento della foto. 4:4:4 conserva la piena risoluzione del colore. 4:2:2 la dimezza in orizzontale e 4:2:0 su entrambi gli assi.
profile-tables-help = Determinano quali dettagli scarta il JPEG. Inizia con Robidoux. L’allegato K è la scelta classica e MS-SSIM privilegia la somiglianza visiva.
profile-coding-help = Il JPEG progressivo mostra un’anteprima che diventa più nitida durante il caricamento. Disattivalo per caricare l’immagine dall’alto verso il basso.
profile-help = Questo profilo codifica una volta con le tue impostazioni o, se attivata, esegue una ricerca adattiva. Le foto vengono saltate se qualità o risparmio non bastano. Le gain map HDR supportate vengono conservate.
profile-invalid-name = Usa da 1 a 48 caratteri.
profile-duplicate = Nome già usato. Scegline un altro.
profile-quality = Qualità
profile-score = SSIMULACRA2 minimo
profile-sampling = Sottocampionamento cromatico
profile-source = Origine
profile-tables = Tabelle di quantizzazione
profile-annex = Allegato K
profile-coding = Codifica
profile-progressive = JPEG progressivo
profile-confirm-delete = Conferma eliminazione
profile-delete = Elimina profilo
profile-save = Salva e usa
profile-summary = Un tentativo · Qualità { $quality } · SSIMULACRA2 minimo { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = JPEG sequenziale
profile-tip-adaptive = Qualità JPEG adattiva · { $low }–{ $high }
    Fino a { $count } ricodifiche e 2 prove senza perdita
    Sottocampionamento originale · Tabelle Robidoux
    JPEG sequenziale e progressivo
profile-tip-lossless = Pixel identici · Nessuna riquantizzazione
    Sottocampionamento e tabelle originali
    2 prove · JPEG sequenziale e progressivo
profile-tip-custom = Qualità fissa · { $quality }
    Sottocampionamento · { $sampling }
    Tabelle · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Aree ≥ { $region }
profile-tip-savings = Risparmio minimo · { $percent }% e { $kib } KiB
profile-tip-savings-percent = Risparmio minimo · { $percent }%
summary-files = File: { $count }
onboarding-title = Benvenuto in { $app }
onboarding-body = Scegli dove salvare le copie ottimizzate. { $app } mantiene la struttura delle cartelle.
onboarding-choose = Scegli cartella di destinazione
onboarding-later = Più tardi
notice-output-required = Scegli una cartella di destinazione prima di ottimizzare.
session-counts = Ottimizzati { $optimized } · Saltati { $skipped } · Annullati { $cancelled } · Errori { $failed }
notice-settings-recovered = Impossibile leggere le impostazioni. Si usano i valori predefiniti. Se possibile il file danneggiato viene salvato come settings.invalid.toml nella stessa cartella.
notice-dialog-failed = Impossibile aprire la finestra di selezione file.
close-busy-title = Interrompere il lavoro e chiudere?
close-busy-detail = { $app } sta ancora elaborando immagini. Se chiudi ora, il lavoro si interrompe: i file completati vengono mantenuti, quelli incompleti non vengono scritti e gli originali non vengono mai modificati.
close-busy-close = Chiudi comunque
close-busy-keep = Continua a lavorare
notice-closing = Interruzione del lavoro in corso prima della chiusura…
about-title = Informazioni su { $app }
about-version = Versione { $version }
about-provisional = «{ $app }» è un nome provvisorio.
about-copyright = Copyright { $years } © { $publisher }
about-author = Autore: { $author }
about-license = Concesso in licenza Apache 2.0.
about-description = { $app } ottimizza e converte le immagini in locale e salva copie per impostazione predefinita.
about-section-system = Sistema
about-section-components = Componenti
about-version-label = Versione
about-build-release = Build di rilascio
about-build-debug = Build di debug
about-os = Sistema operativo
about-target = Destinazione di compilazione
about-cpu = Processore
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } thread
    }
about-memory = Memoria
about-graphics = Scheda grafica
about-graphics-software = rendering software
about-unknown = Sconosciuto
about-displays = Schermi
about-display-primary = principale
about-display-current = questa finestra
about-data-folder = Cartella dei dati
about-data-folder-none = Non disponibile
about-ui = Interfaccia
about-decoder = Decodificatore JPEG
about-encoder = Codificatore JPEG
about-transcoder = Transcodificatore JPEG senza perdita
about-metric = Metrica di qualità
about-schema = Schema dei risultati
about-copy = Copia informazioni
about-copied = Informazioni copiate negli appunti.
about-open-data = Apri cartella dei dati
notice-history-unavailable = Lotto completato. Impossibile aggiornare la cronologia locale: { $error }
preview-before = Originale · { $size }
preview-after = Copia ottimizzata · { $size }
preview-after-convert = Copia convertita · { $size }
preview-loading = Caricamento anteprima…
preview-failed = Anteprima non disponibile: { $error }
preview-icon-no-picture = Questa icona contiene solo immagini JPEG 2000 o in formati vecchi, che non possono essere mostrate.
preview-note = Anteprima SDR, colori sRGB
preview-gestures = Viste sincronizzate · Scorri per lo zoom, trascina per spostare
preview-slider-gestures = Rotellina per ingrandire, trascina per spostare · Trascina il divisore per confrontare
preview-slider = Confronta con un cursore
preview-divider = Divisore del confronto
quick-toggles-title = Impostazioni rapide
quick-toggles-hint = Ctrl due volte o Esc per chiudere
preview-zoom-in = Ingrandisci
preview-zoom-out = Riduci
preview-fit = Adatta
preview-fit-hint = Adatta l’intera foto al pannello
preview-native = 1:1
preview-size-mismatch = Le dimensioni di originale e copia non coincidono.
preview-native-hint = Dimensioni reali · Un pixel per pixel dello schermo
preview-zoom = { $percent }%
preview-close = Chiudi anteprima
preview-open-row = Confronta { $name } prima e dopo
settings-section-history = Cronologia
settings-history-enabled = Mantieni cronologia locale (riconosce copie di { $app })
settings-history-privacy = Privacy: non salvare i percorsi
settings-history-retention = Conserva per
settings-history-days = { $days } giorni
settings-history-forever = Sempre
settings-history-loading = Caricamento cronologia…
settings-history-unavailable = Cronologia non disponibile: { $error }
settings-history-empty = Cronologia vuota.
settings-history-recent = Voci recenti (prima le più recenti, ora locale)
settings-history-search = Cerca per nome o percorso del file
settings-history-matches = { $count } risultati visualizzati su { $total }
action-history-load-more = Carica altri risultati
settings-history-stats = Voci: { $entries } · Ottimizzati: { $optimized } · Risparmio totale: { $saved }
action-clear-history = Cancella cronologia
action-clear-history-confirm = Fai di nuovo clic per cancellare tutto
notice-history-cleared = Voci eliminate: { $count }.
action-restore-original = Ripristina originale
action-restore-original-for = Ripristina l’originale di { $name }
history-restore-title = Ripristinare l’originale?
history-restore-detail = La versione ottimizzata di { $name } sarà sostituita dall’originale del backup.
history-restore-done = L’originale di { $name } è stato ripristinato.
history-restore-failed = { $name } non è stato ripristinato. { $reason }
history-restore-already = Questo originale è già stato ripristinato.
history-restore-replaced-again = Il file è stato sostituito di nuovo in seguito. Ripristina prima quella sostituzione più recente.
history-restore-no-backup = Non esiste un backup di questo originale.
history-restore-backup-missing = Manca il file di backup.
history-restore-file-missing = Il file non si trova più dove è stato sostituito.
history-restore-changed = Il file è stato modificato dopo la sostituzione, quindi resta com’è. L’originale è ancora nel backup.
history-restore-busy = Attendi il termine dell’elaborazione in corso.

## Help menu

help-menu = Aiuto
help-about = Informazioni su { $app }
help-user-guide = Guida utente
help-whats-new = Novità
help-check-updates = Controlla aggiornamenti
help-report-issue = Segnala un problema
help-ask-question = Fai una domanda
help-suggest = Suggerisci un miglioramento o una nuova funzionalità
help-report-compatibility = Segnala un file HDR o Motion Photo
help-report-security = Segnala una vulnerabilità di sicurezza
help-copy-system-info = Copia informazioni di sistema
help-open-settings-folder = Apri la cartella delle impostazioni
help-website = Sito web (GitHub)
help-donate = Fai una donazione
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compressione
profile-mode-help = La compressione adattiva cerca la qualità più bassa, fino al tuo massimo, che rispetta ancora il punteggio SSIMULACRA2 minimo. Se disattivata, la foto viene codificata una volta alla qualità scelta.
profile-adaptive = Compressione adattiva
profile-group-all = Tutti i formati
profile-group-formats = Qualità per formato
profile-group-formats-help = Ogni codificatore ha una propria scala di qualità, quindi lo stesso numero dà risultati diversi. Attiva un formato per assegnargli una qualità propria. Gli altri usano la qualità qui sopra.
profile-format-shared = Usa la qualità qui sopra
profile-quality-range = Intervallo di qualità
profile-quality-range-help = La ricerca parte dall’alto e scende finché la foto rispetta il punteggio minimo, mai sotto il limite inferiore. Un limite inferiore più alto garantisce più dettaglio.
profile-summary-adaptive = Adattivo · Qualità { $min }–{ $quality } · SSIMULACRA2 minimo { $score }
profile-tip-custom-adaptive = Qualità adattiva · { $min }–{ $quality }
    Sottocampionamento · { $sampling }
    Tabelle · { $tables } · { $coding }
label-resize = Ridimensiona
resize-none = Nessun ridimensionamento
resize-none-desc = Le copie mantengono le dimensioni originali.
resize-needs-copies = Il ridimensionamento vale solo per le copie. Disattiva la sostituzione degli originali per usarlo.
resize-default-name = Ridimensiona { $count }
resize-unlimited = Illimitato
resize-editor = Profilo di ridimensionamento
resize-help = Queste regole valgono solo per le copie. Le foto non vengono mai ingrandite, e quelle già entro i limiti vengono ottimizzate come al solito.
resize-long-edge = Lato lungo
resize-long-edge-help = Limita il lato più lungo, qualunque sia l’orientamento. Lascia vuoto per nessun limite.
resize-box = Riquadro
resize-box-help = Larghezza e altezza massime. Entrambe possono restare vuote. Il riquadro ruota con la foto, salvo con orientamento fisso.
resize-box-width = Larghezza massima
resize-box-height = Altezza massima
resize-megapixels = Megapixel
resize-megapixels-help = Limita il numero totale di pixel, ad esempio 12 per 12 MP. Lascia vuoto per nessun limite.
resize-aspect = Proporzioni
resize-aspect-help = Ritaglia il centro della foto a queste proporzioni prima del ridimensionamento. Originale mantiene tutta la foto.
resize-aspect-original = Originale
resize-aspect-custom = Personalizzate
resize-orientation = Orientamento
resize-orientation-help = Per impostazione predefinita, proporzioni e riquadro seguono la foto: 4:5 diventa 5:4 per una foto orizzontale. Fissa l’orientamento per applicarli esattamente come inseriti.
resize-fixed-orientation = Orientamento fisso
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Inserisci pixel interi fino a 65.535 e megapixel fino a 1.000, oppure lascia vuoto il campo.
resize-invalid-aspect = Inserisci le proporzioni come larghezza:altezza, ad esempio 3:4.
resize-empty = Imposta almeno una regola.
resize-rule-long-edge = Lato lungo ≤ { $px } px
resize-rule-width = Larghezza ≤ { $px } px
resize-rule-height = Altezza ≤ { $px } px
resize-rule-box = Entro { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Ritaglio { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = Email (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapixel
resize-preset-square = Quadrato 1:1 (1080 px)
resize-preset-portrait-4-5 = Verticale 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Sfondo 16:9 (4K)
resize-preset-print-3-2 = Stampa 3:2

## Updates

update-check-now = Controlla aggiornamenti
update-checking = Ricerca aggiornamenti…
update-up-to-date = { $app } è aggiornato ({ $version }).
update-current = Versione installata: { $version }.
update-available-title = { $app } { $version } è disponibile
update-badge = Aggiornamento disponibile
update-badge-progress = Aggiornamento in corso…
update-whats-new = Novità
update-install = Installa e riavvia
update-skip = Salta questa versione
update-later = Più tardi
update-close = Chiudi
update-cancel = Annulla
update-retry = Riprova
update-release-page = Pagina della versione
update-downloading = Download: { $done } di { $total }
update-installing = Installazione in corso. { $app } si riavvia da solo al termine.
update-cancelled = Il download è stato annullato.
update-manual = Questa copia non può aggiornarsi da sola. Scarica la versione { $version } dalla pagina della versione.
update-admin-prompt = Il sistema chiederà la password di amministratore per installare il pacchetto.
update-wait-batch = Completa o interrompi l’ottimizzazione in corso prima di aggiornare.
update-error-network = Impossibile raggiungere GitHub. Controlla la connessione e riprova più tardi.
update-error-unsupported = Questa copia non può aggiornarsi da sola. Scarica la nuova versione dalla pagina della versione.
update-error-checksum = Non è stato possibile verificare il download, quindi non è stato installato.
update-error-not-writable = Impossibile scrivere in { $path }. Sposta { $app } in una cartella scrivibile o aggiorna dalla pagina della versione.
update-error-elevation = Servono i diritti di amministratore e non è disponibile alcuna richiesta di password. Installa il pacchetto dalla pagina della versione.
update-error-install = Installazione non riuscita ({ $detail }). La versione attuale non è cambiata.
profile-formats =
    La qualità e la ricerca adattiva si applicano ad AVIF, HEIC, JPEG, JPEG XL con perdita e WebP con perdita.
    GIF, JPEG XL senza perdita, ICNS, ICO, PNG, TIFF e WebP senza perdita restano senza perdita.
    SVG resta esatto con Senza perdita; gli altri profili possono arrotondarne i numeri.

nav-convert = Converti
convert-files = File da convertire ({ $count })
convert-drop-hint = Converti le immagini in un altro formato e conserva gli originali.
convert-status-running = Conversione in corso…
convert-status-done = Convertita
convert-output-required = Scegli una cartella di destinazione prima di convertire.
convert-copy-queue-files = Copia i file da “{ nav-queue }”
convert-use-queue-quality = Usa il profilo di “{ nav-queue }”
convert-retry-skipped = Riprova i file saltati
convert-retry-skipped-tooltip = Rimetti i file saltati nell’elenco di conversione ({ $count })
convert-discard-hdr = Converti HDR in SDR
convert-drop-unknown-metadata = Rimuovi metadati non riconosciuti
convert-drop-unknown-metadata-hint = Rimuove i dati privati della fotocamera e altri metadati non riconosciuti invece di saltare la foto. I dati dopo l’immagine vengono comunque saltati.
convert-only-smaller = Mantieni solo i file più piccoli
convert-only-smaller-hint = Salta una copia che non è più piccola dell’originale o che non raggiunge il punteggio minimo. Se disattivato, ogni foto viene convertita, alla qualità massima se il punteggio è irraggiungibile.
convert-replace-transparency = Sostituisci la trasparenza con un colore
convert-background-colour = Colore di sfondo
convert-same-folder = Stessa cartella
convert-another-folder = Un’altra cartella
convert-heic-unavailable = HEIC richiede le Estensioni di immagine HEIF e le Estensioni video HEVC su Windows, ImageIO su macOS o libheif con libde265 e x265 su Linux.
settings-format-heic = HEIC
settings-format-auto = Automatico (il più piccolo)
convert-auto-hint = Prova i formati compatibili che preservano l’immagine, trasparenza inclusa, e salva la copia più piccola. La modalità automatica richiede più tempo della scelta di un singolo formato.
convert-gif-hint = Il GIF conserva fino a 256 colori per fotogramma e supporta pixel trasparenti o opachi. La trasparenza parziale richiede uno sfondo. Il GIF conserva XMP. Attiva «{ settings-strip-metadata }» per i file con EXIF.
convert-target-format = Formato di destinazione
convert-target-format-hint =
    Il tipo di file delle copie. A cosa serve ciascuno:
    Automatico: la copia più piccola tra i formati adatti all’immagine.
    AVIF: foto leggere per il web.
    BMP: vecchi programmi Windows; non compresso e pesante.
    GIF: grafica semplice e animazioni, fino a 256 colori.
    HEIC: foto per dispositivi Apple.
    ICNS: icone per app e cartelle di macOS.
    ICO: icone per programmi, siti web e collegamenti.
    JPEG: foto che si aprono ovunque.
    JPEG XL: la qualità migliore per le dimensioni; ancora poche app lo aprono.
    PNG: screenshot, loghi e trasparenza, senza perdita.
    TIFF: stampa, modifica e archiviazione, senza perdita.
    WebP: Per pagine web, con trasparenza e animazioni GIF o APNG.
convert-profile = Profilo
convert-profile-hint = Gli stessi profili di “{ nav-queue }”, inclusi quelli personalizzati. Ogni copia ottiene il file più piccolo che raggiunge ancora il punteggio SSIMULACRA2 minimo del profilo: da circa 90 in su la differenza è difficile da notare, 70 sta bene a dimensione normale. Un profilo personalizzato imposta anche la qualità, o l’intervallo che esplora, e le sue impostazioni JPEG valgono per le copie JPEG. Senza perdita mantiene ogni pixel, nei formati che lo consentono.
convert-quality-range = Qualità adattiva · { $low }–{ $high }
convert-png-lossless = Il PNG è sempre senza perdita. Le animazioni GIF e WebP diventano APNG con gli stessi pixel e le dimensioni originali.
convert-tiff-lossless = Il TIFF è sempre senza perdita.
convert-bmp-lossless = BMP usa RGB a 8 bit non compresso e può mantenere la trasparenza.
convert-ico-hint = Le icone ricevono ciascuna delle dimensioni 256, 128, 64, 48, 32, 24 e 16 per cui l’immagine è abbastanza grande. Un’immagine non quadrata viene centrata in un quadrato trasparente. Attiva «{ settings-strip-metadata }» per i file con EXIF o XMP.
convert-icns-hint = Le icone ricevono ciascuna delle dimensioni 16, 32, 64, 128, 256, 512 e 1024 per cui l’immagine è abbastanza grande, con le voci per gli schermi Retina. Un’immagine non quadrata viene centrata in un quadrato trasparente. Attiva «{ settings-strip-metadata }» per i file con EXIF o XMP.
convert-svg-hint = I file SVG vengono disegnati alla dimensione data dalle impostazioni di ridimensionamento e possono essere ingranditi. Il testo usa i font installati su questo computer; un file che richiede un font mancante viene ignorato. Senza una dimensione impostata, un’icona di Windows viene disegnata a 256 pixel sul lato lungo e una di macOS a 1024.
convert-alpha-hint = Le immagini con trasparenza verranno saltate.
convert-discard-hdr-hint = Usa la base SDR delle foto Ultra HDR JPEG e Apple HEIF con gain map supportate e scarta la gain map. Se disattivato, queste foto vengono saltate.
convert-replace-transparency-hint = Riempie le aree trasparenti con il colore scelto, così la copia è completamente opaca. Se disattivato, la trasparenza viene mantenuta quando il formato di destinazione la supporta; altrimenti l’immagine viene saltata.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Esclude dalle copie i dati EXIF e XMP (fotocamera, data e posizione). Il profilo colore viene mantenuto e l’orientamento è già applicato ai pixel.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Rimuove dalle copie il luogo in cui sono state scattate le foto e mantiene gli altri metadati. Una foto la cui posizione non può essere rimossa in sicurezza viene saltata. Testi come didascalie e parole chiave non vengono controllati.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Aggiunge alle copie JPEG, PNG e GIF un breve commento che indica che sono state convertite con { $app }, con versione, formato di destinazione e dimensioni. Aiuta a riconoscere le copie convertite, anche in altri strumenti. Il commento occupa circa 60 byte. Le copie WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO e ICNS non lo ricevono.

statistics-conversions = Conversioni
statistics-conversions-none = Nessuna conversione di formato finora.
statistics-converted-files = File convertiti
statistics-conversions-size = Dimensione prima → dopo
statistics-conversions-change = Variazione delle dimensioni
settings-section-watched = Cartelle monitorate
watch-description = Finché { $app } è aperto, anche se ridotto a icona o nascosto nell’area di notifica, le nuove immagini vengono ottimizzate. Ogni cartella salva copie in una cartella di destinazione o sostituisce gli originali.
watch-enable-path = Monitora { $path }
watch-off = Monitoraggio disattivato
watch-active = In attesa di nuove immagini
watch-paused = Monitoraggio in pausa
watch-waiting = In attesa che termini l’elaborazione in corso
watch-starting = Avvio del monitoraggio…
watch-folder-unavailable = Cartella non disponibile
watch-folders-required = Aggiungi una cartella per avviare il monitoraggio.
watch-output-required = Scegli una cartella di destinazione prima di avviare il monitoraggio.
watch-output-unavailable = La cartella di destinazione non è disponibile.
watch-output-contains-source = La cartella di destinazione non può coincidere con una cartella monitorata né contenerla.
watch-output-changed = La cartella di destinazione è stata spostata. Selezionala di nuovo nelle impostazioni.
watch-start-failed = Impossibile avviare il monitoraggio. Verifica che le cartelle siano accessibili.
watch-source-folders = Cartelle da monitorare
watch-output-folder = Cartella di destinazione per le immagini monitorate
watch-recursive = Includi le sottocartelle
watch-initial = Elabora anche le immagini già presenti nella cartella
watch-remove-path = Rimuovi la cartella monitorata { $path }
watch-open-path = Apri la cartella monitorata { $path }
watch-open-output = Apri la cartella di destinazione { $path }
watch-edit-path = Modifica la cartella monitorata { $path }
watch-editor = Cartella monitorata
watch-editor-new = Aggiungi una cartella monitorata
watch-editor-help = Queste impostazioni valgono solo per questa cartella e partono da quelle di Ottimizza.
watch-formats-all = Seleziona tutti
watch-formats-none = Deseleziona tutti
watch-format-disabled = Disattivato nelle impostazioni.
watch-formats-empty = Questa cartella non elaborerà file finché non sarà selezionato un formato attivo nelle impostazioni.
watch-source-no-backup = I file SVG, ICO e ICNS sono spesso file sorgente. Se vengono riscritti qui, non viene salvata una copia di sicurezza.
watch-replace-hint = Ogni nuova immagine viene sostituita quando la versione ottimizzata è più piccola. Prima viene salvato un backup.
watch-replace-no-backup = Ogni nuova immagine viene sostituita senza conferma quando la versione ottimizzata è più piccola. L’operazione è irreversibile.
watch-replace-unavailable = Il registro delle sostituzioni non è disponibile. Gli originali non sono stati modificati.
watch-save = Salva
watch-remove-title = Smettere di monitorare questa cartella?
watch-remove-note = { $path } e le relative impostazioni verranno rimosse dall’elenco. Nessun file viene eliminato.
watch-cancel-batch = Annulla l’elaborazione in corso
watch-indicator = Cartelle monitorate · { $state } · { $count } elaborate
watch-recent = Risultati recenti
watch-no-results = In questa sessione non sono state elaborate immagini dalle cartelle monitorate.
compare-formats = Confronta formati
compare-close = Chiudi confronto
compare-profile = Profilo di conversione
compare-waiting = In attesa che termini il lotto delle cartelle monitorate…
compare-reading = Lettura dell’originale…
compare-original = Originale
compare-original-format = Formato originale
compare-picture = Immagine originale: { $name }
compare-queued = In coda
compare-running = Conversione in corso…
compare-column-size = Dimensione finale
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, ordine crescente
       *[descending] { $label }, ordine decrescente
    }
compare-saving =
    { $direction ->
        [larger] { $change } più grande
        [smaller] { $change } più piccolo
       *[same] Stesse dimensioni
    }
compare-exact = Pixel identici
compare-below-target = Sotto l’obiettivo di { $score }
compare-heic-colour-warning = I colori possono variare in altre app
compare-smallest = Copia più piccola
compare-preview = Anteprima
compare-preview-format = Mostra anteprima in { $format }
compare-preview-unavailable = Impossibile decodificare l’immagine per l’anteprima.
compare-use-format = Converti in questo formato
compare-convert-format = Converti in { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Apri { $app }
tray-watch = Monitora le cartelle
tray-quit = Esci da { $app }
