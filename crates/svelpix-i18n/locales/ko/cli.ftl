cli-result-optimized = 최적화됨 { $before } → { $after } (−{ $percent })
cli-result-would-optimize = 최적화 예정 { $before } → { $after } (−{ $percent })
cli-result-skipped = 건너뜀: { $reason }
cli-result-failed = 실패: { $reason }
cli-result-cancelled = 취소됨
cli-summary =
    { $processed ->
       *[other] 파일 { $processed }개 처리
    }: 최적화 { $optimized }개, 건너뜀 { $skipped }개, 실패 { $failed }개.
cli-saved = { $original } 중 { $saved }({ $percent })를 절약했습니다.
cli-would-save = { $original } 중 { $saved }({ $percent })를 절약할 수 있습니다.
cli-output-required = --dry-run을 지정하지 않으면 출력 폴더(--output)가 필요합니다.
cli-inspect-format = 형식
cli-inspect-dimensions = 크기(해상도)
cli-inspect-hdr = HDR 게인 맵
cli-inspect-motion = 모션 포토
cli-inspect-optimizable = 최적화 가능
cli-yes = 예
cli-no = 아니요
cli-inspect-components = { $count ->
       *[other] 구성 요소 { $count }개
    }
jpeg-coding-baseline = 베이스라인
jpeg-coding-extended-sequential = 확장 순차
jpeg-coding-progressive = 프로그레시브
jpeg-coding-lossless = 무손실
jpeg-coding-hierarchical = 계층형
jpeg-coding-arithmetic-sequential = 산술 순차
jpeg-coding-arithmetic-progressive = 산술 프로그레시브
jpeg-coding-arithmetic-lossless = 산술 무손실
cli-inspect-quality = 원본 품질(추정)
cli-inspect-quality-exact = { $quality }(표준 테이블)
cli-inspect-quality-approx = 약 { $quality }(사용자 지정 테이블)
cli-history-unavailable = 로컬 기록을 사용할 수 없습니다: { $error }
cli-history-empty = 로컬 기록이 비어 있습니다.
cli-history-stats = { $entries ->
       *[other] 항목 { $entries }개
    }: 최적화 { $optimized }개, 건너뜀 { $skipped }개, 실패 { $failed }개. { $original } 중 { $saved } 절약.
cli-history-cleared = { $count ->
       *[other] 기록 항목 { $count }개를 삭제했습니다.
    }
history-status-optimized = 최적화됨
history-status-converted = 변환됨
history-status-resized = 크기 조정됨
history-status-skipped = 건너뜀
history-status-failed = 실패
history-status-cancelled = 취소됨

## 명령줄 도움말(`--help`). 인수 이름, `[OPTIONS]`, `[default: …]`,
## `[possible values: …]`는 clap 구문이므로 그대로 둡니다.
cli-help-heading-usage = 사용법:
cli-help-heading-arguments = 인수
cli-help-heading-options = 옵션
cli-help-heading-commands = 명령
cli-help-value-command = 명령
cli-help-flag-help = 도움말 출력
cli-help-flag-version = 버전 출력
cli-help-subcommand-help = 이 메시지 또는 지정한 하위 명령의 도움말 출력
cli-help-arg-language = 사람이 읽는 출력의 UI 언어: `system` 또는 BCP 47 태그(예: `ko`).
cli-help-inspect = 형식, HDR/모션 신호, 최적화 가능 여부를 읽기 전용으로 검사합니다.
cli-help-inspect-arg-paths = 검사할 파일.
cli-help-inspect-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-help-optimize = 사진을 별도 폴더에 최적화하거나 --replace로 원본을 교체합니다.
cli-help-optimize-arg-paths = 파일 및/또는 폴더.
cli-help-optimize-arg-output = 출력 폴더(--dry-run 또는 --replace가 없으면 필수). 상대 폴더 구조가 유지됩니다.
cli-help-optimize-arg-profile = 최적화 프로필: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing 또는 앱에 저장한 프로필의 이름.
cli-help-optimize-arg-recursive = 하위 폴더까지 탐색합니다(기본값).
cli-help-optimize-arg-no_recursive = 하위 폴더를 탐색하지 않습니다.
cli-help-optimize-arg-dry_run = 메모리에서 후보를 평가하고 아무것도 쓰지 않습니다.
cli-help-optimize-arg-no_clobber_fail = 출력 파일이 이미 있으면 이름을 바꾸지 않고 실패 처리합니다.
cli-help-optimize-arg-json = 마지막에 버전이 지정된 JSON 문서 하나를 출력합니다.
cli-help-optimize-arg-jsonl = JSON Lines를 스트리밍합니다. 파일마다 결과 한 줄, 마지막에 요약 한 줄.
cli-help-optimize-arg-workers = 작업자 스레드 수(0 = 자동).
cli-help-optimize-arg-quiet = 요약만 출력합니다.
cli-help-optimize-arg-no_history = 이번 실행에서는 로컬 기록을 읽거나 쓰지 않습니다.
cli-help-optimize-arg-max_size = 사본의 최대 크기(예: 500KB, 2MB). 여전히 더 큰 사본은 맞을 때까지 품질을 낮춰 인코딩합니다. --replace와 함께 사용할 수 없습니다.
cli-help-optimize-arg-name = -web 과 같은 사본의 접미사 또는 {"{name}"} 이(가) 포함된 전체 이름. {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"} 도 사용할 수 있습니다. 확장자는 자동으로 붙습니다.
cli-help-optimize-arg-unsigned_copies = 지원되는 카메라 C2PA 자격 증명을 제외하여 서명 없는 사본을 만듭니다. --replace와 함께 사용할 수 없습니다.
cli-help-optimize-arg-unsigned_in_place = --replace와 함께: 바꾼 원본에서 지원되는 카메라 C2PA 자격 증명을 제외합니다. 서명된 사진은 백업에만 남습니다. ({ settings-jpeg-only })
cli-help-optimize-arg-memory_budget_mib = 모든 작업자가 한꺼번에 사용할 수 있는 작업 메모리(MiB, 기본값 8192). 큰 사진은 동시에 처리하는 파일 수를 줄여 실행하며, 전체 예산보다 많은 메모리가 필요한 사진은 RESOURCE_LIMIT으로 건너뜁니다.
cli-help-history = 로컬 최적화 기록(통계, 최근 항목, 삭제).
cli-help-history-stats = 전체 로컬 기록의 합계.
cli-help-history-stats-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-help-history-list = 최근 항목을 최신순으로 표시합니다.
cli-help-history-list-arg-limit = 항목 수(최대 10000).
cli-help-history-list-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-help-history-clear = 모든 기록 항목을 삭제합니다.
cli-help-mcp = 로컬 Model Context Protocol 서버.
cli-help-mcp-serve = stdio로 MCP를 제공합니다. 기본적으로 접근이 거부됩니다.
cli-help-mcp-serve-arg-allow_read_all = 모든 입력 경로에서 읽기를 허용합니다.
cli-help-mcp-serve-arg-allow_replace = 승인된 입력을 백업과 함께 명시적으로 교체하는 것을 허용합니다.
cli-help-mcp-serve-arg-stdio = stdio 전송을 사용합니다(필수, 네트워크 수신 대기 없음).
cli-help-mcp-serve-arg-allow_read = 서버가 읽을 수 있는 폴더(반복 지정 가능). 기본값: 없음(모두 거부).
cli-help-mcp-serve-arg-allow_write = 최적화한 사본을 쓸 수 있는 폴더(반복 지정 가능). 기본값: 없음.

## 제자리 교체와 저널.
cli-help-optimize-arg-replace = 원본을 제자리에서 교체합니다(--yes 필요). --no-backup을 지정하지 않으면 각 원본의 검증된 백업이 유지됩니다.
cli-help-optimize-arg-no_backup = --replace와 함께 사용하면 원본 백업을 남기지 않습니다.
cli-help-optimize-arg-yes = 이번 실행의 --replace를 확인합니다.
cli-help-journal = 제자리 교체 저널: 목록, 복구, 복원, 백업 정리.
cli-help-journal-list = 최근 제자리 교체를 최신순으로 표시합니다.
cli-help-journal-list-arg-limit = 항목 수.
cli-help-journal-list-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-help-journal-recover = 충돌이나 정전으로 중단된 교체를 정리합니다.
cli-help-journal-restore = 교체된 파일의 백업 원본을 되돌려 놓습니다.
cli-help-journal-restore-arg-id = 저널 항목 번호(`journal list` 참조).
cli-help-journal-prune = 지정한 일수보다 오래된, 완료된 교체의 백업을 삭제합니다.
cli-help-journal-prune-arg-older_than_days = 최소 경과 일수(0 = 완료된 모든 교체).
cli-help-journal-prune-arg-yes = 백업 삭제를 확인합니다.
cli-help-journal-prune-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-replace-needs-yes = --replace는 원본 파일을 변경합니다. --yes를 추가하여 확인하거나(--no-backup도 지정하지 않으면 백업이 유지됩니다) --output으로 사본을 만드세요.
cli-replace-unavailable = 제자리 교체를 사용할 수 없습니다: { $error }
cli-result-replaced = 제자리 교체됨 { $before } → { $after } (−{ $percent })
cli-result-backup = 백업: { $path }
cli-journal-recovered =
    { $count ->
       *[other] 중단된 교체 { $count }개를 정리했습니다.
    }
cli-journal-empty = 기록된 제자리 교체가 없습니다.
cli-journal-nothing-to-recover = 복구할 항목이 없습니다.
cli-journal-restored = 항목 #{ $id } 복원됨: { $path }
cli-journal-restore-failed = 복원할 수 없습니다: { $error }
cli-journal-prune-needs-yes = 정리하면 교체된 원본의 백업이 영구적으로 삭제됩니다. --yes를 추가하여 확인하세요.
cli-journal-pruned =
    { $count ->
       *[other] 백업 { $count }개({ $size })를 삭제했습니다.
    }
cli-journal-prune-kept =
    { $count ->
       *[other] 원본과 더 이상 일치하지 않는 백업 { $count }개를 유지했습니다: { $ids }
    }
journal-state-prepared = 준비됨
journal-state-backed-up = 백업됨
journal-state-staged = 스테이징됨
journal-state-committing = 커밋 중
journal-state-committed = 교체됨
journal-state-rolled-back = 롤백됨
journal-state-needs-attention = 확인 필요
journal-state-restored = 복원됨

## 진단, 내보내기, 검증, 벤치마크, 감시 폴더.
cli-help-arg-verbose = stderr에 진단 메시지를 출력합니다(경로나 이미지 메타데이터는 포함하지 않음).
cli-help-common-arg-workers = 최대 작업자 스레드 수(0 = --resource-mode에 따라 결정).
cli-help-common-arg-disable_format = 이 형식의 원본 파일을 건너뜁니다. 여러 번 지정할 수 있습니다.
cli-help-validate-arg-strip_metadata = 제거 대상 메타데이터가 삭제되고 표시 방향과 색상 프로필이 유지되었는지 확인합니다.
cli-help-common-arg-resource_mode = 작업자 스케줄링: quiet(작업자 적게), balanced 또는 maximum(모든 프로세서).
cli-help-common-arg-memory_budget_mib = 모든 작업자가 한꺼번에 사용할 수 있는 작업 메모리(MiB, 기본값 8192).
cli-help-common-arg-exclude = 패턴과 일치하는 파일을 건너뜁니다(반복 지정 가능). *, **, ?를 사용할 수 있으며, /가 포함된 패턴은 추가한 폴더 아래의 경로와 일치합니다.
cli-help-common-arg-min_savings_percent = 파일을 유지하기 위한 최소 절감률(%, 기본값 1).
cli-help-common-arg-min_savings_kib = 파일을 유지하기 위한 최소 절감량(KiB, 기본값 0).
cli-help-common-arg-csv = 모든 파일의 CSV 보고서도 이 경로에 씁니다.
cli-help-common-arg-quiet = 요약만 출력합니다.
cli-help-export = 크기나 형식을 변경한 복사본을 별도 폴더에 저장합니다.
cli-help-export-arg-paths = 파일 및/또는 폴더.
cli-help-export-arg-output = 출력 폴더(필수). 상대 폴더 구조가 유지됩니다.
cli-help-export-arg-preset = 내보내기 프리셋: web(2560 px), email(1600 px), original-size 또는 custom.
cli-help-export-arg-format = JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO 또는 ICNS로 변환합니다. auto는 TIFF, BMP, ICO, ICNS를 제외한 형식 중 가장 작은 사본을 저장합니다. 생략하면 원본 형식을 유지합니다. SVG 파일은 요청한 크기로 그려지며, 문서보다 커질 수 있습니다. 크기를 지정하지 않으면 Windows 아이콘은 긴 쪽 256픽셀, macOS 아이콘은 1024픽셀로 그려집니다.
cli-help-export-arg-lossless = 무손실 변환을 사용합니다. PNG, WebP, JPEG XL, TIFF, BMP, ICO, ICNS에서 사용할 수 있습니다. 정지 이미지의 경우 auto에서는 PNG, WebP, JPEG XL만 시도합니다. 픽셀을 그대로 유지할 수 있으면 GIF 애니메이션으로도 변환합니다.
cli-help-export-arg-max_width = 최대 너비(픽셀, 0 = 제한 없음). 확대하지 않습니다.
cli-help-export-arg-max_height = 최대 높이(픽셀, 0 = 제한 없음). 확대하지 않습니다.
cli-help-export-arg-min_score = 크기를 조정한 이미지 대비 인코딩 결과의 최소 SSIMULACRA2 점수(50–100).
cli-help-export-arg-no_recursive = 하위 폴더를 탐색하지 않습니다.
cli-help-export-arg-max_size = 사본의 최대 크기(예: 500KB, 2MB). 사본이 맞을 때까지 품질을 낮추며 이미지 치수는 바꾸지 않습니다.
cli-help-export-arg-name = -web 과 같은 사본의 접미사 또는 {"{name}"} 이(가) 포함된 전체 이름. {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"} 도 사용할 수 있습니다. 확장자는 자동으로 붙습니다.
cli-help-export-arg-dry_run = 메모리에서 평가하고 아무것도 쓰지 않습니다.
cli-help-export-arg-json = 마지막에 버전이 지정된 JSON 문서 하나를 출력합니다.
cli-help-export-arg-jsonl = JSON Lines를 스트리밍합니다. 파일마다 결과 한 줄, 마지막에 요약 한 줄.
cli-help-validate = 프로필 기준으로 최적화 후보를 원본과 비교합니다. 검증에 실패하면 종료 코드 3을 반환합니다.
cli-help-validate-arg-original = 원본 파일.
cli-help-validate-arg-candidate = 원본과 비교할 후보.
cli-help-validate-arg-profile = 임계값을 적용할 프로필: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing 또는 앱에 저장한 프로필의 이름.
cli-help-validate-arg-unsigned_copies = 카메라 C2PA 자격 증명이 없는 후보를 허용합니다.
cli-help-validate-arg-json = 버전이 지정된 JSON을 출력합니다.
cli-help-benchmark = 이미지를 쓰지 않고 사진 모음의 절감량, 점수, 속도를 측정합니다.
cli-help-benchmark-arg-paths = 측정할 폴더 또는 파일(변경되지 않음).
cli-help-benchmark-arg-output = benchmark.json 및 benchmark.csv를 저장할 폴더.
cli-help-benchmark-arg-profile = 측정할 프로필: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing 또는 앱에 저장한 프로필의 이름.
cli-help-watch = 감시 폴더에 들어오는 사진을 최적화하여 별도 출력 폴더에 저장합니다.
cli-help-watch-arg-paths = 감시할 폴더.
cli-help-watch-arg-output = 최적화한 사본의 출력 폴더(원본은 교체되지 않습니다).
cli-help-watch-arg-profile = 최적화 프로필: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing 또는 앱에 저장한 프로필의 이름.
cli-help-watch-arg-no_recursive = 하위 폴더를 감시하지 않습니다.
cli-help-watch-arg-settle_ms = 최적화하기 전에 파일이 변경 없이 유지되어야 하는 시간(밀리초).
cli-help-watch-arg-initial_scan = 감시를 시작할 때 폴더에 이미 있는 사진도 최적화합니다.
cli-help-watch-arg-stop_after_secs = 지정한 초가 지나면 중지합니다(0 = 중단할 때까지).
cli-help-watch-arg-jsonl = JSON Lines를 출력합니다(파일마다 결과 한 줄).
cli-result-exported = 내보냄 { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = 내보내기 예정 { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
       *[other] 파일 { $processed }개 처리
    }: 내보냄 { $exported }개, 건너뜀 { $skipped }개, 실패 { $failed }개. { $original }을(를) { $output }(으)로 내보냈습니다.
cli-export-format-unsupported = 이 버전에서는 { $format }(으)로 내보낼 수 없습니다.
cli-exclude-invalid = 제외 패턴은 비어 있을 수 없으며 최대 256자여야 합니다.
cli-csv-failed = CSV 보고서를 쓸 수 없습니다: { $error }
cli-validate-read-failed = 파일을 읽을 수 없습니다: { $error }
cli-validate-passed = 검증을 통과했습니다.
cli-validate-failed = 검증에 실패했습니다: { $reason }
cli-validate-secondary = 보조 지표(참고용) { $metric }: { $value }
cli-check-passed = { "[" }통과]
cli-check-failed = { "[" }실패]
cli-check-not-applicable = { "[" }해당 없음]
cli-check-not-evaluated = { "[" }평가 안 됨]
cli-benchmark-done =
    { $count ->
       *[other] 파일 { $count }개 측정
    }: { $original } 중 { $saved } 절약 예상, 분당 { $rate }개 파일. 보고서: { $path }
cli-watch-started =
    { $count ->
       *[other] 폴더 { $count }개를 감시하는 중입니다. 최적화한 사본은 { $output }에 저장됩니다. 중지하려면 Ctrl+C를 누르세요.
    }

cli-help-export-arg-resize = 기본 제공 크기 조정 규칙: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 또는 print-3-2. 프리셋 크기를 대체하며 --max-width와 --max-height는 계속 적용됩니다.
cli-help-export-arg-long_edge = 긴 변의 최대 길이(픽셀). 확대하지 않습니다.
cli-help-export-arg-max_megapixels = 최대 픽셀 수(메가픽셀, 예: 12). 확대하지 않습니다.
cli-help-export-arg-aspect = 1:1, 4:5, 16:9 같은 비율로 중앙을 자릅니다.
cli-help-export-arg-fixed_orientation = --aspect와 크기 상자를 사진에 맞춰 회전하지 않고 지정한 그대로 적용합니다.
cli-help-common-arg-strip_metadata = 출력에서 메타데이터(EXIF, XMP, IPTC, 주석)를 제거합니다. ICC 프로필, 방향, HDR 게인 맵 또는 Motion Photo 구조는 유지됩니다.
cli-help-common-arg-strip_location = 사진을 촬영한 장소(GPS 및 장소 필드)만 제거합니다. 위치를 제거할 수 없는 파일은 건너뜁니다.
cli-help-common-arg-keep_debug_data = 카메라 디버그 데이터(예: Qualcomm 디버그 기록)를 유지합니다. 기본적으로는 제거됩니다. --strip-metadata와 함께 쓰면 무시됩니다. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = 더 강하게 압축하거나 HDR 또는 메타데이터를 제거하거나 크기를 바꿀 수 있을 때 { $app } 복사본을 다시 최적화합니다. 기본적으로 꺼져 있습니다.
cli-help-common-arg-include_externally_optimized = 다른 최적화 도구(JPEGmini, jpeg-recompress)로 이미 압축된 사진도 처리합니다. 기본적으로는 건너뜁니다. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = JPEG, PNG, GIF 사본에 최적화 주석({ $app }, 버전, 프로필)을 추가하지 않습니다.
cli-help-common-arg-discard_hdr = Ultra HDR JPEG와 Apple HEIC 사본에서 지원되는 게인 맵을 제거합니다. HDR 모션 포토는 건너뜁니다.

## update

cli-help-update = 새 릴리스를 확인하고 설치합니다.
cli-help-update-arg-check = 확인만 하고 다운로드하거나 설치하지 않습니다.
cli-help-update-arg-yes = 묻지 않고 다운로드하여 설치합니다.
cli-help-update-arg-prerelease = 시험판 버전을 포함합니다.
cli-update-up-to-date = { $app } { $version }이(가) 최신 버전입니다.
cli-update-available = { $app } { $version }을(를) 사용할 수 있습니다(설치됨: { $current }). 릴리스 페이지: { $url }
cli-update-needs-yes = 다운로드, 확인, 설치하려면 --yes를 추가하세요.
cli-update-downloading = { $name } 다운로드 중({ $size })…
cli-update-after-exit = 이 명령이 끝나면 설치 프로그램이 시작됩니다.
cli-update-installed = { $app } { $version }을(를) 설치했습니다.
cli-update-failed = 업데이트 실패: { $error }

cli-help-common-arg-png_level = PNG · 최적화 수준 (0–6, 기본값 2)
cli-help-common-arg-avif_speed = AVIF · 인코딩 속도 (0–10, 기본값 8)
cli-help-common-arg-jxl_effort = JPEG XL · 인코딩 처리량 (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = 투명한 부분을 #RRGGBB 형식으로 지정한 색으로 바꿉니다. --format이 필요합니다.
cli-help-export-arg-drop_unknown_metadata = 파일을 건너뛰는 대신 카메라 전용 세그먼트 등 인식할 수 없는 데이터를 제거합니다. 이미지 뒤의 데이터는 계속 건너뜁니다. --format이 필요합니다.
cli-profile-unknown = 알 수 없는 프로필 “{ $name }”입니다. 사용 가능한 프로필: { $ids }.
