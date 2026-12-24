queue-title = Fila de otimização ({ $count })
queue-discovering = A procurar fotografias…
queue-pending = A aguardar início · { $count }
queue-empty = Ainda não há fotografias.
queue-col-file = Ficheiro
queue-col-format = Formato
queue-col-type = Tipo
queue-col-size = Antes / Depois
queue-col-status = Estado
queue-progress = { $total ->
        [one] { $done } de { $total } concluído
       *[other] { $done } de { $total } concluídos
    }

status-discovered = Em espera
status-optimizing = A otimizar…
status-optimized = Poupou { $percent } ({ $saved })
status-would-optimize = Pouparia { $percent } ({ $saved })
status-larger = { $percent } maior
convert-status-larger = Convertida · { $percent } maior
status-skipped = Ignorado
status-failed = Falhou
status-cancelled = Cancelado

badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Movimento

queue-search = Procurar ficheiros
queue-no-match = Nenhum ficheiro corresponde à pesquisa ou ao filtro.
queue-filter-all = Todos
queue-filter-active = Em curso
queue-filter-optimized = Otimizados
queue-filter-skipped = Ignorados
queue-filter-failed = Com falha
history-filter-converted = Convertidos
history-filter-resized = Redimensionados
queue-sort-added = Adição
queue-sort-name = Nome
queue-sort-format = Formato
queue-sort-size = Tamanho
queue-sort-savings = Poupança
queue-selected =
    { $count ->
        [one] { $count } ficheiro selecionado
       *[other] { $count } ficheiros selecionados
    }
action-retry = Tentar novamente
action-remove = Remover da lista
remove-confirm-title = Remover da lista?
remove-confirm-queue =
    { $count ->
        [one] Tem a certeza de que quer remover a imagem selecionada da fila?
       *[other] Tem a certeza de que quer remover as { $count } imagens selecionadas da fila?
    }
remove-confirm-convert =
    { $count ->
        [one] Tem a certeza de que quer remover a imagem selecionada da lista de conversão?
       *[other] Tem a certeza de que quer remover as { $count } imagens selecionadas da lista de conversão?
    }
remove-confirm-note = Os ficheiros no disco não são alterados.
action-show-in-folder = Mostrar na pasta
action-copy-path = Copiar caminho
action-clear-selection = Limpar seleção
notice-queue-restored =
    { $count ->
        [one] Foi restaurado { $count } item da última sessão. Comece quando quiser.
       *[other] Foram restaurados { $count } itens da última sessão. Comece quando quiser.
    }
action-open-default = Abrir no programa predefinido
badge-resized = { $width } × { $height }
badge-not-resized = Não redimensionada
queue-not-resized = Não redimensionada: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Sem perdas
queue-compression = Qualidade { $quality } · pontuação SSIMULACRA2 { $score }
queue-compression-lossless = Sem perdas: os mesmos píxeis, ficheiro mais pequeno
