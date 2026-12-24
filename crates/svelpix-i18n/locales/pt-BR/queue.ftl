queue-title = Fila de otimização ({ $count })
queue-discovering = Procurando fotos…
queue-pending = Aguardando início · { $count }
queue-empty = Ainda não há fotos.
queue-col-file = Arquivo
queue-col-format = Formato
queue-col-type = Tipo
queue-col-size = Antes / Depois
queue-col-status = Estado
queue-progress = { $total ->
        [one] { $done } de { $total } concluído
       *[other] { $done } de { $total } concluídos
    }
status-discovered = Em espera
status-optimizing = Otimizando…
status-optimized = Economizou { $percent } ({ $saved })
status-would-optimize = Economizaria { $percent } ({ $saved })
status-larger = { $percent } maior
convert-status-larger = Convertida · { $percent } maior
status-skipped = Ignorado
status-failed = Falhou
status-cancelled = Cancelado
badge-hdr = HDR
badge-hdr-sdr = HDR → SDR
badge-motion = Movimento

queue-search = Pesquisar arquivos
queue-no-match = Nenhum arquivo corresponde à pesquisa ou ao filtro.
queue-filter-all = Todos
queue-filter-active = Em andamento
queue-filter-optimized = Otimizados
queue-filter-skipped = Ignorados
queue-filter-failed = Com falha
history-filter-converted = Convertidos
history-filter-resized = Redimensionados
queue-sort-added = Adição
queue-sort-name = Nome
queue-sort-format = Formato
queue-sort-size = Tamanho
queue-sort-savings = Economia
queue-selected =
    { $count ->
        [one] { $count } arquivo selecionado
       *[other] { $count } arquivos selecionados
    }
action-retry = Tentar novamente
action-remove = Remover da lista
remove-confirm-title = Remover da lista?
remove-confirm-queue =
    { $count ->
        [one] Tem certeza de que deseja remover a imagem selecionada da fila?
       *[other] Tem certeza de que deseja remover as { $count } imagens selecionadas da fila?
    }
remove-confirm-convert =
    { $count ->
        [one] Tem certeza de que deseja remover a imagem selecionada da lista de conversão?
       *[other] Tem certeza de que deseja remover as { $count } imagens selecionadas da lista de conversão?
    }
remove-confirm-note = Os arquivos no disco não são alterados.
action-show-in-folder = Mostrar na pasta
action-copy-path = Copiar caminho
action-clear-selection = Limpar seleção
notice-queue-restored =
    { $count ->
        [one] { $count } item da última sessão foi restaurado. Comece quando quiser.
       *[other] { $count } itens da última sessão foram restaurados. Comece quando quiser.
    }
action-open-default = Abrir no aplicativo padrão
badge-resized = { $width } × { $height }
badge-not-resized = Não redimensionada
queue-not-resized = Não redimensionada: { $reason }
badge-quality = Q{ $quality }
badge-lossless = Sem perdas
queue-compression = Qualidade { $quality } · pontuação SSIMULACRA2 { $score }
queue-compression-lossless = Sem perdas: os mesmos pixels, arquivo menor
