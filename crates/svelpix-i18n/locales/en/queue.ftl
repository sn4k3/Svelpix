queue-title = Optimization queue ({ $count })
queue-discovering = Looking for photos…
queue-pending = Waiting to start · { $count }
queue-empty = No photos yet.
queue-col-file = File
queue-col-format = Format
queue-col-type = Type
queue-col-size = Before / After
queue-col-status = Status
queue-progress = { $done } of { $total } done

status-discovered = Waiting
status-optimizing = Optimizing…
status-optimized = Saved { $percent } ({ $saved })
status-would-optimize = Would save { $percent } ({ $saved })
status-larger = { $percent } larger
convert-status-larger = Converted · { $percent } larger
status-skipped = Skipped
status-failed = Failed
status-cancelled = Cancelled

badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Motion

queue-search = Search files
queue-no-match = No files match the search or filter.
queue-filter-all = All
queue-filter-active = In progress
queue-filter-optimized = Optimized
queue-filter-skipped = Skipped
queue-filter-failed = Failed
history-filter-converted = Converted
history-filter-resized = Resized
queue-sort-added = Added
queue-sort-name = Name
queue-sort-format = Format
queue-sort-size = Size
queue-sort-savings = Savings
queue-selected =
    { $count ->
        [one] { $count } file selected
       *[other] { $count } files selected
    }
action-retry = Retry
action-remove = Remove from list
remove-confirm-title = Remove from the list?
remove-confirm-queue =
    { $count ->
        [one] Are you sure you want to remove the selected image from the queue?
       *[other] Are you sure you want to remove the selected { $count } images from the queue?
    }
remove-confirm-convert =
    { $count ->
        [one] Are you sure you want to remove the selected image from the conversion list?
       *[other] Are you sure you want to remove the selected { $count } images from the conversion list?
    }
remove-confirm-note = Files on disk are not changed.
action-show-in-folder = Show in folder
action-copy-path = Copy path
action-clear-selection = Clear selection
notice-queue-restored =
    { $count ->
        [one] Restored { $count } item from the last session. Start when ready.
       *[other] Restored { $count } items from the last session. Start when ready.
    }
action-open-default = Open with default app
badge-resized = { $width } × { $height }
badge-not-resized = Not resized
queue-not-resized = Not resized: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Lossless
queue-compression = quality { $quality } · SSIMULACRA2 score { $score }
queue-compression-lossless = Lossless: same pixels, smaller file
