queue-title = 최적화 대기열 ({ $count })
queue-discovering = 사진을 찾는 중…
queue-pending = 시작 대기 중 · { $count }
queue-empty = 아직 사진이 없습니다.
queue-col-file = 파일
queue-col-format = 형식
queue-col-type = 형식
queue-col-size = 처리 전 / 후
queue-col-status = 상태
queue-progress = { $total }개 중 { $done }개 완료

status-discovered = 대기 중
status-optimizing = 최적화하는 중…
status-optimized = { $percent } 절약({ $saved })
status-would-optimize = { $percent } 절약 예상({ $saved })
status-larger = { $percent } 증가
convert-status-larger = 변환 완료 · { $percent } 증가
status-skipped = 건너뜀
status-failed = 실패
status-cancelled = 취소됨

badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = 모션

queue-search = 파일 검색
queue-no-match = 검색어나 필터와 일치하는 파일이 없습니다.
queue-filter-all = 전체
queue-filter-active = 진행 중
queue-filter-optimized = 최적화됨
queue-filter-skipped = 건너뜀
queue-filter-failed = 실패
history-filter-converted = 변환됨
history-filter-resized = 크기 조정됨
queue-sort-added = 추가순
queue-sort-name = 이름
queue-sort-format = 형식
queue-sort-size = 크기
queue-sort-savings = 절감량
queue-selected =
    { $count ->
       *[other] 파일 { $count }개 선택됨
    }
action-retry = 다시 시도
action-remove = 목록에서 제거
remove-confirm-title = 목록에서 제거할까요?
remove-confirm-queue = 선택한 이미지 { $count }개를 대기열에서 제거하시겠습니까?
remove-confirm-convert = 선택한 이미지 { $count }개를 변환 목록에서 제거하시겠습니까?
remove-confirm-note = 디스크의 파일은 변경되지 않습니다.
action-show-in-folder = 폴더에서 보기
action-copy-path = 경로 복사
action-clear-selection = 선택 해제
notice-queue-restored =
    { $count ->
       *[other] 지난 세션의 항목 { $count }개를 복원했습니다. 준비되면 시작하세요.
    }
action-open-default = 기본 앱으로 열기
badge-resized = { $width } × { $height }
badge-not-resized = 크기 조정 안 됨
queue-not-resized = 크기 조정 안 됨: { $reason }
badge-quality = Q{ $quality }
badge-lossless = 무손실
queue-compression = 품질 { $quality } · SSIMULACRA2 점수 { $score }
queue-compression-lossless = 무손실: 같은 픽셀, 더 작은 파일
