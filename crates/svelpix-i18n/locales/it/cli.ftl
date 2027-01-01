cli-result-optimized = ottimizzato { $before } → { $after } (−{ $percent })
cli-result-would-optimize = previsione { $before } → { $after } (−{ $percent })
cli-result-skipped = saltato: { $reason }
cli-result-failed = errore: { $reason }
cli-result-cancelled = annullato
cli-summary = Elaborati: { $processed }, ottimizzati: { $optimized }, saltati: { $skipped }, errori: { $failed }.
cli-saved = Risparmio: { $saved } su { $original } ({ $percent }).
cli-would-save = Risparmio previsto: { $saved } su { $original } ({ $percent }).
cli-output-required = Indica la destinazione con --output salvo con --dry-run.
cli-inspect-format = Formato
cli-inspect-dimensions = Dimensioni
cli-inspect-hdr = Mappa di guadagno HDR
cli-inspect-motion = Foto in movimento
cli-inspect-optimizable = Ottimizzabile
cli-yes = sì
cli-no = no
cli-inspect-components = Componenti: { $count }
jpeg-coding-baseline = di base
jpeg-coding-extended-sequential = sequenziale esteso
jpeg-coding-progressive = progressivo
jpeg-coding-lossless = senza perdita
jpeg-coding-hierarchical = gerarchico
jpeg-coding-arithmetic-sequential = sequenziale aritmetico
jpeg-coding-arithmetic-progressive = progressivo aritmetico
jpeg-coding-arithmetic-lossless = aritmetico senza perdita
cli-inspect-quality = Qualità originale stimata
cli-inspect-quality-exact = { $quality } (tabelle standard)
cli-inspect-quality-approx = circa { $quality } (tabelle personalizzate)
cli-history-unavailable = Cronologia non disponibile: { $error }
cli-history-empty = Cronologia vuota.
cli-history-stats = Voci { $entries }, ottimizzati { $optimized }, saltati { $skipped }, errori { $failed }. Risparmio { $saved } su { $original }.
cli-history-cleared = Voci eliminate: { $count }.
history-status-optimized = ottimizzato
history-status-converted = convertito
history-status-resized = ridimensionato
history-status-skipped = saltato
history-status-failed = errore
history-status-cancelled = annullato
cli-help-heading-usage = Uso:
cli-help-heading-arguments = Argomenti
cli-help-heading-options = Opzioni
cli-help-heading-commands = Comandi
cli-help-value-command = COMANDO
cli-help-flag-help = Mostra aiuto
cli-help-flag-version = Mostra versione
cli-help-subcommand-help = Mostra questo messaggio o l’aiuto dei sottocomandi indicati
cli-help-arg-language = Lingua dell’interfaccia: system o codice BCP 47 (es. it).
cli-help-inspect = Ispeziona formato, HDR, movimento e ottimizzabilità in sola lettura.
cli-help-inspect-arg-paths = File da esaminare.
cli-help-inspect-arg-json = Mostra JSON con versione.
cli-help-optimize = Ottimizza in un’altra cartella o sostituisci gli originali con --replace.
cli-help-optimize-arg-paths = File o cartelle.
cli-help-optimize-arg-output = Destinazione richiesta salvo con --dry-run o --replace. Mantiene la struttura delle cartelle.
cli-help-optimize-arg-profile = Profilo di ottimizzazione: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o il nome di un profilo salvato nell’app.
cli-help-optimize-arg-recursive = Includi sottocartelle (predefinito).
cli-help-optimize-arg-no_recursive = Escludi sottocartelle.
cli-help-optimize-arg-dry_run = Valuta in memoria senza scrivere.
cli-help-optimize-arg-no_clobber_fail = Se il file esiste, segnala errore senza rinominarlo.
cli-help-optimize-arg-json = Mostra alla fine un documento JSON con versione.
cli-help-optimize-arg-jsonl = JSON Lines: un risultato per file e un riepilogo finale.
cli-help-optimize-arg-workers = Thread di lavoro (0 = automatico).
cli-help-optimize-arg-quiet = Mostra solo il riepilogo.
cli-help-optimize-arg-no_history = Non leggere né scrivere la cronologia locale per questa esecuzione.
cli-help-optimize-arg-max_size = Dimensione massima della copia, ad esempio 500KB o 2MB. Le copie ancora più grandi vengono codificate con qualità inferiore finché non rientrano. Incompatibile con --replace.
cli-help-optimize-arg-name = Suffisso delle copie, ad esempio -web, o il loro nome completo se contiene {"{name}"}. Anche {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. L’estensione viene aggiunta.
cli-help-optimize-arg-unsigned_copies = Crea copie non firmate omettendo le credenziali di contenuto C2PA (firme) supportate. Incompatibile con --replace.
cli-help-optimize-arg-unsigned_in_place = Con --replace: omette le credenziali di contenuto C2PA (firme) supportate dagli originali sostituiti. Solo un backup conserva il file firmato.
cli-help-optimize-arg-memory_budget_mib = Memoria totale in MiB (8192 predefiniti). Le foto grandi riducono il parallelismo. Quelle oltre il limite vengono saltate con RESOURCE_LIMIT.
cli-help-history = Cronologia locale (statistiche, voci recenti, pulizia).
cli-help-history-stats = Totali cronologia locale.
cli-help-history-stats-arg-json = Mostra JSON con versione.
cli-help-history-list = Ultime voci, dalla più recente.
cli-help-history-list-arg-limit = Numero di voci (massimo 10000).
cli-help-history-list-arg-json = Mostra JSON con versione.
cli-help-history-clear = Elimina tutta la cronologia.
cli-help-mcp = Server locale Model Context Protocol.
cli-help-mcp-serve = Servi MCP su stdio. Accesso negato per impostazione predefinita.
cli-help-mcp-serve-arg-allow_read_all = Consenti lettura da qualsiasi percorso di ingresso.
cli-help-mcp-serve-arg-allow_replace = Consenti sostituzione esplicita degli originali autorizzati con backup.
cli-help-mcp-serve-arg-stdio = Usa stdio (obbligatorio, nessun ascolto di rete).
cli-help-mcp-serve-arg-allow_read = Cartella leggibile (ripetibile). Nessuna predefinita.
cli-help-mcp-serve-arg-allow_write = Cartella per copie ottimizzate (ripetibile). Nessuna predefinita.
cli-help-optimize-arg-replace = Sostituisci originali (richiede --yes). Backup verificato salvo con --no-backup.
cli-help-optimize-arg-no_backup = Con --replace non conservare backup.
cli-help-optimize-arg-yes = Conferma --replace per questa esecuzione.
cli-help-journal = Registro sostituzioni: elenco, recupero, ripristino e pulizia dei backup.
cli-help-journal-list = Ultime sostituzioni, dalla più recente.
cli-help-journal-list-arg-limit = Numero di voci.
cli-help-journal-list-arg-json = Mostra JSON con versione.
cli-help-journal-recover = Recupera sostituzioni interrotte da arresti o blackout.
cli-help-journal-restore = Ripristina l’originale dal backup.
cli-help-journal-restore-arg-id = Numero voce (vedi journal list).
cli-help-journal-prune = Elimina backup delle sostituzioni completate da più giorni di quelli indicati.
cli-help-journal-prune-arg-older_than_days = Età minima in giorni (0 = tutte le sostituzioni completate).
cli-help-journal-prune-arg-yes = Conferma eliminazione backup.
cli-help-journal-prune-arg-json = Mostra JSON con versione.
cli-replace-needs-yes = --replace modifica gli originali. Conferma con --yes (backup salvo con --no-backup) o usa --output per creare copie.
cli-replace-unavailable = Sostituzione non disponibile: { $error }
cli-result-replaced = sostituito { $before } → { $after } (−{ $percent })
cli-result-backup = backup: { $path }
cli-journal-recovered = Sostituzioni interrotte recuperate: { $count }.
cli-journal-empty = Nessuna sostituzione registrata.
cli-journal-nothing-to-recover = Nulla da recuperare.
cli-journal-restored = Voce n. { $id } ripristinata: { $path }
cli-journal-restore-failed = Ripristino non riuscito: { $error }
cli-journal-prune-needs-yes = La pulizia elimina definitivamente i backup. Conferma con --yes.
cli-journal-pruned = Backup eliminati: { $count } ({ $size }).
cli-journal-prune-kept = Backup conservati perché diversi dagli originali: { $count } ({ $ids }).
journal-state-prepared = preparato
journal-state-backed-up = backup eseguito
journal-state-staged = pronto per l’applicazione
journal-state-committing = applicazione in corso
journal-state-committed = sostituito
journal-state-rolled-back = annullato
journal-state-needs-attention = RICHIEDE ATTENZIONE
journal-state-restored = ripristinato

## Diagnostica, esportazione, convalida, benchmark e cartelle monitorate.
cli-help-arg-verbose = Messaggi diagnostici su stderr (senza percorsi né metadati delle immagini).
cli-help-common-arg-workers = Numero massimo di thread di lavoro (0 = deciso da --resource-mode).
cli-help-common-arg-disable_format = Ignora i file sorgente in questo formato. L’opzione può essere ripetuta.
cli-help-validate-arg-strip_metadata = Verifica che i metadati rimovibili siano stati eliminati e che l’orientamento di visualizzazione e il profilo colore siano stati conservati.
cli-help-common-arg-resource_mode = Distribuzione del lavoro: quiet (meno thread), balanced o maximum (tutti i processori).
cli-help-common-arg-memory_budget_mib = Memoria di lavoro utilizzabile contemporaneamente da tutti i thread, in MiB (predefinito 8192).
cli-help-common-arg-exclude = Salta i file che corrispondono a un modello (ripetibile). Usa *, ** e ?; un modello con / si applica al percorso sotto la cartella aggiunta.
cli-help-common-arg-min_savings_percent = Risparmio minimo, in percentuale, per conservare un file (predefinito 1).
cli-help-common-arg-min_savings_kib = Risparmio minimo, in KiB, per conservare un file (predefinito 0).
cli-help-common-arg-csv = Scrivi anche un report CSV di tutti i file in questo percorso.
cli-help-common-arg-quiet = Mostra solo il riepilogo.
cli-help-export = Salva le copie ridimensionate o convertite in una cartella separata.
cli-help-export-arg-paths = File e/o cartelle.
cli-help-export-arg-output = Cartella di output (obbligatoria). La struttura relativa delle cartelle viene mantenuta.
cli-help-export-arg-preset = Preimpostazione di esportazione: web (2560 px), email (1600 px), original-size o custom.
cli-help-export-arg-format = Converte in JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO o ICNS. Usa auto per tenere la copia più piccola, escludendo TIFF, BMP, ICO e ICNS. Ometti questa opzione per mantenere il formato di origine. I file SVG vengono disegnati alla dimensione richiesta, che può superare quella del documento. Senza una dimensione impostata, un’icona di Windows viene disegnata a 256 pixel sul lato lungo e una di macOS a 1024.
cli-help-export-arg-lossless = Richiede la conversione senza perdita. Disponibile per PNG, WebP, JPEG XL, TIFF, BMP, ICO e ICNS. Per le immagini statiche, con auto vengono provati solo PNG, WebP e JPEG XL. È disponibile anche il GIF animato se conserva i pixel esatti.
cli-help-export-arg-max_width = Larghezza massima in pixel (0 = illimitata). Non ingrandisce mai.
cli-help-export-arg-max_height = Altezza massima in pixel (0 = illimitata). Non ingrandisce mai.
cli-help-export-arg-min_score = Punteggio SSIMULACRA2 minimo della codifica rispetto all’immagine ridimensionata (50–100).
cli-help-export-arg-no_recursive = Non scorrere le sottocartelle.
cli-help-export-arg-max_size = Dimensione massima della copia, ad esempio 500KB o 2MB. La qualità viene ridotta finché la copia non rientra; le dimensioni in pixel no.
cli-help-export-arg-name = Suffisso delle copie, ad esempio -web, o il loro nome completo se contiene {"{name}"}. Anche {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. L’estensione viene aggiunta.
cli-help-export-arg-dry_run = Valuta in memoria; non scrive nulla.
cli-help-export-arg-json = Stampa un unico documento JSON con versione alla fine.
cli-help-export-arg-jsonl = Trasmetti JSON Lines: un risultato per file, poi una riga di riepilogo.
cli-help-validate = Confronta un candidato ottimizzato con l’originale secondo un profilo. Codice di uscita 3 se la convalida non riesce.
cli-help-validate-arg-original = File originale.
cli-help-validate-arg-candidate = Candidato da confrontare con l’originale.
cli-help-validate-arg-profile = Profilo le cui soglie si applicano: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o il nome di un profilo salvato nell’app.
cli-help-validate-arg-unsigned_copies = Accetta un candidato senza la credenziale di contenuto C2PA (firma) dell’originale.
cli-help-validate-arg-json = Stampa JSON con versione.
cli-help-benchmark = Misura risparmio, punteggi e velocità su un insieme di foto senza scrivere immagini.
cli-help-benchmark-arg-paths = Cartelle o file da misurare (mai modificati).
cli-help-benchmark-arg-output = Cartella per benchmark.json e benchmark.csv.
cli-help-benchmark-arg-profile = Profilo da misurare: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o il nome di un profilo salvato nell’app.
cli-help-watch = Ottimizza le foto appena arrivano nelle cartelle monitorate, in una cartella di output separata.
cli-help-watch-arg-paths = Cartelle da monitorare.
cli-help-watch-arg-output = Cartella di output delle copie ottimizzate (gli originali non vengono mai sostituiti).
cli-help-watch-arg-profile = Profilo di ottimizzazione: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing o il nome di un profilo salvato nell’app.
cli-help-watch-arg-no_recursive = Non monitorare le sottocartelle.
cli-help-watch-arg-settle_ms = Millisecondi in cui un file deve restare invariato prima di essere ottimizzato.
cli-help-watch-arg-initial_scan = Ottimizza anche le foto già presenti nelle cartelle all’avvio del monitoraggio.
cli-help-watch-arg-stop_after_secs = Fermati dopo questo numero di secondi (0 = fino all’interruzione).
cli-help-watch-arg-jsonl = Stampa JSON Lines (un risultato per file).
cli-result-exported = esportato { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = verrebbe esportato { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } file elaborato
       *[other] { $processed } file elaborati
    }: { $exported } esportati, { $skipped } saltati, { $failed } non riusciti. Esportati { $output } a partire da { $original }.
cli-export-format-unsupported = L’esportazione in { $format } non è disponibile in questa versione.
cli-exclude-invalid = I modelli di esclusione non possono essere vuoti né superare 256 caratteri.
cli-csv-failed = Impossibile scrivere il report CSV: { $error }
cli-validate-read-failed = Impossibile leggere i file: { $error }
cli-validate-passed = Convalida superata.
cli-validate-failed = Convalida non riuscita: { $reason }
cli-validate-secondary = Metrica secondaria (informativa) { $metric }: { $value }
cli-check-passed = { "[" }superato]
cli-check-failed = { "[" }NON RIUSCITO]
cli-check-not-applicable = { "[" }n/d]
cli-check-not-evaluated = { "[" }non valutato]
cli-benchmark-done =
    { $count ->
        [one] { $count } file misurato
       *[other] { $count } file misurati
    }: risparmierebbe { $saved } su { $original }, { $rate } file al minuto. Report: { $path }
cli-watch-started =
    { $count ->
        [one] Monitoraggio di { $count } cartella. Le copie ottimizzate vanno in { $output }. Premi Ctrl+C per fermare.
       *[other] Monitoraggio di { $count } cartelle. Le copie ottimizzate vanno in { $output }. Premi Ctrl+C per fermare.
    }

cli-help-export-arg-resize = Regole di ridimensionamento incluse: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 o print-3-2. Sostituisce la dimensione del preset; --max-width e --max-height restano valide.
cli-help-export-arg-long_edge = Lunghezza massima del lato lungo in pixel. Non ingrandisce mai.
cli-help-export-arg-max_megapixels = Numero massimo di pixel in megapixel, ad esempio 12. Non ingrandisce mai.
cli-help-export-arg-aspect = Ritaglia il centro a proporzioni come 1:1, 4:5 o 16:9.
cli-help-export-arg-fixed_orientation = Applica --aspect e il riquadro così come indicati, senza ruotarli con la foto.
cli-help-common-arg-strip_metadata = Rimuove i metadati dai file generati (EXIF, XMP, IPTC, commenti); profilo ICC, orientamento e struttura della gain map HDR o del Motion Photo vengono mantenuti.
cli-help-common-arg-strip_location = Rimuovi solo il luogo dello scatto (GPS e campi del luogo). I file la cui posizione non può essere rimossa vengono saltati.
cli-help-common-arg-keep_debug_data = Mantiene i dati di debug della fotocamera (come i record di debug Qualcomm), rimossi per impostazione predefinita; ignorato con --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Ottimizza di nuovo le copie di { $app } se è possibile comprimerle di più, rimuovere HDR o metadati o ridimensionarle. Disattivato per impostazione predefinita.
cli-help-common-arg-include_externally_optimized = Elabora anche le foto già compresse da un altro ottimizzatore (JPEGmini, jpeg-recompress); per impostazione predefinita vengono saltate. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Non aggiunge il commento di ottimizzazione ({ $app }, versione e profilo) alle copie JPEG, PNG e GIF.
cli-help-common-arg-discard_hdr = Rimuove le mappe di guadagno supportate dalle copie Ultra HDR JPEG e Apple HEIC. Le foto in movimento HDR vengono ignorate.

## update

cli-help-update = Cerca una versione più recente e installala.
cli-help-update-arg-check = Solo controllo; non scaricare né installare.
cli-help-update-arg-yes = Scarica e installa senza chiedere.
cli-help-update-arg-prerelease = Includi le versioni preliminari.
cli-update-up-to-date = { $app } { $version } è la versione più recente.
cli-update-available = { $app } { $version } è disponibile (installata: { $current }). Pagina della versione: { $url }
cli-update-needs-yes = Aggiungi --yes per scaricarla, verificarla e installarla.
cli-update-downloading = Download di { $name } ({ $size })…
cli-update-after-exit = Il programma di installazione si avvia al termine di questo comando.
cli-update-installed = { $app } { $version } installato.
cli-update-failed = Aggiornamento non riuscito: { $error }

cli-help-common-arg-png_level = PNG · Livello di ottimizzazione (0–6, Predefinito 2)
cli-help-common-arg-avif_speed = AVIF · Velocità di codifica (0–10, Predefinito 8)
cli-help-common-arg-jxl_effort = JPEG XL · Impegno di codifica (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Sostituisci la trasparenza con questo colore, scritto come #RRGGBB. Richiede --format.
cli-help-export-arg-drop_unknown_metadata = Rimuovi i dati non riconosciuti, come i segmenti privati della fotocamera, invece di saltare il file. I dati dopo l’immagine vengono comunque saltati. Richiede --format.
cli-profile-unknown = Profilo sconosciuto “{ $name }”. Profili disponibili: { $ids }.
