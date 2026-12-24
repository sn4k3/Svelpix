queue-title = Coda di ottimizzazione ({ $count })
queue-discovering = Ricerca foto…
queue-pending = In attesa · { $count }
queue-empty = Nessuna foto.
queue-col-file = File
queue-col-format = Formato
queue-col-type = Tipo
queue-col-size = Prima / Dopo
queue-col-status = Stato
queue-progress = { $done } di { $total }
status-discovered = In attesa
status-optimizing = Ottimizzazione…
status-optimized = Risparmio { $percent } ({ $saved })
status-would-optimize = Risparmio previsto { $percent } ({ $saved })
status-larger = { $percent } più grande
convert-status-larger = Convertita · { $percent } più grande
status-skipped = Saltato
status-failed = Errore
status-cancelled = Annullato
badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Movimento

queue-search = Cerca file
queue-no-match = Nessun file corrisponde alla ricerca o al filtro.
queue-filter-all = Tutti
queue-filter-active = In corso
queue-filter-optimized = Ottimizzati
queue-filter-skipped = Saltati
queue-filter-failed = Non riusciti
history-filter-converted = Convertiti
history-filter-resized = Ridimensionati
queue-sort-added = Aggiunta
queue-sort-name = Nome
queue-sort-format = Formato
queue-sort-size = Dimensione
queue-sort-savings = Risparmio
queue-selected =
    { $count ->
        [one] { $count } file selezionato
       *[other] { $count } file selezionati
    }
action-retry = Riprova
action-remove = Rimuovi dall’elenco
remove-confirm-title = Rimuovere dall’elenco?
remove-confirm-queue =
    { $count ->
        [one] Vuoi davvero rimuovere l’immagine selezionata dalla coda?
       *[other] Vuoi davvero rimuovere le { $count } immagini selezionate dalla coda?
    }
remove-confirm-convert =
    { $count ->
        [one] Vuoi davvero rimuovere l’immagine selezionata dall’elenco di conversione?
       *[other] Vuoi davvero rimuovere le { $count } immagini selezionate dall’elenco di conversione?
    }
remove-confirm-note = I file sul disco non vengono modificati.
action-show-in-folder = Mostra nella cartella
action-copy-path = Copia percorso
action-clear-selection = Annulla selezione
notice-queue-restored =
    { $count ->
        [one] Ripristinato { $count } elemento dall’ultima sessione. Avvia quando vuoi.
       *[other] Ripristinati { $count } elementi dall’ultima sessione. Avvia quando vuoi.
    }
action-open-default = Apri con l’app predefinita
badge-resized = { $width } × { $height }
badge-not-resized = Non ridimensionata
queue-not-resized = Non ridimensionata: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Senza perdita
queue-compression = Qualità { $quality } · punteggio SSIMULACRA2 { $score }
queue-compression-lossless = Senza perdita: stessi pixel, file più piccolo
