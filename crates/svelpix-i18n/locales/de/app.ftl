app-tagline = Weniger Speicher. Gleicher Glanz.
image-filter = Bilder
replace-originals = Originale ersetzen
copy-destination-folder = In einem Ordner nach Wahl
copy-name-example = Beispiel: { $name }
copy-name = Name oder Suffix
copy-name-hint = Text ohne {"{name}"} wird an den ursprünglichen Namen angehängt: _web → IMG_1234_web.jpg. Mit {"{name}"} ist er der ganze Name: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Beides kann {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"} enthalten. {"{size}"} steht für Breite und Höhe, etwa 1920x1080. {"{profile}"} ist das Profil, etwa web-sharing. {"{camera}"} bis {"{focal}"} beschreiben die Aufnahme und ergeben unknown, wenn das Foto nichts dazu enthält. Das Datum ist das der Aufnahme oder, wenn es fehlt, das im Namen oder das der letzten Änderung der Datei. {"{phone_name}"} ist ebenfalls ein ganzer Name: IMG_20260714_183005. Datum, Ordner, Kamera, Objektiv oder Größe werden nicht wiederholt, wenn sie schon im ursprünglichen Namen stehen. Die Endung wird ergänzt, und ein vergebener Name bekommt eine Nummer. Leer lassen für den üblichen Namen.
copy-name-invalid = Nur die genannten Platzhalter verwenden, ohne \ / : * ? " < > | und ohne Leerzeichen oder Punkt am Ende
copy-name-presets = Vorgefertigte Namen
copy-name-preset-default = Standard
copy-name-preset-profile = Profil
copy-name-preset-profile-quality = Profil und Qualität
copy-name-preset-profile-score = Profil und Punktzahl
copy-name-preset-size = Abmessungen
copy-name-preset-date = Datum und Name
copy-name-preset-date-time = Datum, Uhrzeit und Name
copy-name-preset-phone = Wie beim Smartphone
copy-name-preset-folder = Ordner und Name
copy-name-preset-camera = Kamera und Name
copy-limit = Maximale Dateigröße
copy-limit-hint = Eine Kopie, die noch größer ist, wird mit geringerer Qualität neu kodiert, bis sie passt. Ihre Abmessungen bleiben gleich. Ein Foto, das bei dieser Größe deutlich beschädigt aussähe oder keine Qualität zum Senken hat, wird übersprungen.
copy-limit-none = Keine Grenze
copy-limit-custom = Eigene Größe…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Größe in MB
copy-limit-invalid = Größe von { $low } bis { $high } MB eingeben. Die letzte gültige Größe gilt weiter.
copy-limit-needs-copies = Die Größengrenze gilt für Kopien, nicht für ersetzte Originale.
replace-hint = Die automatische Optimierung startet die Warteschlange sofort. Vor jedem Ersetzen wird eine Sicherung erstellt.
backup-folder = Sicherung in einem Ordner
backup-trash = Kopie im Papierkorb
backup-none = Keine Sicherung
backup-default = Ordner auswählen…
backup-trash-hint = Die Kopie bleibt bis zum Leeren im Papierkorb.
backup-none-hint = Das Ersetzen ist endgültig. Die automatische Optimierung startet sofort.
backup-trash-error = Verschieben in den Papierkorb nicht bestätigt. Sicherung unter { $path } prüfen.
action-replace = Optimieren und ersetzen
replace-store-required = Für Sicherungen ist ein lokaler Einstellungsordner erforderlich.
app-provisional-name = Vorläufiger Name
drop-title = Fotos oder Ordner hier ablegen
drop-hint = Bilder optimieren und Originale behalten.
drop-quick-toggles = Schnelleinstellungen: SDR, Metadaten und mehr
notice-dismiss = Hinweis schließen
drop-active = Zum Hinzufügen loslassen
action-add-files = Dateien hinzufügen…
action-add-folder = Ordner hinzufügen…
action-optimize = Optimieren
action-preview-savings = Ersparnis vorab prüfen
action-preview-savings-tooltip = Probiert die wartenden Dateien aus, ohne etwas zu schreiben. Das dauert etwa so lange wie der echte Lauf. Automatisches Optimieren ausschalten, um Dateien vor dem Start zu prüfen.
estimate-running = { $done } von { $total } geprüft…
estimate-saved = Mögliche Ersparnis: { $saved } ({ $percent })
estimate-none = Hier gibt es nichts zu sparen.
estimate-larger = Die Kopien wären { $size } größer als die Originale.
estimate-files = Dateien mit Ergebnis: { $count } von { $total }
action-cancel = Abbrechen
action-pause = Pausieren
action-resume = Fortsetzen
action-stop = Beenden
stop-title = Arbeit beenden?
stop-detail-batch = Fertige Dateien bleiben erhalten. Die Dateien, die gerade verarbeitet werden, werden nicht geschrieben, und wartende Dateien werden nicht verarbeitet.
stop-detail-preview = Die Vorabprüfung der Ersparnis wird beendet. Es werden keine Dateien geschrieben.
stop-detail-watched = Nur der laufende Vorgang wird beendet. Fertige Dateien bleiben erhalten, und die Dateien, die gerade verarbeitet werden, werden nicht geschrieben. Die Ordner werden weiter überwacht, und wartende Dateien werden als Nächstes verarbeitet.
stop-detail-update = Der Download wird beendet und nichts wird installiert.
notice-batch-crashed = Die Verarbeitung wurde unerwartet beendet. Was nicht fertig wurde, wartet wieder.
notice-watch-crashed = Die Verarbeitung wurde unerwartet beendet. Die Überwachung ist pausiert; setzen Sie sie fort, um es erneut zu versuchen.
action-open-output = Ordner öffnen
action-change-output = Ändern…
action-clear = Liste leeren
action-choose-output = Zielordner wählen…
action-settings = Einstellungen
action-close = Schließen
action-done = Fertig
label-profile = Optimierungsprofil
profile-show-list = Profile in einer Liste anzeigen
option-changed = Weicht vom Standard ab
label-output = Ausgabe
label-output-not-set = Nicht festgelegt
label-auto-optimize = Automatisch optimieren
label-recursive = Unterordner einbeziehen
label-preservation = Strenger Schutz für HDR und Metadaten
profile-lossless = Verlustfrei
profile-lossless-desc = Alle Pixel bleiben unverändert. Die Einsparung ist meist geringer.
profile-maximum-quality = Maximale Qualität
profile-maximum-quality-desc = Bewahrt feine Details, auch wenn die Datei dadurch größer bleibt.
profile-balanced = Ausgewogen
profile-balanced-desc = Für die meisten Fotos empfohlen. Reduziert die Dateigröße und erhält Details.
profile-high-compression = Hohe Kompression
profile-high-compression-desc = Deutlich kleinere Dateien, die dem Original noch sehr nahekommen.
profile-maximum-compression = Maximale Kompression
profile-maximum-compression-desc = Kleinere Dateien haben Vorrang. Feine Details können verloren gehen.
profile-web-sharing = Web und Teilen
profile-web-sharing-desc = Viel kleinere Dateien zum Teilen. Feine Details können verloren gehen, Originale daher aufbewahren.
profile-tip-custom-desc = Verwendet Ihre Einstellungen, mit einer Kodierung oder einer adaptiven Suche.
summary-original = Originalgröße
summary-output = Ausgabegröße
summary-saved = Platz gespart
summary-none = —
session-title = Sitzungsübersicht
session-optimized = Optimierte Dateien: { $count }
profile-new = Neu…
profile-edit = Bearbeiten…
profile-default-name = Benutzerdefiniert { $count }
profile-editor = Eigenes Profil
profile-name = Profilname
profile-name-help = Wählen Sie einen eindeutigen Namen mit 1 bis 48 Zeichen für die Profilliste.
profile-quality-help = Von 1 bis 100. Höhere Werte erhalten mehr Details, erzeugen aber meist größere Dateien. Auch bei 100 sind Verluste möglich.
profile-score-help = Vergleicht das optimierte Bild mit dem Original. Fotos unter diesem Wert werden übersprungen. Ein höherer Wert verlangt größere Ähnlichkeit.
profile-sampling-help = Original behält die Farbabtastung bei. 4:4:4 erhält die volle Farbauflösung. 4:2:2 halbiert sie horizontal, 4:2:0 in beiden Richtungen.
profile-tables-help = Die Tabellen bestimmen, welche Details JPEG verwirft. Beginnen Sie mit Robidoux. Anhang K ist die klassische Wahl, MS-SSIM bevorzugt visuelle Ähnlichkeit.
profile-coding-help = Progressive JPEGs werden beim Laden schrittweise schärfer. Deaktivieren Sie die Option, um das Bild von oben nach unten zu laden.
profile-help = Dieses Profil kodiert einmal mit Ihren Einstellungen oder sucht, wenn aktiviert, adaptiv. Fotos werden übersprungen, wenn Qualität oder Ersparnis nicht reichen. Unterstützte HDR-Gain-Maps bleiben erhalten.
profile-invalid-name = 1 bis 48 Zeichen eingeben.
profile-duplicate = Name bereits vergeben. Anderen Namen wählen.
profile-quality = Qualität
profile-score = SSIMULACRA2-Minimum
profile-sampling = Farbunterabtastung
profile-source = Quelle
profile-tables = Quantisierungstabellen
profile-annex = Anhang K
profile-coding = Kodierung
profile-progressive = Progressives JPEG
profile-confirm-delete = Löschen bestätigen
profile-delete = Profil löschen
profile-save = Speichern und nutzen
profile-summary = Ein Versuch · Qualität { $quality } · SSIMULACRA2 mindestens { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = Sequenzielles JPEG
profile-tip-adaptive = Adaptive JPEG-Qualität · { $low }–{ $high }
    Bis zu { $count } Neukodierungen und 2 verlustfreie Versuche
    Originalunterabtastung · Robidoux-Tabellen
    Sequenzielles und progressives JPEG
profile-tip-lossless = Identische Pixel · Keine Neuquantisierung
    Ursprüngliche Unterabtastung und Tabellen
    2 Versuche · Sequenzielles und progressives JPEG
profile-tip-custom = Feste Qualität · { $quality }
    Unterabtastung · { $sampling }
    Tabellen · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Regionen ≥ { $region }
profile-tip-savings = Mindesteinsparung · { $percent } % und { $kib } KiB
profile-tip-savings-percent = Mindesteinsparung · { $percent } %
summary-files = Dateien: { $count }
onboarding-title = Willkommen bei { $app }
onboarding-body = Speicherort für optimierte Kopien wählen. { $app } behält die Ordnerstruktur bei.
onboarding-choose = Zielordner wählen
onboarding-later = Später
notice-output-required = Vor der Optimierung einen Zielordner wählen.
session-counts = Optimiert { $optimized } · Übersprungen { $skipped } · Abgebrochen { $cancelled } · Fehler { $failed }
notice-settings-recovered = Einstellungen nicht lesbar. Standardwerte werden verwendet. Die beschädigte Datei bleibt nach Möglichkeit als settings.invalid.toml im selben Ordner erhalten.
notice-dialog-failed = Dateidialog konnte nicht geöffnet werden.
close-busy-title = Arbeit abbrechen und schließen?
close-busy-detail = { $app } verarbeitet noch Bilder. Wenn Sie jetzt schließen, wird die Arbeit beendet: Fertige Dateien bleiben erhalten, unfertige werden nicht geschrieben und Originale werden nie verändert.
close-busy-close = Trotzdem schließen
close-busy-keep = Weiterarbeiten
notice-closing = Laufende Arbeit wird vor dem Schließen beendet…
about-title = Über { $app }
about-version = Version { $version }
about-provisional = „{ $app }“ ist ein vorläufiger Name.
about-copyright = Copyright { $years } © { $publisher }
about-author = Autor: { $author }
about-license = Lizenziert unter der Apache-Lizenz 2.0.
about-description = { $app } optimiert und konvertiert Bilder lokal und speichert standardmäßig Kopien.
about-section-system = System
about-section-components = Komponenten
about-version-label = Version
about-build-release = Release-Build
about-build-debug = Debug-Build
about-os = Betriebssystem
about-target = Build-Ziel
about-cpu = Prozessor
about-cpu-threads =
    { $count ->
        [one] { $count } Thread
       *[other] { $count } Threads
    }
about-memory = Arbeitsspeicher
about-graphics = Grafikkarte
about-graphics-software = Software-Rendering
about-unknown = Unbekannt
about-displays = Bildschirme
about-display-primary = Hauptbildschirm
about-display-current = dieses Fenster
about-data-folder = Datenordner
about-data-folder-none = Nicht verfügbar
about-ui = Oberfläche
about-decoder = JPEG-Decoder
about-encoder = JPEG-Encoder
about-transcoder = Verlustfreier JPEG-Transcoder
about-metric = Qualitätsmetrik
about-schema = Ergebnisschema
about-copy = Informationen kopieren
about-copied = Informationen in die Zwischenablage kopiert.
about-open-data = Datenordner öffnen
notice-history-unavailable = Stapel abgeschlossen. Lokaler Verlauf konnte nicht aktualisiert werden: { $error }
preview-before = Original · { $size }
preview-after = Optimierte Kopie · { $size }
preview-after-convert = Konvertierte Kopie · { $size }
preview-loading = Vorschau wird geladen…
preview-failed = Vorschau nicht verfügbar: { $error }
preview-icon-no-picture = Dieses Symbol enthält nur JPEG-2000-Bilder oder Bilder in alten Formaten, die nicht angezeigt werden können.
preview-note = SDR-Vorschau, sRGB-Farben
preview-gestures = Ansichten gekoppelt · Scrollen zum Zoomen, Ziehen zum Verschieben
preview-slider-gestures = Mausrad zum Zoomen, Ziehen zum Verschieben · Trennlinie ziehen zum Vergleichen
preview-slider = Mit Schieberegler vergleichen
preview-divider = Vergleichstrennlinie
quick-toggles-title = Schnelleinstellungen
quick-toggles-hint = Zweimal Strg oder Esc zum Schließen
preview-zoom-in = Vergrößern
preview-zoom-out = Verkleinern
preview-fit = Einpassen
preview-fit-hint = Ganzes Foto in den Bereich einpassen
preview-native = 1:1
preview-size-mismatch = Original und Kopie haben verschiedene Abmessungen.
preview-native-hint = Originalgröße · Ein Bildpixel pro Bildschirmpixel
preview-zoom = { $percent }%
preview-close = Vorschau schließen
preview-open-row = Vorher und nachher vergleichen: { $name }
settings-section-history = Verlauf
settings-history-enabled = Lokalen Verlauf speichern (erkennt Kopien von { $app })
settings-history-privacy = Datenschutz: Keine Pfade speichern
settings-history-retention = Aufbewahrung
settings-history-days = { $days } Tage
settings-history-forever = Unbegrenzt
settings-history-loading = Verlauf wird geladen…
settings-history-unavailable = Verlauf nicht verfügbar: { $error }
settings-history-empty = Verlauf ist leer.
settings-history-recent = Letzte Einträge (neueste zuerst, Ortszeit)
settings-history-search = Nach Dateinamen oder Pfaden suchen
settings-history-matches = { $count } von { $total } Treffern angezeigt
action-history-load-more = Mehr laden
settings-history-stats = Einträge: { $entries } · Optimiert: { $optimized } · Insgesamt gespart: { $saved }
action-clear-history = Verlauf löschen
action-clear-history-confirm = Zum Löschen erneut klicken
notice-history-cleared = Gelöschte Einträge: { $count }.
action-restore-original = Original wiederherstellen
action-restore-original-for = Original von { $name } wiederherstellen
history-restore-title = Original wiederherstellen?
history-restore-detail = Die optimierte Version von { $name } wird durch das Original aus der Sicherung ersetzt.
history-restore-done = Das Original von { $name } wurde wiederhergestellt.
history-restore-failed = { $name } wurde nicht wiederhergestellt. { $reason }
history-restore-already = Dieses Original wurde bereits wiederhergestellt.
history-restore-replaced-again = Die Datei wurde später erneut ersetzt. Stellen Sie zuerst diese neuere Ersetzung wieder her.
history-restore-no-backup = Von diesem Original gibt es keine Sicherung.
history-restore-backup-missing = Die Sicherungsdatei fehlt.
history-restore-file-missing = Die Datei ist nicht mehr dort, wo sie ersetzt wurde.
history-restore-changed = Die Datei wurde nach dem Ersetzen geändert und bleibt deshalb unverändert. Ihr Original liegt weiterhin in der Sicherung.
history-restore-busy = Warten Sie, bis die laufende Verarbeitung abgeschlossen ist.

## Help menu

help-menu = Hilfe
help-about = Über { $app }
help-user-guide = Benutzerhandbuch
help-whats-new = Neuigkeiten
help-check-updates = Nach Updates suchen
help-report-issue = Problem melden
help-ask-question = Frage stellen
help-suggest = Verbesserung oder neue Funktion vorschlagen
help-report-compatibility = HDR- oder Motion-Photo-Datei melden
help-report-security = Sicherheitslücke melden
help-copy-system-info = Systeminformationen kopieren
help-open-settings-folder = Einstellungsordner öffnen
help-website = Website (GitHub)
help-donate = Spenden
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Komprimierung
profile-mode-help = Die adaptive Komprimierung sucht die niedrigste Qualität bis zu Ihrem Maximum, die den minimalen SSIMULACRA2-Wert noch erreicht. Ausgeschaltet wird das Foto einmal mit der gewählten Qualität kodiert.
profile-adaptive = Adaptive Komprimierung
profile-group-all = Alle Formate
profile-group-formats = Qualität pro Format
profile-group-formats-help = Jeder Encoder hat seine eigene Qualitätsskala, daher führt derselbe Wert zu unterschiedlichen Ergebnissen. Aktivieren Sie ein Format, um ihm eine eigene Qualität zu geben. Die übrigen verwenden die Qualität oben.
profile-format-shared = Verwendet die Qualität oben
profile-quality-range = Qualitätsbereich
profile-quality-range-help = Die Suche beginnt oben und geht tiefer, solange das Foto den Mindestwert erreicht, aber nie unter die Untergrenze. Eine höhere Untergrenze sichert mehr Details.
profile-summary-adaptive = Adaptiv · Qualität { $min }–{ $quality } · SSIMULACRA2 mindestens { $score }
profile-tip-custom-adaptive = Adaptive Qualität · { $min }–{ $quality }
    Unterabtastung · { $sampling }
    Tabellen · { $tables } · { $coding }
label-resize = Größe ändern
resize-none = Keine Größenänderung
resize-none-desc = Kopien behalten ihre Originalabmessungen.
resize-needs-copies = Die Größenänderung gilt nur für Kopien. Deaktivieren Sie das Ersetzen der Originale, um sie zu nutzen.
resize-default-name = Größe { $count }
resize-unlimited = Unbegrenzt
resize-editor = Größenprofil
resize-help = Diese Regeln gelten nur für Kopien. Fotos werden nie vergrößert, und Fotos innerhalb der Grenzen werden wie gewohnt optimiert.
resize-long-edge = Lange Kante
resize-long-edge-help = Begrenzt die längste Seite, unabhängig von der Ausrichtung. Leer lassen für keine Begrenzung.
resize-box = Begrenzungsrahmen
resize-box-help = Maximale Breite und Höhe. Beide dürfen leer bleiben. Der Rahmen dreht sich mit dem Foto, außer bei fester Ausrichtung.
resize-box-width = Maximale Breite
resize-box-height = Maximale Höhe
resize-megapixels = Megapixel
resize-megapixels-help = Begrenzt die Gesamtzahl der Pixel, etwa 12 für 12 MP. Leer lassen für keine Begrenzung.
resize-aspect = Seitenverhältnis
resize-aspect-help = Schneidet die Bildmitte vor dem Skalieren auf dieses Verhältnis zu. Original behält das ganze Foto.
resize-aspect-original = Original
resize-aspect-custom = Benutzerdefiniert
resize-orientation = Ausrichtung
resize-orientation-help = Standardmäßig folgen Verhältnis und Rahmen dem Foto: 4:5 wird bei einem Querformat zu 5:4. Fixieren Sie die Ausrichtung, um sie genau wie eingegeben anzuwenden.
resize-fixed-orientation = Feste Ausrichtung
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Geben Sie ganze Pixel bis 65.535 und Megapixel bis 1.000 ein oder lassen Sie das Feld leer.
resize-invalid-aspect = Geben Sie das Verhältnis als Breite:Höhe ein, etwa 3:4.
resize-empty = Legen Sie mindestens eine Regel fest.
resize-rule-long-edge = Lange Kante ≤ { $px } px
resize-rule-width = Breite ≤ { $px } px
resize-rule-height = Höhe ≤ { $px } px
resize-rule-box = Innerhalb { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Zuschnitt { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = E-Mail (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 Megapixel
resize-preset-square = Quadrat 1:1 (1080 px)
resize-preset-portrait-4-5 = Hochformat 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Hintergrundbild 16:9 (4K)
resize-preset-print-3-2 = Druck 3:2

## Updates

update-check-now = Nach Updates suchen
update-checking = Suche nach Updates…
update-up-to-date = { $app } ist auf dem neuesten Stand ({ $version }).
update-current = Installierte Version: { $version }.
update-available-title = { $app } { $version } ist verfügbar
update-badge = Update verfügbar
update-badge-progress = Wird aktualisiert…
update-whats-new = Neuerungen
update-install = Installieren und neu starten
update-skip = Diese Version überspringen
update-later = Später
update-close = Schließen
update-cancel = Abbrechen
update-retry = Erneut versuchen
update-release-page = Release-Seite
update-downloading = Download: { $done } von { $total }
update-installing = Wird installiert. { $app } startet danach von selbst neu.
update-cancelled = Der Download wurde abgebrochen.
update-manual = Diese Kopie kann sich nicht selbst aktualisieren. Version { $version } ist auf der Release-Seite erhältlich.
update-admin-prompt = Das System fragt nach dem Administratorpasswort, um das Paket zu installieren.
update-wait-batch = Vor dem Update die laufende Optimierung abschließen oder stoppen.
update-error-network = GitHub ist nicht erreichbar. Bitte die Verbindung prüfen und es später erneut versuchen.
update-error-unsupported = Diese Kopie kann sich nicht selbst aktualisieren. Die neue Version ist auf der Release-Seite erhältlich.
update-error-checksum = Der Download konnte nicht überprüft werden und wurde daher nicht installiert.
update-error-not-writable = In { $path } kann nicht geschrieben werden. { $app } in einen beschreibbaren Ordner verschieben oder über die Release-Seite aktualisieren.
update-error-elevation = Administratorrechte sind nötig, aber keine Passwortabfrage ist verfügbar. Das Paket bitte über die Release-Seite installieren.
update-error-install = Die Installation ist fehlgeschlagen ({ $detail }). Die aktuelle Version bleibt unverändert.
profile-formats =
    Qualität und adaptive Suche gelten für AVIF, HEIC, JPEG, verlustbehaftetes JPEG XL und verlustbehaftetes WebP.
    GIF, verlustfreies JPEG XL, ICNS, ICO, PNG, TIFF und verlustfreies WebP bleiben verlustfrei.
    SVG bleibt mit Verlustfrei exakt; andere Profile dürfen die Zahlen runden.

nav-convert = Konvertieren
convert-files = Zu konvertierende Dateien ({ $count })
convert-drop-hint = Konvertieren Sie Bilder in ein anderes Format und behalten Sie die Originale.
convert-status-running = Wird konvertiert …
convert-status-done = Konvertiert
convert-output-required = Wählen Sie vor dem Konvertieren einen Zielordner.
convert-copy-queue-files = Dateien aus „{ nav-queue }“ kopieren
convert-use-queue-quality = Profil aus „{ nav-queue }“ übernehmen
convert-retry-skipped = Übersprungene erneut versuchen
convert-retry-skipped-tooltip = Übersprungene Dateien zurück in die Konvertierungsliste verschieben ({ $count })
convert-discard-hdr = HDR in SDR konvertieren
convert-drop-unknown-metadata = Unbekannte Metadaten entfernen
convert-drop-unknown-metadata-hint = Entfernt private Kameradaten und andere unbekannte Metadaten, statt das Foto zu überspringen. Daten nach dem Bild werden weiterhin übersprungen.
convert-only-smaller = Nur kleinere Dateien behalten
convert-only-smaller-hint = Überspringt eine Kopie, die nicht kleiner als das Original ist oder den Mindestwert verfehlt. Ausgeschaltet wird jedes Foto konvertiert, mit höchster Qualität, wenn der Wert unerreichbar ist.
convert-replace-transparency = Transparenz durch eine Farbe ersetzen
convert-background-colour = Hintergrundfarbe
convert-same-folder = Gleicher Ordner
convert-another-folder = Anderer Ordner
convert-heic-unavailable = HEIC erfordert HEIF-Bilderweiterungen und HEVC-Videoerweiterungen unter Windows, ImageIO unter macOS oder libheif mit libde265 und x265 unter Linux.
settings-format-heic = HEIC
settings-format-auto = Automatisch (kleinste)
convert-auto-hint = Probiert kompatible Formate aus, die das Bild samt Transparenz erhalten, und speichert die kleinste Kopie. Der automatische Modus dauert länger als die Auswahl eines einzelnen Formats.
convert-gif-hint = GIF speichert bis zu 256 Farben pro Bild und unterstützt vollständig transparente oder deckende Pixel. Teiltransparenz braucht eine Hintergrundfarbe. GIF behält XMP. Aktivieren Sie bei Dateien mit EXIF „{ settings-strip-metadata }“.
convert-target-format = Zielformat
convert-target-format-hint =
    Der Dateityp der Kopien. Wofür sich jeder eignet:
    Automatisch: die kleinste Kopie unter den Formaten, die zum Bild passen.
    AVIF: kleine Fotos fürs Web.
    BMP: alte Windows-Programme; unkomprimiert und groß.
    GIF: einfache Grafiken und Animationen, bis zu 256 Farben.
    HEIC: Fotos für Apple-Geräte.
    ICNS: Symbole für Apps und Ordner unter macOS.
    ICO: Symbole für Programme, Websites und Verknüpfungen.
    JPEG: Fotos, die sich überall öffnen lassen.
    JPEG XL: die beste Qualität für die Größe; bisher öffnen es nur wenige Apps.
    PNG: Bildschirmfotos, Logos und Transparenz, verlustfrei.
    TIFF: Druck, Bearbeitung und Archivierung, verlustfrei.
    WebP: Für Webseiten mit Transparenz sowie GIF- und APNG-Animationen.
convert-profile = Profil
convert-profile-hint = Dieselben Profile wie in „{ nav-queue }“, auch Ihre eigenen. Jede Kopie erhält die kleinste Datei, die den SSIMULACRA2-Mindestwert des Profils noch erreicht: ab etwa 90 ist kaum ein Unterschied zu sehen, 70 sieht in normaler Größe gut aus. Ein eigenes Profil legt auch die Qualität oder den durchsuchten Bereich fest, und seine JPEG-Einstellungen gelten für JPEG-Kopien. Verlustfrei behält jedes Pixel, bei Formaten, die das können.
convert-quality-range = Adaptive Qualität · { $low }–{ $high }
convert-png-lossless = PNG ist immer verlustfrei. GIF- und WebP-Animationen ergeben pixelgenaue APNG-Kopien in Originalgröße.
convert-tiff-lossless = TIFF ist immer verlustfrei.
convert-bmp-lossless = BMP verwendet unkomprimiertes 8-Bit-RGB und kann Transparenz erhalten.
convert-ico-hint = Symbole erhalten jede der Größen 256, 128, 64, 48, 32, 24 und 16, für die das Bild groß genug ist. Ein nicht quadratisches Bild wird auf einem transparenten Quadrat zentriert. Für Dateien mit EXIF oder XMP „{ settings-strip-metadata }“ aktivieren.
convert-icns-hint = Symbole erhalten jede der Größen 16, 32, 64, 128, 256, 512 und 1024, für die das Bild groß genug ist, mit den Einträgen für Retina-Bildschirme. Ein nicht quadratisches Bild wird auf einem transparenten Quadrat zentriert. Für Dateien mit EXIF oder XMP „{ settings-strip-metadata }“ aktivieren.
convert-svg-hint = SVG-Dateien werden in der Größe gezeichnet, die die Größeneinstellungen ergeben, und dürfen dabei vergrößert werden. Text verwendet die auf diesem Computer installierten Schriftarten; eine Datei, der eine Schriftart fehlt, wird übersprungen. Ohne Größenvorgabe wird ein Windows-Symbol mit 256 Pixeln an der längeren Seite gezeichnet, ein macOS-Symbol mit 1024.
convert-alpha-hint = Bilder mit Transparenz werden übersprungen.
convert-discard-hdr-hint = Verwendet die SDR-Basis unterstützter Ultra-HDR-JPEG- und Apple-HEIF-Fotos mit Gain Map und verwirft die Gain Map. Ist die Option aus, werden diese Fotos übersprungen.
convert-replace-transparency-hint = Füllt transparente Bereiche mit der gewählten Farbe, sodass die Kopie vollständig deckend ist. Ist die Option aus, bleibt die Transparenz erhalten, wenn das Zielformat sie unterstützt; sonst wird das Bild übersprungen.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Lässt EXIF und XMP (Kamera, Datum und Ort) in den Kopien weg. Das Farbprofil bleibt erhalten, und die Ausrichtung ist bereits auf die Pixel angewendet.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Entfernt den Aufnahmeort aus den Kopien und behält die anderen Metadaten. Ein Foto, dessen Standort sich nicht sicher entfernen lässt, wird übersprungen. Texte wie Beschreibungen und Stichwörter werden nicht geprüft.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Fügt JPEG-, PNG- und GIF-Kopien einen kurzen Kommentar hinzu, dass sie mit { $app } konvertiert wurden, samt Version, Zielformat und Größe. Damit lassen sich konvertierte Kopien erkennen, auch in anderen Programmen. Der Kommentar belegt etwa 60 Byte. WebP-, AVIF-, JPEG-XL-, HEIC, TIFF-, BMP-, ICO- und ICNS-Kopien erhalten ihn nicht.

statistics-conversions = Konvertierungen
statistics-conversions-none = Noch keine Formatkonvertierungen.
statistics-converted-files = Konvertierte Dateien
statistics-conversions-size = Dateigröße vorher → nachher
statistics-conversions-change = Änderung der Dateigröße
settings-section-watched = Überwachte Ordner
watch-description = Solange { $app } geöffnet ist, werden neue Bilder optimiert, auch bei minimiertem oder im Infobereich ausgeblendetem Fenster. Jeder Ordner speichert Kopien in einem Ausgabeordner oder ersetzt die Originale.
watch-enable-path = { $path } überwachen
watch-off = Überwachung deaktiviert
watch-active = Warten auf neue Bilder
watch-paused = Überwachung pausiert
watch-waiting = Warten auf den laufenden Vorgang
watch-starting = Überwachung wird gestartet …
watch-folder-unavailable = Ordner nicht verfügbar
watch-folders-required = Fügen Sie einen Ordner hinzu, um die Überwachung zu starten.
watch-output-required = Wählen Sie vor dem Start einen Ausgabeordner.
watch-output-unavailable = Der Ausgabeordner ist nicht verfügbar.
watch-output-contains-source = Der Ausgabeordner darf kein überwachter Ordner sein und keinen überwachten Ordner enthalten.
watch-output-changed = Der Speicherort des Ausgabeordners hat sich geändert. Wählen Sie ihn in den Einstellungen erneut aus.
watch-start-failed = Die Überwachung konnte nicht gestartet werden. Prüfen Sie, ob die Ordner zugänglich sind.
watch-source-folders = Zu überwachende Ordner
watch-output-folder = Ausgabeordner für überwachte Bilder
watch-recursive = Unterordner einbeziehen
watch-initial = Bereits im Ordner vorhandene Bilder ebenfalls verarbeiten
watch-remove-path = Überwachten Ordner { $path } entfernen
watch-open-path = Überwachten Ordner { $path } öffnen
watch-open-output = Ausgabeordner { $path } öffnen
watch-edit-path = Überwachten Ordner { $path } bearbeiten
watch-editor = Überwachter Ordner
watch-editor-new = Überwachten Ordner hinzufügen
watch-editor-help = Diese Einstellungen gelten nur für diesen Ordner und beginnen mit den Einstellungen von „Optimieren“.
watch-formats-all = Alle auswählen
watch-formats-none = Alle abwählen
watch-format-disabled = In den Einstellungen deaktiviert.
watch-formats-empty = Dieser Ordner verarbeitet erst Dateien, wenn ein in den Einstellungen aktiviertes Format ausgewählt ist.
watch-source-no-backup = SVG-, ICO- und ICNS-Dateien sind häufig Quelldateien. Beim Überschreiben wird hier keine Sicherung erstellt.
watch-replace-hint = Jedes neue Bild wird ersetzt, wenn die optimierte Version kleiner ist. Vorher wird eine Sicherung erstellt.
watch-replace-no-backup = Jedes neue Bild wird ohne Rückfrage ersetzt, wenn die optimierte Version kleiner ist. Das lässt sich nicht rückgängig machen.
watch-replace-unavailable = Das Ersetzungsprotokoll ist nicht verfügbar. Die Originale wurden nicht verändert.
watch-save = Speichern
watch-remove-title = Diesen Ordner nicht mehr überwachen?
watch-remove-note = { $path } und die zugehörigen Einstellungen werden aus der Liste entfernt. Es werden keine Dateien gelöscht.
watch-cancel-batch = Laufenden Vorgang abbrechen
watch-indicator = Überwachte Ordner · { $state } · { $count } verarbeitet
watch-recent = Letzte Ergebnisse
watch-no-results = In dieser Sitzung wurden noch keine überwachten Bilder verarbeitet.
compare-formats = Formate vergleichen
compare-close = Vergleich schließen
compare-profile = Konvertierungsprofil
compare-waiting = Warten auf den laufenden Auftrag für überwachte Ordner …
compare-reading = Original wird gelesen …
compare-original = Original
compare-original-format = Originalformat
compare-picture = Originalbild: { $name }
compare-queued = In Warteschlange
compare-running = Wird konvertiert …
compare-column-size = Zielgröße
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, aufsteigend sortiert
       *[descending] { $label }, absteigend sortiert
    }
compare-saving =
    { $direction ->
        [larger] { $change } größer
        [smaller] { $change } kleiner
       *[same] Gleiche Größe
    }
compare-exact = Pixelgenau
compare-below-target = Unter dem Zielwert { $score }
compare-heic-colour-warning = Farben können in anderen Apps abweichen
compare-smallest = Kleinste Kopie
compare-preview = Vorschau
compare-preview-format = Vorschau für { $format }
compare-preview-unavailable = Das Bild konnte für die Vorschau nicht decodiert werden.
compare-use-format = In dieses Format konvertieren
compare-convert-format = In { $format } konvertieren
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = { $app } öffnen
tray-watch = Ordner überwachen
tray-quit = { $app } beenden
