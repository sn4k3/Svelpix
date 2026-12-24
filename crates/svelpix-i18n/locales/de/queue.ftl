queue-title = Warteschlange ({ $count })
queue-discovering = Fotos werden gesucht…
queue-pending = Wartend · { $count }
queue-empty = Noch keine Fotos.
queue-col-file = Datei
queue-col-format = Format
queue-col-type = Typ
queue-col-size = Vorher / Nachher
queue-col-status = Status
queue-progress = { $done } von { $total }
status-discovered = Wartend
status-optimizing = Optimierung…
status-optimized = { $percent } gespart ({ $saved })
status-would-optimize = { $percent } möglich ({ $saved })
status-larger = { $percent } größer
convert-status-larger = Konvertiert · { $percent } größer
status-skipped = Übersprungen
status-failed = Fehler
status-cancelled = Abgebrochen
badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Bewegung

queue-search = Dateien suchen
queue-no-match = Keine Datei entspricht der Suche oder dem Filter.
queue-filter-all = Alle
queue-filter-active = In Arbeit
queue-filter-optimized = Optimiert
queue-filter-skipped = Übersprungen
queue-filter-failed = Fehlgeschlagen
history-filter-converted = Konvertiert
history-filter-resized = Skaliert
queue-sort-added = Hinzugefügt
queue-sort-name = Name
queue-sort-format = Format
queue-sort-size = Größe
queue-sort-savings = Ersparnis
queue-selected =
    { $count ->
        [one] { $count } Datei ausgewählt
       *[other] { $count } Dateien ausgewählt
    }
action-retry = Erneut versuchen
action-remove = Aus der Liste entfernen
remove-confirm-title = Aus der Liste entfernen?
remove-confirm-queue =
    { $count ->
        [one] Möchten Sie das ausgewählte Bild wirklich aus der Warteschlange entfernen?
       *[other] Möchten Sie die { $count } ausgewählten Bilder wirklich aus der Warteschlange entfernen?
    }
remove-confirm-convert =
    { $count ->
        [one] Möchten Sie das ausgewählte Bild wirklich aus der Konvertierungsliste entfernen?
       *[other] Möchten Sie die { $count } ausgewählten Bilder wirklich aus der Konvertierungsliste entfernen?
    }
remove-confirm-note = Dateien auf dem Datenträger bleiben unverändert.
action-show-in-folder = Im Ordner anzeigen
action-copy-path = Pfad kopieren
action-clear-selection = Auswahl aufheben
notice-queue-restored =
    { $count ->
        [one] { $count } Eintrag aus der letzten Sitzung wiederhergestellt. Starten Sie, wann Sie möchten.
       *[other] { $count } Einträge aus der letzten Sitzung wiederhergestellt. Starten Sie, wann Sie möchten.
    }
action-open-default = Mit Standard-App öffnen
badge-resized = { $width } × { $height }
badge-not-resized = Nicht skaliert
queue-not-resized = Nicht skaliert: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Verlustfrei
queue-compression =-Qualität { $quality } · SSIMULACRA2-Wert { $score }
queue-compression-lossless = Verlustfrei: gleiche Pixel, kleinere Datei
