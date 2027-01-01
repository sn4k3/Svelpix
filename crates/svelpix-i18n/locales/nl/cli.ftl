cli-result-optimized = geoptimaliseerd { $before } → { $after } (−{ $percent })
cli-result-would-optimize = zou optimaliseren { $before } → { $after } (−{ $percent })
cli-result-skipped = overgeslagen: { $reason }
cli-result-failed = mislukt: { $reason }
cli-result-cancelled = geannuleerd
cli-summary =
    { $processed ->
        [one] { $processed } bestand verwerkt
       *[other] { $processed } bestanden verwerkt
    }: { $optimized } geoptimaliseerd, { $skipped } overgeslagen, { $failed } mislukt.
cli-saved = { $saved } van { $original } bespaard ({ $percent }).
cli-would-save = Zou { $saved } van { $original } besparen ({ $percent }).
cli-output-required = Een uitvoermap is vereist (gebruik --output), tenzij --dry-run is opgegeven.
cli-inspect-format = Indeling
cli-inspect-dimensions = Afmetingen
cli-inspect-hdr = HDR-gain map
cli-inspect-motion = Bewegingsfoto
cli-inspect-optimizable = Kan optimaliseren
cli-yes = ja
cli-no = nee
cli-inspect-components = { $count ->
        [one] { $count } component
       *[other] { $count } componenten
    }
jpeg-coding-baseline = baseline
jpeg-coding-extended-sequential = uitgebreid sequentieel
jpeg-coding-progressive = progressief
jpeg-coding-lossless = verliesvrij
jpeg-coding-hierarchical = hiërarchisch
jpeg-coding-arithmetic-sequential = rekenkundig sequentieel
jpeg-coding-arithmetic-progressive = rekenkundig progressief
jpeg-coding-arithmetic-lossless = rekenkundig verliesvrij
cli-inspect-quality = Bronkwaliteit (schatting)
cli-inspect-quality-exact = { $quality } (standaardtabellen)
cli-inspect-quality-approx = ongeveer { $quality } (aangepaste tabellen)
cli-history-unavailable = De lokale geschiedenis is niet beschikbaar: { $error }
cli-history-empty = De lokale geschiedenis is leeg.
cli-history-stats = { $entries ->
        [one] { $entries } item
       *[other] { $entries } items
    }: { $optimized } geoptimaliseerd, { $skipped } overgeslagen, { $failed } mislukt. { $saved } van { $original } bespaard.
cli-history-cleared = { $count ->
        [one] { $count } geschiedenisitem verwijderd.
       *[other] { $count } geschiedenisitems verwijderd.
    }
history-status-optimized = geoptimaliseerd
history-status-converted = geconverteerd
history-status-resized = formaat gewijzigd
history-status-skipped = overgeslagen
history-status-failed = mislukt
history-status-cancelled = geannuleerd

## Command-line help (`--help`). Argument names, `[OPTIONS]`, `[default: …]`
## and `[possible values: …]` are clap syntax and stay as they are.
cli-help-heading-usage = Gebruik:
cli-help-heading-arguments = Argumenten
cli-help-heading-options = Opties
cli-help-heading-commands = Opdrachten
cli-help-value-command = OPDRACHT
cli-help-flag-help = Help weergeven
cli-help-flag-version = Versie weergeven
cli-help-subcommand-help = Dit bericht of de help van de opgegeven subopdracht(en) weergeven
cli-help-arg-language = Taal van de gebruikersinterface voor leesbare uitvoer: `system` of een BCP 47-tag (bijv. `pt-PT`).
cli-help-inspect = Alleen-lezen controle van indeling, HDR-/bewegingssignalen en optimaliseerbaarheid.
cli-help-inspect-arg-paths = Te controleren bestanden.
cli-help-inspect-arg-json = Geversioneerde JSON weergeven.
cli-help-optimize = Foto’s optimaliseren naar een aparte map of originelen vervangen met --replace.
cli-help-optimize-arg-paths = Bestanden en/of mappen.
cli-help-optimize-arg-output = Uitvoermap (vereist, tenzij --dry-run of --replace). De relatieve maplay-out blijft behouden.
cli-help-optimize-arg-profile = Optimalisatieprofiel: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing of de naam van een in de app opgeslagen profiel.
cli-help-optimize-arg-recursive = Submappen doorlopen (standaard).
cli-help-optimize-arg-no_recursive = Submappen niet doorlopen.
cli-help-optimize-arg-dry_run = Kandidaten in het geheugen beoordelen; niets schrijven.
cli-help-optimize-arg-no_clobber_fail = Mislukken in plaats van hernoemen als er al een uitvoerbestand bestaat.
cli-help-optimize-arg-json = Aan het einde één geversioneerd JSON-document weergeven.
cli-help-optimize-arg-jsonl = JSON Lines streamen: één resultaat per bestand, daarna een samenvattingsregel.
cli-help-optimize-arg-workers = Werkthreads (0 = automatisch).
cli-help-optimize-arg-quiet = Alleen de samenvatting weergeven.
cli-help-optimize-arg-no_history = De lokale geschiedenis voor deze uitvoering niet lezen of schrijven.
cli-help-optimize-arg-max_size = Maximale grootte van een kopie, zoals 500KB of 2MB. Kopieën die nog groter zijn, worden met lagere kwaliteit gecodeerd tot ze passen. Niet te combineren met --replace.
cli-help-optimize-arg-name = Achtervoegsel van de kopieën, zoals -web, of hun volledige naam als die {"{name}"} bevat. Ook {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. De extensie wordt toegevoegd.
cli-help-optimize-arg-unsigned_copies = Ongetekende kopieën maken door ondersteunde C2PA-inhoudsreferenties (handtekeningen) weg te laten. Niet combineerbaar met --replace.
cli-help-optimize-arg-unsigned_in_place = Met --replace: ondersteunde C2PA-inhoudsreferenties (handtekeningen) weglaten uit de vervangen originelen. Alleen een back-up bewaart het ondertekende bestand.
cli-help-optimize-arg-memory_budget_mib = Werkgeheugen dat alle werkers tegelijk mogen gebruiken, in MiB (standaard 8192). Grote foto’s draaien dan met minder bestanden parallel; een foto die meer nodig heeft dan het hele budget wordt overgeslagen met RESOURCE_LIMIT.
cli-help-history = Lokale optimalisatiegeschiedenis (statistieken, recente items, wissen).
cli-help-history-stats = Totalen over de hele lokale geschiedenis.
cli-help-history-stats-arg-json = Geversioneerde JSON weergeven.
cli-help-history-list = Meest recente items, nieuwste eerst.
cli-help-history-list-arg-limit = Aantal items (maximaal 10000).
cli-help-history-list-arg-json = Geversioneerde JSON weergeven.
cli-help-history-clear = Elk geschiedenisitem verwijderen.
cli-help-mcp = Lokale Model Context Protocol-server.
cli-help-mcp-serve = MCP aanbieden via stdio. Toegang is standaard geweigerd.
cli-help-mcp-serve-arg-allow_read_all = Lezen vanaf elk invoerpad toestaan.
cli-help-mcp-serve-arg-allow_replace = Expliciet vervangen van geautoriseerde invoer met een back-up toestaan.
cli-help-mcp-serve-arg-stdio = Het stdio-transport gebruiken (vereist; er is geen netwerkluisteraar).
cli-help-mcp-serve-arg-allow_read = Map waaruit de server mag lezen (herhaalbaar). Standaard: geen (alles geweigerd).
cli-help-mcp-serve-arg-allow_write = Map waarin geoptimaliseerde kopieën mogen worden geschreven (herhaalbaar). Standaard: geen.

## In-place replacement and its journal.
cli-help-optimize-arg-replace = De originelen ter plaatse vervangen (vereist --yes). Van elk origineel blijft een geverifieerde back-up bewaard, tenzij --no-backup is opgegeven.
cli-help-optimize-arg-no_backup = Met --replace: geen back-ups van de originelen bewaren.
cli-help-optimize-arg-yes = --replace voor deze uitvoering bevestigen.
cli-help-journal = Journaal van vervangingen ter plaatse: weergeven, herstellen, terugzetten, back-ups opschonen.
cli-help-journal-list = Meest recente vervangingen ter plaatse, nieuwste eerst.
cli-help-journal-list-arg-limit = Aantal items.
cli-help-journal-list-arg-json = Geversioneerde JSON weergeven.
cli-help-journal-recover = Vervangingen afhandelen die zijn onderbroken door een crash of stroomuitval.
cli-help-journal-restore = Het origineel uit de back-up van een vervanging terugzetten.
cli-help-journal-restore-arg-id = Nummer van het journaalitem (zie `journal list`).
cli-help-journal-prune = Back-ups van voltooide vervangingen ouder dan een aantal dagen verwijderen.
cli-help-journal-prune-arg-older_than_days = Minimumleeftijd in dagen (0 = alle voltooide vervangingen).
cli-help-journal-prune-arg-yes = Het verwijderen van back-ups bevestigen.
cli-help-journal-prune-arg-json = Geversioneerde JSON weergeven.
cli-replace-needs-yes = --replace wijzigt je originele bestanden. Voeg --yes toe om te bevestigen (back-ups blijven aan, tenzij je ook --no-backup opgeeft), of gebruik --output om kopieën te schrijven.
cli-replace-unavailable = Vervangen ter plaatse is niet beschikbaar: { $error }
cli-result-replaced = ter plaatse vervangen { $before } → { $after } (−{ $percent })
cli-result-backup = back-up: { $path }
cli-journal-recovered =
    { $count ->
        [one] { $count } onderbroken vervanging afgehandeld.
       *[other] { $count } onderbroken vervangingen afgehandeld.
    }
cli-journal-empty = Geen vervangingen ter plaatse geregistreerd.
cli-journal-nothing-to-recover = Niets te herstellen.
cli-journal-restored = Item #{ $id } teruggezet: { $path }
cli-journal-restore-failed = Terugzetten mislukt: { $error }
cli-journal-prune-needs-yes = Opschonen verwijdert back-ups van vervangen originelen definitief. Voeg --yes toe om te bevestigen.
cli-journal-pruned =
    { $count ->
        [one] { $count } back-up verwijderd ({ $size }).
       *[other] { $count } back-ups verwijderd ({ $size }).
    }
cli-journal-prune-kept =
    { $count ->
        [one] { $count } back-up bewaard die niet meer overeenkomt met het origineel: { $ids }
       *[other] { $count } back-ups bewaard die niet meer overeenkomen met hun originelen: { $ids }
    }
journal-state-prepared = voorbereid
journal-state-backed-up = back-up gemaakt
journal-state-staged = klaargezet
journal-state-committing = wordt doorgevoerd
journal-state-committed = vervangen
journal-state-rolled-back = teruggedraaid
journal-state-needs-attention = AANDACHT VEREIST
journal-state-restored = teruggezet

## Diagnostics, export, validation, benchmark and watch folders.
cli-help-arg-verbose = Diagnostische berichten op stderr (geen paden of afbeeldingsmetadata).
cli-help-common-arg-workers = Maximaal aantal werkthreads (0 = bepaald door --resource-mode).
cli-help-common-arg-disable_format = Sla bronbestanden in dit formaat over. Kan worden herhaald.
cli-help-validate-arg-strip_metadata = Controleer of verwijderbare metadata zijn gewist en de weergaveoriëntatie en het kleurprofiel behouden zijn.
cli-help-common-arg-resource_mode = Werkverdeling: quiet (minder werkers), balanced of maximum (alle processors).
cli-help-common-arg-memory_budget_mib = Werkgeheugen dat alle werkers tegelijk mogen gebruiken, in MiB (standaard 8192).
cli-help-common-arg-exclude = Bestanden overslaan die overeenkomen met een patroon (herhaalbaar). Gebruik *, ** en ?; een patroon met / komt overeen met het pad onder de toegevoegde map.
cli-help-common-arg-min_savings_percent = Minimale besparing in procenten om een bestand te behouden (standaard 1).
cli-help-common-arg-min_savings_kib = Minimale besparing in KiB om een bestand te behouden (standaard 0).
cli-help-common-arg-csv = Ook een CSV-rapport van elk bestand naar dit pad schrijven.
cli-help-common-arg-quiet = Alleen de samenvatting weergeven.
cli-help-export = Slaat verkleinde of geconverteerde kopieën op in een aparte map.
cli-help-export-arg-paths = Bestanden en/of mappen.
cli-help-export-arg-output = Uitvoermap (vereist). De relatieve maplay-out blijft behouden.
cli-help-export-arg-preset = Exportvoorinstelling: web (2560 px), email (1600 px), original-size of custom.
cli-help-export-arg-format = Converteert naar JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO of ICNS. Gebruik auto om de kleinste kopie te bewaren, met uitzondering van TIFF, BMP, ICO en ICNS. Laat deze optie weg om de bronindeling te behouden. SVG-bestanden worden op het gevraagde formaat getekend, dat groter kan zijn dan het document. Zonder opgegeven grootte wordt een Windows-pictogram met 256 pixels aan de lange zijde getekend en een macOS-pictogram met 1024.
cli-help-export-arg-lossless = Vereist verliesloze conversie. Beschikbaar voor PNG, WebP, JPEG XL, TIFF, BMP, ICO en ICNS. Voor stilstaande beelden met auto worden alleen PNG, WebP en JPEG XL geprobeerd. Een geanimeerde GIF is ook mogelijk als de pixels exact blijven.
cli-help-export-arg-max_width = Maximale breedte in pixels (0 = onbeperkt). Vergroot nooit.
cli-help-export-arg-max_height = Maximale hoogte in pixels (0 = onbeperkt). Vergroot nooit.
cli-help-export-arg-min_score = Minimale SSIMULACRA2-score van de codering ten opzichte van de verkleinde afbeelding (50–100).
cli-help-export-arg-no_recursive = Submappen niet doorlopen.
cli-help-export-arg-max_size = Maximale grootte van een kopie, zoals 500KB of 2MB. De kwaliteit wordt verlaagd tot de kopie past; de afmetingen niet.
cli-help-export-arg-name = Achtervoegsel van de kopieën, zoals -web, of hun volledige naam als die {"{name}"} bevat. Ook {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. De extensie wordt toegevoegd.
cli-help-export-arg-dry_run = In het geheugen beoordelen; niets schrijven.
cli-help-export-arg-json = Aan het einde één geversioneerd JSON-document weergeven.
cli-help-export-arg-jsonl = JSON Lines streamen: één resultaat per bestand, daarna een samenvattingsregel.
cli-help-validate = Een geoptimaliseerde kandidaat onder een profiel met zijn origineel vergelijken. Afsluitcode 3 als de validatie mislukt.
cli-help-validate-arg-original = Origineel bestand.
cli-help-validate-arg-candidate = Kandidaat om met het origineel te vergelijken.
cli-help-validate-arg-profile = Profiel waarvan de drempels gelden: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing of de naam van een in de app opgeslagen profiel.
cli-help-validate-arg-unsigned_copies = Een kandidaat zonder de C2PA-inhoudsreferentie (handtekening) van het origineel accepteren.
cli-help-validate-arg-json = Geversioneerde JSON weergeven.
cli-help-benchmark = Besparing, scores en snelheid meten op een set foto’s zonder afbeeldingen te schrijven.
cli-help-benchmark-arg-paths = Te meten mappen of bestanden (nooit gewijzigd).
cli-help-benchmark-arg-output = Map voor benchmark.json en benchmark.csv.
cli-help-benchmark-arg-profile = Te meten profiel: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing of de naam van een in de app opgeslagen profiel.
cli-help-watch = Foto’s optimaliseren zodra ze in bewaakte mappen binnenkomen, naar een aparte uitvoermap.
cli-help-watch-arg-paths = Te bewaken mappen.
cli-help-watch-arg-output = Uitvoermap voor geoptimaliseerde kopieën (originelen worden nooit vervangen).
cli-help-watch-arg-profile = Optimalisatieprofiel: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing of de naam van een in de app opgeslagen profiel.
cli-help-watch-arg-no_recursive = Submappen niet bewaken.
cli-help-watch-arg-settle_ms = Milliseconden dat een bestand ongewijzigd moet blijven voordat het wordt geoptimaliseerd.
cli-help-watch-arg-initial_scan = Ook foto’s optimaliseren die al in de mappen staan wanneer het bewaken begint.
cli-help-watch-arg-stop_after_secs = Stoppen na dit aantal seconden (0 = tot onderbreking).
cli-help-watch-arg-jsonl = JSON Lines weergeven (één resultaat per bestand).
cli-result-exported = geëxporteerd { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = zou exporteren { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } bestand verwerkt
       *[other] { $processed } bestanden verwerkt
    }: { $exported } geëxporteerd, { $skipped } overgeslagen, { $failed } mislukt. { $output } geëxporteerd uit { $original }.
cli-export-format-unsupported = Exporteren naar { $format } is in deze versie niet beschikbaar.
cli-exclude-invalid = Uitsluitpatronen mogen niet leeg zijn en mogen maximaal 256 tekens bevatten.
cli-csv-failed = Het CSV-rapport kon niet worden geschreven: { $error }
cli-validate-read-failed = De bestanden konden niet worden gelezen: { $error }
cli-validate-passed = Validatie geslaagd.
cli-validate-failed = Validatie mislukt: { $reason }
cli-validate-secondary = Secundaire metriek (informatief) { $metric }: { $value }
cli-check-passed = { "[" }geslaagd]
cli-check-failed = { "[" }MISLUKT]
cli-check-not-applicable = { "[" }n.v.t.]
cli-check-not-evaluated = { "[" }niet beoordeeld]
cli-benchmark-done =
    { $count ->
        [one] { $count } bestand gemeten
       *[other] { $count } bestanden gemeten
    }: zou { $saved } van { $original } besparen, { $rate } bestanden per minuut. Rapport: { $path }
cli-watch-started =
    { $count ->
        [one] { $count } map wordt bewaakt. Geoptimaliseerde kopieën gaan naar { $output }. Druk op Ctrl+C om te stoppen.
       *[other] { $count } mappen worden bewaakt. Geoptimaliseerde kopieën gaan naar { $output }. Druk op Ctrl+C om te stoppen.
    }

cli-help-export-arg-resize = Ingebouwde formaatregels: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 of print-3-2. Vervangt het formaat van de voorinstelling; --max-width en --max-height blijven gelden.
cli-help-export-arg-long_edge = Maximale lengte van de langste zijde in pixels. Vergroot nooit.
cli-help-export-arg-max_megapixels = Maximaal aantal pixels in megapixels, zoals 12. Vergroot nooit.
cli-help-export-arg-aspect = Snijdt het midden bij tot een verhouding zoals 1:1, 4:5 of 16:9.
cli-help-export-arg-fixed_orientation = Past --aspect en het formaatkader toe zoals opgegeven, zonder ze met de foto mee te draaien.
cli-help-common-arg-strip_metadata = Verwijdert metadata uit de uitvoer (EXIF, XMP, IPTC, opmerkingen); ICC-profiel, oriëntatie en de structuur van HDR-gain-map of Motion Photo blijven behouden.
cli-help-common-arg-strip_location = Alleen verwijderen waar de foto is gemaakt (gps en plaatsvelden). Bestanden waarvan de locatie niet kan worden verwijderd, worden overgeslagen.
cli-help-common-arg-keep_debug_data = Behoudt camera-debuggegevens (zoals Qualcomm-debugrecords), die standaard worden verwijderd; genegeerd met --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Optimaliseert kopieën van { $app } opnieuw als sterker comprimeren, HDR of metagegevens verwijderen, of de afmetingen aanpassen mogelijk is. Standaard uitgeschakeld.
cli-help-common-arg-include_externally_optimized = Verwerkt ook foto’s die een andere optimizer (JPEGmini, jpeg-recompress) al heeft gecomprimeerd; standaard worden ze overgeslagen. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Voegt geen optimalisatieopmerking ({ $app }, versie en profiel) toe aan JPEG-, PNG- en GIF-kopieën.
cli-help-common-arg-discard_hdr = Verwijdert ondersteunde versterkingskaarten uit Ultra HDR JPEG- en Apple HEIC-kopieën. HDR-bewegingsfoto’s worden overgeslagen.

## update

cli-help-update = Zoeken naar een nieuwere versie en die installeren.
cli-help-update-arg-check = Alleen controleren; niets downloaden of installeren.
cli-help-update-arg-yes = Downloaden en installeren zonder te vragen.
cli-help-update-arg-prerelease = Voorlopige versies meenemen.
cli-update-up-to-date = { $app } { $version } is de nieuwste versie.
cli-update-available = { $app } { $version } is beschikbaar (geïnstalleerd: { $current }). Releasepagina: { $url }
cli-update-needs-yes = Voeg --yes toe om de versie te downloaden, te controleren en te installeren.
cli-update-downloading = { $name } downloaden ({ $size })…
cli-update-after-exit = Het installatieprogramma start zodra deze opdracht is afgelopen.
cli-update-installed = { $app } { $version } geïnstalleerd.
cli-update-failed = Bijwerken mislukt: { $error }

cli-help-common-arg-png_level = PNG · Optimalisatieniveau (0–6, Standaard 2)
cli-help-common-arg-avif_speed = AVIF · Codeersnelheid (0–10, Standaard 8)
cli-help-common-arg-jxl_effort = JPEG XL · Codeerinspanning (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Transparantie vervangen door deze kleur, geschreven als #RRGGBB. Vereist --format.
cli-help-export-arg-drop_unknown_metadata = Onbekende gegevens, zoals privé-camerasegmenten, verwijderen in plaats van het bestand over te slaan. Gegevens na de afbeelding worden nog steeds overgeslagen. Vereist --format.
cli-profile-unknown = Onbekend profiel “{ $name }”. Beschikbare profielen: { $ids }.
