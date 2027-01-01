cli-result-optimized = optimiert { $before } → { $after } (−{ $percent })
cli-result-would-optimize = Prognose { $before } → { $after } (−{ $percent })
cli-result-skipped = übersprungen: { $reason }
cli-result-failed = Fehler: { $reason }
cli-result-cancelled = abgebrochen
cli-summary = Verarbeitet: { $processed }, optimiert: { $optimized }, übersprungen: { $skipped }, Fehler: { $failed }.
cli-saved = { $saved } von { $original } gespart ({ $percent }).
cli-would-save = Prognose: { $saved } von { $original } gespart ({ $percent }).
cli-output-required = Zielordner mit --output angeben, außer bei --dry-run.
cli-inspect-format = Format
cli-inspect-dimensions = Abmessungen
cli-inspect-hdr = HDR-Gain-Map
cli-inspect-motion = Bewegungsfoto
cli-inspect-optimizable = Optimierbar
cli-yes = ja
cli-no = nein
cli-inspect-components = Komponenten: { $count }
jpeg-coding-baseline = Basis
jpeg-coding-extended-sequential = erweitert sequenziell
jpeg-coding-progressive = progressiv
jpeg-coding-lossless = verlustfrei
jpeg-coding-hierarchical = hierarchisch
jpeg-coding-arithmetic-sequential = arithmetisch sequenziell
jpeg-coding-arithmetic-progressive = arithmetisch progressiv
jpeg-coding-arithmetic-lossless = arithmetisch verlustfrei
cli-inspect-quality = Geschätzte Quellqualität
cli-inspect-quality-exact = { $quality } (Standardtabellen)
cli-inspect-quality-approx = ca. { $quality } (eigene Tabellen)
cli-history-unavailable = Verlauf nicht verfügbar: { $error }
cli-history-empty = Verlauf ist leer.
cli-history-stats = Einträge { $entries }, optimiert { $optimized }, übersprungen { $skipped }, Fehler { $failed }. { $saved } von { $original } gespart.
cli-history-cleared = Gelöschte Einträge: { $count }.
history-status-optimized = optimiert
history-status-converted = konvertiert
history-status-resized = skaliert
history-status-skipped = übersprungen
history-status-failed = Fehler
history-status-cancelled = abgebrochen
cli-help-heading-usage = Aufruf:
cli-help-heading-arguments = Argumente
cli-help-heading-options = Optionen
cli-help-heading-commands = Befehle
cli-help-value-command = BEFEHL
cli-help-flag-help = Hilfe anzeigen
cli-help-flag-version = Version anzeigen
cli-help-subcommand-help = Diese Meldung oder Hilfe zu Unterbefehlen anzeigen
cli-help-arg-language = Oberflächensprache: system oder BCP-47-Tag (z. B. de).
cli-help-inspect = Format, HDR, Bewegung und Optimierbarkeit nur lesend prüfen.
cli-help-inspect-arg-paths = Zu prüfende Dateien.
cli-help-inspect-arg-json = JSON mit Versionsangabe ausgeben.
cli-help-optimize = Fotos in einen Zielordner optimieren oder Originale mit --replace ersetzen.
cli-help-optimize-arg-paths = Dateien oder Ordner.
cli-help-optimize-arg-output = Zielordner erforderlich außer bei --dry-run oder --replace. Ordnerstruktur bleibt erhalten.
cli-help-optimize-arg-profile = Optimierungsprofil: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing oder der Name eines in der App gespeicherten Profils.
cli-help-optimize-arg-recursive = Unterordner einbeziehen (Standard).
cli-help-optimize-arg-no_recursive = Unterordner ausschließen.
cli-help-optimize-arg-dry_run = Im Speicher prüfen, nichts schreiben.
cli-help-optimize-arg-no_clobber_fail = Bei vorhandenem Ziel Fehler melden statt umbenennen.
cli-help-optimize-arg-json = Am Ende ein JSON-Dokument mit Version ausgeben.
cli-help-optimize-arg-jsonl = JSON Lines: ein Ergebnis pro Datei, dann Zusammenfassung.
cli-help-optimize-arg-workers = Arbeitsthreads (0 = automatisch).
cli-help-optimize-arg-quiet = Nur Zusammenfassung ausgeben.
cli-help-optimize-arg-no_history = Lokalen Verlauf diesmal weder lesen noch schreiben.
cli-help-optimize-arg-max_size = Maximale Größe einer Kopie, etwa 500KB oder 2MB. Noch größere Kopien werden mit geringerer Qualität kodiert, bis sie passen. Nicht mit --replace möglich.
cli-help-optimize-arg-name = Suffix der Kopien, etwa -web, oder ihr ganzer Name, wenn er {"{name}"} enthält. Außerdem {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. Die Endung wird ergänzt.
cli-help-optimize-arg-unsigned_copies = Unsignierte Kopien ohne unterstützte C2PA-Inhaltsnachweise (Signaturen) erstellen. Unvereinbar mit --replace.
cli-help-optimize-arg-unsigned_in_place = Mit --replace: unterstützte C2PA-Inhaltsnachweise (Signaturen) aus den ersetzten Originalen weglassen. Nur eine Sicherung behält die signierte Datei.
cli-help-optimize-arg-memory_budget_mib = Gesamtspeicher in MiB (Standard 8192). Große Fotos verringern die Parallelität. Fotos über dem Limit werden mit RESOURCE_LIMIT übersprungen.
cli-help-history = Lokaler Verlauf (Statistik, letzte Einträge, Löschen).
cli-help-history-stats = Summen des lokalen Verlaufs.
cli-help-history-stats-arg-json = JSON mit Versionsangabe ausgeben.
cli-help-history-list = Letzte Einträge, neueste zuerst.
cli-help-history-list-arg-limit = Anzahl der Einträge (maximal 10000).
cli-help-history-list-arg-json = JSON mit Versionsangabe ausgeben.
cli-help-history-clear = Gesamten Verlauf löschen.
cli-help-mcp = Lokaler Model Context Protocol-Server.
cli-help-mcp-serve = MCP über stdio bereitstellen. Zugriff standardmäßig verweigert.
cli-help-mcp-serve-arg-allow_read_all = Alle Eingabepfade zum Lesen freigeben.
cli-help-mcp-serve-arg-allow_replace = Explizites Ersetzen freigegebener Eingaben mit Sicherung erlauben.
cli-help-mcp-serve-arg-stdio = stdio verwenden (erforderlich, kein Netzwerkdienst).
cli-help-mcp-serve-arg-allow_read = Leseordner (mehrfach möglich). Standard: keiner.
cli-help-mcp-serve-arg-allow_write = Zielordner für optimierte Kopien (mehrfach möglich). Standard: keiner.
cli-help-optimize-arg-replace = Originale ersetzen (erfordert --yes). Geprüfte Sicherungen außer bei --no-backup.
cli-help-optimize-arg-no_backup = Bei --replace keine Sicherungen behalten.
cli-help-optimize-arg-yes = --replace für diesen Lauf bestätigen.
cli-help-journal = Ersetzungsjournal: Auflisten, Wiederherstellen und Bereinigen von Sicherungen.
cli-help-journal-list = Letzte Ersetzungen, neueste zuerst.
cli-help-journal-list-arg-limit = Anzahl der Einträge.
cli-help-journal-list-arg-json = JSON mit Versionsangabe ausgeben.
cli-help-journal-recover = Durch Absturz oder Stromausfall unterbrochene Ersetzungen bereinigen.
cli-help-journal-restore = Original aus Sicherung wiederherstellen.
cli-help-journal-restore-arg-id = Eintragsnummer (siehe journal list).
cli-help-journal-prune = Sicherungen abgeschlossener Ersetzungen nach der angegebenen Tagesfrist löschen.
cli-help-journal-prune-arg-older_than_days = Mindestalter in Tagen (0 = alle abgeschlossenen).
cli-help-journal-prune-arg-yes = Löschen der Sicherungen bestätigen.
cli-help-journal-prune-arg-json = JSON mit Versionsangabe ausgeben.
cli-replace-needs-yes = --replace ändert Originale. Mit --yes bestätigen (Sicherung außer bei --no-backup) oder mit --output Kopien erstellen.
cli-replace-unavailable = Ersetzen nicht verfügbar: { $error }
cli-result-replaced = ersetzt { $before } → { $after } (−{ $percent })
cli-result-backup = Sicherung: { $path }
cli-journal-recovered = Bereinigte unterbrochene Ersetzungen: { $count }.
cli-journal-empty = Keine Ersetzungen erfasst.
cli-journal-nothing-to-recover = Nichts wiederherzustellen.
cli-journal-restored = Eintrag #{ $id } wiederhergestellt: { $path }
cli-journal-restore-failed = Wiederherstellung fehlgeschlagen: { $error }
cli-journal-prune-needs-yes = Die Bereinigung löscht Sicherungen endgültig. Mit --yes bestätigen.
cli-journal-pruned = Gelöschte Sicherungen: { $count } ({ $size }).
cli-journal-prune-kept = Wegen Abweichung vom Original behaltene Sicherungen: { $count } ({ $ids }).
journal-state-prepared = vorbereitet
journal-state-backed-up = gesichert
journal-state-staged = bereitgestellt
journal-state-committing = wird übernommen
journal-state-committed = ersetzt
journal-state-rolled-back = zurückgesetzt
journal-state-needs-attention = PRÜFUNG NÖTIG
journal-state-restored = wiederhergestellt

## Diagnose, Export, Validierung, Benchmark und überwachte Ordner.
cli-help-arg-verbose = Diagnosemeldungen auf stderr (ohne Pfade oder Bildmetadaten).
cli-help-common-arg-workers = Höchstzahl an Arbeitsthreads (0 = durch --resource-mode bestimmt).
cli-help-common-arg-disable_format = Überspringt Quelldateien in diesem Format. Kann mehrfach angegeben werden.
cli-help-validate-arg-strip_metadata = Prüfen, ob entfernbare Metadaten gelöscht wurden und Anzeigeausrichtung und Farbprofil erhalten blieben.
cli-help-common-arg-resource_mode = Arbeitsverteilung: quiet (weniger Threads), balanced oder maximum (alle Prozessoren).
cli-help-common-arg-memory_budget_mib = Arbeitsspeicher, den alle Threads gleichzeitig nutzen dürfen, in MiB (Standard 8192).
cli-help-common-arg-exclude = Dateien überspringen, die einem Muster entsprechen (wiederholbar). Verwenden Sie *, ** und ?; ein Muster mit / gilt für den Pfad unterhalb des hinzugefügten Ordners.
cli-help-common-arg-min_savings_percent = Mindestersparnis in Prozent, damit eine Datei behalten wird (Standard 1).
cli-help-common-arg-min_savings_kib = Mindestersparnis in KiB, damit eine Datei behalten wird (Standard 0).
cli-help-common-arg-csv = Zusätzlich einen CSV-Bericht aller Dateien an diesen Pfad schreiben.
cli-help-common-arg-quiet = Nur die Zusammenfassung ausgeben.
cli-help-export = Speichert verkleinerte oder konvertierte Kopien in einem separaten Ordner.
cli-help-export-arg-paths = Dateien und/oder Ordner.
cli-help-export-arg-output = Ausgabeordner (erforderlich). Die relative Ordnerstruktur bleibt erhalten.
cli-help-export-arg-preset = Exportvorgabe: web (2560 px), email (1600 px), original-size oder custom.
cli-help-export-arg-format = Konvertiert in JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO oder ICNS. auto behält die kleinste Kopie und schließt TIFF, BMP, ICO und ICNS aus. Ohne diese Option bleibt das Quellformat erhalten. SVG-Dateien werden in der angeforderten Größe gezeichnet, die größer als das Dokument sein kann. Ohne Größenvorgabe wird ein Windows-Symbol mit 256 Pixeln an der längeren Seite gezeichnet, ein macOS-Symbol mit 1024.
cli-help-export-arg-lossless = Verlangt verlustfreie Konvertierung. Verfügbar für PNG, WebP, JPEG XL, TIFF, BMP, ICO und ICNS. Für Einzelbilder mit auto werden nur PNG, WebP und JPEG XL versucht. Animierte GIF-Kopien sind bei exakten Pixeln ebenfalls möglich.
cli-help-export-arg-max_width = Maximale Breite in Pixeln (0 = unbegrenzt). Vergrößert nie.
cli-help-export-arg-max_height = Maximale Höhe in Pixeln (0 = unbegrenzt). Vergrößert nie.
cli-help-export-arg-min_score = Minimaler SSIMULACRA2-Wert der Kodierung gegenüber dem verkleinerten Bild (50–100).
cli-help-export-arg-no_recursive = Unterordner nicht durchsuchen.
cli-help-export-arg-max_size = Maximale Größe einer Kopie, etwa 500KB oder 2MB. Die Qualität sinkt, bis die Kopie passt; die Abmessungen bleiben gleich.
cli-help-export-arg-name = Suffix der Kopien, etwa -web, oder ihr ganzer Name, wenn er {"{name}"} enthält. Außerdem {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. Die Endung wird ergänzt.
cli-help-export-arg-dry_run = Im Speicher auswerten; nichts schreiben.
cli-help-export-arg-json = Am Ende ein versioniertes JSON-Dokument ausgeben.
cli-help-export-arg-jsonl = JSON Lines streamen: ein Ergebnis pro Datei, danach eine Zusammenfassungszeile.
cli-help-validate = Einen optimierten Kandidaten nach einem Profil mit dem Original vergleichen. Exitcode 3, wenn die Validierung fehlschlägt.
cli-help-validate-arg-original = Originaldatei.
cli-help-validate-arg-candidate = Kandidat, der mit dem Original verglichen wird.
cli-help-validate-arg-profile = Profil, dessen Schwellenwerte gelten: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing oder der Name eines in der App gespeicherten Profils.
cli-help-validate-arg-unsigned_copies = Einen Kandidaten ohne den C2PA-Inhaltsnachweis (Signatur) des Originals akzeptieren.
cli-help-validate-arg-json = Versioniertes JSON ausgeben.
cli-help-benchmark = Ersparnis, Werte und Geschwindigkeit an einer Fotoauswahl messen, ohne Bilder zu schreiben.
cli-help-benchmark-arg-paths = Zu messende Ordner oder Dateien (werden nie verändert).
cli-help-benchmark-arg-output = Ordner für benchmark.json und benchmark.csv.
cli-help-benchmark-arg-profile = Zu messendes Profil: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing oder der Name eines in der App gespeicherten Profils.
cli-help-watch = Fotos optimieren, sobald sie in überwachten Ordnern eintreffen, in einen separaten Ausgabeordner.
cli-help-watch-arg-paths = Zu überwachende Ordner.
cli-help-watch-arg-output = Ausgabeordner für optimierte Kopien (Originale werden nie ersetzt).
cli-help-watch-arg-profile = Optimierungsprofil: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing oder der Name eines in der App gespeicherten Profils.
cli-help-watch-arg-no_recursive = Unterordner nicht überwachen.
cli-help-watch-arg-settle_ms = Millisekunden, die eine Datei unverändert bleiben muss, bevor sie optimiert wird.
cli-help-watch-arg-initial_scan = Auch Fotos optimieren, die beim Start der Überwachung bereits in den Ordnern liegen.
cli-help-watch-arg-stop_after_secs = Nach so vielen Sekunden beenden (0 = bis zur Unterbrechung).
cli-help-watch-arg-jsonl = JSON Lines ausgeben (ein Ergebnis pro Datei).
cli-result-exported = exportiert { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = würde exportieren { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } Datei verarbeitet
       *[other] { $processed } Dateien verarbeitet
    }: { $exported } exportiert, { $skipped } übersprungen, { $failed } fehlgeschlagen. { $output } aus { $original } exportiert.
cli-export-format-unsupported = Der Export als { $format } ist in dieser Version nicht verfügbar.
cli-exclude-invalid = Ausschlussmuster dürfen nicht leer sein und höchstens 256 Zeichen haben.
cli-csv-failed = Der CSV-Bericht konnte nicht geschrieben werden: { $error }
cli-validate-read-failed = Die Dateien konnten nicht gelesen werden: { $error }
cli-validate-passed = Validierung bestanden.
cli-validate-failed = Validierung fehlgeschlagen: { $reason }
cli-validate-secondary = Sekundäre Metrik (informativ) { $metric }: { $value }
cli-check-passed = { "[" }bestanden]
cli-check-failed = { "[" }FEHLGESCHLAGEN]
cli-check-not-applicable = { "[" }entfällt]
cli-check-not-evaluated = { "[" }nicht geprüft]
cli-benchmark-done =
    { $count ->
        [one] { $count } Datei gemessen
       *[other] { $count } Dateien gemessen
    }: würde { $saved } von { $original } sparen, { $rate } Dateien pro Minute. Bericht: { $path }
cli-watch-started =
    { $count ->
        [one] { $count } Ordner wird überwacht. Optimierte Kopien landen in { $output }. Mit Strg+C beenden.
       *[other] { $count } Ordner werden überwacht. Optimierte Kopien landen in { $output }. Mit Strg+C beenden.
    }

cli-help-export-arg-resize = Integrierte Größenregeln: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 oder print-3-2. Ersetzt die Größe der Vorgabe; --max-width und --max-height gelten weiterhin.
cli-help-export-arg-long_edge = Maximale Länge der längsten Seite in Pixeln. Vergrößert nie.
cli-help-export-arg-max_megapixels = Maximale Pixelzahl in Megapixeln, etwa 12. Vergrößert nie.
cli-help-export-arg-aspect = Schneidet die Mitte auf ein Seitenverhältnis wie 1:1, 4:5 oder 16:9 zu.
cli-help-export-arg-fixed_orientation = Wendet --aspect und den Größenrahmen unverändert an, statt sie mit dem Foto zu drehen.
cli-help-common-arg-strip_metadata = Entfernt Metadaten aus den Ausgaben (EXIF, XMP, IPTC, Kommentare); ICC-Profil, Ausrichtung und die Struktur von HDR-Gain-Map oder Motion Photo bleiben erhalten.
cli-help-common-arg-strip_location = Nur den Aufnahmeort entfernen (GPS und Ortsfelder). Dateien, deren Standort sich nicht entfernen lässt, werden übersprungen.
cli-help-common-arg-keep_debug_data = Behält Kamera-Debugdaten (etwa Qualcomm-Debugdaten), die standardmäßig entfernt werden; wird mit --strip-metadata ignoriert. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Optimiert Kopien von { $app } erneut, wenn stärkere Komprimierung, das Entfernen von HDR oder Metadaten oder eine Größenänderung möglich ist. Standardmäßig deaktiviert.
cli-help-common-arg-include_externally_optimized = Verarbeitet auch Fotos, die ein anderer Optimierer (JPEGmini, jpeg-recompress) bereits komprimiert hat; standardmäßig werden sie übersprungen. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Fügt JPEG-, PNG- und GIF-Kopien keinen Optimierungskommentar ({ $app }, Version und Profil) hinzu.
cli-help-common-arg-discard_hdr = Entfernt unterstützte Gain-Maps aus Ultra-HDR-JPEG- und Apple-HEIC-Kopien. HDR-Bewegungsfotos werden übersprungen.

## update

cli-help-update = Nach einer neueren Version suchen und sie installieren.
cli-help-update-arg-check = Nur prüfen; nichts herunterladen oder installieren.
cli-help-update-arg-yes = Ohne Rückfrage herunterladen und installieren.
cli-help-update-arg-prerelease = Vorabversionen einbeziehen.
cli-update-up-to-date = { $app } { $version } ist die neueste Version.
cli-update-available = { $app } { $version } ist verfügbar (installiert: { $current }). Release-Seite: { $url }
cli-update-needs-yes = Mit --yes wird sie heruntergeladen, geprüft und installiert.
cli-update-downloading = { $name } wird heruntergeladen ({ $size })…
cli-update-after-exit = Das Installationsprogramm startet, sobald dieser Befehl beendet ist.
cli-update-installed = { $app } { $version } installiert.
cli-update-failed = Update fehlgeschlagen: { $error }

cli-help-common-arg-png_level = PNG · Optimierungsstufe (0–6, Standard 2)
cli-help-common-arg-avif_speed = AVIF · Encodergeschwindigkeit (0–10, Standard 8)
cli-help-common-arg-jxl_effort = JPEG XL · Encoderaufwand (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Transparenz durch diese Farbe ersetzen, geschrieben als #RRGGBB. Erfordert --format.
cli-help-export-arg-drop_unknown_metadata = Unbekannte Daten wie private Kamerasegmente entfernen, statt die Datei zu überspringen. Daten nach dem Bild werden weiterhin übersprungen. Erfordert --format.
cli-profile-unknown = Unbekanntes Profil „{ $name }“. Verfügbare Profile: { $ids }.
