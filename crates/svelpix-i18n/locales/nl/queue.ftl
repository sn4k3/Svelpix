queue-title = Optimalisatiewachtrij ({ $count })
queue-discovering = Foto’s zoeken…
queue-pending = Wacht op start · { $count }
queue-empty = Nog geen foto’s.
queue-col-file = Bestand
queue-col-format = Formaat
queue-col-type = Type
queue-col-size = Voor / Na
queue-col-status = Status
queue-progress = { $done } van { $total } klaar

status-discovered = Wachtend
status-optimizing = Optimaliseren…
status-optimized = { $percent } bespaard ({ $saved })
status-would-optimize = Zou { $percent } besparen ({ $saved })
status-larger = { $percent } groter
convert-status-larger = Geconverteerd · { $percent } groter
status-skipped = Overgeslagen
status-failed = Mislukt
status-cancelled = Geannuleerd

badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Beweging

queue-search = Bestanden zoeken
queue-no-match = Geen bestanden komen overeen met de zoekopdracht of het filter.
queue-filter-all = Alle
queue-filter-active = Bezig
queue-filter-optimized = Geoptimaliseerd
queue-filter-skipped = Overgeslagen
queue-filter-failed = Mislukt
history-filter-converted = Geconverteerd
history-filter-resized = Formaat gewijzigd
queue-sort-added = Toegevoegd
queue-sort-name = Naam
queue-sort-format = Formaat
queue-sort-size = Grootte
queue-sort-savings = Besparing
queue-selected =
    { $count ->
        [one] { $count } bestand geselecteerd
       *[other] { $count } bestanden geselecteerd
    }
action-retry = Opnieuw proberen
action-remove = Uit lijst verwijderen
remove-confirm-title = Uit de lijst verwijderen?
remove-confirm-queue =
    { $count ->
        [one] Weet je zeker dat je de geselecteerde afbeelding uit de wachtrij wilt verwijderen?
       *[other] Weet je zeker dat je de { $count } geselecteerde afbeeldingen uit de wachtrij wilt verwijderen?
    }
remove-confirm-convert =
    { $count ->
        [one] Weet je zeker dat je de geselecteerde afbeelding uit de conversielijst wilt verwijderen?
       *[other] Weet je zeker dat je de { $count } geselecteerde afbeeldingen uit de conversielijst wilt verwijderen?
    }
remove-confirm-note = Bestanden op de schijf veranderen niet.
action-show-in-folder = In map tonen
action-copy-path = Pad kopiëren
action-clear-selection = Selectie wissen
notice-queue-restored =
    { $count ->
        [one] { $count } item uit de vorige sessie hersteld. Start wanneer je klaar bent.
       *[other] { $count } items uit de vorige sessie hersteld. Start wanneer je klaar bent.
    }
action-open-default = Openen met standaardapp
badge-resized = { $width } × { $height }
badge-not-resized = Formaat niet gewijzigd
queue-not-resized = Formaat niet gewijzigd: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Verliesvrij
queue-compression =-kwaliteit { $quality } · SSIMULACRA2-score { $score }
queue-compression-lossless = Verliesvrij: dezelfde pixels, kleiner bestand
