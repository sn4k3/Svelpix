app-tagline = Moins de volume. Même éclat.
image-filter = Images
replace-originals = Remplacer les originaux
copy-destination-folder = Dans un dossier au choix
copy-name-example = Exemple : { $name }
copy-name = Nom ou suffixe
copy-name-hint = Un texte sans {"{name}"} est ajouté au nom d’origine : _web → IMG_1234_web.jpg. Avec {"{name}"}, c’est le nom complet : {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Les deux acceptent {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} correspond à la largeur et à la hauteur, par exemple 1920x1080. {"{profile}"} est le profil, par exemple web-sharing. De {"{camera}"} à {"{focal}"}, ils décrivent la prise de vue et donnent unknown si la photo ne l’indique pas. La date est celle de la prise de vue ou, à défaut, celle du nom ou de la dernière modification du fichier. {"{phone_name}"} est aussi un nom complet : IMG_20260714_183005. Une date, un dossier, un appareil, un objectif ou des dimensions déjà présents dans le nom d’origine ne sont pas répétés. L’extension est ajoutée et un nom déjà pris reçoit un numéro. Laissez vide pour le nom habituel.
copy-name-invalid = Utilisez uniquement les variables indiquées, sans \ / : * ? " < > | et sans espace ni point à la fin
copy-name-presets = Noms prédéfinis
copy-name-preset-default = Par défaut
copy-name-preset-profile = Profil
copy-name-preset-profile-quality = Profil et qualité
copy-name-preset-profile-score = Profil et score
copy-name-preset-size = Dimensions
copy-name-preset-date = Date et nom
copy-name-preset-date-time = Date, heure et nom
copy-name-preset-phone = Style téléphone
copy-name-preset-folder = Dossier et nom
copy-name-preset-camera = Appareil photo et nom
copy-limit = Taille maximale du fichier
copy-limit-hint = Une copie encore trop grande est réencodée avec une qualité plus basse jusqu’à ce qu’elle respecte la limite. Ses dimensions ne changent pas. Une photo qui serait visiblement dégradée à cette taille, ou sans qualité à réduire, est ignorée.
copy-limit-none = Aucune limite
copy-limit-custom = Personnalisée…
copy-limit-kb = { $size } Ko
copy-limit-mb = { $size } Mo
copy-limit-field = Taille en Mo
copy-limit-invalid = Saisissez une taille de { $low } à { $high } Mo. La dernière taille valide reste utilisée.
copy-limit-needs-copies = La limite de taille s’applique aux copies, pas aux originaux remplacés.
replace-hint = L’optimisation automatique lance immédiatement la file d’attente. Chaque original est sauvegardé avant son remplacement.
backup-folder = Sauvegarde dans un dossier
backup-trash = Copie dans la corbeille
backup-none = Aucune sauvegarde
backup-default = Choisir un dossier…
backup-trash-hint = La copie reste dans la corbeille jusqu’à ce qu’elle soit vidée.
backup-none-hint = Le remplacement est irréversible. L’optimisation automatique démarre immédiatement.
backup-trash-error = Envoi à la corbeille non confirmé. Vérifiez la copie dans { $path }.
action-replace = Optimiser et remplacer
replace-store-required = Un dossier de paramètres local est requis pour les sauvegardes.
app-provisional-name = Nom provisoire
drop-title = Déposez ici des photos ou des dossiers
drop-hint = Optimisez vos images en conservant les originaux.
drop-quick-toggles = Réglages rapides : SDR, métadonnées et plus
notice-dismiss = Fermer l’avis
drop-active = Relâchez pour ajouter
action-add-files = Ajouter des fichiers…
action-add-folder = Ajouter un dossier…
action-optimize = Optimiser
action-preview-savings = Prévoir le gain
action-preview-savings-tooltip = Teste les fichiers en attente sans rien écrire. La durée est proche de celle du traitement réel. Désactivez l’optimisation automatique pour vérifier les fichiers avant leur traitement.
estimate-running = Vérification de { $done } sur { $total }…
estimate-saved = Vous gagneriez { $saved } ({ $percent })
estimate-none = Il n’y a rien à gagner ici.
estimate-larger = Les copies prendraient { $size } de plus que les originaux.
estimate-files = Fichiers avec un résultat : { $count } sur { $total }
action-cancel = Annuler
action-pause = Suspendre
action-resume = Reprendre
action-stop = Arrêter
stop-title = Arrêter le travail ?
stop-detail-batch = Les fichiers terminés sont conservés. Les fichiers en cours de traitement ne sont pas écrits et ceux en attente ne sont pas traités.
stop-detail-preview = La prévision du gain s’arrête. Aucun fichier n’est écrit.
stop-detail-watched = Seul le traitement en cours s’arrête. Les fichiers terminés sont conservés et les fichiers en cours de traitement ne sont pas écrits. Les dossiers restent surveillés et les fichiers en attente sont traités ensuite.
stop-detail-update = Le téléchargement s’arrête et rien n’est installé.
notice-batch-crashed = Le traitement s’est arrêté de façon inattendue. Ce qui n’a pas été terminé est de nouveau en attente.
notice-watch-crashed = Le traitement s’est arrêté de façon inattendue. La surveillance est suspendue ; reprenez-la pour réessayer.
action-open-output = Ouvrir le dossier
action-change-output = Modifier…
action-clear = Vider la liste
action-choose-output = Choisir le dossier de sortie…
action-settings = Paramètres
action-close = Fermer
action-done = Terminé
label-profile = Profil d’optimisation
profile-show-list = Afficher les profils dans une liste
option-changed = Différent de la valeur par défaut
label-output = Sortie
label-output-not-set = Non défini
label-auto-optimize = Optimisation automatique
label-recursive = Inclure les sous-dossiers
label-preservation = Protection stricte du HDR et des métadonnées
profile-lossless = Sans perte
profile-lossless-desc = Conserve chaque pixel à l’identique. Le gain est généralement plus faible.
profile-maximum-quality = Qualité maximale
profile-maximum-quality-desc = Privilégie les détails fins, même si le fichier reste plus volumineux.
profile-balanced = Équilibré
profile-balanced-desc = Recommandé pour la plupart des photos. Réduit la taille tout en préservant les détails.
profile-high-compression = Compression élevée
profile-high-compression-desc = Des fichiers nettement plus légers qui restent proches de l’original.
profile-maximum-compression = Compression maximale
profile-maximum-compression-desc = Privilégie les petits fichiers. Certains détails fins peuvent disparaître.
profile-web-sharing = Web et partage
profile-web-sharing-desc = Des fichiers bien plus légers à partager. Des détails fins peuvent disparaître : conservez les originaux.
profile-tip-custom-desc = Utilise vos réglages, avec un seul encodage ou une recherche adaptative.
summary-original = Taille initiale
summary-output = Taille finale
summary-saved = Espace gagné
summary-none = —
session-title = Bilan de la session
session-optimized = Fichiers optimisés : { $count }
profile-new = Nouveau…
profile-edit = Modifier…
profile-default-name = Personnalisé { $count }
profile-editor = Profil personnalisé
profile-name = Nom du profil
profile-name-help = Choisissez un nom unique de 1 à 48 caractères pour retrouver ce profil dans la liste.
profile-quality-help = De 1 à 100. Une valeur élevée préserve plus de détails, mais produit souvent un fichier plus lourd. Même à 100, des pertes restent possibles.
profile-score-help = Compare l’image optimisée à l’original. Les photos sous ce seuil sont ignorées. Augmentez-le pour exiger une ressemblance plus fidèle.
profile-sampling-help = Original conserve l’échantillonnage de la photo. Le 4:4:4 garde la pleine résolution des couleurs. Le 4:2:2 la divise par deux en largeur et le 4:2:0 sur les deux axes.
profile-tables-help = Ces tables déterminent quels détails le JPEG élimine. Commencez par Robidoux. L’annexe K est le choix classique et MS-SSIM privilégie la ressemblance visuelle.
profile-coding-help = Le JPEG progressif affiche un aperçu qui devient plus net au fil du chargement. Désactivez cette option pour charger l’image de haut en bas.
profile-help = Ce profil encode une fois avec vos réglages ou, si vous l’activez, cherche de façon adaptative. Les photos sont ignorées si la qualité ou le gain est insuffisant. Les gain maps HDR prises en charge sont préservées.
profile-invalid-name = Utilisez de 1 à 48 caractères.
profile-duplicate = Ce nom existe déjà. Choisissez-en un autre.
profile-quality = Qualité
profile-score = SSIMULACRA2 minimal
profile-sampling = Sous-échantillonnage chromatique
profile-source = Source
profile-tables = Tables de quantification
profile-annex = Annexe K
profile-coding = Encodage
profile-progressive = JPEG progressif
profile-confirm-delete = Confirmer la suppression
profile-delete = Supprimer le profil
profile-save = Enregistrer et utiliser
profile-summary = Un essai · Qualité { $quality } · SSIMULACRA2 minimal { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = JPEG séquentiel
profile-tip-adaptive = Qualité JPEG adaptative · { $low }–{ $high }
    Jusqu’à { $count } réencodages et 2 essais sans perte
    Sous-échantillonnage d’origine · Tables Robidoux
    JPEG séquentiel et progressif
profile-tip-lossless = Pixels identiques · Sans requantification
    Sous-échantillonnage et tables d’origine
    2 essais · JPEG séquentiel et progressif
profile-tip-custom = Qualité fixe · { $quality }
    Sous-échantillonnage · { $sampling }
    Tables · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Zones ≥ { $region }
profile-tip-savings = Gain minimal · { $percent } % et { $kib } KiB
profile-tip-savings-percent = Gain minimal · { $percent } %
summary-files = Fichiers : { $count }
onboarding-title = Bienvenue dans { $app }
onboarding-body = Choisissez où enregistrer les copies optimisées. { $app } conserve l’arborescence.
onboarding-choose = Choisir le dossier de sortie
onboarding-later = Plus tard
notice-output-required = Choisissez un dossier de sortie avant l’optimisation.
session-counts = Optimisés { $optimized } · Ignorés { $skipped } · Annulés { $cancelled } · Échecs { $failed }
notice-settings-recovered = Paramètres illisibles. Les valeurs par défaut sont utilisées. Si possible, le fichier endommagé est conservé sous settings.invalid.toml dans le même dossier.
notice-dialog-failed = Impossible d’ouvrir le sélecteur de fichiers.
close-busy-title = Arrêter le travail et fermer ?
close-busy-detail = { $app } traite encore des images. Si vous fermez maintenant, le travail s’arrête : les fichiers terminés sont conservés, les fichiers inachevés ne sont pas écrits et les originaux ne sont jamais modifiés.
close-busy-close = Fermer quand même
close-busy-keep = Continuer
notice-closing = Arrêt du travail en cours avant la fermeture…
about-title = À propos de { $app }
about-version = Version { $version }
about-provisional = « { $app } » est un nom provisoire.
about-copyright = Copyright { $years } © { $publisher }
about-author = Auteur : { $author }
about-license = Sous licence Apache 2.0.
about-description = { $app } optimise et convertit les images localement et enregistre des copies par défaut.
about-section-system = Système
about-section-components = Composants
about-version-label = Version
about-build-release = Version de production
about-build-debug = Version de débogage
about-os = Système d’exploitation
about-target = Cible de compilation
about-cpu = Processeur
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } threads
    }
about-memory = Mémoire
about-graphics = Carte graphique
about-graphics-software = rendu logiciel
about-unknown = Inconnu
about-displays = Écrans
about-display-primary = principal
about-display-current = cette fenêtre
about-data-folder = Dossier de données
about-data-folder-none = Non disponible
about-ui = Interface
about-decoder = Décodeur JPEG
about-encoder = Encodeur JPEG
about-transcoder = Transcodeur JPEG sans perte
about-metric = Mesure de qualité
about-schema = Schéma des résultats
about-copy = Copier les informations
about-copied = Informations copiées dans le presse-papiers.
about-open-data = Ouvrir le dossier de données
notice-history-unavailable = Lot terminé. Impossible de mettre à jour l’historique local : { $error }
preview-before = Original · { $size }
preview-after = Copie optimisée · { $size }
preview-after-convert = Copie convertie · { $size }
preview-loading = Chargement de l’aperçu…
preview-failed = Aperçu indisponible : { $error }
preview-icon-no-picture = Cette icône ne contient que des images JPEG 2000 ou d’anciens formats, qui ne peuvent pas être affichées.
preview-note = Aperçu SDR, couleurs sRGB
preview-gestures = Vues synchronisées · Molette pour zoomer, glisser pour déplacer
preview-slider-gestures = Molette pour zoomer, glisser pour déplacer · Faites glisser le séparateur pour comparer
preview-slider = Comparer avec un curseur
preview-divider = Séparateur de comparaison
quick-toggles-title = Réglages rapides
quick-toggles-hint = Ctrl deux fois ou Échap pour fermer
preview-zoom-in = Agrandir
preview-zoom-out = Réduire
preview-fit = Adapter
preview-fit-hint = Ajuster la photo entière au panneau
preview-native = 1:1
preview-size-mismatch = Les dimensions de l’original et de la copie diffèrent.
preview-native-hint = Taille réelle · Un pixel par pixel d’écran
preview-zoom = { $percent }%
preview-close = Fermer l’aperçu
preview-open-row = Comparer { $name } avant et après
settings-section-history = Historique
settings-history-enabled = Garder l’historique local (détecte les copies de { $app })
settings-history-privacy = Confidentialité : ne pas stocker les chemins
settings-history-retention = Conserver pendant
settings-history-days = { $days } jours
settings-history-forever = Toujours
settings-history-loading = Chargement de l’historique…
settings-history-unavailable = Historique indisponible : { $error }
settings-history-empty = Historique vide.
settings-history-recent = Entrées récentes (les plus récentes d’abord, heure locale)
settings-history-search = Rechercher des noms ou des chemins de fichiers
settings-history-matches = { $count } résultats affichés sur { $total }
action-history-load-more = Charger plus
settings-history-stats = Entrées : { $entries } · Optimisés : { $optimized } · Gain total : { $saved }
action-clear-history = Effacer l’historique
action-clear-history-confirm = Cliquez à nouveau pour tout effacer
notice-history-cleared = Entrées supprimées : { $count }.
action-restore-original = Restaurer l’original
action-restore-original-for = Restaurer l’original de { $name }
history-restore-title = Restaurer l’original ?
history-restore-detail = La version optimisée de { $name } sera remplacée par l’original de la sauvegarde.
history-restore-done = L’original de { $name } a été restauré.
history-restore-failed = { $name } n’a pas été restauré. { $reason }
history-restore-already = Cet original a déjà été restauré.
history-restore-replaced-again = Le fichier a de nouveau été remplacé ensuite. Restaurez d’abord ce remplacement plus récent.
history-restore-no-backup = Il n’existe aucune sauvegarde de cet original.
history-restore-backup-missing = Le fichier de sauvegarde est introuvable.
history-restore-file-missing = Le fichier n’est plus à l’endroit où il a été remplacé.
history-restore-changed = Le fichier a été modifié après son remplacement, il reste donc tel quel. Son original est toujours dans la sauvegarde.
history-restore-busy = Attendez la fin du traitement en cours.

## Help menu

help-menu = Aide
help-about = À propos de { $app }
help-user-guide = Guide de l'utilisateur
help-whats-new = Nouveautés
help-check-updates = Rechercher des mises à jour
help-report-issue = Signaler un problème
help-ask-question = Poser une question
help-suggest = Suggérer une amélioration ou une nouvelle fonctionnalité
help-report-compatibility = Signaler un fichier HDR ou Motion Photo
help-report-security = Signaler une faille de sécurité
help-copy-system-info = Copier les informations système
help-open-settings-folder = Ouvrir le dossier des paramètres
help-website = Site web (GitHub)
help-donate = Faire un don
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compression
profile-mode-help = La compression adaptative cherche la qualité la plus basse, jusqu’à votre maximum, qui respecte encore le score SSIMULACRA2 minimal. Désactivée, la photo est encodée une fois à la qualité choisie.
profile-adaptive = Compression adaptative
profile-group-all = Tous les formats
profile-group-formats = Qualité par format
profile-group-formats-help = Chaque encodeur a sa propre échelle de qualité : un même nombre donne donc des résultats différents. Activez un format pour lui donner sa propre qualité. Les autres utilisent la qualité ci-dessus.
profile-format-shared = Utilise la qualité ci-dessus
profile-quality-range = Plage de qualité
profile-quality-range-help = La recherche part du haut et descend tant que la photo respecte le score minimal, jamais sous la borne basse. Une borne basse plus haute garantit plus de détails.
profile-summary-adaptive = Adaptatif · Qualité { $min }–{ $quality } · SSIMULACRA2 minimal { $score }
profile-tip-custom-adaptive = Qualité adaptative · { $min }–{ $quality }
    Sous-échantillonnage · { $sampling }
    Tables · { $tables } · { $coding }
label-resize = Redimensionner
resize-none = Sans redimensionnement
resize-none-desc = Les copies gardent leurs dimensions d’origine.
resize-needs-copies = Le redimensionnement ne s’applique qu’aux copies. Désactivez le remplacement des originaux pour l’utiliser.
resize-default-name = Redimensionner { $count }
resize-unlimited = Illimité
resize-editor = Profil de redimensionnement
resize-help = Ces règles ne s’appliquent qu’aux copies. Les photos ne sont jamais agrandies, et celles déjà dans les limites sont optimisées comme d’habitude.
resize-long-edge = Grand côté
resize-long-edge-help = Limite le côté le plus long, quelle que soit l’orientation. Laissez vide pour ne pas limiter.
resize-box = Cadre
resize-box-help = Largeur et hauteur maximales. L’une ou l’autre peut rester vide. Le cadre pivote avec la photo, sauf si l’orientation est fixe.
resize-box-width = Largeur maximale
resize-box-height = Hauteur maximale
resize-megapixels = Mégapixels
resize-megapixels-help = Limite le nombre total de pixels, par exemple 12 pour 12 Mpx. Laissez vide pour ne pas limiter.
resize-aspect = Format
resize-aspect-help = Recadre le centre de la photo à ce format avant le redimensionnement. Original garde la photo entière.
resize-aspect-original = Original
resize-aspect-custom = Personnalisé
resize-orientation = Orientation
resize-orientation-help = Par défaut, le format et le cadre suivent la photo : 4:5 devient 5:4 pour une photo paysage. Fixez l’orientation pour les appliquer tels que saisis.
resize-fixed-orientation = Orientation fixe
resize-unit-px = px
resize-unit-mp = Mpx
resize-invalid-number = Saisissez des pixels entiers jusqu’à 65 535 et des mégapixels jusqu’à 1 000, ou laissez le champ vide.
resize-invalid-aspect = Saisissez le format sous la forme largeur:hauteur, par exemple 3:4.
resize-empty = Définissez au moins une règle.
resize-rule-long-edge = Grand côté ≤ { $px } px
resize-rule-width = Largeur ≤ { $px } px
resize-rule-height = Hauteur ≤ { $px } px
resize-rule-box = Dans { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } Mpx
resize-rule-aspect = Recadrage { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = E-mail (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 mégapixels
resize-preset-square = Carré 1:1 (1080 px)
resize-preset-portrait-4-5 = Portrait 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Fond d’écran 16:9 (4K)
resize-preset-print-3-2 = Impression 3:2

## Updates

update-check-now = Rechercher des mises à jour
update-checking = Recherche de mises à jour…
update-up-to-date = { $app } est à jour ({ $version }).
update-current = Vous avez la version { $version }.
update-available-title = { $app } { $version } est disponible
update-badge = Mise à jour disponible
update-badge-progress = Mise à jour…
update-whats-new = Nouveautés
update-install = Installer et redémarrer
update-skip = Ignorer cette version
update-later = Plus tard
update-close = Fermer
update-cancel = Annuler
update-retry = Réessayer
update-release-page = Page de la version
update-downloading = Téléchargement : { $done } sur { $total }
update-installing = Installation en cours. { $app } redémarre tout seul à la fin.
update-cancelled = Le téléchargement a été annulé.
update-manual = Cette copie ne peut pas se mettre à jour elle-même. Téléchargez la version { $version } depuis la page de la version.
update-admin-prompt = Le système demandera le mot de passe administrateur pour installer le paquet.
update-wait-batch = Terminez ou arrêtez l’optimisation en cours avant de mettre à jour.
update-error-network = Impossible de joindre GitHub. Vérifiez la connexion et réessayez plus tard.
update-error-unsupported = Cette copie ne peut pas se mettre à jour elle-même. Téléchargez la nouvelle version depuis la page de la version.
update-error-checksum = Le téléchargement n’a pas pu être vérifié ; il n’a donc pas été installé.
update-error-not-writable = Impossible d’écrire dans { $path }. Déplacez { $app } dans un dossier accessible en écriture, ou mettez à jour depuis la page de la version.
update-error-elevation = Des droits administrateur sont nécessaires et aucune invite de mot de passe n’est disponible. Installez le paquet depuis la page de la version.
update-error-install = L’installation a échoué ({ $detail }). La version actuelle n’a pas changé.
profile-formats =
    La qualité et la recherche adaptative s’appliquent aux AVIF, HEIC, JPEG, JPEG XL avec pertes et WebP avec pertes.
    GIF, JPEG XL sans perte, ICNS, ICO, PNG, TIFF et WebP sans perte restent sans perte.
    Le SVG reste exact avec Sans perte ; les autres profils peuvent arrondir ses nombres.

nav-convert = Convertir
convert-files = Fichiers à convertir ({ $count })
convert-drop-hint = Convertissez des images dans un autre format et conservez les originaux.
convert-status-running = Conversion en cours…
convert-status-done = Convertie
convert-output-required = Choisissez un dossier de destination avant de convertir.
convert-copy-queue-files = Copier les fichiers de « { nav-queue } »
convert-use-queue-quality = Utiliser le profil de « { nav-queue } »
convert-retry-skipped = Réessayer les fichiers ignorés
convert-retry-skipped-tooltip = Remettre les fichiers ignorés dans la liste de conversion ({ $count })
convert-discard-hdr = Convertir le HDR en SDR
convert-drop-unknown-metadata = Supprimer les métadonnées non reconnues
convert-drop-unknown-metadata-hint = Supprime les données privées de l’appareil et les autres métadonnées non reconnues au lieu d’ignorer la photo. Les données après l’image restent ignorées.
convert-only-smaller = Garder uniquement les fichiers plus petits
convert-only-smaller-hint = Ignore une copie qui n’est pas plus petite que l’original ou qui n’atteint pas le score minimal. Désactivé, chaque photo est convertie, à la qualité maximale si le score est hors de portée.
convert-replace-transparency = Remplacer la transparence par une couleur
convert-background-colour = Couleur de fond
convert-same-folder = Même dossier
convert-another-folder = Autre dossier
convert-heic-unavailable = HEIC nécessite les Extensions d’image HEIF et les Extensions vidéo HEVC sous Windows, ImageIO sous macOS ou libheif avec libde265 et x265 sous Linux.
settings-format-heic = HEIC
settings-format-auto = Auto (le plus léger)
convert-auto-hint = Essaie les formats compatibles qui préservent l’image et sa transparence, puis enregistre la copie la plus légère. Le mode automatique prend plus de temps que le choix d’un seul format.
convert-gif-hint = Le GIF conserve jusqu’à 256 couleurs par image et accepte les pixels transparents ou opaques. La transparence partielle demande un fond. Le GIF conserve le XMP. Activez « { settings-strip-metadata } » pour les fichiers avec EXIF.
convert-target-format = Format cible
convert-target-format-hint =
    Le type de fichier des copies. À quoi sert chacun :
    Auto : la copie la plus légère parmi les formats adaptés à l’image.
    AVIF : photos légères pour le web.
    BMP : anciens programmes Windows ; sans compression et volumineux.
    GIF : graphismes simples et animations, jusqu’à 256 couleurs.
    HEIC : photos pour les appareils Apple.
    ICNS : icônes pour les apps et les dossiers de macOS.
    ICO : icônes pour les programmes, les sites web et les raccourcis.
    JPEG : photos qui s’ouvrent partout.
    JPEG XL : la meilleure qualité pour la taille ; encore peu d’applications l’ouvrent.
    PNG : captures d’écran, logos et transparence, sans perte.
    TIFF : impression, retouche et archivage, sans perte.
    WebP : Pour les pages web, avec transparence et animations GIF ou APNG.
convert-profile = Profil
convert-profile-hint = Les mêmes profils que dans « { nav-queue } », y compris les vôtres. Chaque copie reçoit le fichier le plus léger qui atteint encore le score SSIMULACRA2 minimal du profil : à partir d’environ 90 la différence est difficile à voir, 70 est correct à taille normale. Un profil personnalisé fixe aussi la qualité, ou la plage qu’il explore, et ses réglages JPEG s’appliquent aux copies JPEG. Sans perte conserve chaque pixel, pour les formats qui le permettent.
convert-quality-range = Qualité adaptative · { $low }–{ $high }
convert-png-lossless = Le PNG est toujours sans perte. Les animations GIF et WebP donnent des APNG de taille d’origine aux pixels identiques.
convert-tiff-lossless = Le TIFF est toujours sans perte.
convert-bmp-lossless = BMP utilise du RVB 8 bits non compressé et peut conserver la transparence.
convert-ico-hint = Les icônes reçoivent chacune des tailles 256, 128, 64, 48, 32, 24 et 16 pour lesquelles l’image est assez grande. Une image non carrée est centrée dans un carré transparent. Activez « { settings-strip-metadata } » pour les fichiers avec EXIF ou XMP.
convert-icns-hint = Les icônes reçoivent chacune des tailles 16, 32, 64, 128, 256, 512 et 1024 pour lesquelles l’image est assez grande, avec les entrées pour les écrans Retina. Une image non carrée est centrée dans un carré transparent. Activez « { settings-strip-metadata } » pour les fichiers avec EXIF ou XMP.
convert-svg-hint = Les fichiers SVG sont dessinés à la taille donnée par les réglages de redimensionnement et peuvent être agrandis. Le texte utilise les polices installées sur cet ordinateur ; un fichier qui demande une police absente est ignoré. Sans taille définie, une icône Windows est dessinée à 256 pixels sur son grand côté et une icône macOS à 1024.
convert-alpha-hint = Les images avec transparence seront ignorées.
convert-discard-hdr-hint = Utilise la base SDR des photos Ultra HDR JPEG et Apple HEIF à carte de gain prises en charge et supprime la carte de gain. Désactivé, ces photos sont ignorées.
convert-replace-transparency-hint = Remplit les zones transparentes avec la couleur choisie pour que la copie soit entièrement opaque. Désactivé, la transparence est conservée si le format cible la prend en charge ; sinon, l’image est ignorée.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Exclut des copies les données EXIF et XMP (appareil, date et lieu). Le profil colorimétrique est conservé et l’orientation est déjà appliquée aux pixels.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Supprime des copies le lieu de prise de vue et conserve les autres métadonnées. Une photo dont le lieu ne peut pas être supprimé sans risque est ignorée. Les textes comme les légendes et les mots-clés ne sont pas vérifiés.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Ajoute aux copies JPEG, PNG et GIF un court commentaire indiquant qu’elles ont été converties par { $app }, avec sa version, le format cible et la taille. Cela aide à repérer les copies converties, y compris dans d’autres outils. Le commentaire occupe environ 60 octets. Les copies WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO et ICNS ne le reçoivent pas.

statistics-conversions = Conversions
statistics-conversions-none = Aucune conversion de format pour le moment.
statistics-converted-files = Fichiers convertis
statistics-conversions-size = Taille avant → après
statistics-conversions-change = Variation de taille
settings-section-watched = Dossiers surveillés
watch-description = Les nouvelles images sont optimisées tant que { $app } est ouvert, même si la fenêtre est réduite ou masquée dans la zone de notification. Chaque dossier enregistre des copies dans un dossier de destination ou remplace les originaux.
watch-enable-path = Surveiller { $path }
watch-off = Surveillance désactivée
watch-active = En attente de nouvelles images
watch-paused = Surveillance en pause
watch-waiting = En attente de la fin du traitement en cours
watch-starting = Démarrage de la surveillance…
watch-folder-unavailable = Dossier indisponible
watch-folders-required = Ajoutez un dossier pour démarrer la surveillance.
watch-output-required = Choisissez un dossier de destination avant de démarrer la surveillance.
watch-output-unavailable = Le dossier de destination est indisponible.
watch-output-contains-source = Le dossier de destination ne peut être ni un dossier surveillé ni son dossier parent.
watch-output-changed = Le dossier de destination a changé d’emplacement. Sélectionnez-le à nouveau dans les paramètres.
watch-start-failed = Impossible de démarrer la surveillance. Vérifiez que les dossiers sont accessibles.
watch-source-folders = Dossiers à surveiller
watch-output-folder = Dossier de destination des images surveillées
watch-recursive = Inclure les sous-dossiers
watch-initial = Traiter aussi les images déjà présentes dans le dossier
watch-remove-path = Retirer le dossier surveillé { $path }
watch-open-path = Ouvrir le dossier surveillé { $path }
watch-open-output = Ouvrir le dossier de destination { $path }
watch-edit-path = Modifier le dossier surveillé { $path }
watch-editor = Dossier surveillé
watch-editor-new = Ajouter un dossier surveillé
watch-editor-help = Ces réglages s’appliquent uniquement à ce dossier et reprennent au départ ceux d’Optimiser.
watch-formats-all = Tout sélectionner
watch-formats-none = Tout désélectionner
watch-format-disabled = Désactivé dans les paramètres.
watch-formats-empty = Ce dossier ne traitera aucun fichier tant qu’un format activé dans les paramètres ne sera pas sélectionné.
watch-source-no-backup = Les fichiers SVG, ICO et ICNS sont souvent des fichiers source. S’ils sont réécrits ici, aucune sauvegarde n’est conservée.
watch-replace-hint = Chaque nouvelle image est remplacée si sa version optimisée est plus légère. Une sauvegarde est d’abord enregistrée.
watch-replace-no-backup = Chaque nouvelle image est remplacée sans confirmation si sa version optimisée est plus légère. Cette action est irréversible.
watch-replace-unavailable = Le journal des remplacements n’est pas disponible. Les originaux n’ont pas été modifiés.
watch-save = Enregistrer
watch-remove-title = Ne plus surveiller ce dossier ?
watch-remove-note = { $path } et ses réglages seront retirés de la liste. Aucun fichier n’est supprimé.
watch-cancel-batch = Annuler le traitement en cours
watch-indicator = Dossiers surveillés · { $state } · { $count } traitées
watch-recent = Résultats récents
watch-no-results = Aucune image surveillée n’a été traitée pendant cette session.
compare-formats = Comparer les formats
compare-close = Fermer la comparaison
compare-profile = Profil de conversion
compare-waiting = En attente de la fin du lot des dossiers surveillés…
compare-reading = Lecture de l’original…
compare-original = Original
compare-original-format = Format d’origine
compare-picture = Image originale : { $name }
compare-queued = En attente
compare-running = Conversion en cours…
compare-column-size = Taille obtenue
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, tri croissant
       *[descending] { $label }, tri décroissant
    }
compare-saving =
    { $direction ->
        [larger] { $change } plus volumineux
        [smaller] { $change } plus léger
       *[same] Même taille
    }
compare-exact = Pixels identiques
compare-below-target = Sous l’objectif de { $score }
compare-heic-colour-warning = Les couleurs peuvent varier dans d’autres applications
compare-smallest = Copie la plus légère
compare-preview = Aperçu
compare-preview-format = Afficher l’aperçu en { $format }
compare-preview-unavailable = Impossible de décoder l’image pour l’aperçu.
compare-use-format = Convertir dans ce format
compare-convert-format = Convertir en { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Ouvrir { $app }
tray-watch = Surveiller les dossiers
tray-quit = Quitter { $app }
