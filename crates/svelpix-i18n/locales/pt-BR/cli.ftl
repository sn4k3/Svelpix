cli-result-optimized = otimizado { $before } → { $after } (−{ $percent })
cli-result-would-optimize = seria otimizado { $before } → { $after } (−{ $percent })
cli-result-skipped = ignorado: { $reason }
cli-result-failed = falhou: { $reason }
cli-result-cancelled = cancelado
cli-summary =
    { $processed ->
        [one] { $processed } arquivo processado
       *[other] { $processed } arquivos processados
    }: { $optimized } { $optimized ->
        [one] otimizado
       *[other] otimizados
    }, { $skipped } { $skipped ->
        [one] ignorado
       *[other] ignorados
    }, { $failed } com falha.
cli-saved = Economizou { $saved } de { $original } ({ $percent }).
cli-would-save = Economizaria { $saved } de { $original } ({ $percent }).
cli-output-required = É necessária uma pasta de saída (use --output), exceto com --dry-run.
cli-inspect-format = Formato
cli-inspect-dimensions = Dimensões
cli-inspect-hdr = Mapa de ganho HDR
cli-inspect-motion = Foto em movimento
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
        [one] { $entries } registro
       *[other] { $entries } registros
    }: { $optimized ->
        [one] { $optimized } otimizado
       *[other] { $optimized } otimizados
    }, { $skipped ->
        [one] { $skipped } ignorado
       *[other] { $skipped } ignorados
    }, { $failed ->
        [one] { $failed } falhado
       *[other] { $failed } falhados
    }. Economizou { $saved } de { $original }.
cli-history-cleared = { $count ->
        [one] { $count } registro do histórico excluído.
       *[other] { $count } registros do histórico excluídos.
    }
history-status-optimized = otimizado
history-status-converted = convertido
history-status-resized = redimensionado
history-status-skipped = ignorado
history-status-failed = falhado
history-status-cancelled = cancelado
cli-help-heading-usage = Utilização:
cli-help-heading-arguments = Argumentos
cli-help-heading-options = Opções
cli-help-heading-commands = Comandos
cli-help-value-command = COMANDO
cli-help-flag-help = Mostrar a ajuda
cli-help-flag-version = Mostrar a versão
cli-help-subcommand-help = Mostrar esta mensagem ou a ajuda do(s) subcomando(s) indicado(s)
cli-help-arg-language = Idioma do texto para pessoas: `system` ou uma etiqueta BCP 47 (p. ex. `pt-BR`).
cli-help-inspect = Inspeção só de leitura do formato, dos sinais HDR/movimento e da possibilidade de otimizar.
cli-help-inspect-arg-paths = Arquivos a inspecionar.
cli-help-inspect-arg-json = Escrever JSON com versão.
cli-help-optimize = Otimize fotos em outra pasta ou substitua os originais com --replace.
cli-help-optimize-arg-paths = Arquivos e/ou pastas.
cli-help-optimize-arg-output = Pasta de saída (obrigatória exceto com --dry-run ou --replace). A estrutura de pastas é preservada.
cli-help-optimize-arg-profile = Perfil de otimização: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil salvo no aplicativo.
cli-help-optimize-arg-recursive = Incluir subpastas (padrão).
cli-help-optimize-arg-no_recursive = Não incluir subpastas.
cli-help-optimize-arg-dry_run = Avaliar candidatos em memória; não escrever nada.
cli-help-optimize-arg-no_clobber_fail = Falhar em vez de mudar o nome quando um arquivo de saída já existe.
cli-help-optimize-arg-json = Escrever um documento JSON com versão no fim.
cli-help-optimize-arg-jsonl = Emitir JSON Lines: um resultado por arquivo e depois uma linha de resumo.
cli-help-optimize-arg-workers = Threads de trabalho (0 = automático).
cli-help-optimize-arg-quiet = Mostrar só o resumo.
cli-help-optimize-arg-no_history = Não ler nem escrever o histórico local nesta execução.
cli-help-optimize-arg-max_size = Tamanho máximo da cópia, como 500KB ou 2MB. As cópias ainda maiores são codificadas com menor qualidade até caberem. Incompatível com --replace.
cli-help-optimize-arg-name = Sufixo das cópias, como -web, ou o nome completo quando contém {"{name}"}. Também {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. A extensão é adicionada.
cli-help-optimize-arg-unsigned_copies = Criar cópias sem assinatura, omitindo as credenciais de conteúdo C2PA (assinaturas) compatíveis. Incompatível com --replace.
cli-help-optimize-arg-unsigned_in_place = Com --replace: omite as credenciais de conteúdo C2PA (assinaturas) compatíveis nos originais substituídos. Só um backup mantém o arquivo assinado.
cli-help-optimize-arg-memory_budget_mib = Memória de trabalho que todas as threads de trabalho podem usar ao mesmo tempo, em MiB (padrão 8192). As fotos grandes são então processadas com menos arquivos em paralelo; uma foto que precise de mais do que todo o orçamento é ignorada com RESOURCE_LIMIT.
cli-help-history = Histórico local de otimização (estatísticas, registros recentes, exclusão).
cli-help-history-stats = Totais de todo o histórico local.
cli-help-history-stats-arg-json = Escrever JSON com versão.
cli-help-history-list = Registros mais recentes, primeiro os mais novos.
cli-help-history-list-arg-limit = Número de registros (no máximo 10000).
cli-help-history-list-arg-json = Escrever JSON com versão.
cli-help-history-clear = Excluir todos os registros do histórico.
cli-help-mcp = Servidor local do Model Context Protocol.
cli-help-mcp-serve = Servir MCP por stdio. Por padrão, o acesso é recusado.
cli-help-mcp-serve-arg-allow_read_all = Permitir a leitura de qualquer caminho de entrada.
cli-help-mcp-serve-arg-allow_replace = Permitir a substituição explícita de originais autorizados com cópia de segurança.
cli-help-mcp-serve-arg-stdio = Usar o transporte stdio (obrigatório; não existe nenhum servidor de rede).
cli-help-mcp-serve-arg-allow_read = Pasta que o servidor pode ler (repetível). Padrão: nenhuma (tudo negado).
cli-help-mcp-serve-arg-allow_write = Pasta onde as cópias otimizadas podem ser salvas (repetível). Padrão: nenhuma.
cli-help-optimize-arg-replace = Substituir os originais no local (requer --yes). É salva uma cópia de segurança verificada de cada original, exceto com --no-backup.
cli-help-optimize-arg-no_backup = Com --replace: não salvar cópias de segurança dos originais.
cli-help-optimize-arg-yes = Confirmar --replace nesta execução.
cli-help-journal = Diário das substituições no local: listar, recuperar, restaurar, limpar cópias de segurança.
cli-help-journal-list = Substituições no local mais recentes, primeiro as mais novas.
cli-help-journal-list-arg-limit = Número de registros.
cli-help-journal-list-arg-json = Escrever JSON com versão.
cli-help-journal-recover = Resolver substituições interrompidas por uma falha ou corte de energia.
cli-help-journal-restore = Restaurar o original salvo na cópia de segurança de uma substituição.
cli-help-journal-restore-arg-id = Número do registro no diário (ver `journal list`).
cli-help-journal-prune = Apagar as cópias de segurança de substituições concluídas com mais de um número de dias.
cli-help-journal-prune-arg-older_than_days = Idade mínima em dias (0 = todas as substituições concluídas).
cli-help-journal-prune-arg-yes = Confirmar que as cópias de segurança são apagadas.
cli-help-journal-prune-arg-json = Escrever JSON com versão.
cli-replace-needs-yes = --replace altera os seus arquivos originais. Acrescente --yes para confirmar (as cópias de segurança continuam ativas, exceto com --no-backup) ou use --output para escrever cópias.
cli-replace-unavailable = A substituição no local não está disponível: { $error }
cli-result-replaced = substituído no local { $before } → { $after } (−{ $percent })
cli-result-backup = cópia de segurança: { $path }
cli-journal-recovered =
    { $count ->
        [one] Foi resolvida { $count } substituição interrompida.
       *[other] Foram resolvidas { $count } substituições interrompidas.
    }
cli-journal-empty = Não há substituições no local registradas.
cli-journal-nothing-to-recover = Nada para recuperar.
cli-journal-restored = Registro n.º { $id } restaurado: { $path }
cli-journal-restore-failed = Não foi possível restaurar: { $error }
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
journal-state-restored = restaurado

## Diagnóstico, exportação, validação, benchmark e pastas monitoradas.
cli-help-arg-verbose = Mensagens de diagnóstico no stderr (sem caminhos nem metadados das imagens).
cli-help-common-arg-workers = Número máximo de threads de trabalho (0 = definido por --resource-mode).
cli-help-common-arg-disable_format = Ignore arquivos de origem neste formato. Pode ser repetida.
cli-help-validate-arg-strip_metadata = Verificar se os metadados removíveis foram retirados e se a orientação de exibição e o perfil de cor foram preservados.
cli-help-common-arg-resource_mode = Distribuição do trabalho: quiet (menos threads), balanced ou maximum (todos os processadores).
cli-help-common-arg-memory_budget_mib = Memória de trabalho que todas as threads podem usar ao mesmo tempo, em MiB (padrão 8192).
cli-help-common-arg-exclude = Ignorar arquivos que correspondam a um padrão (repetível). Use *, ** e ?; um padrão com / corresponde ao caminho dentro da pasta adicionada.
cli-help-common-arg-min_savings_percent = Economia mínima, em porcentagem, para manter um arquivo (padrão 1).
cli-help-common-arg-min_savings_kib = Economia mínima, em KiB, para manter um arquivo (padrão 0).
cli-help-common-arg-csv = Gravar também um relatório CSV de todos os arquivos neste caminho.
cli-help-common-arg-quiet = Mostrar apenas o resumo.
cli-help-export = Salva cópias redimensionadas ou convertidas em uma pasta separada.
cli-help-export-arg-paths = Arquivos e/ou pastas.
cli-help-export-arg-output = Pasta de saída (obrigatória). A estrutura relativa de pastas é mantida.
cli-help-export-arg-preset = Predefinição de exportação: web (2560 px), email (1600 px), original-size ou custom.
cli-help-export-arg-format = Converte para JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO ou ICNS. Use auto para salvar a menor cópia, excluindo TIFF, BMP, ICO e ICNS. Omita esta opção para manter o formato original. Arquivos SVG são desenhados no tamanho pedido, que pode ser maior que o documento. Sem tamanho definido, um ícone do Windows é desenhado com 256 pixels no lado maior e um do macOS com 1024.
cli-help-export-arg-lossless = Exige conversão sem perdas. Disponível para PNG, WebP, JPEG XL, TIFF, BMP, ICO e ICNS. Para imagens estáticas, com auto, só são testados PNG, WebP e JPEG XL. Também é possível gerar GIF animado se os pixels forem preservados.
cli-help-export-arg-max_width = Largura máxima em pixels (0 = sem limite). Nunca amplia.
cli-help-export-arg-max_height = Altura máxima em pixels (0 = sem limite). Nunca amplia.
cli-help-export-arg-min_score = Pontuação SSIMULACRA2 mínima da codificação em relação à imagem redimensionada (50–100).
cli-help-export-arg-no_recursive = Não percorrer subpastas.
cli-help-export-arg-max_size = Tamanho máximo da cópia, como 500KB ou 2MB. A qualidade é reduzida até a cópia caber; as dimensões não.
cli-help-export-arg-name = Sufixo das cópias, como -web, ou o nome completo quando contém {"{name}"}. Também {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. A extensão é adicionada.
cli-help-export-arg-dry_run = Avaliar na memória; não gravar nada.
cli-help-export-arg-json = Imprimir um único documento JSON com versão no final.
cli-help-export-arg-jsonl = Transmitir JSON Lines: um resultado por arquivo e depois uma linha de resumo.
cli-help-validate = Comparar um candidato otimizado com o original segundo um perfil. Código de saída 3 quando a validação falha.
cli-help-validate-arg-original = Arquivo original.
cli-help-validate-arg-candidate = Candidato a comparar com o original.
cli-help-validate-arg-profile = Perfil cujos limites se aplicam: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil salvo no aplicativo.
cli-help-validate-arg-unsigned_copies = Aceitar um candidato sem a credencial de conteúdo C2PA (assinatura) do original.
cli-help-validate-arg-json = Imprimir JSON com versão.
cli-help-benchmark = Medir economia, pontuações e velocidade em um conjunto de fotos sem gravar imagens.
cli-help-benchmark-arg-paths = Pastas ou arquivos a medir (nunca modificados).
cli-help-benchmark-arg-output = Pasta para benchmark.json e benchmark.csv.
cli-help-benchmark-arg-profile = Perfil a medir: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil salvo no aplicativo.
cli-help-watch = Otimizar fotos conforme chegam às pastas monitoradas, para uma pasta de saída separada.
cli-help-watch-arg-paths = Pastas a monitorar.
cli-help-watch-arg-output = Pasta de saída das cópias otimizadas (os originais nunca são substituídos).
cli-help-watch-arg-profile = Perfil de otimização: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing ou o nome de um perfil salvo no aplicativo.
cli-help-watch-arg-no_recursive = Não monitorar subpastas.
cli-help-watch-arg-settle_ms = Milissegundos que um arquivo deve ficar inalterado antes de ser otimizado.
cli-help-watch-arg-initial_scan = Otimizar também as fotos que já estão nas pastas quando o monitoramento começa.
cli-help-watch-arg-stop_after_secs = Parar após esta quantidade de segundos (0 = até ser interrompido).
cli-help-watch-arg-jsonl = Imprimir JSON Lines (um resultado por arquivo).
cli-result-exported = exportado { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = seria exportado { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } arquivo processado
       *[other] { $processed } arquivos processados
    }: { $exported } exportados, { $skipped } ignorados, { $failed } com falha. Exportado { $output } a partir de { $original }.
cli-export-format-unsupported = A exportação para { $format } não está disponível nesta versão.
cli-exclude-invalid = Os padrões de exclusão não podem estar vazios nem ter mais de 256 caracteres.
cli-csv-failed = Não foi possível gravar o relatório CSV: { $error }
cli-validate-read-failed = Não foi possível ler os arquivos: { $error }
cli-validate-passed = Validação aprovada.
cli-validate-failed = A validação falhou: { $reason }
cli-validate-secondary = Métrica secundária (informativa) { $metric }: { $value }
cli-check-passed = { "[" }aprovado]
cli-check-failed = { "[" }FALHOU]
cli-check-not-applicable = { "[" }n/a]
cli-check-not-evaluated = { "[" }não avaliado]
cli-benchmark-done =
    { $count ->
        [one] { $count } arquivo medido
       *[other] { $count } arquivos medidos
    }: economizaria { $saved } de { $original }, { $rate } arquivos por minuto. Relatório: { $path }
cli-watch-started =
    { $count ->
        [one] Monitorando { $count } pasta. As cópias otimizadas vão para { $output }. Pressione Ctrl+C para parar.
       *[other] Monitorando { $count } pastas. As cópias otimizadas vão para { $output }. Pressione Ctrl+C para parar.
    }

cli-help-export-arg-resize = Regras de redimensionamento incluídas: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 ou print-3-2. Substitui o tamanho da predefinição; --max-width e --max-height continuam valendo.
cli-help-export-arg-long_edge = Comprimento máximo do lado maior em pixels. Nunca amplia.
cli-help-export-arg-max_megapixels = Número máximo de pixels em megapixels, por exemplo 12. Nunca amplia.
cli-help-export-arg-aspect = Recorta o centro numa proporção como 1:1, 4:5 ou 16:9.
cli-help-export-arg-fixed_orientation = Aplica --aspect e a caixa de tamanho como indicados, sem girá-los com a foto.
cli-help-common-arg-strip_metadata = Remove metadados dos arquivos gerados (EXIF, XMP, IPTC, comentários); o perfil ICC, a orientação e a estrutura do gain map HDR ou do Motion Photo são mantidos.
cli-help-common-arg-strip_location = Remover apenas o local onde a foto foi tirada (GPS e campos de lugar). Os arquivos cuja localização não possa ser removida são ignorados.
cli-help-common-arg-keep_debug_data = Mantém os dados de depuração da câmera (como os registros de depuração da Qualcomm), que são removidos por padrão; ignorado com --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Otimiza novamente cópias do { $app } quando é possível comprimir mais, remover HDR ou metadados, ou redimensionar. Desativado por padrão.
cli-help-common-arg-include_externally_optimized = Processa também fotos já comprimidas por outro otimizador (JPEGmini, jpeg-recompress); por padrão elas são ignoradas. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Não adiciona o comentário de otimização ({ $app }, versão e perfil) às cópias JPEG, PNG e GIF.
cli-help-common-arg-discard_hdr = Remove os mapas de ganho compatíveis das cópias Ultra HDR JPEG e Apple HEIC. Fotos em movimento HDR são ignoradas.

## update

cli-help-update = Verificar se há uma versão mais nova e instalá-la.
cli-help-update-arg-check = Apenas verificar; não baixar nem instalar.
cli-help-update-arg-yes = Baixar e instalar sem perguntar.
cli-help-update-arg-prerelease = Incluir versões de pré-lançamento.
cli-update-up-to-date = O { $app } { $version } é a versão mais recente.
cli-update-available = O { $app } { $version } está disponível (instalado: { $current }). Página da versão: { $url }
cli-update-needs-yes = Adicione --yes para baixar, verificar e instalar.
cli-update-downloading = Baixando { $name } ({ $size })…
cli-update-after-exit = O instalador começa quando este comando terminar.
cli-update-installed = { $app } { $version } instalado.
cli-update-failed = A atualização falhou: { $error }

cli-help-common-arg-png_level = PNG · Nível de otimização (0–6, Padrão 2)
cli-help-common-arg-avif_speed = AVIF · Velocidade do codificador (0–10, Padrão 8)
cli-help-common-arg-jxl_effort = JPEG XL · Esforço do codificador (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Substituir a transparência por esta cor, escrita como #RRGGBB. Requer --format.
cli-help-export-arg-drop_unknown_metadata = Remover dados não reconhecidos, como segmentos privados da câmera, em vez de pular o arquivo. Dados após a imagem continuam sendo pulados. Requer --format.
cli-profile-unknown = Perfil desconhecido “{ $name }”. Perfis disponíveis: { $ids }.
