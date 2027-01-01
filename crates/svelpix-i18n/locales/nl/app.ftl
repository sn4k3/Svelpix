# Main window and shared labels. The product name is always the $app
# placeholder (from branding.toml); never write it literally.

app-tagline = Minder omvang. Dezelfde pracht.
image-filter = Afbeeldingen
replace-originals = Originelen vervangen
copy-destination-folder = Een map naar keuze
copy-name-example = Voorbeeld: { $name }
copy-name = Naam of achtervoegsel
copy-name-hint = Tekst zonder {"{name}"} komt achter de oorspronkelijke naam: _web → IMG_1234_web.jpg. Met {"{name}"} is het de volledige naam: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Beide kunnen {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"} gebruiken. {"{size}"} is de breedte en hoogte, zoals 1920x1080. {"{profile}"} is het profiel, zoals web-sharing. {"{camera}"} tot en met {"{focal}"} beschrijven de opname en geven unknown als de foto het niet vermeldt. De datum is die van de opname of, als die ontbreekt, die in de naam of van de laatste wijziging van het bestand. {"{phone_name}"} is ook een volledige naam: IMG_20260714_183005. Een datum, map, camera, lens of formaat dat al in de oorspronkelijke naam staat, wordt niet herhaald. De extensie wordt toegevoegd en een bezette naam krijgt een nummer. Laat leeg voor de gebruikelijke naam.
copy-name-invalid = Gebruik alleen de genoemde plaatsaanduidingen, zonder \ / : * ? " < > | en zonder spatie of punt aan het einde
copy-name-presets = Kant-en-klare namen
copy-name-preset-default = Standaard
copy-name-preset-profile = Profiel
copy-name-preset-profile-quality = Profiel en kwaliteit
copy-name-preset-profile-score = Profiel en score
copy-name-preset-size = Afmetingen
copy-name-preset-date = Datum en naam
copy-name-preset-date-time = Datum, tijd en naam
copy-name-preset-phone = Telefoonstijl
copy-name-preset-folder = Map en naam
copy-name-preset-camera = Camera en naam
copy-limit = Maximale bestandsgrootte
copy-limit-hint = Een kopie die nog groter is, wordt met lagere kwaliteit opnieuw gecodeerd tot die past. De afmetingen blijven gelijk. Een foto die bij die grootte duidelijk beschadigd zou zijn, of geen kwaliteit heeft om te verlagen, wordt overgeslagen.
copy-limit-none = Geen limiet
copy-limit-custom = Aangepast…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Grootte in MB
copy-limit-invalid = Voer een grootte in van { $low } tot { $high } MB. De laatste geldige grootte blijft in gebruik.
copy-limit-needs-copies = De limiet geldt voor kopieën, niet voor vervangen originelen.
replace-hint = Automatisch optimaliseren start de wachtrij direct. Vóór elke vervanging wordt een back-up bewaard.
backup-folder = Back-up in een map
backup-trash = Een kopie naar de prullenbak sturen
backup-none = Geen back-up
backup-default = Map kiezen…
backup-trash-hint = De kopie blijft herstelbaar tot de prullenbak wordt geleegd.
backup-none-hint = Vervangen is onomkeerbaar. Automatisch optimaliseren start de wachtrij direct.
backup-trash-error = Het verplaatsen naar de prullenbak kon niet worden bevestigd. Controleer de back-up op { $path }.
action-replace = Optimaliseren en vervangen
replace-store-required = Voor vervangen is een lokale instellingenmap nodig voor back-ups.
app-provisional-name = Voorlopige werknaam

drop-title = Zet foto’s of mappen hier neer
drop-hint = Optimaliseer afbeeldingen en houd je originelen intact.
drop-quick-toggles = Snelle instellingen: SDR, metadata en meer
notice-dismiss = Melding sluiten
drop-active = Loslaten om toe te voegen

action-add-files = Bestanden toevoegen…
action-add-folder = Map toevoegen…
action-optimize = Optimaliseren
action-preview-savings = Besparing vooraf bekijken
action-preview-savings-tooltip = Probeert de wachtende bestanden zonder iets te schrijven. Dit duurt ongeveer even lang als de echte verwerking. Zet automatisch optimaliseren uit om bestanden te controleren voordat ze starten.
estimate-running = { $done } van { $total } gecontroleerd…
estimate-saved = Je zou { $saved } besparen ({ $percent })
estimate-none = Hier valt niets te besparen.
estimate-larger = De kopieën zouden { $size } meer innemen dan de originelen.
estimate-files = Bestanden met resultaat: { $count } van { $total }
action-cancel = Annuleren
action-pause = Pauzeren
action-resume = Hervatten
action-stop = Stoppen
stop-title = Het werk stoppen?
stop-detail-batch = Voltooide bestanden blijven bewaard. De bestanden die nu worden verwerkt, worden niet geschreven en wachtende bestanden worden niet verwerkt.
stop-detail-preview = De voorberekening van de besparing stopt. Er worden geen bestanden geschreven.
stop-detail-watched = Alleen de huidige batch stopt. Voltooide bestanden blijven bewaard en de bestanden die nu worden verwerkt, worden niet geschreven. De mappen blijven bewaakt en wachtende bestanden worden daarna verwerkt.
stop-detail-update = De download stopt en er wordt niets geïnstalleerd.
notice-batch-crashed = De verwerking is onverwacht gestopt. Wat niet is voltooid, wacht weer.
notice-watch-crashed = De verwerking is onverwacht gestopt. Het bewaken is gepauzeerd; hervat het om het opnieuw te proberen.
action-open-output = Map openen
action-change-output = Wijzigen…
action-clear = Lijst wissen
action-choose-output = Uitvoermap kiezen…
action-settings = Instellingen
action-close = Sluiten
action-done = Klaar

label-profile = Optimalisatieprofiel
profile-show-list = Profielen in een lijst tonen
option-changed = Wijkt af van de standaard
label-output = Uitvoer
label-output-not-set = Niet ingesteld
label-auto-optimize = Automatisch optimaliseren
label-recursive = Submappen opnemen
label-preservation = Strikte bescherming van HDR en metadata

profile-lossless = Verliesvrij
profile-lossless-desc = Houdt elke pixel ongewijzigd. Verwacht een kleinere besparing.
profile-maximum-quality = Maximale kwaliteit
profile-maximum-quality-desc = Geeft voorrang aan fijn detail, ook als het bestand groter blijft.
profile-balanced = Gebalanceerd
profile-balanced-desc = Aanbevolen voor de meeste foto’s. Verkleint het bestand en behoudt detail.
profile-high-compression = Hoge compressie
profile-high-compression-desc = Merkbaar kleinere bestanden die nog dicht bij het origineel liggen.
profile-maximum-compression = Maximale compressie
profile-maximum-compression-desc = Geeft voorrang aan kleinere bestanden. Er kan wat fijn detail verloren gaan.
profile-web-sharing = Web en delen
profile-web-sharing-desc = Veel kleinere bestanden om te delen. Fijn detail kan verloren gaan, dus bewaar de originelen.
profile-tip-custom-desc = Gebruikt je instellingen, met één codering of een adaptieve zoektocht.

summary-original = Originele grootte
summary-output = Uitvoergrootte
summary-saved = Ruimte bespaard
summary-none = —
session-title = Sessieoverzicht
session-optimized = { $count ->
        [one] { $count } bestand geoptimaliseerd
       *[other] { $count } bestanden geoptimaliseerd
    }
profile-new = Nieuw…
profile-edit = Bewerken…
profile-default-name = Aangepast { $count }
profile-editor = Aangepast profiel
profile-name = Profielnaam
profile-name-help = Kies een unieke naam van 1 tot 48 tekens om dit profiel in de lijst te herkennen.
profile-quality-help = Van 1 tot 100. Hogere waarden behouden meer detail, maar geven meestal grotere bestanden. Zelfs 100 kan detail verliezen.
profile-score-help = Vergelijkt de geoptimaliseerde afbeelding met het origineel. Foto’s met een score onder deze drempel worden overgeslagen. Verhoog de waarde om alleen nauwkeurigere resultaten te accepteren.
profile-sampling-help = Origineel behoudt de subsampling van de bron. 4:4:4 behoudt de volledige kleurresolutie. 4:2:2 halveert die horizontaal en 4:2:0 in beide richtingen.
profile-tables-help = Deze tabellen bepalen welke details JPEG weglaat. Begin met Robidoux. Annex K is de klassieke keuze en MS-SSIM geeft de voorkeur aan visuele gelijkenis.
profile-coding-help = Progressieve JPEG toont een grof voorbeeld dat scherper wordt tijdens het laden. Schakel dit uit voor sequentieel laden van boven naar beneden.
profile-help = Dit profiel codeert één keer met je instellingen, of zoekt adaptief als dat aanstaat. Foto’s worden overgeslagen als kwaliteit of besparing tekortschiet. Ondersteunde HDR-gain-maps blijven behouden.
profile-invalid-name = Kies een naam van 1 tot 48 tekens.
profile-duplicate = Er bestaat al een profiel met deze naam. Kies een andere naam.
profile-quality = Kwaliteit
profile-score = Minimale SSIMULACRA2
profile-sampling = Chroma-subsampling
profile-source = Bron
profile-tables = Kwantisatietabellen
profile-annex = Annex K
profile-coding = Codering
profile-progressive = Progressieve JPEG
profile-confirm-delete = Verwijdering bevestigen
profile-delete = Profiel verwijderen
profile-save = Opslaan en gebruiken
profile-summary = Eén poging · Kwaliteit { $quality } · Minimale SSIMULACRA2 { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = Sequentiële JPEG
profile-tip-adaptive = Adaptieve JPEG-kwaliteit · { $low }–{ $high }
    Tot { $count } hercoderingen + 2 verliesvrije pogingen
    Subsampling van de bron · Robidoux-tabellen
    Sequentiële en progressieve JPEG
profile-tip-lossless = Identieke pixels · Geen herkwantisatie
    Oorspronkelijke subsampling en tabellen
    2 pogingen · Sequentiële en progressieve JPEG
profile-tip-custom = Vaste kwaliteit · { $quality }
    Subsampling · { $sampling }
    Tabellen · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Regio’s ≥ { $region }
profile-tip-savings = Minimale besparing · { $percent }% en { $kib } KiB
profile-tip-savings-percent = Minimale besparing · { $percent }%

summary-files =
    { $count ->
        [one] { $count } bestand
       *[other] { $count } bestanden
    }

onboarding-title = Welkom bij { $app }
onboarding-body = Kies waar geoptimaliseerde kopieën worden opgeslagen. { $app } behoudt je mapstructuur.
onboarding-choose = Uitvoermap kiezen
onboarding-later = Later

notice-output-required = Kies een uitvoermap voordat je gaat optimaliseren.
session-counts = Geoptimaliseerd { $optimized } · Overgeslagen { $skipped } · Geannuleerd { $cancelled } · Mislukt { $failed }
notice-settings-recovered = Je instellingenbestand kon niet worden gelezen, dus de standaardwaarden worden gebruikt. Een beschadigd bestand blijft indien mogelijk als settings.invalid.toml in dezelfde map bewaard.
notice-dialog-failed = Het systeemvenster voor bestanden kon niet worden geopend.
close-busy-title = Werk stoppen en sluiten?
close-busy-detail = { $app } verwerkt nog afbeeldingen. Als je nu sluit, stopt het werk: voltooide bestanden blijven bewaard, onvoltooide worden niet geschreven en originelen worden nooit gewijzigd.
close-busy-close = Toch sluiten
close-busy-keep = Doorgaan
notice-closing = Lopend werk wordt gestopt voor het sluiten…

about-title = Over { $app }
about-version = Versie { $version }
about-provisional = “{ $app }” is een voorlopige werknaam.
about-copyright = Copyright { $years } © { $publisher }
about-author = Auteur: { $author }
about-license = Gelicentieerd onder de Apache License 2.0.
about-description = { $app } optimaliseert en converteert afbeeldingen lokaal en slaat standaard kopieën op.
about-section-system = Systeem
about-section-components = Onderdelen
about-version-label = Versie
about-build-release = Releasebuild
about-build-debug = Debugbuild
about-os = Besturingssysteem
about-target = Buildtarget
about-cpu = Processor
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } threads
    }
about-memory = Geheugen
about-graphics = Videokaart
about-graphics-software = softwarematige weergave
about-unknown = Onbekend
about-displays = Beeldschermen
about-display-primary = primair
about-display-current = dit venster
about-data-folder = Gegevensmap
about-data-folder-none = Niet beschikbaar
about-ui = Interface
about-decoder = JPEG-decoder
about-encoder = JPEG-encoder
about-transcoder = Verliesvrije JPEG-transcoder
about-metric = Kwaliteitsmetriek
about-schema = Resultaatschema
about-copy = Informatie kopiëren
about-copied = Informatie naar het klembord gekopieerd.
about-open-data = Gegevensmap openen
notice-history-unavailable = De batch is voltooid, maar de lokale geschiedenis kon niet worden bijgewerkt: { $error }
preview-before = Origineel · { $size }
preview-after = Geoptimaliseerde kopie · { $size }
preview-after-convert = Geconverteerde kopie · { $size }
preview-loading = Voorbeeld laden…
preview-failed = Het voorbeeld kon niet worden getoond: { $error }
preview-icon-no-picture = Dit pictogram bevat alleen JPEG 2000-afbeeldingen of afbeeldingen in oude formaten, die niet kunnen worden getoond.
preview-note = SDR-voorbeeld, kleuren weergegeven als sRGB
preview-gestures = Zoomen en schuiven zijn gekoppeld · Scroll om te zoomen, sleep om te verplaatsen
preview-slider-gestures = Scroll om te zoomen, sleep om te verplaatsen · Sleep de scheidingslijn om te vergelijken
preview-slider = Vergelijken met een schuifregelaar
preview-divider = Scheidingslijn van de vergelijking
quick-toggles-title = Snelle instellingen
quick-toggles-hint = Twee keer Ctrl of Esc om te sluiten
preview-zoom-in = Inzoomen
preview-zoom-out = Uitzoomen
preview-fit = Passend
preview-fit-hint = Hele foto passend in het paneel
preview-native = 1:1
preview-size-mismatch = Het origineel en de kopie hebben verschillende afmetingen.
preview-native-hint = Werkelijke grootte · Eén afbeeldingspixel per schermpixel
preview-zoom = { $percent }%
preview-close = Voorbeeld sluiten
preview-open-row = Het voorbeeld van voor en na van { $name } openen
settings-section-history = Geschiedenis
settings-history-enabled = Een lokale geschiedenis bijhouden (herkent kopieën die { $app } al heeft gemaakt)
settings-history-privacy = Privacymodus: geen bestandspaden opslaan
settings-history-retention = Items bewaren gedurende
settings-history-days = { $days ->
        [one] { $days } dag
       *[other] { $days } dagen
    }
settings-history-forever = Voor altijd
settings-history-loading = Geschiedenis laden…
settings-history-unavailable = De geschiedenis is niet beschikbaar: { $error }
settings-history-empty = De geschiedenis is leeg.
settings-history-recent = Recente items (nieuwste eerst, lokale tijd)
settings-history-search = Zoeken op bestandsnaam of pad
settings-history-matches = { $count } van { $total } resultaten weergegeven
action-history-load-more = Meer laden
settings-history-stats = { $entries ->
        [one] { $entries } item
       *[other] { $entries } items
    }, { $optimized } geoptimaliseerd, in totaal { $saved } bespaard.
action-clear-history = Geschiedenis wissen
action-clear-history-confirm = Klik nogmaals om de hele geschiedenis te verwijderen
notice-history-cleared = { $count ->
        [one] { $count } geschiedenisitem verwijderd.
       *[other] { $count } geschiedenisitems verwijderd.
    }
action-restore-original = Origineel herstellen
action-restore-original-for = Origineel van { $name } herstellen
history-restore-title = Het origineel herstellen?
history-restore-detail = De geoptimaliseerde versie van { $name } wordt vervangen door het origineel uit de back-up.
history-restore-done = Het origineel van { $name } is hersteld.
history-restore-failed = { $name } is niet hersteld. { $reason }
history-restore-already = Dit origineel is al hersteld.
history-restore-replaced-again = Het bestand is later opnieuw vervangen. Herstel eerst die nieuwere vervanging.
history-restore-no-backup = Er is geen back-up van dit origineel.
history-restore-backup-missing = Het back-upbestand ontbreekt.
history-restore-file-missing = Het bestand staat niet meer waar het is vervangen.
history-restore-changed = Het bestand is na het vervangen gewijzigd en blijft daarom zoals het is. Het origineel staat nog in de back-up.
history-restore-busy = Wacht tot de huidige verwerking klaar is.

## Help menu

help-menu = Help
help-about = Over { $app }
help-user-guide = Gebruikershandleiding
help-whats-new = Wat is er nieuw
help-check-updates = Controleren op updates
help-report-issue = Een probleem melden
help-ask-question = Een vraag stellen
help-suggest = Een verbetering of nieuwe functie voorstellen
help-report-compatibility = Een HDR- of Motion Photo-bestand melden
help-report-security = Een beveiligingslek melden
help-copy-system-info = Systeeminformatie kopiëren
help-open-settings-folder = Instellingenmap openen
help-website = Website (GitHub)
help-donate = Doneren
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compressie
profile-mode-help = Adaptieve compressie zoekt de laagste kwaliteit, tot je maximum, die nog aan de minimale SSIMULACRA2-score voldoet. Uitgeschakeld wordt de foto één keer gecodeerd met de gekozen kwaliteit.
profile-adaptive = Adaptieve compressie
profile-group-all = Alle formaten
profile-group-formats = Kwaliteit per formaat
profile-group-formats-help = Elke encoder heeft zijn eigen kwaliteitsschaal, dus hetzelfde getal geeft verschillende resultaten. Schakel een formaat in om het een eigen kwaliteit te geven. De andere gebruiken de kwaliteit hierboven.
profile-format-shared = Gebruikt de kwaliteit hierboven
profile-quality-range = Kwaliteitsbereik
profile-quality-range-help = Het zoeken begint bovenaan en gaat lager zolang de foto aan de minimale score voldoet, nooit onder de ondergrens. Een hogere ondergrens garandeert meer detail.
profile-summary-adaptive = Adaptief · Kwaliteit { $min }–{ $quality } · Minimale SSIMULACRA2 { $score }
profile-tip-custom-adaptive = Adaptieve kwaliteit · { $min }–{ $quality }
    Subsampling · { $sampling }
    Tabellen · { $tables } · { $coding }
label-resize = Formaat wijzigen
resize-none = Geen formaatwijziging
resize-none-desc = Kopieën behouden hun oorspronkelijke afmetingen.
resize-needs-copies = Formaatwijziging geldt alleen voor kopieën. Schakel het vervangen van originelen uit om het te gebruiken.
resize-default-name = Formaat { $count }
resize-unlimited = Onbeperkt
resize-editor = Formaatprofiel
resize-help = Deze regels gelden alleen voor kopieën. Foto’s worden nooit vergroot, en foto’s binnen de grenzen worden zoals gewoonlijk geoptimaliseerd.
resize-long-edge = Lange zijde
resize-long-edge-help = Beperkt de langste zijde, ongeacht de oriëntatie. Laat leeg voor geen limiet.
resize-box = Kader
resize-box-help = Maximale breedte en hoogte. Beide mogen leeg blijven. Het kader draait mee met de foto, behalve bij een vaste oriëntatie.
resize-box-width = Maximale breedte
resize-box-height = Maximale hoogte
resize-megapixels = Megapixels
resize-megapixels-help = Beperkt het totale aantal pixels, zoals 12 voor 12 MP. Laat leeg voor geen limiet.
resize-aspect = Beeldverhouding
resize-aspect-help = Snijdt het midden van de foto bij tot deze verhouding vóór het schalen. Origineel behoudt de hele foto.
resize-aspect-original = Origineel
resize-aspect-custom = Aangepast
resize-orientation = Oriëntatie
resize-orientation-help = Standaard volgen de verhouding en het kader de foto: 4:5 wordt 5:4 bij een liggende foto. Zet de oriëntatie vast om ze precies zoals ingevoerd toe te passen.
resize-fixed-orientation = Vaste oriëntatie
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Voer hele pixels tot 65.535 en megapixels tot 1.000 in, of laat het veld leeg.
resize-invalid-aspect = Voer de verhouding in als breedte:hoogte, zoals 3:4.
resize-empty = Stel minstens één regel in.
resize-rule-long-edge = Lange zijde ≤ { $px } px
resize-rule-width = Breedte ≤ { $px } px
resize-rule-height = Hoogte ≤ { $px } px
resize-rule-box = Binnen { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Bijsnijden { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = E-mail (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapixels
resize-preset-square = Vierkant 1:1 (1080 px)
resize-preset-portrait-4-5 = Staand 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Achtergrond 16:9 (4K)
resize-preset-print-3-2 = Afdruk 3:2

## Updates

update-check-now = Controleren op updates
update-checking = Zoeken naar updates…
update-up-to-date = { $app } is bijgewerkt ({ $version }).
update-current = Je hebt versie { $version }.
update-available-title = { $app } { $version } is beschikbaar
update-badge = Update beschikbaar
update-badge-progress = Bijwerken…
update-whats-new = Wat is er nieuw
update-install = Installeren en herstarten
update-skip = Deze versie overslaan
update-later = Later
update-close = Sluiten
update-cancel = Annuleren
update-retry = Opnieuw proberen
update-release-page = Releasepagina
update-downloading = Downloaden: { $done } van { $total }
update-installing = Bezig met installeren. { $app } start daarna vanzelf opnieuw.
update-cancelled = Het downloaden is geannuleerd.
update-manual = Deze kopie kan zichzelf niet bijwerken. Download versie { $version } via de releasepagina.
update-admin-prompt = Je systeem vraagt om een beheerderswachtwoord om het pakket te installeren.
update-wait-batch = Rond de lopende optimalisatie af of stop die voordat je bijwerkt.
update-error-network = GitHub is niet bereikbaar. Controleer de verbinding en probeer het later opnieuw.
update-error-unsupported = Deze kopie kan zichzelf niet bijwerken. Download de nieuwe versie via de releasepagina.
update-error-checksum = De download kon niet worden gecontroleerd en is daarom niet geïnstalleerd.
update-error-not-writable = Kan niet schrijven naar { $path }. Verplaats { $app } naar een map waarin je kunt schrijven, of werk bij via de releasepagina.
update-error-elevation = Beheerdersrechten zijn nodig en er is geen wachtwoordvenster beschikbaar. Installeer het pakket via de releasepagina.
update-error-install = De installatie is mislukt ({ $detail }). De huidige versie is niet gewijzigd.
profile-formats =
    Kwaliteit en adaptief zoeken gelden voor AVIF, HEIC, JPEG, JPEG XL met verlies en WebP met verlies.
    GIF, verliesvrije JPEG XL, ICNS, ICO, PNG, TIFF en verliesvrije WebP blijven verliesvrij.
    SVG blijft exact met Verliesvrij; andere profielen kunnen de getallen afronden.

nav-convert = Converteren
convert-files = Te converteren bestanden ({ $count })
convert-drop-hint = Converteer afbeeldingen naar een ander formaat en behoud de originelen.
convert-status-running = Bezig met converteren…
convert-status-done = Geconverteerd
convert-output-required = Kies een doelmap voordat je converteert.
convert-copy-queue-files = Bestanden uit ‘{ nav-queue }’ kopiëren
convert-use-queue-quality = Profiel van ‘{ nav-queue }’ gebruiken
convert-retry-skipped = Overgeslagen bestanden opnieuw proberen
convert-retry-skipped-tooltip = Overgeslagen bestanden terugzetten op de conversielijst ({ $count })
convert-discard-hdr = HDR naar SDR converteren
convert-drop-unknown-metadata = Onbekende metadata verwijderen
convert-drop-unknown-metadata-hint = Verwijdert privé-cameragegevens en andere onbekende metadata in plaats van de foto over te slaan. Gegevens na de afbeelding worden nog steeds overgeslagen.
convert-only-smaller = Alleen kleinere bestanden behouden
convert-only-smaller-hint = Slaat een kopie over die niet kleiner is dan het origineel of de minimumscore niet haalt. Uit: elke foto wordt geconverteerd, op de hoogste kwaliteit als de score onhaalbaar is.
convert-replace-transparency = Transparantie door een kleur vervangen
convert-background-colour = Achtergrondkleur
convert-same-folder = Dezelfde map
convert-another-folder = Een andere map
convert-heic-unavailable = Voor HEIC zijn HEIF-afbeeldingsextensies en HEVC-video-extensies nodig op Windows, ImageIO op macOS of libheif met libde265 en x265 op Linux.
settings-format-heic = HEIC
settings-format-auto = Automatisch (kleinste)
convert-auto-hint = Probeert compatibele indelingen die de afbeelding en de transparantie behouden en bewaart de kleinste kopie. Automatisch kiezen duurt langer dan één indeling kiezen.
convert-gif-hint = GIF bewaart tot 256 kleuren per frame en ondersteunt transparante of dekkende pixels. Gedeeltelijke transparantie vereist een achtergrondkleur. GIF bewaart XMP. Zet ‘{ settings-strip-metadata }’ aan voor bestanden met EXIF.
convert-target-format = Doelformaat
convert-target-format-hint =
    Het bestandstype van de kopieën. Waar elk goed voor is:
    Automatisch: de kleinste kopie van de formaten die bij de afbeelding passen.
    AVIF: kleine foto’s voor het web.
    BMP: oude Windows-programma’s; niet gecomprimeerd en groot.
    GIF: eenvoudige afbeeldingen en animaties, tot 256 kleuren.
    HEIC: foto’s voor Apple-apparaten.
    ICNS: pictogrammen voor apps en mappen in macOS.
    ICO: pictogrammen voor programma’s, websites en snelkoppelingen.
    JPEG: foto’s die overal opengaan.
    JPEG XL: de beste kwaliteit voor de grootte; nog weinig apps openen het.
    PNG: schermafbeeldingen, logo’s en transparantie, zonder verlies.
    TIFF: afdrukken, bewerken en archiveren, zonder verlies.
    WebP: Voor webpagina’s met transparantie en GIF- of APNG-animaties.
convert-profile = Profiel
convert-profile-hint = Dezelfde profielen als bij ‘{ nav-queue }’, ook je eigen profielen. Elke kopie krijgt het kleinste bestand dat de minimale SSIMULACRA2-score van het profiel nog haalt: vanaf ongeveer 90 is het verschil moeilijk te zien, 70 ziet er op normale grootte goed uit. Een eigen profiel bepaalt ook de kwaliteit, of het bereik dat het doorzoekt, en de JPEG-instellingen gelden voor JPEG-kopieën. Verliesvrij behoudt elke pixel, bij indelingen die dat kunnen.
convert-quality-range = Adaptieve kwaliteit · { $low }–{ $high }
convert-png-lossless = PNG is altijd verliesvrij. GIF- en WebP-animaties worden APNG-kopieën met dezelfde pixels en afmetingen.
convert-tiff-lossless = TIFF is altijd verliesvrij.
convert-bmp-lossless = BMP gebruikt ongecomprimeerd 8-bits RGB en kan transparantie behouden.
convert-ico-hint = Pictogrammen krijgen elk van de groottes 256, 128, 64, 48, 32, 24 en 16 waarvoor de afbeelding groot genoeg is. Een niet-vierkante afbeelding wordt gecentreerd op een transparant vierkant. Schakel ‘{ settings-strip-metadata }’ in voor bestanden met EXIF of XMP.
convert-icns-hint = Pictogrammen krijgen elk van de groottes 16, 32, 64, 128, 256, 512 en 1024 waarvoor de afbeelding groot genoeg is, met de vermeldingen voor Retina-schermen. Een niet-vierkante afbeelding wordt gecentreerd op een transparant vierkant. Schakel ‘{ settings-strip-metadata }’ in voor bestanden met EXIF of XMP.
convert-svg-hint = SVG-bestanden worden getekend op de grootte die de formaatinstellingen opgeven en mogen worden vergroot. Tekst gebruikt de lettertypen op deze computer; een bestand waarvoor een lettertype ontbreekt, wordt overgeslagen. Zonder opgegeven grootte wordt een Windows-pictogram met 256 pixels aan de lange zijde getekend en een macOS-pictogram met 1024.
convert-alpha-hint = Afbeeldingen met transparantie worden overgeslagen.
convert-discard-hdr-hint = Gebruikt de SDR-basis van ondersteunde Ultra HDR JPEG- en Apple HEIF-foto's met gain map en laat de gain map weg. Als dit uit staat, worden deze foto's overgeslagen.
convert-replace-transparency-hint = Vult transparante delen met de gekozen kleur, zodat de kopie volledig dekkend is. Als dit uit staat, blijft de transparantie behouden als het doelformaat die ondersteunt; anders wordt de afbeelding overgeslagen.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Laat EXIF en XMP (camera, datum en locatie) weg uit de kopieën. Het kleurprofiel blijft behouden en de stand is al op de pixels toegepast.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Verwijdert uit de kopieën waar foto’s zijn gemaakt en behoudt de andere metadata. Een foto waarvan de locatie niet veilig kan worden verwijderd, wordt overgeslagen. Teksten zoals bijschriften en trefwoorden worden niet gecontroleerd.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Voegt aan JPEG-, PNG- en GIF-kopieën een korte opmerking toe dat ze met { $app } zijn geconverteerd, met versie, doelformaat en afmetingen. Zo zijn geconverteerde kopieën te herkennen, ook in andere programma’s. De opmerking neemt ongeveer 60 bytes in beslag. WebP-, AVIF-, JPEG XL-, HEIC, TIFF-, BMP-, ICO- en ICNS-kopieën krijgen die niet.

statistics-conversions = Conversies
statistics-conversions-none = Nog geen formaatconversies.
statistics-converted-files = Geconverteerde bestanden
statistics-conversions-size = Bestandsgrootte vóór → na
statistics-conversions-change = Verschil in bestandsgrootte
settings-section-watched = Bewaakte mappen
watch-description = Nieuwe afbeeldingen worden geoptimaliseerd zolang { $app } open is, ook als het venster is geminimaliseerd of verborgen in het systeemvak. Elke map bewaart kopieën in een uitvoermap of vervangt de originelen.
watch-enable-path = { $path } bewaken
watch-off = Bewaking uitgeschakeld
watch-active = Wachten op nieuwe afbeeldingen
watch-paused = Bewaking gepauzeerd
watch-waiting = Wachten tot de huidige batch klaar is
watch-starting = Mapbewaking starten…
watch-folder-unavailable = Map niet beschikbaar
watch-folders-required = Voeg een map toe om de bewaking te starten.
watch-output-required = Kies een uitvoermap voordat je de bewaking start.
watch-output-unavailable = De uitvoermap is niet beschikbaar.
watch-output-contains-source = De uitvoermap mag geen bewaakte map zijn of een bewaakte map bevatten.
watch-output-changed = De uitvoermap is verplaatst. Selecteer de map opnieuw in de instellingen.
watch-start-failed = De mapbewaking kon niet worden gestart. Controleer of de mappen toegankelijk zijn.
watch-source-folders = Te bewaken mappen
watch-output-folder = Uitvoermap voor bewaakte afbeeldingen
watch-recursive = Submappen opnemen
watch-initial = Verwerk ook afbeeldingen die al in de map staan
watch-remove-path = Bewaakte map { $path } verwijderen
watch-open-path = Bewaakte map { $path } openen
watch-open-output = Uitvoermap { $path } openen
watch-edit-path = Bewaakte map { $path } bewerken
watch-editor = Bewaakte map
watch-editor-new = Bewaakte map toevoegen
watch-editor-help = Deze instellingen gelden alleen voor deze map en beginnen met de instellingen van Optimaliseren.
watch-formats-all = Alles selecteren
watch-formats-none = Alles deselecteren
watch-format-disabled = Uitgeschakeld in Instellingen.
watch-formats-empty = Deze map verwerkt pas bestanden als er een in Instellingen ingeschakeld formaat is geselecteerd.
watch-source-no-backup = SVG-, ICO- en ICNS-bestanden zijn vaak bronbestanden. Als ze hier worden herschreven, wordt er geen back-up gemaakt.
watch-replace-hint = Elke nieuwe afbeelding wordt vervangen als de geoptimaliseerde versie kleiner is. Eerst wordt een back-up bewaard.
watch-replace-no-backup = Elke nieuwe afbeelding wordt zonder te vragen vervangen als de geoptimaliseerde versie kleiner is. Dit kan niet ongedaan worden gemaakt.
watch-replace-unavailable = Het vervangingslogboek is niet beschikbaar. De originelen zijn niet gewijzigd.
watch-save = Opslaan
watch-remove-title = Deze map niet meer bewaken?
watch-remove-note = { $path } en de bijbehorende instellingen worden uit de lijst verwijderd. Er worden geen bestanden verwijderd.
watch-cancel-batch = Huidige batch annuleren
watch-indicator = Bewaakte mappen · { $state } · { $count } verwerkt
watch-recent = Recente resultaten
watch-no-results = Er zijn in deze sessie nog geen afbeeldingen uit bewaakte mappen verwerkt.
compare-formats = Indelingen vergelijken
compare-close = Vergelijking sluiten
compare-profile = Conversieprofiel
compare-waiting = Wachten tot de batch voor bewaakte mappen klaar is…
compare-reading = Origineel lezen…
compare-original = Origineel
compare-original-format = Oorspronkelijk formaat
compare-picture = Originele afbeelding: { $name }
compare-queued = In wachtrij
compare-running = Converteren…
compare-column-size = Doelgrootte
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, oplopend gesorteerd
       *[descending] { $label }, aflopend gesorteerd
    }
compare-saving =
    { $direction ->
        [larger] { $change } groter
        [smaller] { $change } kleiner
       *[same] Even groot
    }
compare-exact = Identieke pixels
compare-below-target = Onder het doel van { $score }
compare-heic-colour-warning = Kleuren kunnen in andere apps afwijken
compare-smallest = Kleinste kopie
compare-preview = Voorbeeld
compare-preview-format = Voorbeeld van { $format } bekijken
compare-preview-unavailable = De afbeelding kon niet worden gedecodeerd voor het voorbeeld.
compare-use-format = Naar deze indeling converteren
compare-convert-format = Converteren naar { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = { $app } openen
tray-watch = Mappen bewaken
tray-quit = { $app } afsluiten
