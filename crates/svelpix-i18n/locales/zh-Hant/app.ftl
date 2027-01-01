# 主視窗與共用標籤。產品名稱一律使用 $app 預留位置
# （來自 branding.toml），絕不直接寫出。

app-tagline = 體積更小，光彩依舊。
image-filter = 影像
replace-originals = 取代原始檔案
copy-destination-folder = 自選資料夾
copy-name-example = 範例：{ $name }
copy-name = 名稱或字尾
copy-name-hint = 不含 {"{name}"} 的文字會加在原名稱之後：_web → IMG_1234_web.jpg。包含 {"{name}"} 時則為完整名稱：{"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg。兩者都可以使用 {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}。{"{size}"} 為寬度和高度，例如 1920x1080。{"{profile}"} 為所用設定檔，例如 web-sharing。{"{camera}"} 到 {"{focal}"} 為拍攝資訊，相片中沒有時為 unknown。日期為拍攝時間，若沒有則為名稱中的日期，再沒有則為檔案的最後修改時間。{"{phone_name}"} 也是完整名稱：IMG_20260714_183005。原名稱中已有的日期、資料夾、相機、鏡頭或尺寸不會重複。副檔名會自動加上，名稱已被使用時會加上編號。留空則使用一般的名稱。
copy-name-invalid = 請僅使用列出的預留位置，不含 \ / : * ? " < > |，且結尾不能是空格或句點
copy-name-presets = 預設組合名稱
copy-name-preset-default = 預設
copy-name-preset-profile = 設定檔
copy-name-preset-profile-quality = 設定檔和品質
copy-name-preset-profile-score = 設定檔和分數
copy-name-preset-size = 圖片尺寸
copy-name-preset-date = 日期和名稱
copy-name-preset-date-time = 日期、時間和名稱
copy-name-preset-phone = 手機樣式
copy-name-preset-folder = 資料夾和名稱
copy-name-preset-camera = 相機和名稱
copy-limit = 檔案大小上限
copy-limit-hint = 仍然超出的副本會以較低品質重新編碼，直到符合上限。影像尺寸保持不變。在該大小下會明顯受損的相片，或沒有品質可降低的相片會被略過。
copy-limit-none = 無上限
copy-limit-custom = 自訂…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = 大小（MB）
copy-limit-invalid = 請輸入 { $low } 到 { $high } MB 之間的大小。仍使用上一個有效的大小。
copy-limit-needs-copies = 大小上限適用於副本，不適用於被取代的原始檔案。
replace-hint = 自動最佳化會立即開始處理佇列。每次取代前都會先儲存備份。
backup-folder = 備份到資料夾
backup-trash = 將副本移至資源回收筒
backup-none = 不備份
backup-default = 選擇資料夾…
backup-trash-hint = 在清空資源回收筒之前，都可以復原副本。
backup-none-hint = 取代後無法復原。自動最佳化會立即開始處理佇列。
backup-trash-error = 無法確認是否已移至資源回收筒。請檢查位於 { $path } 的備份。
action-replace = 最佳化並取代
replace-store-required = 取代原始檔案需要本機設定資料夾來存放備份。
app-provisional-name = 暫定名稱

drop-title = 將相片或資料夾拖放到此處
drop-hint = 最佳化影像並保留原始檔案。
drop-quick-toggles = 快速設定：SDR、中繼資料等
notice-dismiss = 關閉通知
drop-active = 放開即可加入

action-add-files = 新增檔案…
action-add-folder = 新增資料夾…
action-optimize = 最佳化
action-preview-savings = 預覽可節省空間
action-preview-savings-tooltip = 試處理等待中的檔案，不寫入任何內容。所需時間與實際執行相近。若要在開始前檢查檔案，請關閉自動最佳化。
estimate-running = 正在檢查 { $done } / { $total }…
estimate-saved = 可節省 { $saved }（{ $percent }）
estimate-none = 這裡沒有可節省的空間。
estimate-larger = 副本會比原始檔案多佔用 { $size }。
estimate-files = 有結果的檔案：{ $count } / { $total }
action-cancel = 取消
action-pause = 暫停
action-resume = 繼續
action-stop = 停止
stop-title = 要停止目前的工作嗎？
stop-detail-batch = 已完成的檔案會保留。正在處理的檔案不會寫入，等待中的檔案不會處理。
stop-detail-preview = 節省空間的預覽將停止。不會寫入任何檔案。
stop-detail-watched = 只停止目前的批次。已完成的檔案會保留，正在處理的檔案不會寫入。資料夾仍會繼續監看，等待中的檔案會接著處理。
stop-detail-update = 下載將停止，不會安裝任何內容。
notice-batch-crashed = 處理意外停止。未完成的部分已重新進入等待狀態。
notice-watch-crashed = 處理意外停止。監看已暫停，繼續監看即可重試。
action-open-output = 開啟資料夾
action-change-output = 變更…
action-clear = 清除清單
action-choose-output = 選擇輸出資料夾…
action-settings = 設定
action-close = 關閉
action-done = 完成

label-profile = 最佳化設定檔
profile-show-list = 在清單中顯示設定檔
option-changed = 已變更，與預設值不同
label-output = 輸出
label-output-not-set = 未設定
label-auto-optimize = 自動最佳化
label-recursive = 包含子資料夾
label-preservation = 嚴格保護 HDR 與中繼資料

profile-lossless = 無損
profile-lossless-desc = 保持每個像素不變，節省的空間通常較少。
profile-maximum-quality = 最高品質
profile-maximum-quality-desc = 優先保留精細細節，即使檔案仍然較大。
profile-balanced = 平衡
profile-balanced-desc = 適合大多數相片。在保留細節的同時縮小檔案大小。
profile-high-compression = 高壓縮
profile-high-compression-desc = 檔案明顯更小，觀感仍接近原圖。
profile-maximum-compression = 最大壓縮
profile-maximum-compression-desc = 優先縮小檔案，可能會損失部分細節。
profile-web-sharing = 網頁與分享
profile-web-sharing-desc = 檔案小得多，適合分享。可能會損失細節，請保留原圖。
profile-tip-custom-desc = 使用您選擇的設定，編碼一次或進行自適應搜尋。

summary-original = 原始大小
summary-output = 輸出大小
summary-saved = 節省空間
summary-none = —
session-title = 本次工作階段摘要
session-optimized = 已最佳化 { $count } 個檔案
profile-new = 新增…
profile-edit = 編輯…
profile-default-name = 自訂 { $count }
profile-editor = 自訂設定檔
profile-name = 設定檔名稱
profile-name-help = 請輸入 1 到 48 個字元的唯一名稱，以便在清單中識別此設定檔。
profile-quality-help = 範圍為 1 到 100。數值越高，保留的細節越多，檔案通常也越大。即使設為 100 仍可能損失細節。
profile-score-help = 將最佳化後的圖片與原圖比較。分數低於此門檻的相片會被略過。調高門檻可只接受更相近的結果。
profile-sampling-help = 「來源」會沿用原圖的取樣方式。4:4:4 保留完整的色彩解析度；4:2:2 將水平方向減半；4:2:0 則將水平與垂直方向都減半。
profile-tables-help = 這些表格決定 JPEG 捨棄哪些細節。建議先從 Robidoux 開始。附錄 K 是傳統選項，MS-SSIM 則更重視視覺相似度。
profile-coding-help = 漸進式 JPEG 會先顯示模糊的預覽，並在載入過程中逐漸變清晰。關閉後會改為由上而下依序載入。
profile-help = 此設定檔依您的設定編碼一次，啟用後則進行自適應搜尋。品質或節省不足時會略過相片。支援的 HDR 增益圖會被保留。
profile-invalid-name = 請輸入 1 到 48 個字元的名稱。
profile-duplicate = 已有相同名稱的設定檔，請改用其他名稱。
profile-quality = 品質
profile-score = 最低 SSIMULACRA2
profile-sampling = 色度次取樣
profile-source = 來源
profile-tables = 量化表
profile-annex = 附錄 K
profile-coding = 編碼
profile-progressive = 漸進式 JPEG
profile-confirm-delete = 確認刪除
profile-delete = 刪除設定檔
profile-save = 儲存並使用
profile-summary = 嘗試一次 · 品質 { $quality } · 最低 SSIMULACRA2 { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = 循序式 JPEG
profile-tip-adaptive = 自適應 JPEG 品質 · { $low }–{ $high }
    最多重新編碼 { $count } 次，另加 2 次無損嘗試
    來源次取樣 · Robidoux 量化表
    循序式與漸進式 JPEG
profile-tip-lossless = 像素完全相同 · 不重新量化
    原始次取樣與量化表
    2 次嘗試 · 循序式與漸進式 JPEG
profile-tip-custom = 固定品質 · { $quality }
    次取樣 · { $sampling }
    量化表 · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · 區域 ≥ { $region }
profile-tip-savings = 最低節省 · { $percent }% 且 { $kib } KiB
profile-tip-savings-percent = 最低節省 · { $percent }%

summary-files = { $count } 個檔案

onboarding-title = 歡迎使用 { $app }
onboarding-body = 請選擇要儲存最佳化副本的位置。{ $app } 會保留您的資料夾結構。
onboarding-choose = 選擇輸出資料夾
onboarding-later = 稍後

notice-output-required = 請先選擇輸出資料夾，再進行最佳化。
session-counts = 已最佳化 { $optimized } · 已略過 { $skipped } · 已取消 { $cancelled } · 失敗 { $failed }
notice-settings-recovered = 無法讀取您的設定檔案，因此改用預設值。如有可能，損毀的檔案會以 settings.invalid.toml 為名保留在同一個資料夾中。
notice-dialog-failed = 無法開啟系統的檔案對話方塊。
close-busy-title = 停止處理並關閉？
close-busy-detail = { $app } 仍在處理影像。現在關閉將停止處理：已完成的檔案會保留，未完成的檔案不會寫入，原始檔案絕不會被變更。
close-busy-close = 仍然關閉
close-busy-keep = 繼續處理
notice-closing = 正在停止處理，然後關閉…

about-title = 關於 { $app }
about-version = 版本 { $version }
about-provisional = 「{ $app }」為暫定名稱。
about-copyright = Copyright { $years } © { $publisher }
about-author = 作者：{ $author }
about-license = 依 Apache License 2.0 授權。
about-description = { $app } 在本機最佳化與轉換影像，預設儲存副本。
about-section-system = 系統
about-section-components = 元件
about-version-label = 版本
about-build-release = 發行版本
about-build-debug = 偵錯版本
about-os = 作業系統
about-target = 建置目標
about-cpu = 處理器
about-cpu-threads = { $count } 個執行緒
about-memory = 記憶體
about-graphics = 顯示卡
about-graphics-software = 軟體算繪
about-unknown = 未知
about-displays = 顯示器
about-display-primary = 主要
about-display-current = 此視窗
about-data-folder = 資料資料夾
about-data-folder-none = 無法使用
about-ui = 介面
about-decoder = JPEG 解碼器
about-encoder = JPEG 編碼器
about-transcoder = JPEG 無損轉碼器
about-metric = 品質指標
about-schema = 結果結構描述
about-copy = 複製資訊
about-copied = 資訊已複製到剪貼簿。
about-open-data = 開啟資料資料夾
notice-history-unavailable = 批次已完成，但無法更新本機歷程記錄：{ $error }
preview-before = 原圖 · { $size }
preview-after = 最佳化副本 · { $size }
preview-after-convert = 轉換後的副本 · { $size }
preview-loading = 正在載入預覽…
preview-failed = 無法顯示預覽：{ $error }
preview-icon-no-picture = 此圖示只有無法顯示的 JPEG 2000 或舊格式圖片。
preview-note = SDR 預覽，色彩以 sRGB 顯示
preview-gestures = 縮放與平移同步 · 捲動滾輪可縮放，拖曳可移動
preview-slider-gestures = 捲動縮放，拖曳移動 · 拖曳分隔線進行比較
preview-slider = 使用滑桿比較
preview-divider = 比較分隔線
quick-toggles-title = 快速設定
quick-toggles-hint = 按兩次 Ctrl 或 Esc 關閉
preview-zoom-in = 放大
preview-zoom-out = 縮小
preview-fit = 符合視窗
preview-fit-hint = 將整張相片調整至面板大小
preview-native = 1:1
preview-size-mismatch = 原圖與副本的尺寸不同。
preview-native-hint = 實際大小 · 每個圖片像素對應一個螢幕像素
preview-zoom = { $percent }%
preview-close = 關閉預覽
preview-open-row = 開啟 { $name } 的最佳化前後預覽
settings-section-history = 歷程記錄
settings-history-enabled = 保留本機歷程記錄（可辨識 { $app } 已建立的副本）
settings-history-privacy = 隱私模式：不儲存檔案路徑
settings-history-retention = 保留項目時間
settings-history-days = { $days } 天
settings-history-forever = 永久
settings-history-loading = 正在載入歷程記錄…
settings-history-unavailable = 無法使用歷程記錄：{ $error }
settings-history-empty = 歷程記錄是空的。
settings-history-recent = 最近的項目（由新到舊，使用本機時間）
settings-history-search = 搜尋檔案名稱或路徑
settings-history-matches = 共 { $total } 筆符合條件，已顯示 { $count } 筆
action-history-load-more = 載入更多
settings-history-stats = 共 { $entries } 筆項目，已最佳化 { $optimized } 個，累計節省 { $saved }。
action-clear-history = 清除歷程記錄
action-clear-history-confirm = 再按一次即可刪除所有歷程記錄
notice-history-cleared = 已刪除 { $count } 筆歷程記錄。
action-restore-original = 還原原始檔案
action-restore-original-for = 還原 { $name } 的原始檔案
history-restore-title = 要還原原始檔案嗎？
history-restore-detail = 最佳化後的 { $name } 將以備份中的原始檔案取代。
history-restore-done = 已還原 { $name } 的原始檔案。
history-restore-failed = 未還原 { $name }。{ $reason }
history-restore-already = 此原始檔案已經還原過。
history-restore-replaced-again = 此檔案之後又被取代過。請先還原較新的那次取代。
history-restore-no-backup = 沒有此原始檔案的備份。
history-restore-backup-missing = 備份檔案遺失。
history-restore-file-missing = 此檔案已不在取代時的位置。
history-restore-changed = 此檔案在取代後已變更，因此維持原狀。原始檔案仍在備份中。
history-restore-busy = 請等待目前的處理完成。

## Help menu

help-menu = 說明
help-about = 關於 { $app }
help-user-guide = 使用者指南
help-whats-new = 新功能
help-check-updates = 檢查更新
help-report-issue = 回報問題
help-ask-question = 提出問題
help-suggest = 建議改進或新功能
help-report-compatibility = 回報 HDR 或動態相片檔案
help-report-security = 回報安全性漏洞
help-copy-system-info = 複製系統資訊
help-open-settings-folder = 開啟設定資料夾
help-website = 網站 (GitHub)
help-donate = 贊助
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = 壓縮
profile-mode-help = 自適應壓縮會在您設定的上限內，尋找仍符合最低 SSIMULACRA2 分數的最低 品質。關閉時，相片以所選品質編碼一次。
profile-adaptive = 自適應壓縮
profile-group-all = 所有格式
profile-group-formats = 各格式的品質
profile-group-formats-help = 每種編碼器都有自己的品質標度，因此同一數值會產生不同的結果。開啟某個格式即可為其單獨設定品質，其他格式使用上方的品質。
profile-format-shared = 使用上方的品質
profile-quality-range = 品質範圍
profile-quality-range-help = 搜尋從上限開始，只要相片仍符合最低分數就繼續降低，但不會低於下限。下限越高，保留的細節越有保證。
profile-summary-adaptive = 自適應 · 品質 { $min }–{ $quality } · 最低 SSIMULACRA2 { $score }
profile-tip-custom-adaptive = 自適應品質 · { $min }–{ $quality }
    次取樣 · { $sampling }
    量化表 · { $tables } · { $coding }
label-resize = 調整尺寸
resize-none = 不調整尺寸
resize-none-desc = 副本保留原始尺寸。
resize-needs-copies = 調整尺寸僅適用於副本。若要使用，請關閉取代原始檔。
resize-default-name = 調整尺寸 { $count }
resize-unlimited = 不限
resize-editor = 尺寸設定檔
resize-help = 這些規則僅適用於副本。相片絕不會被放大，已在限制內的相片照常最佳化。
resize-long-edge = 長邊
resize-long-edge-help = 不論方向，限制最長的一邊。留空表示不限。
resize-box = 邊界框
resize-box-help = 最大寬度與高度，皆可留空。除非固定方向，邊界框會隨相片旋轉。
resize-box-width = 最大寬度
resize-box-height = 最大高度
resize-megapixels = 百萬像素
resize-megapixels-help = 限制總像素數，例如 12 代表 12 MP。留空表示不限。
resize-aspect = 長寬比
resize-aspect-help = 調整尺寸前，依此比例裁切相片中央。「原始」保留整張相片。
resize-aspect-original = 原始
resize-aspect-custom = 自訂
resize-orientation = 方向
resize-orientation-help = 預設情況下，比例與邊界框會跟隨相片：橫向相片的 4:5 會變為 5:4。固定方向後將完全依輸入套用。
resize-fixed-orientation = 固定方向
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = 請輸入不超過 65,535 的整數像素與不超過 1,000 的百萬像素，或將欄位留空。
resize-invalid-aspect = 請以 寬:高 輸入比例，例如 3:4。
resize-empty = 請至少設定一條規則。
resize-rule-long-edge = 長邊 ≤ { $px } px
resize-rule-width = 寬度 ≤ { $px } px
resize-rule-height = 高度 ≤ { $px } px
resize-rule-box = 不超過 { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = 裁切 { $ratio }
resize-preset-web = 網頁 (2560 px)
resize-preset-email = 電子郵件 (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 1200 萬像素
resize-preset-square = 正方形 1:1 (1080 px)
resize-preset-portrait-4-5 = 直式 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = 桌布 16:9 (4K)
resize-preset-print-3-2 = 列印 3:2

## Updates

update-check-now = 檢查更新
update-checking = 正在檢查更新…
update-up-to-date = { $app } 已是最新版本（{ $version }）。
update-current = 目前版本：{ $version }
update-available-title = { $app } { $version } 現已推出
update-badge = 有可用的更新
update-badge-progress = 正在更新…
update-whats-new = 新功能
update-install = 安裝並重新啟動
update-skip = 略過此版本
update-later = 稍後
update-close = 關閉
update-cancel = 取消
update-retry = 重試
update-release-page = 發行頁面
update-downloading = 正在下載 { $done } / { $total }
update-installing = 正在安裝。完成後 { $app } 會自動重新啟動。
update-cancelled = 下載已取消。
update-manual = 此副本無法自行更新。請從發行頁面下載 { $version } 版。
update-admin-prompt = 安裝套件時系統會要求輸入管理員密碼。
update-wait-batch = 請先完成或停止目前的最佳化再更新。
update-error-network = 無法連線至 GitHub。請檢查網路連線，稍後再試。
update-error-unsupported = 此副本無法自行更新。請從發行頁面下載新版本。
update-error-checksum = 無法驗證下載的檔案，因此未安裝。
update-error-not-writable = 無法寫入 { $path }。請將 { $app } 移至可寫入的資料夾，或從發行頁面更新。
update-error-elevation = 需要系統管理員權限，但沒有可用的密碼提示。請從發行頁面安裝套件。
update-error-install = 安裝失敗（{ $detail }）。目前版本未變更。
profile-formats =
    品質與自適應搜尋適用於 AVIF、HEIC、JPEG、有損 JPEG XL 和有損 WebP。
    GIF、無損 JPEG XL、ICNS、ICO、PNG、TIFF 和無損 WebP 維持無損。
    SVG 在無損設定下保持精確；其他設定檔可能會捨入其中的數值。

nav-convert = 轉換
convert-files = 待轉換檔案（{ $count }）
convert-drop-hint = 將影像轉換為其他格式並保留原始檔案。
convert-status-running = 正在轉換…
convert-status-done = 已轉換
convert-output-required = 請先選擇輸出資料夾，再開始轉換。
convert-copy-queue-files = 從「{ nav-queue }」複製檔案
convert-use-queue-quality = 使用「{ nav-queue }」的設定檔
convert-retry-skipped = 重試已略過的檔案
convert-retry-skipped-tooltip = 將已略過的檔案移回轉換清單（{ $count } 個）
convert-discard-hdr = 將 HDR 轉換為 SDR
convert-drop-unknown-metadata = 移除無法辨識的中繼資料
convert-drop-unknown-metadata-hint = 移除相機私有資料等無法辨識的中繼資料，而不是略過相片。影像之後的資料仍會略過。
convert-only-smaller = 僅保留更小的檔案
convert-only-smaller-hint = 略過不比原始檔案小或未達最低分數的副本。關閉時，轉換每張相片；若無法達到分數，則以最高品質轉換。
convert-replace-transparency = 用色彩填滿透明區域
convert-background-colour = 背景色彩
convert-same-folder = 相同資料夾
convert-another-folder = 其他資料夾
convert-heic-unavailable = 使用 HEIC 時，Windows 需要 HEIF 影像延伸模組和 HEVC 視訊延伸模組，macOS 需要 ImageIO，Linux 需要搭配 libde265 和 x265 的 libheif。
settings-format-heic = HEIC
settings-format-auto = 自動（最小）
convert-auto-hint = 嘗試能保留影像及其透明度的相容格式，並儲存最小的副本。自動選擇比指定單一格式更耗時。
convert-gif-hint = GIF 每格最多保留 256 種顏色，支援完全透明或完全不透明的像素。半透明需要背景色。GIF 會保留 XMP。轉換含 EXIF 的檔案時請開啟「{ settings-strip-metadata }」。
convert-target-format = 目標格式
convert-target-format-hint =
    副本的檔案類型。各格式的用途：
    自動：在適合該圖片的格式中選出最小的副本。
    AVIF：用於網頁的小型相片。
    BMP：舊版 Windows 程式；未壓縮，檔案大。
    GIF：簡單圖形與動畫，最多 256 色。
    HEIC：用於 Apple 裝置的相片。
    ICNS：用於 macOS App 和檔案夾的圖示。
    ICO：用於程式、網站和捷徑的圖示。
    JPEG：在任何地方都能開啟的相片。
    JPEG XL：同樣大小下畫質最佳；目前支援的 App 較少。
    PNG：螢幕截圖、標誌與透明背景，無損。
    TIFF：列印、編輯與封存，無損。
    WebP：適合網頁，支援透明和 GIF 或 APNG 動畫。
convert-profile = 設定檔
convert-profile-hint = 與「{ nav-queue }」相同的設定檔，包括自訂設定檔。每個副本都會採用仍達到該設定檔最低 SSIMULACRA2 分數的最小檔案：約 90 以上很難看出差異，70 在一般大小下效果良好。自訂設定檔也會設定品質（或搜尋範圍），其 JPEG 設定適用於 JPEG 副本。無損會在支援的格式中保留每個像素。
convert-quality-range = 自適應品質 · { $low }–{ $high }
convert-png-lossless = PNG 一律使用無失真壓縮。GIF 和 WebP 動畫可按原尺寸轉換為像素完全一致的 APNG。
convert-tiff-lossless = TIFF 一律使用無失真壓縮。
convert-bmp-lossless = BMP 使用未壓縮的 8 位元 RGB，可保留透明度。
convert-ico-hint = 圖示會包含 256、128、64、48、32、24 和 16 中影像尺寸足夠大的各個尺寸。非正方形影像會置中放在透明正方形上。含 EXIF 或 XMP 的檔案請開啟「{ settings-strip-metadata }」。
convert-icns-hint = 圖示會包含 16、32、64、128、256、512 和 1024 中影像尺寸足夠大的各個尺寸，並附有供 Retina 螢幕使用的項目。非正方形影像會置中放在透明正方形上。含 EXIF 或 XMP 的檔案請開啟「{ settings-strip-metadata }」。
convert-svg-hint = SVG 檔案依調整大小設定給出的尺寸繪製，且可以放大。文字使用本機安裝的字型；缺少所需字型的檔案會略過。未設定尺寸時，Windows 圖示會以長邊 256 像素繪製，macOS 圖示以 1024 像素繪製。
convert-alpha-hint = 含透明區域的影像將略過。
convert-discard-hdr-hint = 使用受支援的 Ultra HDR JPEG 與 Apple HEIF 增益圖相片的 SDR 基礎影像，並捨棄增益圖。關閉時將略過這些相片。
convert-replace-transparency-hint = 以所選顏色填滿透明區域，使副本完全不透明。關閉時，若目標格式支援透明度則保留，否則略過該影像。
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = 副本中不包含 EXIF 與 XMP（相機、日期與位置資訊）。保留色彩設定檔，方向已套用至像素。
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = 從副本中移除拍攝地點並保留其他中繼資料。無法安全移除位置的相片會被略過。不檢查說明和關鍵字等文字。
convert-comment = { settings-optimization-comment }
convert-comment-hint = 在 JPEG、PNG 與 GIF 副本中加入一則簡短註解，說明它們由 { $app } 轉換，並註明版本、目標格式與尺寸。這有助於識別轉換後的副本，其他工具也能使用。註解約佔 60 位元組。WebP、AVIF、JPEG XL 、HEIC、TIFF、BMP、ICO 和 ICNS 副本不會加入。

statistics-conversions = 格式轉換
statistics-conversions-none = 尚未轉換任何檔案格式。
statistics-converted-files = 已轉換的檔案數
statistics-conversions-size = 轉換前 → 轉換後大小
statistics-conversions-change = 大小變化
settings-section-watched = 監看資料夾
watch-description = 只要 { $app } 仍在執行，即使視窗已最小化或隱藏到系統匣，也會最佳化新圖片。每個資料夾可以將副本儲存到輸出資料夾，也可以取代原始檔案。
watch-enable-path = 監看 { $path }
watch-off = 監看已關閉
watch-active = 正在等候新圖片
watch-paused = 監看已暫停
watch-waiting = 正在等候目前的批次完成
watch-starting = 正在啟動資料夾監看…
watch-folder-unavailable = 無法存取資料夾
watch-folders-required = 加入資料夾即可開始監看。
watch-output-required = 開始監看前，請先選擇輸出資料夾。
watch-output-unavailable = 無法存取輸出資料夾。
watch-output-contains-source = 輸出資料夾不得與監看資料夾相同，也不得包含監看資料夾。
watch-output-changed = 輸出資料夾的位置已變更。請在設定中重新選擇。
watch-start-failed = 無法啟動資料夾監看。請確認您能存取這些資料夾。
watch-source-folders = 要監看的資料夾
watch-output-folder = 監看圖片的輸出資料夾
watch-recursive = 包含子資料夾
watch-initial = 一併處理資料夾內已有的圖片
watch-remove-path = 移除監看資料夾 { $path }
watch-open-path = 開啟監看資料夾 { $path }
watch-open-output = 開啟輸出資料夾 { $path }
watch-edit-path = 編輯監看資料夾 { $path }
watch-editor = 監看資料夾
watch-editor-new = 新增監看資料夾
watch-editor-help = 這些設定僅適用於此資料夾，初始值取自「最佳化」設定。
watch-formats-all = 全選
watch-formats-none = 全部取消選取
watch-format-disabled = 已在設定中關閉。
watch-formats-empty = 選取一個已在設定中啟用的格式後，此資料夾才會處理檔案。
watch-source-no-backup = SVG、ICO 和 ICNS 通常是原始檔。在此處覆寫這些檔案不會留下備份。
watch-replace-hint = 如果最佳化後的檔案較小，就會取代新圖片。取代前會先儲存備份。
watch-replace-no-backup = 如果最佳化後的檔案較小，就會直接取代新圖片，不再詢問。此操作無法復原。
watch-replace-unavailable = 取代記錄無法使用。原始檔案未變更。
watch-save = 儲存
watch-remove-title = 不再監看此資料夾？
watch-remove-note = { $path } 及其設定將從清單中移除。不會刪除任何檔案。
watch-cancel-batch = 取消目前的批次
watch-indicator = 監看資料夾 · { $state } · 已處理 { $count } 張
watch-recent = 近期結果
watch-no-results = 本次執行尚未處理監看資料夾中的圖片。
compare-formats = 比較格式
compare-close = 關閉比較
compare-profile = 轉換設定檔
compare-waiting = 正在等候監看資料夾的批次完成…
compare-reading = 正在讀取原始影像…
compare-original = 原始影像
compare-original-format = 原始格式
compare-picture = 原始影像：{ $name }
compare-queued = 排隊中
compare-running = 正在轉換…
compare-column-size = 目標大小
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }，遞增排序
       *[descending] { $label }，遞減排序
    }
compare-saving =
    { $direction ->
        [larger] 增加 { $change }
        [smaller] 減少 { $change }
       *[same] 大小相同
    }
compare-exact = 像素完全相同
compare-below-target = 低於目標分數 { $score }
compare-heic-colour-warning = 色彩在其他應用程式中可能不同
compare-smallest = 最小副本
compare-preview = 預覽
compare-preview-format = 預覽 { $format }
compare-preview-unavailable = 無法解碼影像以顯示預覽。
compare-use-format = 轉換成此格式
compare-convert-format = 轉換成 { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = 開啟 { $app }
tray-watch = 監看資料夾
tray-quit = 結束 { $app }
