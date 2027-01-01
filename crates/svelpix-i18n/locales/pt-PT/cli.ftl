cli-result-optimized = otimizado { $before } → { $after } (−{ $percent })
cli-result-would-optimize = seria otimizado { $before } → { $after } (−{ $percent })
cli-result-skipped = ignorado: { $reason }
cli-result-failed = falhou: { $reason }
cli-result-cancelled = cancelado
cli-summary =
    { $processed ->
        [one] { $processed } ficheiro processado
       *[other] { $processed } ficheiros processados
    }: { $optimized } { $optimized ->
        [one] otimizado
       *[other] otimizados
    }, { $skipped } { $skipped ->
        [one] ignorado
       *[other] ignorados
    }, { $failed } com falha.
cli-saved = Poupou { $saved } de { $original } ({ $percent }).
cli-would-save = Pouparia { $saved } de { $original } ({ $percent }).
cli-output-required = É necessária uma pasta de saída (use --output), exceto com --dry-run.
cli-inspect-format = Formato
cli-inspect-dimensions = Dimensões
cli-inspect-hdr = Mapa de ganho HDR
cli-inspect-motion = Fotografia em movimento
cli-inspect-optimizable = Pode otimizar
cli-yes = sim
cli-no = não
cli-inspect-components = { $count ->
        [one] { $count } componente
       *[other] { $count } componentes
    }
jpeg-coding-baseline = linha de base
jpeg-coding-extended-sequential = sequencial estendido
jpeg-coding-progressive = progressivo
jpeg-coding-lossless = sem perdas
jpeg-coding-hierarchical = hierárquico
jpeg-coding-arithmetic-sequential = aritmético sequencial
jpeg-coding-arithmetic-progressive = aritmético progressivo
jpeg-coding-arithmetic-lossless = aritmético sem perdas
cli-inspect-quality = Qualidade de origem (estimativa)
cli-inspect-quality-exact = { $quality } (tabelas padrão)
cli-inspect-quality-approx = cerca de { $quality } (tabelas personalizadas)
cli-history-unavailable = O histórico local não está disponível: { $error }
cli-history-empty = O histórico local está vazio.
cli-history-stats = { $entries ->
        [one] { $entries } registo
       *[other] { $entries } registos
    }: { $optimized ->
        [one] { $optimized } otimizado
       *[other] { $optimized } otimizados
    }, { $skipped ->
        [one] { $skipped } ignorado
       *[other] { $skipped } ignorados
    }, { $failed ->
        [one] { $failed } falhado
       *[other] { $failed } falhados
    }. Poupou { $saved } de { $original }.
cli-history-cleared = { $count ->
        [one] { $count } registo do histórico eliminado.
       *[other] { $count } registos do histórico eliminados.
    }
history-status-optimized = otimizado
history-status-converted = convertido
history-status-resized = redimensionado
history-status-skipped = ignorado
history-status-failed = falhado
history-status-cancelled = cancelado

## Ajuda da linha de comandos (`--help`). Nomes de argumentos, `[OPTIONS]`,
## `[default: …]` e `[possible values: …]` são sintaxe do clap e ficam como estão.
cli-help-heading-usage = Utilização:
cli-help-heading-arguments = Argumentos
cli-help-heading-options = Opções
cli-help-heading-commands = Comandos
cli-help-value-command = COMANDO
cli-help-flag-help = Mostrar a ajuda
cli-help-flag-version = Mostrar a versão
cli-help-subcommand-help = Mostrar esta mensagem ou a ajuda do(s) subcomando(s) indicado(s)
cli-help-arg-language = Idioma do texto para pessoas: `system` ou uma etiqueta BCP 47 (p. ex. `pt-PT`).
cli-help-inspect = Inspeção só de leitura do formato, dos sinais HDR/movimento e da possibilidade de otimizar.
cli-help-inspect-arg-paths = Ficheiros a inspecionar.
cli-help-inspect-arg-json = Escrever JSON com versão.
cli-help-optimize = Otimizar fotografias para outra pasta ou substituir os originais com --replace.
cli-help-optimize-arg-paths = Ficheiros e/ou pastas.
cli-help-optimize-arg-output = Pasta de saída (obrigatória exceto com --dry-run ou --replace). A estrutura relativa de pastas é preservada.
cli-help-optimize-arg-profile = Perfil de otimização: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil guardado na aplicação.
cli-help-optimize-arg-recursive = Incluir subpastas (predefinição).
cli-help-optimize-arg-no_recursive = Não incluir subpastas.
cli-help-optimize-arg-dry_run = Avaliar candidatos em memória; não escrever nada.
cli-help-optimize-arg-no_clobber_fail = Falhar em vez de mudar o nome quando um ficheiro de saída já existe.
cli-help-optimize-arg-json = Escrever um documento JSON com versão no fim.
cli-help-optimize-arg-jsonl = Emitir JSON Lines: um resultado por ficheiro e depois uma linha de resumo.
cli-help-optimize-arg-workers = Threads de trabalho (0 = automático).
cli-help-optimize-arg-quiet = Mostrar só o resumo.
cli-help-optimize-arg-no_history = Não ler nem escrever o histórico local nesta execução.
cli-help-optimize-arg-max_size = Tamanho máximo da cópia, como 500KB ou 2MB. As cópias ainda maiores são codificadas com menor qualidade até caberem. Incompatível com --replace.
cli-help-optimize-arg-name = Sufixo das cópias, como -web, ou o nome completo quando contém {"{name}"}. Também {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. A extensão é acrescentada.
cli-help-optimize-arg-unsigned_copies = Criar cópias sem assinatura, omitindo as credenciais de conteúdo C2PA (assinaturas) suportadas. Incompatível com --replace.
cli-help-optimize-arg-unsigned_in_place = Com --replace: omite as credenciais de conteúdo C2PA (assinaturas) suportadas nos originais substituídos. Só uma cópia de segurança mantém o ficheiro assinado.
cli-help-optimize-arg-memory_budget_mib = Memória de trabalho que todas as threads de trabalho podem usar ao mesmo tempo, em MiB (predefinição 8192). As fotografias grandes são então processadas com menos ficheiros em paralelo; uma fotografia que precise de mais do que todo o orçamento é ignorada com RESOURCE_LIMIT.
cli-help-history = Histórico local de otimização (estatísticas, registos recentes, eliminação).
cli-help-history-stats = Totais de todo o histórico local.
cli-help-history-stats-arg-json = Escrever JSON com versão.
cli-help-history-list = Registos mais recentes, primeiro os mais novos.
cli-help-history-list-arg-limit = Número de registos (no máximo 10000).
cli-help-history-list-arg-json = Escrever JSON com versão.
cli-help-history-clear = Eliminar todos os registos do histórico.
cli-help-mcp = Servidor local do Model Context Protocol.
cli-help-mcp-serve = Servir MCP por stdio. Por predefinição, o acesso é recusado.
cli-help-mcp-serve-arg-allow_read_all = Permitir a leitura de qualquer caminho de entrada.
cli-help-mcp-serve-arg-allow_replace = Permitir a substituição explícita de originais autorizados com cópia de segurança.
cli-help-mcp-serve-arg-stdio = Usar o transporte stdio (obrigatório; não existe nenhum servidor de rede).
cli-help-mcp-serve-arg-allow_read = Pasta que o servidor pode ler (repetível). Predefinição: nenhuma (tudo negado).
cli-help-mcp-serve-arg-allow_write = Pasta onde as cópias otimizadas podem ser escritas (repetível). Predefinição: nenhuma.

## Substituição no local e respetivo diário.
cli-help-optimize-arg-replace = Substituir os originais no local (requer --yes). É guardada uma cópia de segurança verificada de cada original, exceto com --no-backup.
cli-help-optimize-arg-no_backup = Com --replace: não guardar cópias de segurança dos originais.
cli-help-optimize-arg-yes = Confirmar --replace nesta execução.
cli-help-journal = Diário das substituições no local: listar, recuperar, repor, limpar cópias de segurança.
cli-help-journal-list = Substituições no local mais recentes, primeiro as mais novas.
cli-help-journal-list-arg-limit = Número de registos.
cli-help-journal-list-arg-json = Escrever JSON com versão.
cli-help-journal-recover = Resolver substituições interrompidas por uma falha ou corte de energia.
cli-help-journal-restore = Repor o original guardado na cópia de segurança de uma substituição.
cli-help-journal-restore-arg-id = Número do registo no diário (ver `journal list`).
cli-help-journal-prune = Apagar as cópias de segurança de substituições concluídas com mais de um número de dias.
cli-help-journal-prune-arg-older_than_days = Idade mínima em dias (0 = todas as substituições concluídas).
cli-help-journal-prune-arg-yes = Confirmar que as cópias de segurança são apagadas.
cli-help-journal-prune-arg-json = Escrever JSON com versão.
cli-replace-needs-yes = --replace altera os seus ficheiros originais. Acrescente --yes para confirmar (as cópias de segurança continuam ativas, exceto com --no-backup) ou use --output para escrever cópias.
cli-replace-unavailable = A substituição no local não está disponível: { $error }
cli-result-replaced = substituído no local { $before } → { $after } (−{ $percent })
cli-result-backup = cópia de segurança: { $path }
cli-journal-recovered =
    { $count ->
        [one] Foi resolvida { $count } substituição interrompida.
       *[other] Foram resolvidas { $count } substituições interrompidas.
    }
cli-journal-empty = Não há substituições no local registadas.
cli-journal-nothing-to-recover = Nada para recuperar.
cli-journal-restored = Registo n.º { $id } reposto: { $path }
cli-journal-restore-failed = Não foi possível repor: { $error }
cli-journal-prune-needs-yes = A limpeza apaga definitivamente as cópias de segurança dos originais substituídos. Acrescente --yes para confirmar.
cli-journal-pruned =
    { $count ->
        [one] Foi apagada { $count } cópia de segurança ({ $size }).
       *[other] Foram apagadas { $count } cópias de segurança ({ $size }).
    }
cli-journal-prune-kept =
    { $count ->
        [one] Foi mantida { $count } cópia de segurança que já não corresponde ao original: { $ids }
       *[other] Foram mantidas { $count } cópias de segurança que já não correspondem aos originais: { $ids }
    }
journal-state-prepared = preparado
journal-state-backed-up = cópia feita
journal-state-staged = preparado para substituir
journal-state-committing = a substituir
journal-state-committed = substituído
journal-state-rolled-back = revertido
journal-state-needs-attention = REQUER ATENÇÃO
journal-state-restored = reposto

## Diagnóstico, exportação, validação, benchmark e pastas vigiadas.
cli-help-arg-verbose = Mensagens de diagnóstico no stderr (sem caminhos nem metadados das imagens).
cli-help-common-arg-workers = Número máximo de threads de trabalho (0 = definido por --resource-mode).
cli-help-common-arg-disable_format = Ignore ficheiros de origem neste formato. Pode repetir esta opção.
cli-help-validate-arg-strip_metadata = Verificar se os metadados removíveis foram retirados e se a orientação de visualização e o perfil de cor foram preservados.
cli-help-common-arg-resource_mode = Distribuição do trabalho: quiet (menos threads), balanced ou maximum (todos os processadores).
cli-help-common-arg-memory_budget_mib = Memória de trabalho que todas as threads podem usar em simultâneo, em MiB (predefinição 8192).
cli-help-common-arg-exclude = Ignorar ficheiros que correspondam a um padrão (repetível). Use *, ** e ?; um padrão com / corresponde ao caminho dentro da pasta adicionada.
cli-help-common-arg-min_savings_percent = Poupança mínima, em percentagem, para manter um ficheiro (predefinição 1).
cli-help-common-arg-min_savings_kib = Poupança mínima, em KiB, para manter um ficheiro (predefinição 0).
cli-help-common-arg-csv = Escrever também um relatório CSV de todos os ficheiros neste caminho.
cli-help-common-arg-quiet = Mostrar apenas o resumo.
cli-help-export = Guarda cópias redimensionadas ou convertidas numa pasta separada.
cli-help-export-arg-paths = Ficheiros e/ou pastas.
cli-help-export-arg-output = Pasta de saída (obrigatória). A estrutura relativa de pastas é mantida.
cli-help-export-arg-preset = Predefinição de exportação: web (2560 px), email (1600 px), original-size ou custom.
cli-help-export-arg-format = Converte para JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO ou ICNS. Use auto para guardar a cópia mais pequena, excluindo TIFF, BMP, ICO e ICNS. Omita esta opção para manter o formato original. Os ficheiros SVG são desenhados no tamanho pedido, que pode ser maior do que o documento. Sem tamanho definido, um ícone do Windows é desenhado com 256 píxeis no lado maior e um do macOS com 1024.
cli-help-export-arg-lossless = Exige conversão sem perdas. Disponível para PNG, WebP, JPEG XL, TIFF, BMP, ICO e ICNS. Para imagens estáticas, com auto, só são experimentados PNG, WebP e JPEG XL. Também é possível gerar GIF animado se os píxeis forem preservados.
cli-help-export-arg-max_width = Largura máxima em píxeis (0 = sem limite). Nunca amplia.
cli-help-export-arg-max_height = Altura máxima em píxeis (0 = sem limite). Nunca amplia.
cli-help-export-arg-min_score = Pontuação SSIMULACRA2 mínima da codificação face à imagem redimensionada (50–100).
cli-help-export-arg-no_recursive = Não percorrer subpastas.
cli-help-export-arg-max_size = Tamanho máximo da cópia, como 500KB ou 2MB. A qualidade é reduzida até a cópia caber; as dimensões não.
cli-help-export-arg-name = Sufixo das cópias, como -web, ou o nome completo quando contém {"{name}"}. Também {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. A extensão é acrescentada.
cli-help-export-arg-dry_run = Avaliar em memória; não escrever nada.
cli-help-export-arg-json = Imprimir um único documento JSON com versão no fim.
cli-help-export-arg-jsonl = Transmitir JSON Lines: um resultado por ficheiro e depois uma linha de resumo.
cli-help-validate = Comparar um candidato otimizado com o original segundo um perfil. Código de saída 3 quando a validação falha.
cli-help-validate-arg-original = Ficheiro original.
cli-help-validate-arg-candidate = Candidato a comparar com o original.
cli-help-validate-arg-profile = Perfil cujos limiares se aplicam: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil guardado na aplicação.
cli-help-validate-arg-unsigned_copies = Aceitar um candidato sem a credencial de conteúdo C2PA (assinatura) do original.
cli-help-validate-arg-json = Imprimir JSON com versão.
cli-help-benchmark = Medir poupanças, pontuações e velocidade num conjunto de fotografias sem escrever imagens.
cli-help-benchmark-arg-paths = Pastas ou ficheiros a medir (nunca modificados).
cli-help-benchmark-arg-output = Pasta para benchmark.json e benchmark.csv.
cli-help-benchmark-arg-profile = Perfil a medir: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil guardado na aplicação.
cli-help-watch = Otimizar fotografias à medida que chegam às pastas vigiadas, para uma pasta de saída separada.
cli-help-watch-arg-paths = Pastas a vigiar.
cli-help-watch-arg-output = Pasta de saída das cópias otimizadas (os originais nunca são substituídos).
cli-help-watch-arg-profile = Perfil de otimização: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil guardado na aplicação.
cli-help-watch-arg-no_recursive = Não vigiar subpastas.
cli-help-watch-arg-settle_ms = Milissegundos que um ficheiro tem de ficar inalterado antes de ser otimizado.
cli-help-watch-arg-initial_scan = Otimizar também as fotografias que já estão nas pastas quando a vigilância começa.
cli-help-watch-arg-stop_after_secs = Parar após este número de segundos (0 = até ser interrompido).
cli-help-watch-arg-jsonl = Imprimir JSON Lines (um resultado por ficheiro).
cli-result-exported = exportado { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = seria exportado { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } ficheiro processado
       *[other] { $processed } ficheiros processados
    }: { $exported } exportados, { $skipped } ignorados, { $failed } com falha. Exportado { $output } a partir de { $original }.
cli-export-format-unsupported = A exportação para { $format } não está disponível nesta versão.
cli-exclude-invalid = Os padrões de exclusão não podem estar vazios e não podem ter mais de 256 caracteres.
cli-csv-failed = Não foi possível escrever o relatório CSV: { $error }
cli-validate-read-failed = Não foi possível ler os ficheiros: { $error }
cli-validate-passed = Validação aprovada.
cli-validate-failed = A validação falhou: { $reason }
cli-validate-secondary = Métrica secundária (informativa) { $metric }: { $value }
cli-check-passed = { "[" }aprovado]
cli-check-failed = { "[" }FALHOU]
cli-check-not-applicable = { "[" }n/a]
cli-check-not-evaluated = { "[" }não avaliado]
cli-benchmark-done =
    { $count ->
        [one] { $count } ficheiro medido
       *[other] { $count } ficheiros medidos
    }: pouparia { $saved } de { $original }, { $rate } ficheiros por minuto. Relatório: { $path }
cli-watch-started =
    { $count ->
        [one] A vigiar { $count } pasta. As cópias otimizadas vão para { $output }. Prima Ctrl+C para parar.
       *[other] A vigiar { $count } pastas. As cópias otimizadas vão para { $output }. Prima Ctrl+C para parar.
    }

cli-help-export-arg-resize = Regras de redimensionamento incluídas: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 ou print-3-2. Substitui o tamanho da predefinição; --max-width e --max-height continuam a aplicar-se.
cli-help-export-arg-long_edge = Comprimento máximo do lado maior em píxeis. Nunca amplia.
cli-help-export-arg-max_megapixels = Número máximo de píxeis em megapíxeis, por exemplo 12. Nunca amplia.
cli-help-export-arg-aspect = Recorta o centro numa proporção como 1:1, 4:5 ou 16:9.
cli-help-export-arg-fixed_orientation = Aplica --aspect e a caixa de tamanho tal como indicados, sem os rodar com a fotografia.
cli-help-common-arg-strip_metadata = Remove metadados dos ficheiros gerados (EXIF, XMP, IPTC, comentários); o perfil ICC, a orientação e a estrutura da gain map HDR ou do Motion Photo são mantidos.
cli-help-common-arg-strip_location = Remover apenas o local onde a foto foi tirada (GPS e campos de lugar). Os ficheiros cuja localização não possa ser removida são ignorados.
cli-help-common-arg-keep_debug_data = Mantém os dados de depuração da câmara (como os registos de depuração da Qualcomm), que são removidos por omissão; ignorado com --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Volta a otimizar cópias do { $app } quando for possível comprimir mais, remover HDR ou metadados, ou redimensionar. Desativado por predefinição.
cli-help-common-arg-include_externally_optimized = Processa também fotografias já comprimidas por outro otimizador (JPEGmini, jpeg-recompress); por omissão são ignoradas. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Não adiciona o comentário de otimização ({ $app }, versão e perfil) às cópias JPEG, PNG e GIF.
cli-help-common-arg-discard_hdr = Remove os mapas de ganho suportados das cópias Ultra HDR JPEG e Apple HEIC. As fotografias em movimento HDR são ignoradas.

## update

cli-help-update = Procurar uma versão mais recente e instalá-la.
cli-help-update-arg-check = Apenas verificar; não transferir nem instalar.
cli-help-update-arg-yes = Transferir e instalar sem perguntar.
cli-help-update-arg-prerelease = Incluir versões de pré-lançamento.
cli-update-up-to-date = O { $app } { $version } é a versão mais recente.
cli-update-available = Está disponível o { $app } { $version } (instalado: { $current }). Página da versão: { $url }
cli-update-needs-yes = Acrescente --yes para o transferir, verificar e instalar.
cli-update-downloading = A transferir { $name } ({ $size })…
cli-update-after-exit = O instalador arranca quando este comando terminar.
cli-update-installed = { $app } { $version } instalado.
cli-update-failed = A atualização falhou: { $error }

cli-help-common-arg-png_level = PNG · Nível de otimização (0–6, Predefinição 2)
cli-help-common-arg-avif_speed = AVIF · Velocidade do codificador (0–10, Predefinição 8)
cli-help-common-arg-jxl_effort = JPEG XL · Esforço do codificador (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Substituir a transparência por esta cor, escrita como #RRGGBB. Requer --format.
cli-help-export-arg-drop_unknown_metadata = Remover dados não reconhecidos, como segmentos privados da câmara, em vez de ignorar o ficheiro. Dados após a imagem continuam a ser ignorados. Requer --format.
cli-profile-unknown = Perfil desconhecido “{ $name }”. Perfis disponíveis: { $ids }.
