# Main window and shared labels. The product name is always the $app
# placeholder (from branding.toml); never write it literally.

app-tagline = Less size. Same brilliance.
image-filter = Images
replace-originals = Replace originals
copy-destination-folder = A folder of your choice
copy-name-example = Example: { $name }
copy-name = Name or suffix
copy-name-hint = Text without {"{name}"} is added after the original name: _web → IMG_1234_web.jpg. With {"{name}"} it is the whole name: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Both can use {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} is the width and height, such as 1920x1080. {"{profile}"} is the profile, such as web-sharing. {"{camera}"} to {"{focal}"} describe the shot and give unknown when the photo does not say. The date is when the photo was taken, or else the date in its name, or when the file was last changed. {"{phone_name}"} is a whole name too: IMG_20260714_183005. A date, folder, camera, lens or size that the original name already has is not repeated. The extension is added, and a name that is taken gets a number. Leave it empty for the usual name.
copy-name-invalid = Use only the listed placeholders, without \ / : * ? " < > |, and no space or dot at the end
copy-name-presets = Ready-made names
copy-name-preset-default = Default
copy-name-preset-profile = Profile
copy-name-preset-profile-quality = Profile and quality
copy-name-preset-profile-score = Profile and score
copy-name-preset-size = Dimensions
copy-name-preset-date = Date and name
copy-name-preset-date-time = Date, time and name
copy-name-preset-phone = Phone style
copy-name-preset-folder = Folder and name
copy-name-preset-camera = Camera and name
copy-limit = Largest file size
copy-limit-hint = A copy that is still larger is encoded again at a lower quality until it fits. Its dimensions stay the same. A photo that would look clearly damaged at that size, or that has no quality to lower, is skipped.
copy-limit-none = No limit
copy-limit-custom = Custom…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Size in MB
copy-limit-invalid = Enter a size from { $low } to { $high } MB. The last valid size is still used.
copy-limit-needs-copies = The size limit applies to copies, not to replaced originals.
replace-hint = Auto-optimize starts the queue immediately. A backup is saved before each replacement.
backup-folder = Back up to a folder
backup-trash = Send a copy to the trash
backup-none = No backup
backup-default = Choose folder…
backup-trash-hint = The copy is recoverable until the trash is emptied.
backup-none-hint = Replacement is irreversible. Auto-optimize starts the queue immediately.
backup-trash-error = Could not confirm the move to trash. Check the backup at { $path }.
action-replace = Optimize and replace
replace-store-required = Replacement requires a local settings folder for backups.
app-provisional-name = Provisional working name

drop-title = Drop photos or folders here
drop-hint = Optimize images while keeping your originals intact.
drop-quick-toggles = Quick settings: SDR, metadata and more
notice-dismiss = Dismiss
drop-active = Release to add

action-add-files = Add files…
action-add-folder = Add folder…
action-optimize = Optimize
action-preview-savings = Preview savings
action-preview-savings-tooltip = Tries the waiting files without writing anything. It takes about as long as the real run. Turn off automatic optimization to check files before they start.
estimate-running = Checking { $done } of { $total }…
estimate-saved = You would save { $saved } ({ $percent })
estimate-none = There is nothing to save here.
estimate-larger = The copies would take { $size } more than the originals.
estimate-files = Files with a result: { $count } of { $total }
action-cancel = Cancel
action-pause = Pause
action-resume = Resume
action-stop = Stop
stop-title = Stop the work?
stop-detail-batch = Finished files are kept. The files being processed now are not written, and the waiting files are not processed.
stop-detail-preview = The savings preview stops. No files are written.
stop-detail-watched = Only the current batch stops. Finished files are kept and the files being processed now are not written. The folders stay watched, and files still waiting are processed next.
stop-detail-update = The download stops and nothing is installed.
notice-batch-crashed = The work stopped unexpectedly. What was not finished is waiting again.
notice-watch-crashed = The work stopped unexpectedly. Watching is paused; resume it to try again.
action-open-output = Open folder
action-change-output = Change…
action-clear = Clear list
action-choose-output = Choose output folder…
action-settings = Settings
action-close = Close
action-done = Done

label-profile = Optimization profile
profile-show-list = Show profiles in a list
option-changed = Changed from the default
label-output = Output
label-output-not-set = Not set
label-auto-optimize = Auto-optimize
label-recursive = Include subfolders
label-preservation = Strict HDR and metadata protection

profile-lossless = Lossless
profile-lossless-desc = Keeps every pixel unchanged. Expect smaller savings.
profile-maximum-quality = Maximum Quality
profile-maximum-quality-desc = Prioritizes fine detail, even if the file stays larger.
profile-balanced = Balanced
profile-balanced-desc = Recommended for most photos. Reduces file size while keeping detail.
profile-high-compression = High Compression
profile-high-compression-desc = Noticeably smaller files that still look close to the original.
profile-maximum-compression = Maximum Compression
profile-maximum-compression-desc = Prioritizes smaller files. Some fine detail may be lost.
profile-web-sharing = Web & Sharing
profile-web-sharing-desc = Much smaller files for sharing. Fine detail may be lost, so keep the originals.
profile-tip-custom-desc = Uses your chosen settings, with one encode or an adaptive search.

summary-original = Original size
summary-output = Output size
summary-saved = Space saved
summary-none = —
session-title = Session summary
session-optimized = { $count ->
        [one] { $count } file optimized
       *[other] { $count } files optimized
    }
profile-new = New…
profile-edit = Edit…
profile-default-name = Custom { $count }
profile-editor = Custom profile
profile-name = Profile name
profile-name-help = Choose a unique name of 1 to 48 characters to identify this profile in the list.
profile-quality-help = From 1 to 100. Higher values retain more detail but usually produce larger files. Even 100 can lose detail.
profile-score-help = Compares the optimized image with the original. Photos scoring below this threshold are skipped. Raise it to accept only closer matches.
profile-sampling-help = Original keeps the source sampling. 4:4:4 keeps full color resolution. 4:2:2 halves it horizontally and 4:2:0 halves it in both directions.
profile-tables-help = These tables control which details JPEG discards. Start with Robidoux. Annex K is the classic choice and MS-SSIM favors visual similarity.
profile-coding-help = Progressive JPEG shows a rough preview that sharpens as the image loads. Turn it off for sequential loading from top to bottom.
profile-help = This profile encodes once with your settings, or searches adaptively when enabled. Photos are skipped if quality or savings fall short. Supported HDR gain maps are preserved.
profile-invalid-name = Choose a name between 1 and 48 characters.
profile-duplicate = A profile with this name already exists. Choose another name.
profile-quality = Quality
profile-score = Minimum SSIMULACRA2
profile-sampling = Chroma subsampling
profile-source = Source
profile-tables = Quantization tables
profile-annex = Annex K
profile-coding = Encoding
profile-progressive = Progressive JPEG
profile-confirm-delete = Confirm deletion
profile-delete = Delete profile
profile-save = Save and use
profile-summary = One attempt · Quality { $quality } · Minimum SSIMULACRA2 { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = Sequential JPEG
profile-tip-adaptive = Adaptive JPEG quality · { $low }–{ $high }
    Up to { $count } re-encodes + 2 lossless trials
    Source subsampling · Robidoux tables
    Sequential and progressive JPEG
profile-tip-lossless = Identical pixels · No requantization
    Original subsampling and tables
    2 trials · Sequential and progressive JPEG
profile-tip-custom = Fixed quality · { $quality }
    Subsampling · { $sampling }
    Tables · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Regions ≥ { $region }
profile-tip-savings = Minimum savings · { $percent }% and { $kib } KiB
profile-tip-savings-percent = Minimum savings · { $percent }%

summary-files =
    { $count ->
        [one] { $count } file
       *[other] { $count } files
    }

onboarding-title = Welcome to { $app }
onboarding-body = Choose where to save optimized copies. { $app } keeps your folder structure.
onboarding-choose = Choose output folder
onboarding-later = Later

notice-output-required = Choose an output folder before optimizing.
session-counts = Optimized { $optimized } · Skipped { $skipped } · Cancelled { $cancelled } · Failed { $failed }
notice-settings-recovered = Your settings file could not be read, so defaults are in use. A damaged file is kept as settings.invalid.toml in the same folder when possible.
notice-dialog-failed = The system file dialog could not be opened.
close-busy-title = Stop work and close?
close-busy-detail = { $app } is still processing images. If you close now, the work stops: finished files are kept, unfinished ones are not written, and originals are never changed.
close-busy-close = Close anyway
close-busy-keep = Keep working
notice-closing = Stopping the work in progress before closing…

about-title = About { $app }
about-version = Version { $version }
about-provisional = “{ $app }” is a provisional working name.
about-copyright = Copyright { $years } © { $publisher }
about-author = Author: { $author }
about-license = Licensed under the Apache License 2.0.
about-description = { $app } optimizes and converts images locally and saves copies by default.
about-section-system = System
about-section-components = Components
about-version-label = Version
about-build-release = Release build
about-build-debug = Debug build
about-os = Operating system
about-target = Build target
about-cpu = Processor
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } threads
    }
about-memory = Memory
about-graphics = Graphics
about-graphics-software = software renderer
about-unknown = Unknown
about-displays = Displays
about-display-primary = primary
about-display-current = this window
about-data-folder = Data folder
about-data-folder-none = Not available
about-ui = Interface
about-decoder = JPEG decoder
about-encoder = JPEG encoder
about-transcoder = JPEG lossless transcoder
about-metric = Quality metric
about-schema = Result schema
about-copy = Copy information
about-copied = Information copied to the clipboard.
about-open-data = Open data folder
notice-history-unavailable = The batch finished, but the local history could not be updated: { $error }
preview-before = Original · { $size }
preview-after = Optimized copy · { $size }
preview-after-convert = Converted copy · { $size }
preview-loading = Loading preview…
preview-failed = The preview could not be shown: { $error }
preview-icon-no-picture = This icon has only JPEG 2000 or old-format pictures, which cannot be shown.
preview-note = SDR preview, colors shown as sRGB
preview-gestures = Zoom and pan are linked · Scroll to zoom, drag to move
preview-slider-gestures = Scroll to zoom, drag to move · Drag the divider to compare
preview-slider = Compare with a slider
preview-divider = Comparison divider
quick-toggles-title = Quick settings
quick-toggles-hint = Ctrl twice or Esc to close
preview-zoom-in = Zoom in
preview-zoom-out = Zoom out
preview-fit = Fit
preview-fit-hint = Fit the whole photo in the panel
preview-native = 1:1
preview-size-mismatch = The original and the copy have different dimensions.
preview-native-hint = Actual size · One image pixel per screen pixel
preview-zoom = { $percent }%
preview-close = Close preview
preview-open-row = Open the before and after preview of { $name }
settings-section-history = History
settings-history-enabled = Keep a local history (recognizes copies { $app } already made)
settings-history-privacy = Privacy mode: do not store file paths
settings-history-retention = Keep entries for
settings-history-days = { $days ->
        [one] { $days } day
       *[other] { $days } days
    }
settings-history-forever = Forever
settings-history-loading = Loading history…
settings-history-unavailable = History is unavailable: { $error }
settings-history-empty = The history is empty.
settings-history-recent = Recent entries (newest first, local time)
settings-history-search = Search file names or paths
settings-history-matches = Showing { $count } of { $total } matches
action-history-load-more = Load more
settings-history-stats = { $entries ->
        [one] { $entries } entry
       *[other] { $entries } entries
    }, { $optimized } optimized, { $saved } saved in total.
action-clear-history = Clear history
action-clear-history-confirm = Click again to delete all history
notice-history-cleared = { $count ->
        [one] { $count } history entry deleted.
       *[other] { $count } history entries deleted.
    }
action-restore-original = Restore original
action-restore-original-for = Restore original of { $name }
history-restore-title = Restore the original?
history-restore-detail = The optimized version of { $name } will be replaced by the original from the backup.
history-restore-done = Restored the original of { $name }.
history-restore-failed = { $name } was not restored. { $reason }
history-restore-already = This original has already been restored.
history-restore-replaced-again = The file was replaced again later. Restore that newer replacement first.
history-restore-no-backup = There is no backup of this original.
history-restore-backup-missing = The backup file is missing.
history-restore-file-missing = The file is no longer where it was replaced.
history-restore-changed = The file changed after it was replaced, so it is left as it is. Its original is still in the backup.
history-restore-busy = Wait until the current processing finishes.

## Help menu

help-menu = Help
help-about = About { $app }
help-user-guide = User guide
help-whats-new = What's new
help-check-updates = Check for updates
help-report-issue = Report an issue
help-ask-question = Ask a question
help-suggest = Suggest an improvement or new feature
help-report-compatibility = Report an HDR or Motion Photo file
help-report-security = Report a security vulnerability
help-copy-system-info = Copy system information
help-open-settings-folder = Open settings folder
help-website = Website (GitHub)
help-donate = Donate
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compression
profile-mode-help = Adaptive compression searches for the lowest quality, up to your maximum, that still meets the minimum SSIMULACRA2 score. When off, the photo is encoded once at the chosen quality.
profile-adaptive = Adaptive compression
profile-group-all = All formats
profile-group-formats = Quality per format
profile-group-formats-help = Each encoder has its own quality scale, so one number gives different results. Turn on a format to give it its own quality. The others use the quality above.
profile-format-shared = Uses the quality above
profile-quality-range = Quality range
profile-quality-range-help = The search starts at the top and goes lower while the photo still meets the minimum score, never below the bottom. A higher bottom guarantees more detail.
profile-summary-adaptive = Adaptive · Quality { $min }–{ $quality } · Minimum SSIMULACRA2 { $score }
profile-tip-custom-adaptive = Adaptive quality · { $min }–{ $quality }
    Subsampling · { $sampling }
    Tables · { $tables } · { $coding }
label-resize = Resize
resize-none = No resizing
resize-none-desc = Copies keep their original dimensions.
resize-needs-copies = Resizing applies to copies only. Turn off replacing originals to use it.
resize-default-name = Resize { $count }
resize-unlimited = Unlimited
resize-editor = Resize profile
resize-help = These rules apply to copies only. Photos are never enlarged, and photos already within the limits are optimized as usual.
resize-long-edge = Long edge
resize-long-edge-help = Limits the longest side, whatever the orientation. Leave it empty for no limit.
resize-box = Bounding box
resize-box-help = Maximum width and height. Either can stay empty. The box turns with the photo unless the orientation is fixed.
resize-box-width = Maximum width
resize-box-height = Maximum height
resize-megapixels = Megapixels
resize-megapixels-help = Limits the total pixel count, such as 12 for 12 MP. Leave it empty for no limit.
resize-aspect = Aspect ratio
resize-aspect-help = Crops the centre of the photo to this ratio before resizing. Original keeps the whole photo.
resize-aspect-original = Original
resize-aspect-custom = Custom
resize-orientation = Orientation
resize-orientation-help = By default, the ratio and the box follow the photo: 4:5 becomes 5:4 for a landscape photo. Fix the orientation to apply them exactly as entered.
resize-fixed-orientation = Fixed orientation
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Enter whole pixels up to 65,535 and megapixels up to 1,000, or leave the field empty.
resize-invalid-aspect = Enter the custom ratio as width:height, such as 3:4.
resize-empty = Set at least one rule.
resize-rule-long-edge = Long edge ≤ { $px } px
resize-rule-width = Width ≤ { $px } px
resize-rule-height = Height ≤ { $px } px
resize-rule-box = Within { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Crop { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = Email (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapixels
resize-preset-square = Square 1:1 (1080 px)
resize-preset-portrait-4-5 = Portrait 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Wallpaper 16:9 (4K)
resize-preset-print-3-2 = Print 3:2

## Updates

update-check-now = Check for updates
update-checking = Checking for updates…
update-up-to-date = { $app } is up to date ({ $version }).
update-current = You have version { $version }.
update-available-title = { $app } { $version } is available
update-badge = Update available
update-badge-progress = Updating…
update-whats-new = What's new
update-install = Install and restart
update-skip = Skip this version
update-later = Later
update-close = Close
update-cancel = Cancel
update-retry = Try again
update-release-page = Release page
update-downloading = Downloading { $done } of { $total }
update-installing = Installing. { $app } restarts by itself when it is done.
update-cancelled = The download was cancelled.
update-manual = This copy cannot update itself. Download version { $version } from the release page.
update-admin-prompt = Your system asks for an administrator password to install the package.
update-wait-batch = Finish or stop the current optimization before updating.
update-error-network = Could not reach GitHub. Check the connection and try again later.
update-error-unsupported = This copy cannot update itself. Download the new version from the release page.
update-error-checksum = The download could not be verified, so it was not installed.
update-error-not-writable = Cannot write to { $path }. Move { $app } to a folder you can write to, or update from the release page.
update-error-elevation = Administrator rights are needed and no password prompt is available. Install the package from the release page.
update-error-install = The installation failed ({ $detail }). The current version is unchanged.
profile-formats =
    Quality and adaptive search apply to AVIF, HEIC, JPEG, lossy JPEG XL and lossy WebP.
    GIF, lossless JPEG XL, ICNS, ICO, PNG, TIFF and lossless WebP remain lossless.
    SVG stays exact with Lossless; other profiles may round its numbers.

nav-convert = Convert
convert-files = Files to convert ({ $count })
convert-drop-hint = Convert images to another format and keep the originals.
convert-status-running = Converting…
convert-status-done = Converted
convert-output-required = Choose an output folder before converting.
convert-copy-queue-files = Copy files from “{ nav-queue }”
convert-use-queue-quality = Use the “{ nav-queue }” profile
convert-retry-skipped = Retry skipped
convert-retry-skipped-tooltip = Return skipped files to the Convert list ({ $count })
convert-discard-hdr = Convert HDR to SDR
convert-drop-unknown-metadata = Drop unrecognised metadata
convert-drop-unknown-metadata-hint = Removes private camera data and other unrecognised metadata instead of skipping the photo. Data after the image still skips.
convert-only-smaller = Only keep smaller files
convert-only-smaller-hint = Skips a copy that is not smaller than the original or misses the minimum score. When off, every photo is converted, at the highest quality if the score is out of reach.
convert-replace-transparency = Replace transparency with a colour
convert-background-colour = Background colour
convert-same-folder = Same folder
convert-another-folder = Another folder
convert-heic-unavailable = HEIC requires HEIF Image Extensions and HEVC Video Extensions on Windows, ImageIO on macOS, or libheif with libde265 and x265 on Linux.
settings-format-heic = HEIC
settings-format-auto = Auto (smallest)
convert-auto-hint = Tries compatible formats that can preserve the image, including its transparency, and saves the smallest copy. Auto takes longer than choosing a single format.
convert-gif-hint = GIF keeps up to 256 colours per frame and supports fully transparent or opaque pixels. A background is needed for partial transparency. GIF keeps XMP. Turn on “{ settings-strip-metadata }” for files with EXIF.
convert-target-format = Target format
convert-target-format-hint =
    The file type of the copies. What each one is good for:
    Auto: the smallest copy among the formats that suit the image.
    AVIF: small photos for the web.
    BMP: old Windows programs; uncompressed and large.
    GIF: simple graphics and animations, up to 256 colours.
    HEIC: photos for Apple devices.
    ICNS: icons for macOS apps and folders.
    ICO: icons for programs, websites and shortcuts.
    JPEG: photos that open anywhere.
    JPEG XL: the best quality for the size; few apps open it yet.
    PNG: screenshots, logos and transparency, without loss.
    TIFF: printing, editing and archiving, without loss.
    WebP: Web pages, transparency and GIF or APNG animations.
convert-profile = Profile
convert-profile-hint = The same profiles as “{ nav-queue }”, including your custom ones. Each copy gets the smallest file that still reaches the profile’s minimum SSIMULACRA2 score: around 90 and above is hard to tell apart, 70 looks good at normal size. A custom profile also sets the quality, or the range it searches, and its JPEG settings apply to JPEG copies. Lossless keeps every pixel, for formats that can be lossless.
convert-quality-range = Adaptive quality · { $low }–{ $high }
convert-png-lossless = PNG is always lossless. GIF or animated WebP converts to pixel-exact APNG at the original size.
convert-tiff-lossless = TIFF is always lossless.
convert-bmp-lossless = BMP uses uncompressed 8-bit RGB and can keep transparency.
convert-ico-hint = Icons get each of the sizes 256, 128, 64, 48, 32, 24 and 16 that the image is large enough for. An image that is not square is centred on a transparent square. Turn on “{ settings-strip-metadata }” for files with EXIF or XMP.
convert-icns-hint = Icons get each of the sizes 16, 32, 64, 128, 256, 512 and 1024 that the image is large enough for, with the entries for Retina screens. An image that is not square is centred on a transparent square. Turn on “{ settings-strip-metadata }” for files with EXIF or XMP.
convert-svg-hint = SVG files are drawn at the size the resize settings give, and may be enlarged. Text uses the fonts installed on this computer; a file that needs a missing font is skipped. With no size set, a Windows icon is drawn at 256 pixels on its long side and a macOS icon at 1024.
convert-alpha-hint = Images with transparency will be skipped.
convert-discard-hdr-hint = Uses the SDR base of supported Ultra HDR JPEG and Apple HEIF gain-map photos and drops the gain map. When off, these photos are skipped.
convert-replace-transparency-hint = Fills transparent areas with the colour you pick, so the copy is fully opaque. When off, transparency is kept where the target format supports it; otherwise the image is skipped.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Leaves EXIF and XMP (camera, date and location details) out of the copies. The colour profile is kept, and the orientation is already applied to the pixels.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Removes where photos were taken from the copies and keeps the other metadata. A photo whose location cannot be removed safely is skipped. Text such as captions and keywords is not checked.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Adds a short comment to JPEG, PNG and GIF copies saying they were converted by { $app }, with its version, target format and size. It helps identify converted copies, including in other tools. The comment adds about 60 bytes. WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO and ICNS copies do not get it.

statistics-conversions = Conversions
statistics-conversions-none = No format conversions yet.
statistics-converted-files = Converted files
statistics-conversions-size = Input → output size
statistics-conversions-change = Size change
settings-section-watched = Watched folders
watch-description = New images are optimized while { $app } is open, including when minimized or hidden in the tray. Each folder saves copies in an output folder or replaces the originals.
watch-enable-path = Watch { $path }
watch-off = Watching is off
watch-active = Watching for images
watch-paused = Watching paused
watch-waiting = Waiting for the current batch
watch-starting = Starting folder monitoring…
watch-folder-unavailable = Folder unavailable
watch-folders-required = Add a folder to start watching.
watch-output-required = Choose an output folder before watching.
watch-output-unavailable = The output folder is unavailable.
watch-output-contains-source = The output folder cannot be a watched folder or contain one.
watch-output-changed = The output folder has moved. Select it again in Settings.
watch-start-failed = Folder monitoring could not start. Check that the folders are accessible.
watch-source-folders = Folders to watch
watch-output-folder = Output folder for watched images
watch-recursive = Include subfolders
watch-initial = Also process images already in the folder
watch-remove-path = Remove watched folder { $path }
watch-open-path = Open watched folder { $path }
watch-open-output = Open output folder { $path }
watch-edit-path = Edit watched folder { $path }
watch-editor = Watched folder
watch-editor-new = Add a watched folder
watch-editor-help = These settings apply to this folder only and start from the Optimize settings.
watch-formats-all = Select all
watch-formats-none = Clear all
watch-format-disabled = Turned off in Settings.
watch-formats-empty = This folder will do nothing until a format is selected and enabled in Settings.
watch-source-no-backup = SVG, ICO and ICNS files are often source files. Rewriting them here leaves no backup.
watch-replace-hint = Each new image is replaced when its optimized version is smaller. A backup is saved first.
watch-replace-no-backup = Each new image is replaced without asking when its optimized version is smaller. This cannot be undone.
watch-replace-unavailable = The replacement journal is unavailable. The originals were not changed.
watch-save = Save
watch-remove-title = Stop watching this folder?
watch-remove-note = { $path } and its settings are removed from the list. No files are deleted.
watch-cancel-batch = Cancel current batch
watch-indicator = Watched folders · { $state } · { $count } processed
watch-recent = Recent results
watch-no-results = No watched images have been processed in this session.
compare-formats = Compare formats
compare-close = Close comparison
compare-profile = Convert profile
compare-waiting = Waiting for the watched-folder batch to finish…
compare-reading = Reading the original…
compare-original = Original
compare-original-format = Original format
compare-picture = Original image: { $name }
compare-queued = Queued
compare-running = Converting…
compare-column-size = Target size
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, sorted ascending
       *[descending] { $label }, sorted descending
    }
compare-saving =
    { $direction ->
        [larger] { $change } larger
        [smaller] { $change } smaller
       *[same] Same size
    }
compare-exact = Exact pixels
compare-below-target = Below the target of { $score }
compare-heic-colour-warning = Colours may differ in other apps
compare-smallest = Smallest copy
compare-preview = Preview
compare-preview-format = Preview { $format }
compare-preview-unavailable = The image could not be decoded for preview.
compare-use-format = Convert to this format
compare-convert-format = Convert to { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Open { $app }
tray-watch = Watch folders
tray-quit = Quit { $app }
