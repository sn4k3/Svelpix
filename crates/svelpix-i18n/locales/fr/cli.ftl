cli-result-optimized = optimisé { $before } → { $after } (−{ $percent })
cli-result-would-optimize = prévision { $before } → { $after } (−{ $percent })
cli-result-skipped = ignoré : { $reason }
cli-result-failed = échec : { $reason }
cli-result-cancelled = annulé
cli-summary = Traités : { $processed }, optimisés : { $optimized }, ignorés : { $skipped }, échecs : { $failed }.
cli-saved = Gain : { $saved } sur { $original } ({ $percent }).
cli-would-save = Gain prévu : { $saved } sur { $original } ({ $percent }).
cli-output-required = Indiquez le dossier de sortie avec --output sauf avec --dry-run.
cli-inspect-format = Format
cli-inspect-dimensions = Dimensions
cli-inspect-hdr = Carte de gain HDR
cli-inspect-motion = Photo animée
cli-inspect-optimizable = Optimisable
cli-yes = oui
cli-no = non
cli-inspect-components = Composantes : { $count }
jpeg-coding-baseline = de base
jpeg-coding-extended-sequential = séquentiel étendu
jpeg-coding-progressive = progressif
jpeg-coding-lossless = sans perte
jpeg-coding-hierarchical = hiérarchique
jpeg-coding-arithmetic-sequential = séquentiel arithmétique
jpeg-coding-arithmetic-progressive = progressif arithmétique
jpeg-coding-arithmetic-lossless = arithmétique sans perte
cli-inspect-quality = Qualité initiale estimée
cli-inspect-quality-exact = { $quality } (tables standard)
cli-inspect-quality-approx = environ { $quality } (tables personnalisées)
cli-history-unavailable = Historique indisponible : { $error }
cli-history-empty = Historique vide.
cli-history-stats = Entrées { $entries }, optimisés { $optimized }, ignorés { $skipped }, échecs { $failed }. Gain { $saved } sur { $original }.
cli-history-cleared = Entrées supprimées : { $count }.
history-status-optimized = optimisé
history-status-converted = converti
history-status-resized = redimensionné
history-status-skipped = ignoré
history-status-failed = échec
history-status-cancelled = annulé
cli-help-heading-usage = Utilisation :
cli-help-heading-arguments = Arguments
cli-help-heading-options = Options
cli-help-heading-commands = Commandes
cli-help-value-command = COMMANDE
cli-help-flag-help = Afficher l’aide
cli-help-flag-version = Afficher la version
cli-help-subcommand-help = Afficher ce message ou l’aide des sous-commandes indiquées
cli-help-arg-language = Langue de l’interface : system ou balise BCP 47 (ex. fr).
cli-help-inspect = Examiner format, HDR, mouvement et optimisation possible en lecture seule.
cli-help-inspect-arg-paths = Fichiers à examiner.
cli-help-inspect-arg-json = Afficher le JSON avec version.
cli-help-optimize = Optimiser dans un autre dossier ou remplacer les originaux avec --replace.
cli-help-optimize-arg-paths = Fichiers ou dossiers.
cli-help-optimize-arg-output = Dossier requis sauf avec --dry-run ou --replace. Arborescence conservée.
cli-help-optimize-arg-profile = Profil d’optimisation : lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou le nom d’un profil enregistré dans l’application.
cli-help-optimize-arg-recursive = Inclure les sous-dossiers par défaut.
cli-help-optimize-arg-no_recursive = Exclure les sous-dossiers.
cli-help-optimize-arg-dry_run = Évaluer en mémoire sans écrire.
cli-help-optimize-arg-no_clobber_fail = Signaler une erreur si le fichier existe, sans le renommer.
cli-help-optimize-arg-json = Afficher un document JSON avec version à la fin.
cli-help-optimize-arg-jsonl = JSON Lines : un résultat par fichier puis un résumé.
cli-help-optimize-arg-workers = Threads de traitement (0 = automatique).
cli-help-optimize-arg-quiet = Afficher uniquement le résumé.
cli-help-optimize-arg-no_history = Ne pas lire ni écrire l’historique local cette fois.
cli-help-optimize-arg-max_size = Taille maximale de la copie, par exemple 500KB ou 2MB. Les copies encore trop grandes sont encodées avec une qualité plus basse. Incompatible avec --replace.
cli-help-optimize-arg-name = Suffixe des copies, comme -web, ou leur nom complet s’il contient {"{name}"}. Également {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. L’extension est ajoutée.
cli-help-optimize-arg-unsigned_copies = Créer des copies non signées sans les Content Credentials C2PA (signatures) pris en charge. Incompatible avec --replace.
cli-help-optimize-arg-unsigned_in_place = Avec --replace : retire les Content Credentials C2PA (signatures) pris en charge des originaux remplacés. Seule une sauvegarde conserve le fichier signé.
cli-help-optimize-arg-memory_budget_mib = Mémoire totale en Mio (8192 par défaut). Les grandes photos réduisent le parallélisme. Celles dépassant la limite sont ignorées avec RESOURCE_LIMIT.
cli-help-history = Historique local (statistiques, entrées récentes, effacement).
cli-help-history-stats = Totaux de l’historique local.
cli-help-history-stats-arg-json = Afficher le JSON avec version.
cli-help-history-list = Entrées récentes, de la plus récente à la plus ancienne.
cli-help-history-list-arg-limit = Nombre d’entrées (maximum 10000).
cli-help-history-list-arg-json = Afficher le JSON avec version.
cli-help-history-clear = Effacer tout l’historique.
cli-help-mcp = Serveur local Model Context Protocol.
cli-help-mcp-serve = Servir MCP sur stdio. Accès refusé par défaut.
cli-help-mcp-serve-arg-allow_read_all = Autoriser la lecture de tout chemin d’entrée.
cli-help-mcp-serve-arg-allow_replace = Autoriser le remplacement explicite des originaux autorisés avec sauvegarde.
cli-help-mcp-serve-arg-stdio = Utiliser stdio (obligatoire, sans écoute réseau).
cli-help-mcp-serve-arg-allow_read = Dossier autorisé en lecture (répétable). Aucun par défaut.
cli-help-mcp-serve-arg-allow_write = Dossier pour les copies optimisées (répétable). Aucun par défaut.
cli-help-optimize-arg-replace = Remplacer les originaux (exige --yes). Sauvegarde vérifiée sauf avec --no-backup.
cli-help-optimize-arg-no_backup = Avec --replace, ne pas conserver de sauvegardes.
cli-help-optimize-arg-yes = Confirmer --replace pour cette exécution.
cli-help-journal = Journal des remplacements : liste, récupération, restauration, purge des sauvegardes.
cli-help-journal-list = Remplacements récents, du plus récent au plus ancien.
cli-help-journal-list-arg-limit = Nombre d’entrées.
cli-help-journal-list-arg-json = Afficher le JSON avec version.
cli-help-journal-recover = Récupérer les remplacements interrompus par une panne.
cli-help-journal-restore = Restaurer l’original sauvegardé.
cli-help-journal-restore-arg-id = Numéro d’entrée (voir journal list).
cli-help-journal-prune = Supprimer les sauvegardes des remplacements terminés depuis plus du nombre de jours indiqué.
cli-help-journal-prune-arg-older_than_days = Âge minimal en jours (0 = tous les remplacements terminés).
cli-help-journal-prune-arg-yes = Confirmer la suppression des sauvegardes.
cli-help-journal-prune-arg-json = Afficher le JSON avec version.
cli-replace-needs-yes = --replace modifie les originaux. Confirmez avec --yes (sauvegardes sauf avec --no-backup) ou utilisez --output pour créer des copies.
cli-replace-unavailable = Remplacement indisponible : { $error }
cli-result-replaced = remplacé { $before } → { $after } (−{ $percent })
cli-result-backup = sauvegarde : { $path }
cli-journal-recovered = Remplacements interrompus récupérés : { $count }.
cli-journal-empty = Aucun remplacement enregistré.
cli-journal-nothing-to-recover = Rien à récupérer.
cli-journal-restored = Entrée nº { $id } restaurée : { $path }
cli-journal-restore-failed = Échec de la restauration : { $error }
cli-journal-prune-needs-yes = La purge supprime définitivement les sauvegardes. Confirmez avec --yes.
cli-journal-pruned = Sauvegardes supprimées : { $count } ({ $size }).
cli-journal-prune-kept = Sauvegardes conservées car différentes des originaux : { $count } ({ $ids }).
journal-state-prepared = préparé
journal-state-backed-up = sauvegardé
journal-state-staged = prêt à appliquer
journal-state-committing = validation en cours
journal-state-committed = remplacé
journal-state-rolled-back = annulé
journal-state-needs-attention = ATTENTION REQUISE
journal-state-restored = restauré

## Diagnostic, exportation, validation, benchmark et dossiers surveillés.
cli-help-arg-verbose = Messages de diagnostic sur stderr (sans chemins ni métadonnées d’image).
cli-help-common-arg-workers = Nombre maximal de threads de travail (0 = fixé par --resource-mode).
cli-help-common-arg-disable_format = Ignore les fichiers source de ce format. Cette option peut être répétée.
cli-help-validate-arg-strip_metadata = Vérifier que les métadonnées supprimables ont été retirées et que l’orientation d’affichage et le profil colorimétrique ont été conservés.
cli-help-common-arg-resource_mode = Répartition du travail : quiet (moins de threads), balanced ou maximum (tous les processeurs).
cli-help-common-arg-memory_budget_mib = Mémoire de travail utilisable simultanément par tous les threads, en Mio (8192 par défaut).
cli-help-common-arg-exclude = Ignorer les fichiers correspondant à un motif (répétable). Utilisez *, ** et ? ; un motif contenant / s’applique au chemin sous le dossier ajouté.
cli-help-common-arg-min_savings_percent = Gain minimal, en pourcentage, pour conserver un fichier (1 par défaut).
cli-help-common-arg-min_savings_kib = Gain minimal, en Kio, pour conserver un fichier (0 par défaut).
cli-help-common-arg-csv = Écrire aussi un rapport CSV de tous les fichiers à cet emplacement.
cli-help-common-arg-quiet = N’afficher que le résumé.
cli-help-export = Enregistre les copies redimensionnées ou converties dans un dossier séparé.
cli-help-export-arg-paths = Fichiers et/ou dossiers.
cli-help-export-arg-output = Dossier de sortie (obligatoire). L’arborescence relative est conservée.
cli-help-export-arg-preset = Préréglage d’exportation : web (2560 px), email (1600 px), original-size ou custom.
cli-help-export-arg-format = Convertit en JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO ou ICNS. Utilisez auto pour garder la copie la plus légère, hors TIFF, BMP, ICO et ICNS. Omettez cette option pour conserver le format d’origine. Les fichiers SVG sont dessinés à la taille demandée, qui peut dépasser celle du document. Sans taille définie, une icône Windows est dessinée à 256 pixels sur son grand côté et une icône macOS à 1024.
cli-help-export-arg-lossless = Exige une conversion sans perte. Disponible pour PNG, WebP, JPEG XL, TIFF, BMP, ICO et ICNS. Pour les images fixes, avec auto, seuls PNG, WebP et JPEG XL sont essayés. Les GIF animés sont aussi disponibles si leurs pixels restent identiques.
cli-help-export-arg-max_width = Largeur maximale en pixels (0 = illimitée). N’agrandit jamais.
cli-help-export-arg-max_height = Hauteur maximale en pixels (0 = illimitée). N’agrandit jamais.
cli-help-export-arg-min_score = Score SSIMULACRA2 minimal de l’encodage par rapport à l’image redimensionnée (50–100).
cli-help-export-arg-no_recursive = Ne pas parcourir les sous-dossiers.
cli-help-export-arg-max_size = Taille maximale de la copie, par exemple 500KB ou 2MB. La qualité est réduite jusqu’à respecter la limite ; les dimensions ne changent pas.
cli-help-export-arg-name = Suffixe des copies, comme -web, ou leur nom complet s’il contient {"{name}"}. Également {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. L’extension est ajoutée.
cli-help-export-arg-dry_run = Évaluer en mémoire ; ne rien écrire.
cli-help-export-arg-json = Afficher un seul document JSON versionné à la fin.
cli-help-export-arg-jsonl = Diffuser du JSON Lines : un résultat par fichier, puis une ligne de résumé.
cli-help-validate = Comparer un candidat optimisé à son original selon un profil. Code de sortie 3 en cas d’échec.
cli-help-validate-arg-original = Fichier original.
cli-help-validate-arg-candidate = Candidat à comparer à l’original.
cli-help-validate-arg-profile = Profil dont les seuils s’appliquent : lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou le nom d’un profil enregistré dans l’application.
cli-help-validate-arg-unsigned_copies = Accepter un candidat sans le Content Credential C2PA (signature) de l’original.
cli-help-validate-arg-json = Afficher du JSON versionné.
cli-help-benchmark = Mesurer gains, scores et vitesse sur un ensemble de photos sans écrire d’images.
cli-help-benchmark-arg-paths = Dossiers ou fichiers à mesurer (jamais modifiés).
cli-help-benchmark-arg-output = Dossier pour benchmark.json et benchmark.csv.
cli-help-benchmark-arg-profile = Profil à mesurer : lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou le nom d’un profil enregistré dans l’application.
cli-help-watch = Optimiser les photos dès leur arrivée dans les dossiers surveillés, vers un dossier de sortie distinct.
cli-help-watch-arg-paths = Dossiers à surveiller.
cli-help-watch-arg-output = Dossier de sortie des copies optimisées (les originaux ne sont jamais remplacés).
cli-help-watch-arg-profile = Profil d’optimisation : lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou le nom d’un profil enregistré dans l’application.
cli-help-watch-arg-no_recursive = Ne pas surveiller les sous-dossiers.
cli-help-watch-arg-settle_ms = Millisecondes pendant lesquelles un fichier doit rester inchangé avant d’être optimisé.
cli-help-watch-arg-initial_scan = Optimiser aussi les photos déjà présentes au début de la surveillance.
cli-help-watch-arg-stop_after_secs = S’arrêter après ce nombre de secondes (0 = jusqu’à interruption).
cli-help-watch-arg-jsonl = Afficher du JSON Lines (un résultat par fichier).
cli-result-exported = exporté { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = serait exporté { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } fichier traité
       *[other] { $processed } fichiers traités
    } : { $exported } exportés, { $skipped } ignorés, { $failed } en échec. { $output } exportés à partir de { $original }.
cli-export-format-unsupported = L’exportation en { $format } n’est pas disponible dans cette version.
cli-exclude-invalid = Les motifs d’exclusion ne doivent pas être vides ni dépasser 256 caractères.
cli-csv-failed = Impossible d’écrire le rapport CSV : { $error }
cli-validate-read-failed = Impossible de lire les fichiers : { $error }
cli-validate-passed = Validation réussie.
cli-validate-failed = Échec de la validation : { $reason }
cli-validate-secondary = Métrique secondaire (informative) { $metric } : { $value }
cli-check-passed = { "[" }réussi]
cli-check-failed = { "[" }ÉCHEC]
cli-check-not-applicable = { "[" }s.o.]
cli-check-not-evaluated = { "[" }non évalué]
cli-benchmark-done =
    { $count ->
        [one] { $count } fichier mesuré
       *[other] { $count } fichiers mesurés
    } : gagnerait { $saved } sur { $original }, { $rate } fichiers par minute. Rapport : { $path }
cli-watch-started =
    { $count ->
        [one] Surveillance de { $count } dossier. Les copies optimisées vont dans { $output }. Appuyez sur Ctrl+C pour arrêter.
       *[other] Surveillance de { $count } dossiers. Les copies optimisées vont dans { $output }. Appuyez sur Ctrl+C pour arrêter.
    }

cli-help-export-arg-resize = Règles de redimensionnement intégrées : web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 ou print-3-2. Remplace la taille du préréglage ; --max-width et --max-height s’appliquent toujours.
cli-help-export-arg-long_edge = Longueur maximale du grand côté en pixels. N’agrandit jamais.
cli-help-export-arg-max_megapixels = Nombre maximal de pixels en mégapixels, par exemple 12. N’agrandit jamais.
cli-help-export-arg-aspect = Recadre le centre à un format comme 1:1, 4:5 ou 16:9.
cli-help-export-arg-fixed_orientation = Applique --aspect et le cadre de taille tels quels, sans les faire pivoter avec la photo.
cli-help-common-arg-strip_metadata = Supprime les métadonnées des fichiers produits (EXIF, XMP, IPTC, commentaires) ; le profil ICC, l’orientation et la structure de gain map HDR ou de Motion Photo sont conservés.
cli-help-common-arg-strip_location = Supprimer uniquement le lieu de prise de vue (GPS et champs de lieu). Les fichiers dont le lieu ne peut pas être supprimé sont ignorés.
cli-help-common-arg-keep_debug_data = Conserve les données de débogage de l’appareil (comme les enregistrements de débogage Qualcomm), supprimées par défaut ; ignoré avec --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Optimise à nouveau les copies de { $app } si elles peuvent être davantage compressées, converties en SDR, débarrassées de métadonnées ou redimensionnées. Désactivé par défaut.
cli-help-common-arg-include_externally_optimized = Traite aussi les photos déjà compressées par un autre optimiseur (JPEGmini, jpeg-recompress) ; elles sont ignorées par défaut. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = N’ajoute pas le commentaire d’optimisation ({ $app }, version et profil) aux copies JPEG, PNG et GIF.
cli-help-common-arg-discard_hdr = Supprime les cartes de gain compatibles des copies Ultra HDR JPEG et Apple HEIC. Les photos animées HDR sont ignorées.

## update

cli-help-update = Rechercher une version plus récente et l’installer.
cli-help-update-arg-check = Vérifier seulement ; ne rien télécharger ni installer.
cli-help-update-arg-yes = Télécharger et installer sans demander.
cli-help-update-arg-prerelease = Inclure les préversions.
cli-update-up-to-date = { $app } { $version } est la version la plus récente.
cli-update-available = { $app } { $version } est disponible (installée : { $current }). Page de la version : { $url }
cli-update-needs-yes = Ajoutez --yes pour la télécharger, la vérifier et l’installer.
cli-update-downloading = Téléchargement de { $name } ({ $size })…
cli-update-after-exit = Le programme d’installation démarre à la fin de cette commande.
cli-update-installed = { $app } { $version } installé.
cli-update-failed = Échec de la mise à jour : { $error }

cli-help-common-arg-png_level = PNG · Niveau d’optimisation (0–6, Par défaut 2)
cli-help-common-arg-avif_speed = AVIF · Vitesse d’encodage (0–10, Par défaut 8)
cli-help-common-arg-jxl_effort = JPEG XL · Effort d’encodage (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Remplacer la transparence par cette couleur, écrite #RRGGBB. Nécessite --format.
cli-help-export-arg-drop_unknown_metadata = Supprimer les données non reconnues, comme les segments privés de l’appareil, au lieu d’ignorer le fichier. Les données après l’image restent ignorées. Nécessite --format.
cli-profile-unknown = Profil inconnu « { $name } ». Profils disponibles : { $ids }.
