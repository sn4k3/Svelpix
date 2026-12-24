queue-title = File d’attente ({ $count })
queue-discovering = Recherche de photos…
queue-pending = En attente · { $count }
queue-empty = Aucune photo.
queue-col-file = Fichier
queue-col-format = Format
queue-col-type = Type
queue-col-size = Avant / Après
queue-col-status = État
queue-progress = { $done } sur { $total }
status-discovered = En attente
status-optimizing = Optimisation…
status-optimized = Gain { $percent } ({ $saved })
status-would-optimize = Gain prévu { $percent } ({ $saved })
status-larger = { $percent } plus lourde
convert-status-larger = Convertie · { $percent } plus lourde
status-skipped = Ignoré
status-failed = Échec
status-cancelled = Annulé
badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Animée

queue-search = Rechercher des fichiers
queue-no-match = Aucun fichier ne correspond à la recherche ou au filtre.
queue-filter-all = Tous
queue-filter-active = En cours
queue-filter-optimized = Optimisés
queue-filter-skipped = Ignorés
queue-filter-failed = En échec
history-filter-converted = Convertis
history-filter-resized = Redimensionnés
queue-sort-added = Ajout
queue-sort-name = Nom
queue-sort-format = Format
queue-sort-size = Taille
queue-sort-savings = Gain
queue-selected =
    { $count ->
        [one] { $count } fichier sélectionné
       *[other] { $count } fichiers sélectionnés
    }
action-retry = Réessayer
action-remove = Retirer de la liste
remove-confirm-title = Retirer de la liste ?
remove-confirm-queue =
    { $count ->
        [one] Voulez-vous vraiment retirer l’image sélectionnée de la file ?
       *[other] Voulez-vous vraiment retirer les { $count } images sélectionnées de la file ?
    }
remove-confirm-convert =
    { $count ->
        [one] Voulez-vous vraiment retirer l’image sélectionnée de la liste de conversion ?
       *[other] Voulez-vous vraiment retirer les { $count } images sélectionnées de la liste de conversion ?
    }
remove-confirm-note = Les fichiers sur le disque ne sont pas modifiés.
action-show-in-folder = Afficher dans le dossier
action-copy-path = Copier le chemin
action-clear-selection = Effacer la sélection
notice-queue-restored =
    { $count ->
        [one] { $count } élément de la dernière session a été restauré. Lancez quand vous voulez.
       *[other] { $count } éléments de la dernière session ont été restaurés. Lancez quand vous voulez.
    }
action-open-default = Ouvrir avec l’application par défaut
badge-resized = { $width } × { $height }
badge-not-resized = Non redimensionnée
queue-not-resized = Non redimensionnée : { $reason }
badge-quality = Q{ $quality }
badge-lossless = Sans perte
queue-compression = Qualité { $quality } · score SSIMULACRA2 { $score }
queue-compression-lossless = Sans perte : mêmes pixels, fichier plus petit
