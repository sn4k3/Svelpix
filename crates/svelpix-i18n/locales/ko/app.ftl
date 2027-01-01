# 메인 창과 공통 레이블. 제품 이름은 항상 $app 자리 표시자(branding.toml에서
# 가져옴)로 쓰고, 직접 적지 않습니다.

app-tagline = 용량은 작게, 화질은 그대로.
image-filter = 이미지
replace-originals = 원본 교체
copy-destination-folder = 직접 선택한 폴더
copy-name-example = 예: { $name }
copy-name = 이름 또는 접미사
copy-name-hint = {"{name}"} 이(가) 없는 텍스트는 원래 이름 뒤에 붙습니다: _web → IMG_1234_web.jpg. {"{name}"} 이(가) 있으면 전체 이름이 됩니다: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. 둘 다 {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"} 를 사용할 수 있습니다. {"{size}"} 는 1920x1080 과 같은 너비와 높이입니다. {"{profile}"} 는 web-sharing 과 같은 프로필입니다. {"{camera}"} 부터 {"{focal}"} 까지는 촬영 정보이며, 사진에 없으면 unknown 이 됩니다. 날짜는 촬영 시각이며, 없으면 이름에 있는 날짜, 그것도 없으면 파일을 마지막으로 수정한 시각입니다. {"{phone_name}"} 도 전체 이름입니다: IMG_20260714_183005. 원래 이름에 이미 있는 날짜, 폴더, 카메라, 렌즈, 크기는 반복하지 않습니다. 확장자는 자동으로 붙고 이미 있는 이름에는 번호가 붙습니다. 비워 두면 기본 이름을 사용합니다.
copy-name-invalid = 표시된 자리표시자만 사용하고 \ / : * ? " < > | 및 끝의 공백이나 마침표는 사용하지 마세요
copy-name-presets = 미리 준비된 이름
copy-name-preset-default = 기본값
copy-name-preset-profile = 프로필
copy-name-preset-profile-quality = 프로필과 품질
copy-name-preset-profile-score = 프로필과 점수
copy-name-preset-size = 이미지 크기
copy-name-preset-date = 날짜와 이름
copy-name-preset-date-time = 날짜, 시간, 이름
copy-name-preset-phone = 휴대폰 스타일
copy-name-preset-folder = 폴더와 이름
copy-name-preset-camera = 카메라와 이름
copy-limit = 최대 파일 크기
copy-limit-hint = 여전히 더 큰 사본은 제한에 맞을 때까지 품질을 낮춰 다시 인코딩합니다. 이미지 치수는 그대로입니다. 그 크기에서 뚜렷하게 손상되거나 낮출 품질이 없는 사진은 건너뜁니다.
copy-limit-none = 제한 없음
copy-limit-custom = 사용자 지정…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = 크기(MB)
copy-limit-invalid = { $low }~{ $high } MB 사이의 크기를 입력하세요. 마지막으로 유효한 크기가 계속 사용됩니다.
copy-limit-needs-copies = 크기 제한은 사본에 적용되며 교체되는 원본에는 적용되지 않습니다.
replace-hint = 자동 최적화를 켜면 대기열 처리가 바로 시작됩니다. 교체하기 전에 각 파일을 백업합니다.
backup-folder = 폴더에 백업
backup-trash = 사본을 휴지통으로 이동
backup-none = 백업 안 함
backup-default = 폴더 선택…
backup-trash-hint = 휴지통을 비우기 전까지 사본을 복구할 수 있습니다.
backup-none-hint = 교체한 파일은 되돌릴 수 없습니다. 자동 최적화를 켜면 처리가 바로 시작됩니다.
backup-trash-error = 휴지통으로 이동했는지 확인할 수 없습니다. 백업 위치를 확인하세요: { $path }
action-replace = 최적화 후 교체
replace-store-required = 교체하려면 백업을 저장할 로컬 설정 폴더가 필요합니다.
app-provisional-name = 임시 작업명

drop-title = 사진이나 폴더를 여기에 놓으세요
drop-hint = 원본은 그대로 두고 이미지를 최적화합니다.
drop-quick-toggles = 빠른 설정: SDR, 메타데이터 등
notice-dismiss = 알림 닫기
drop-active = 놓으면 추가됩니다

action-add-files = 파일 추가…
action-add-folder = 폴더 추가…
action-optimize = 최적화
action-preview-savings = 절약량 미리 보기
action-preview-savings-tooltip = 아무것도 쓰지 않고 대기 중인 파일을 시험합니다. 실제 실행과 비슷한 시간이 걸립니다. 시작 전에 파일을 확인하려면 자동 최적화를 끄세요.
estimate-running = { $total }개 중 { $done }개 확인 중…
estimate-saved = { $saved } 절약 가능({ $percent })
estimate-none = 절약할 것이 없습니다.
estimate-larger = 사본이 원본보다 { $size } 더 큽니다.
estimate-files = 결과가 있는 파일: { $total }개 중 { $count }개
action-cancel = 취소
action-pause = 일시 중지
action-resume = 다시 시작
action-stop = 중지
stop-title = 작업을 중지할까요?
stop-detail-batch = 완료된 파일은 유지됩니다. 지금 처리 중인 파일은 기록되지 않고, 대기 중인 파일은 처리되지 않습니다.
stop-detail-preview = 절약량 미리 보기가 중지됩니다. 파일은 기록되지 않습니다.
stop-detail-watched = 현재 일괄 작업만 중지됩니다. 완료된 파일은 유지되고, 지금 처리 중인 파일은 기록되지 않습니다. 폴더 감시는 계속되며, 대기 중인 파일은 이어서 처리됩니다.
stop-detail-update = 다운로드가 중지되고 아무것도 설치되지 않습니다.
notice-batch-crashed = 작업이 예기치 않게 중단되었습니다. 완료되지 않은 항목은 다시 대기 중입니다.
notice-watch-crashed = 작업이 예기치 않게 중단되었습니다. 폴더 감시가 일시 중지되었습니다. 다시 시작하면 다시 시도합니다.
action-open-output = 폴더 열기
action-change-output = 변경…
action-clear = 목록 지우기
action-choose-output = 출력 폴더 선택…
action-settings = 설정
action-close = 닫기
action-done = 완료

label-profile = 최적화 프로필
profile-show-list = 프로필을 목록으로 표시
option-changed = 기본값에서 변경됨
label-output = 출력
label-output-not-set = 설정 안 됨
label-auto-optimize = 자동 최적화
label-recursive = 하위 폴더 포함
label-preservation = HDR 및 메타데이터 엄격 보호

profile-lossless = 무손실
profile-lossless-desc = 모든 픽셀을 그대로 유지합니다. 용량 절감 효과는 적을 수 있습니다.
profile-maximum-quality = 최고 품질
profile-maximum-quality-desc = 파일이 더 크더라도 세부 표현을 우선합니다.
profile-balanced = 균형
profile-balanced-desc = 대부분의 사진에 권장합니다. 세부 표현을 유지하면서 파일 크기를 줄입니다.
profile-high-compression = 높은 압축
profile-high-compression-desc = 원본에 가까운 모습을 유지하면서 파일을 크게 줄입니다.
profile-maximum-compression = 최대 압축
profile-maximum-compression-desc = 파일 크기 감소를 우선합니다. 일부 세부 표현이 손실될 수 있습니다.
profile-web-sharing = 웹 및 공유
profile-web-sharing-desc = 공유하기 좋게 파일을 훨씬 더 작게 줄입니다. 미세한 세부 표현이 손실될 수 있으니 원본을 보관하세요.
profile-tip-custom-desc = 선택한 설정으로 한 번 인코딩하거나 적응형 검색을 합니다.

summary-original = 원본 크기
summary-output = 출력 크기
summary-saved = 절약한 용량
summary-none = —
session-title = 세션 요약
session-optimized = { $count ->
       *[other] 파일 { $count }개 최적화됨
    }
profile-new = 새로 만들기…
profile-edit = 편집…
profile-default-name = 사용자 지정 { $count }
profile-editor = 사용자 지정 프로필
profile-name = 프로필 이름
profile-name-help = 목록에서 이 프로필을 구분할 수 있도록 1~48자의 고유한 이름을 입력하세요.
profile-quality-help = 1~100 사이의 값입니다. 값이 높을수록 세부 표현이 더 많이 남지만 보통 파일이 커집니다. 100이라도 세부 표현이 손실될 수 있습니다.
profile-score-help = 최적화한 이미지를 원본과 비교합니다. 점수가 이 기준보다 낮은 사진은 건너뜁니다. 값을 높이면 원본과 더 가까운 결과만 허용합니다.
profile-sampling-help = 원본은 원본의 샘플링을 유지합니다. 4:4:4는 색상 해상도를 그대로 유지하고, 4:2:2는 가로 방향을, 4:2:0은 가로와 세로 방향을 모두 절반으로 줄입니다.
profile-tables-help = 이 테이블은 JPEG가 버릴 세부 정보를 결정합니다. 먼저 Robidoux를 사용해 보세요. Annex K는 전통적인 방식이고, MS-SSIM은 시각적 유사성을 중시합니다.
profile-coding-help = 프로그레시브 JPEG는 불러오는 동안 흐릿한 미리보기가 점점 선명해집니다. 끄면 위에서 아래로 순서대로 불러옵니다.
profile-help = 이 프로필은 설정대로 한 번 인코딩하거나, 켜면 적응형으로 검색합니다. 품질이나 절감량이 부족하면 사진을 건너뜁니다. 지원되는 HDR 게인 맵은 보존됩니다.
profile-invalid-name = 1~48자 사이의 이름을 입력하세요.
profile-duplicate = 같은 이름의 프로필이 이미 있습니다. 다른 이름을 입력하세요.
profile-quality = 품질
profile-score = 최소 SSIMULACRA2
profile-sampling = 크로마 서브샘플링
profile-source = 원본
profile-tables = 양자화 테이블
profile-annex = Annex K
profile-coding = 인코딩
profile-progressive = 프로그레시브 JPEG
profile-confirm-delete = 삭제 확인
profile-delete = 프로필 삭제
profile-save = 저장 후 사용
profile-summary = 1회 시도 · 품질 { $quality } · 최소 SSIMULACRA2 { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = 순차 JPEG
profile-tip-adaptive = 적응형 JPEG 품질 · { $low }–{ $high }
    최대 { $count }회 재인코딩 + 무손실 시도 2회
    원본 서브샘플링 · Robidoux 테이블
    순차 및 프로그레시브 JPEG
profile-tip-lossless = 동일한 픽셀 · 재양자화 없음
    원본 서브샘플링 및 테이블
    2회 시도 · 순차 및 프로그레시브 JPEG
profile-tip-custom = 고정 품질 · { $quality }
    서브샘플링 · { $sampling }
    테이블 · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · 영역 ≥ { $region }
profile-tip-savings = 최소 절감량 · { $percent }% 및 { $kib } KiB
profile-tip-savings-percent = 최소 절감량 · { $percent }%

summary-files =
    { $count ->
       *[other] 파일 { $count }개
    }

onboarding-title = { $app }에 오신 것을 환영합니다
onboarding-body = 최적화한 사본을 저장할 위치를 선택하세요. 폴더 구조는 { $app }에서 그대로 유지됩니다.
onboarding-choose = 출력 폴더 선택
onboarding-later = 나중에

notice-output-required = 최적화하기 전에 출력 폴더를 선택하세요.
session-counts = 최적화 { $optimized } · 건너뜀 { $skipped } · 취소 { $cancelled } · 실패 { $failed }
notice-settings-recovered = 설정 파일을 읽을 수 없어 기본값을 사용합니다. 가능하면 손상된 파일은 같은 폴더에 settings.invalid.toml로 보관됩니다.
notice-dialog-failed = 시스템 파일 대화 상자를 열 수 없습니다.
close-busy-title = 작업을 중지하고 닫을까요?
close-busy-detail = { $app }이(가) 아직 이미지를 처리하고 있습니다. 지금 닫으면 작업이 중지됩니다. 완료된 파일은 유지되고, 완료되지 않은 파일은 기록되지 않으며, 원본은 절대 변경되지 않습니다.
close-busy-close = 그래도 닫기
close-busy-keep = 계속 작업
notice-closing = 닫기 전에 진행 중인 작업을 중지하는 중…

about-title = { $app } 정보
about-version = 버전 { $version }
about-provisional = “{ $app }”은(는) 임시 작업명입니다.
about-copyright = Copyright { $years } © { $publisher }
about-author = 제작자: { $author }
about-license = Apache License 2.0에 따라 배포됩니다.
about-description = { $app }은 이미지를 로컬에서 최적화하고 변환하며 기본적으로 사본을 저장합니다.
about-section-system = 시스템
about-section-components = 구성 요소
about-version-label = 버전
about-build-release = 릴리스 빌드
about-build-debug = 디버그 빌드
about-os = 운영 체제
about-target = 빌드 대상
about-cpu = 프로세서
about-cpu-threads = { $count }개 스레드
about-memory = 메모리
about-graphics = 그래픽
about-graphics-software = 소프트웨어 렌더링
about-unknown = 알 수 없음
about-displays = 디스플레이
about-display-primary = 주 디스플레이
about-display-current = 현재 창
about-data-folder = 데이터 폴더
about-data-folder-none = 사용할 수 없음
about-ui = 인터페이스
about-decoder = JPEG 디코더
about-encoder = JPEG 인코더
about-transcoder = JPEG 무손실 트랜스코더
about-metric = 품질 지표
about-schema = 결과 스키마
about-copy = 정보 복사
about-copied = 정보를 클립보드에 복사했습니다.
about-open-data = 데이터 폴더 열기
notice-history-unavailable = 일괄 처리는 완료되었지만 로컬 기록을 업데이트하지 못했습니다: { $error }
preview-before = 원본 · { $size }
preview-after = 최적화한 사본 · { $size }
preview-after-convert = 변환한 사본 · { $size }
preview-loading = 미리보기 불러오는 중…
preview-failed = 미리보기를 표시할 수 없습니다: { $error }
preview-icon-no-picture = 이 아이콘에는 표시할 수 없는 JPEG 2000 또는 옛 형식의 그림만 있습니다.
preview-note = SDR 미리보기, 색상은 sRGB로 표시됩니다
preview-gestures = 확대/축소와 이동이 연동됩니다 · 스크롤하여 확대/축소, 드래그하여 이동
preview-slider-gestures = 스크롤하여 확대하고 드래그하여 이동 · 구분선을 드래그하여 비교
preview-slider = 슬라이더로 비교
preview-divider = 비교 구분선
quick-toggles-title = 빠른 설정
quick-toggles-hint = Ctrl을 두 번 누르거나 Esc로 닫기
preview-zoom-in = 확대
preview-zoom-out = 축소
preview-fit = 화면에 맞춤
preview-fit-hint = 사진 전체를 패널에 맞춤
preview-native = 1:1
preview-size-mismatch = 원본과 사본의 크기(해상도)가 서로 다릅니다.
preview-native-hint = 실제 크기 · 이미지 픽셀 1개를 화면 픽셀 1개로 표시
preview-zoom = { $percent }%
preview-close = 미리보기 닫기
preview-open-row = { $name }의 최적화 전후 미리보기 열기
settings-section-history = 기록
settings-history-enabled = 로컬 기록 보관 ({ $app } 사본을 인식)
settings-history-privacy = 개인 정보 보호 모드: 파일 경로를 저장하지 않음
settings-history-retention = 항목 보관 기간
settings-history-days = { $days ->
       *[other] { $days }일
    }
settings-history-forever = 무기한
settings-history-loading = 기록 불러오는 중…
settings-history-unavailable = 기록을 사용할 수 없습니다: { $error }
settings-history-empty = 기록이 비어 있습니다.
settings-history-recent = 최근 항목(최신순, 현지 시간)
settings-history-search = 파일 이름 또는 경로 검색
settings-history-matches = 결과 { $total }개 중 { $count }개 표시
action-history-load-more = 더 불러오기
settings-history-stats = { $entries ->
       *[other] 항목 { $entries }개
    }, 최적화 { $optimized }개, 총 { $saved } 절약했습니다.
action-clear-history = 기록 지우기
action-clear-history-confirm = 모든 기록을 삭제하려면 한 번 더 클릭하세요
notice-history-cleared = { $count ->
       *[other] 기록 항목 { $count }개를 삭제했습니다.
    }
action-restore-original = 원본 복원
action-restore-original-for = { $name }의 원본 복원
history-restore-title = 원본을 복원할까요?
history-restore-detail = 최적화된 { $name } 파일이 백업의 원본으로 교체됩니다.
history-restore-done = { $name }의 원본을 복원했습니다.
history-restore-failed = { $name } 파일을 복원하지 않았습니다. { $reason }
history-restore-already = 이 원본은 이미 복원되었습니다.
history-restore-replaced-again = 이 파일은 나중에 다시 교체되었습니다. 더 최근의 교체를 먼저 복원하세요.
history-restore-no-backup = 이 원본의 백업이 없습니다.
history-restore-backup-missing = 백업 파일이 없습니다.
history-restore-file-missing = 교체했던 위치에 파일이 더 이상 없습니다.
history-restore-changed = 교체한 뒤 파일이 변경되어 그대로 둡니다. 원본은 백업에 남아 있습니다.
history-restore-busy = 현재 처리가 끝날 때까지 기다리세요.

## Help menu

help-menu = 도움말
help-about = { $app } 정보
help-user-guide = 사용자 가이드
help-whats-new = 새로운 기능
help-check-updates = 업데이트 확인
help-report-issue = 문제 신고
help-ask-question = 질문하기
help-suggest = 개선 사항 또는 새 기능 제안
help-report-compatibility = HDR 또는 모션 포토 파일 신고
help-report-security = 보안 취약점 신고
help-copy-system-info = 시스템 정보 복사
help-open-settings-folder = 설정 폴더 열기
help-website = 웹사이트(GitHub)
help-donate = 후원하기
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = 압축
profile-mode-help = 적응형 압축은 최대값 이하에서 최소 SSIMULACRA2 점수를 충족하는 가장 낮은 품질을 찾습니다. 끄면 선택한 품질로 한 번 인코딩합니다.
profile-adaptive = 적응형 압축
profile-group-all = 모든 형식
profile-group-formats = 형식별 품질
profile-group-formats-help = 인코더마다 품질 척도가 달라 같은 숫자라도 결과가 다릅니다. 형식을 켜면 그 형식만의 품질을 지정할 수 있습니다. 나머지 형식은 위의 품질을 사용합니다.
profile-format-shared = 위의 품질 사용
profile-quality-range = 품질 범위
profile-quality-range-help = 위쪽 값에서 검색을 시작해 사진이 최소 점수를 충족하는 동안 품질을 낮추지만, 아래쪽 값보다 낮추지는 않습니다. 아래쪽 값이 높을수록 디테일이 더 확실히 남습니다.
profile-summary-adaptive = 적응형 · 품질 { $min }–{ $quality } · 최소 SSIMULACRA2 { $score }
profile-tip-custom-adaptive = 적응형 품질 · { $min }–{ $quality }
    서브샘플링 · { $sampling }
    테이블 · { $tables } · { $coding }
label-resize = 크기 조정
resize-none = 크기 조정 안 함
resize-none-desc = 사본은 원래 크기를 유지합니다.
resize-needs-copies = 크기 조정은 사본에만 적용됩니다. 사용하려면 원본 바꾸기를 끄세요.
resize-default-name = 크기 조정 { $count }
resize-unlimited = 제한 없음
resize-editor = 크기 조정 프로필
resize-help = 이 규칙은 사본에만 적용됩니다. 사진은 절대 확대되지 않으며, 이미 제한 안에 있는 사진은 평소대로 최적화됩니다.
resize-long-edge = 긴 변
resize-long-edge-help = 방향과 관계없이 가장 긴 변을 제한합니다. 비워 두면 제한하지 않습니다.
resize-box = 경계 상자
resize-box-help = 최대 너비와 높이입니다. 둘 다 비워 둘 수 있습니다. 방향을 고정하지 않으면 상자가 사진과 함께 회전합니다.
resize-box-width = 최대 너비
resize-box-height = 최대 높이
resize-megapixels = 메가픽셀
resize-megapixels-help = 전체 픽셀 수를 제한합니다(12 MP는 12). 비워 두면 제한하지 않습니다.
resize-aspect = 가로세로 비율
resize-aspect-help = 크기를 조정하기 전에 사진 중앙을 이 비율로 자릅니다. 원본은 사진 전체를 유지합니다.
resize-aspect-original = 원본
resize-aspect-custom = 사용자 지정
resize-orientation = 방향
resize-orientation-help = 기본적으로 비율과 상자는 사진을 따릅니다. 가로 사진에서는 4:5가 5:4가 됩니다. 입력한 그대로 적용하려면 방향을 고정하세요.
resize-fixed-orientation = 방향 고정
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = 65,535 이하의 정수 픽셀과 1,000 이하의 메가픽셀을 입력하거나 비워 두세요.
resize-invalid-aspect = 비율을 너비:높이 형식으로 입력하세요(예: 3:4).
resize-empty = 규칙을 하나 이상 설정하세요.
resize-rule-long-edge = 긴 변 ≤ { $px } px
resize-rule-width = 너비 ≤ { $px } px
resize-rule-height = 높이 ≤ { $px } px
resize-rule-box = { $width } × { $height } px 이내
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = 자르기 { $ratio }
resize-preset-web = 웹 (2560 px)
resize-preset-email = 이메일 (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12메가픽셀
resize-preset-square = 정사각형 1:1 (1080 px)
resize-preset-portrait-4-5 = 세로 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = 배경화면 16:9 (4K)
resize-preset-print-3-2 = 인쇄 3:2

## Updates

update-check-now = 업데이트 확인
update-checking = 업데이트를 확인하는 중…
update-up-to-date = { $app }이(가) 최신 버전입니다({ $version }).
update-current = 현재 버전: { $version }
update-available-title = { $app } { $version }을(를) 사용할 수 있습니다
update-badge = 업데이트 있음
update-badge-progress = 업데이트 중…
update-whats-new = 새로운 기능
update-install = 설치 후 다시 시작
update-skip = 이 버전 건너뛰기
update-later = 나중에
update-close = 닫기
update-cancel = 취소
update-retry = 다시 시도
update-release-page = 릴리스 페이지
update-downloading = 다운로드 중 { $done } / { $total }
update-installing = 설치하는 중입니다. 완료되면 { $app }이(가) 자동으로 다시 시작됩니다.
update-cancelled = 다운로드를 취소했습니다.
update-manual = 이 사본은 스스로 업데이트할 수 없습니다. 릴리스 페이지에서 { $version } 버전을 다운로드하세요.
update-admin-prompt = 패키지를 설치하려면 시스템에서 관리자 암호를 요청합니다.
update-wait-batch = 업데이트하기 전에 진행 중인 최적화를 마치거나 중지하세요.
update-error-network = GitHub에 연결할 수 없습니다. 연결을 확인하고 나중에 다시 시도하세요.
update-error-unsupported = 이 사본은 스스로 업데이트할 수 없습니다. 릴리스 페이지에서 새 버전을 다운로드하세요.
update-error-checksum = 다운로드를 확인할 수 없어 설치하지 않았습니다.
update-error-not-writable = { $path }에 쓸 수 없습니다. { $app }을(를) 쓰기 가능한 폴더로 옮기거나 릴리스 페이지에서 업데이트하세요.
update-error-elevation = 관리자 권한이 필요하지만 암호를 요청할 방법이 없습니다. 릴리스 페이지에서 패키지를 설치하세요.
update-error-install = 설치에 실패했습니다({ $detail }). 현재 버전은 변경되지 않았습니다.
profile-formats =
    품질과 적응형 탐색은 AVIF, HEIC, JPEG, 손실 JPEG XL, 손실 WebP에 적용됩니다.
    GIF, 무손실 JPEG XL, ICNS, ICO, PNG, TIFF, 무손실 WebP는 무손실로 유지됩니다.
    SVG는 무손실에서 정확하게 유지되며, 다른 프로필은 숫자를 반올림할 수 있습니다.

nav-convert = 변환
convert-files = 변환할 파일 ({ $count })
convert-drop-hint = 원본을 보존하면서 이미지를 다른 형식으로 변환합니다.
convert-status-running = 변환 중…
convert-status-done = 변환 완료
convert-output-required = 변환하기 전에 출력 폴더를 선택하세요.
convert-copy-queue-files = ‘{ nav-queue }’에서 파일 복사
convert-use-queue-quality = ‘{ nav-queue }’ 프로필 사용
convert-retry-skipped = 건너뛴 파일 다시 시도
convert-retry-skipped-tooltip = 건너뛴 파일을 변환 목록으로 되돌립니다({ $count }개)
convert-discard-hdr = HDR을 SDR로 변환
convert-drop-unknown-metadata = 인식할 수 없는 메타데이터 제거
convert-drop-unknown-metadata-hint = 사진을 건너뛰는 대신 카메라 전용 데이터 등 인식할 수 없는 메타데이터를 제거합니다. 이미지 뒤의 데이터는 계속 건너뜁니다.
convert-only-smaller = 더 작은 파일만 유지
convert-only-smaller-hint = 원본보다 작지 않거나 최소 점수에 못 미치는 사본을 건너뜁니다. 끄면 모든 사진을 변환하며, 점수에 도달할 수 없으면 최고 품질로 변환합니다.
convert-replace-transparency = 투명 영역을 색으로 채우기
convert-background-colour = 배경색
convert-same-folder = 같은 폴더
convert-another-folder = 다른 폴더
convert-heic-unavailable = HEIC를 사용하려면 Windows에서는 HEIF 이미지 확장 및 HEVC 비디오 확장, macOS에서는 ImageIO, Linux에서는 libde265와 x265를 갖춘 libheif가 필요합니다.
settings-format-heic = HEIC
settings-format-auto = 자동(가장 작게)
convert-auto-hint = 이미지와 투명도를 유지할 수 있는 호환 형식을 시도해 가장 작은 사본을 저장합니다. 자동 선택은 단일 형식을 선택할 때보다 시간이 더 걸립니다.
convert-gif-hint = GIF는 프레임당 최대 256색이며 완전히 투명하거나 불투명한 픽셀을 지원합니다. 반투명에는 배경색이 필요합니다. XMP는 유지됩니다. EXIF가 있는 파일에는 ‘{ settings-strip-metadata }’을(를) 켜세요.
convert-target-format = 대상 형식
convert-target-format-hint =
    복사본의 파일 형식입니다. 형식별 용도:
    자동: 이미지에 맞는 형식 중 가장 작은 복사본.
    AVIF: 웹용 작은 사진.
    BMP: 오래된 Windows 프로그램용. 압축하지 않아 크기가 큽니다.
    GIF: 간단한 그래픽과 애니메이션, 최대 256색.
    HEIC: Apple 기기용 사진.
    ICNS: macOS 앱과 폴더용 아이콘.
    ICO: 프로그램, 웹사이트, 바로 가기용 아이콘.
    JPEG: 어디서나 열리는 사진.
    JPEG XL: 크기 대비 최고 화질. 아직 지원하는 앱이 적습니다.
    PNG: 스크린샷, 로고, 투명도를 손실 없이.
    TIFF: 인쇄, 편집, 보관용. 손실 없음.
    WebP: 웹 페이지용. 투명도와 GIF 및 APNG 애니메이션을 지원합니다.
convert-profile = 프로필
convert-profile-hint = ‘{ nav-queue }’에서와 같은 프로필이며 사용자 지정 프로필도 포함됩니다. 각 사본은 프로필의 최소 SSIMULACRA2 점수를 넘는 가장 작은 파일로 저장됩니다. 약 90점 이상은 차이를 알아보기 어렵고, 70점은 보통 크기에서 보기 좋습니다. 사용자 지정 프로필은 품질(또는 탐색 범위)도 정하며, JPEG 설정은 JPEG 사본에 적용됩니다. 무손실은 지원하는 형식에서 모든 픽셀을 유지합니다.
convert-quality-range = 적응형 품질 · { $low }–{ $high }
convert-png-lossless = PNG는 항상 무손실입니다. GIF와 WebP 애니메이션을 원래 크기와 픽셀 그대로 APNG로 변환합니다.
convert-tiff-lossless = TIFF는 항상 무손실입니다.
convert-bmp-lossless = BMP는 압축하지 않은 8비트 RGB를 사용하며 투명도를 유지할 수 있습니다.
convert-ico-hint = 아이콘에는 256, 128, 64, 48, 32, 24, 16 중 이미지가 충분히 큰 크기가 모두 들어갑니다. 정사각형이 아닌 이미지는 투명한 정사각형 가운데에 배치합니다. EXIF나 XMP가 있는 파일은 ‘{ settings-strip-metadata }’를 켜세요.
convert-icns-hint = 아이콘에는 16, 32, 64, 128, 256, 512, 1024 중 이미지가 충분히 큰 크기가 Retina 화면용 항목과 함께 모두 들어갑니다. 정사각형이 아닌 이미지는 투명한 정사각형 가운데에 배치합니다. EXIF나 XMP가 있는 파일은 ‘{ settings-strip-metadata }’를 켜세요.
convert-svg-hint = SVG 파일은 크기 조정 설정에 따른 크기로 그려지며 확대될 수 있습니다. 텍스트는 이 컴퓨터에 설치된 글꼴을 사용하며, 필요한 글꼴이 없는 파일은 건너뜁니다. 크기를 지정하지 않으면 Windows 아이콘은 긴 쪽 256픽셀, macOS 아이콘은 1024픽셀로 그려집니다.
convert-alpha-hint = 투명 영역이 있는 이미지는 건너뜁니다.
convert-discard-hdr-hint = 지원되는 Ultra HDR JPEG 및 Apple HEIF 게인 맵 사진의 SDR 기본 이미지를 사용하고 게인 맵을 버립니다. 끄면 이러한 사진은 건너뜁니다.
convert-replace-transparency-hint = 투명한 영역을 선택한 색으로 채워 사본을 완전히 불투명하게 만듭니다. 끄면 대상 형식이 지원하는 경우 투명도를 유지하고, 그렇지 않으면 이미지를 건너뜁니다.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = EXIF와 XMP(카메라, 날짜, 위치 정보)를 사본에서 제외합니다. 색 프로필은 유지되며 방향은 이미 픽셀에 적용됩니다.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = 사본에서 촬영 장소를 제거하고 다른 메타데이터는 유지합니다. 위치를 안전하게 제거할 수 없는 사진은 건너뜁니다. 설명이나 키워드 같은 텍스트는 확인하지 않습니다.
convert-comment = { settings-optimization-comment }
convert-comment-hint = JPEG, PNG, GIF 사본에 { $app }(으)로 변환했다는 짧은 주석(버전, 대상 형식, 크기 포함)을 추가합니다. 변환된 사본을 식별하는 데 도움이 되며, 다른 도구에서도 활용할 수 있습니다. 주석은 약 60바이트입니다. WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO, ICNS 사본에는 추가되지 않습니다.

statistics-conversions = 형식 변환
statistics-conversions-none = 아직 형식을 변환한 파일이 없습니다.
statistics-converted-files = 변환된 파일 수
statistics-conversions-size = 변환 전 → 변환 후 크기
statistics-conversions-change = 크기 변화
settings-section-watched = 감시 폴더
watch-description = { $app }이 실행 중이면 창을 최소화하거나 트레이에 숨겨도 새 이미지를 최적화합니다. 폴더마다 출력 폴더에 사본을 저장하거나 원본을 교체할 수 있습니다.
watch-enable-path = { $path } 감시
watch-off = 감시 꺼짐
watch-active = 새 이미지 대기 중
watch-paused = 감시 일시 정지됨
watch-waiting = 현재 일괄 작업이 끝나기를 기다리는 중
watch-starting = 폴더 감시 시작 중…
watch-folder-unavailable = 폴더를 사용할 수 없음
watch-folders-required = 감시를 시작하려면 폴더를 추가하세요.
watch-output-required = 감시를 시작하기 전에 출력 폴더를 선택하세요.
watch-output-unavailable = 출력 폴더를 사용할 수 없습니다.
watch-output-contains-source = 출력 폴더는 감시 폴더와 같거나 감시 폴더를 포함할 수 없습니다.
watch-output-changed = 출력 폴더의 위치가 바뀌었습니다. 설정에서 다시 선택하세요.
watch-start-failed = 폴더 감시를 시작할 수 없습니다. 폴더에 접근할 수 있는지 확인하세요.
watch-source-folders = 감시할 폴더
watch-output-folder = 감시 이미지 출력 폴더
watch-recursive = 하위 폴더 포함
watch-initial = 폴더에 이미 있는 이미지도 처리
watch-remove-path = 감시 폴더 { $path } 제거
watch-open-path = 감시 폴더 { $path } 열기
watch-open-output = 출력 폴더 { $path } 열기
watch-edit-path = 감시 폴더 { $path } 편집
watch-editor = 감시 폴더
watch-editor-new = 감시 폴더 추가
watch-editor-help = 이 설정은 이 폴더에만 적용되며 최적화 설정을 기본값으로 시작합니다.
watch-formats-all = 모두 선택
watch-formats-none = 모두 해제
watch-format-disabled = 설정에서 꺼져 있습니다.
watch-formats-empty = 설정에서 켜진 형식을 선택할 때까지 이 폴더의 파일은 처리되지 않습니다.
watch-source-no-backup = SVG, ICO, ICNS는 원본 작업 파일인 경우가 많습니다. 여기서 덮어쓰면 백업이 남지 않습니다.
watch-replace-hint = 최적화한 파일이 더 작으면 새 이미지를 교체합니다. 교체하기 전에 백업을 저장합니다.
watch-replace-no-backup = 최적화한 파일이 더 작으면 새 이미지를 묻지 않고 교체합니다. 되돌릴 수 없습니다.
watch-replace-unavailable = 교체 기록을 사용할 수 없습니다. 원본은 변경되지 않았습니다.
watch-save = 저장
watch-remove-title = 이 폴더의 감시를 중지할까요?
watch-remove-note = { $path } 및 해당 설정이 목록에서 제거됩니다. 파일은 삭제되지 않습니다.
watch-cancel-batch = 현재 일괄 작업 취소
watch-indicator = 감시 폴더 · { $state } · { $count }개 처리
watch-recent = 최근 결과
watch-no-results = 이번 세션에서 감시 폴더의 이미지를 아직 처리하지 않았습니다.
compare-formats = 형식 비교
compare-close = 비교 닫기
compare-profile = 변환 프로필
compare-waiting = 감시 폴더의 일괄 작업이 끝나기를 기다리는 중…
compare-reading = 원본을 읽는 중…
compare-original = 원본
compare-original-format = 원본 형식
compare-picture = 원본 이미지: { $name }
compare-queued = 대기 중
compare-running = 변환 중…
compare-column-size = 대상 크기
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, 오름차순 정렬
       *[descending] { $label }, 내림차순 정렬
    }
compare-saving =
    { $direction ->
        [larger] { $change } 증가
        [smaller] { $change } 감소
       *[same] 같은 크기
    }
compare-exact = 픽셀 일치
compare-below-target = 목표 점수 { $score } 미만
compare-heic-colour-warning = 다른 앱에서는 색상이 다르게 보일 수 있습니다
compare-smallest = 가장 작은 사본
compare-preview = 미리 보기
compare-preview-format = { $format } 미리 보기
compare-preview-unavailable = 미리 보기용 이미지를 디코딩할 수 없습니다.
compare-use-format = 이 형식으로 변환
compare-convert-format = { $format }(으)로 변환
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = { $app } 열기
tray-watch = 폴더 감시
tray-quit = { $app } 종료
