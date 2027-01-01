app-tagline = Menos tamanho. O mesmo brilho.
image-filter = Imagens
replace-originals = Substituir originais
copy-destination-folder = Em uma pasta à sua escolha
copy-name-example = Exemplo: { $name }
copy-name = Nome ou sufixo
copy-name-hint = Um texto sem {"{name}"} é adicionado ao nome original: _web → IMG_1234_web.jpg. Com {"{name}"}, é o nome completo: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Ambos podem usar {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} é a largura e a altura, como 1920x1080. {"{profile}"} é o perfil, como web-sharing. De {"{camera}"} a {"{focal}"} descrevem a captura e dão unknown quando a foto não informa. A data é a da captura da foto ou, na falta dela, a que está no nome ou a da última alteração do arquivo. {"{phone_name}"} também é um nome completo: IMG_20260714_183005. Uma data, pasta, câmera, lente ou dimensão que o nome original já tenha não é repetida. A extensão é adicionada e um nome já usado recebe um número. Deixe vazio para o nome habitual.
copy-name-invalid = Use apenas os marcadores listados, sem \ / : * ? " < > | e sem espaço ou ponto no final
copy-name-presets = Nomes prontos
copy-name-preset-default = Padrão
copy-name-preset-profile = Perfil
copy-name-preset-profile-quality = Perfil e qualidade
copy-name-preset-profile-score = Perfil e pontuação
copy-name-preset-size = Dimensões
copy-name-preset-date = Data e nome
copy-name-preset-date-time = Data, hora e nome
copy-name-preset-phone = Estilo de celular
copy-name-preset-folder = Pasta e nome
copy-name-preset-camera = Câmera e nome
copy-limit = Tamanho máximo do arquivo
copy-limit-hint = Uma cópia ainda maior é codificada de novo com menor qualidade até caber. As dimensões são mantidas. Uma foto que ficaria visivelmente degradada nesse tamanho, ou sem qualidade para reduzir, é ignorada.
copy-limit-none = Sem limite
copy-limit-custom = Personalizado…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Tamanho em MB
copy-limit-invalid = Digite um tamanho entre { $low } e { $high } MB. O último tamanho válido continua em uso.
copy-limit-needs-copies = O limite de tamanho se aplica às cópias, não aos originais substituídos.
replace-hint = A otimização automática inicia a fila imediatamente. Um backup é salvo antes de cada substituição.
backup-folder = Backup em uma pasta
backup-trash = Cópia na lixeira
backup-none = Sem backup
backup-default = Escolher pasta…
backup-trash-hint = A cópia fica na lixeira até ela ser esvaziada.
backup-none-hint = A substituição é irreversível. A otimização automática inicia a fila imediatamente.
backup-trash-error = Não foi possível confirmar o envio para a lixeira. Verifique a cópia em { $path }.
action-replace = Otimizar e substituir
replace-store-required = A substituição requer uma pasta local de configurações para as cópias de segurança.
app-provisional-name = Nome de trabalho provisório
drop-title = Arraste fotos ou pastas para cá
drop-hint = Otimize imagens sem alterar os originais.
drop-quick-toggles = Configurações rápidas: SDR, metadados e mais
notice-dismiss = Fechar aviso
drop-active = Solte para adicionar
action-add-files = Adicionar arquivos…
action-add-folder = Adicionar pasta…
action-optimize = Otimizar
action-preview-savings = Prever economia
action-preview-savings-tooltip = Testa os arquivos em espera sem gravar nada. Leva quase o mesmo tempo que a execução real. Desative a otimização automática para verificar os arquivos antes de começarem.
estimate-running = Verificando { $done } de { $total }…
estimate-saved = Você economizaria { $saved } ({ $percent })
estimate-none = Não há nada a economizar aqui.
estimate-larger = As cópias ocupariam { $size } a mais do que os originais.
estimate-files = Arquivos com resultado: { $count } de { $total }
action-cancel = Cancelar
action-pause = Pausa
action-resume = Retomar
action-stop = Parar
stop-title = Parar o trabalho?
stop-detail-batch = Os arquivos concluídos são mantidos. Os que estão sendo processados agora não são gravados e os que estão aguardando não são processados.
stop-detail-preview = A previsão de economia para. Nenhum arquivo é gravado.
stop-detail-watched = Somente o lote atual para. Os arquivos concluídos são mantidos e os que estão sendo processados agora não são gravados. As pastas continuam monitoradas e os arquivos em espera são processados em seguida.
stop-detail-update = O download para e nada é instalado.
notice-batch-crashed = O processamento parou inesperadamente. O que não foi concluído está aguardando novamente.
notice-watch-crashed = O processamento parou inesperadamente. O monitoramento está pausado; retome para tentar de novo.
action-open-output = Abrir pasta
action-change-output = Alterar…
action-clear = Limpar lista
action-choose-output = Escolher pasta de saída…
action-settings = Configurações
action-close = Fechar
action-done = Concluído
label-profile = Perfil de otimização
profile-show-list = Mostrar perfis em lista
option-changed = Diferente do padrão
label-output = Saída
label-output-not-set = Não definida
label-auto-optimize = Otimizar automaticamente
label-recursive = Incluir subpastas
label-preservation = Proteção rigorosa de HDR e metadados
profile-lossless = Sem perdas
profile-lossless-desc = Preserva cada pixel da imagem. A economia tende a ser menor.
profile-maximum-quality = Qualidade máxima
profile-maximum-quality-desc = Prioriza os detalhes finos, mesmo que economize menos espaço.
profile-balanced = Equilibrado
profile-balanced-desc = Recomendado para a maioria das fotos. Reduz o tamanho e preserva os detalhes.
profile-high-compression = Compressão alta
profile-high-compression-desc = Arquivos bem menores que continuam próximos do original.
profile-maximum-compression = Compressão máxima
profile-maximum-compression-desc = Prioriza arquivos menores. Alguns detalhes podem se perder.
profile-web-sharing = Web e compartilhamento
profile-web-sharing-desc = Arquivos muito menores para compartilhar. Detalhes finos podem se perder, então guarde os originais.
profile-tip-custom-desc = Usa as configurações escolhidas, com uma codificação ou uma busca adaptativa.
summary-original = Tamanho original
summary-output = Tamanho final
summary-saved = Espaço economizado
summary-none = —
session-title = Resumo da sessão
session-optimized = { $count ->
        [one] { $count } arquivo otimizado
       *[other] { $count } arquivos otimizados
    }
profile-new = Novo…
profile-edit = Editar…
profile-default-name = Personalizado { $count }
profile-editor = Perfil personalizado
profile-name = Nome do perfil
profile-name-help = Escolha um nome exclusivo de 1 a 48 caracteres para identificar o perfil na lista.
profile-quality-help = De 1 a 100. Valores mais altos preservam mais detalhes, mas tendem a gerar arquivos maiores. Mesmo em 100 pode haver perdas.
profile-score-help = Compara a imagem otimizada com a original. Se a pontuação ficar abaixo deste valor, a foto será ignorada. Um mínimo mais alto é mais exigente.
profile-sampling-help = Original mantém a amostragem da foto. 4:4:4 preserva a resolução de cor. 4:2:2 reduz pela metade a resolução horizontal e 4:2:0 também reduz a vertical.
profile-tables-help = Definem quais detalhes o JPEG descarta. Comece com Robidoux. O Anexo K é a opção clássica e o MS-SSIM prioriza a semelhança visual.
profile-coding-help = O JPEG progressivo mostra uma prévia que ganha nitidez à medida que a imagem carrega. Desative para carregar de cima para baixo.
profile-help = Este perfil codifica uma vez com suas configurações ou, se ativado, faz uma busca adaptativa. As fotos são ignoradas se a qualidade ou a economia forem insuficientes. Os mapas de ganho HDR compatíveis são preservados.
profile-invalid-name = Escolha um nome com 1 a 48 caracteres.
profile-duplicate = Já existe um perfil com este nome. Escolha outro nome.
profile-quality = Qualidade
profile-score = SSIMULACRA2 mínimo
profile-sampling = Subamostragem de cor
profile-source = Original
profile-tables = Tabelas de quantização
profile-annex = Anexo K
profile-coding = Codificação
profile-progressive = JPEG progressivo
profile-confirm-delete = Confirmar exclusão
profile-delete = Excluir perfil
profile-save = Salvar e usar
profile-summary = Uma tentativa · Qualidade { $quality } · SSIMULACRA2 mínimo { $score }
profile-444 = 4:4:4
profile-422 = 4:2:2
profile-420 = 4:2:0
profile-robidoux = Robidoux
profile-msssim = MS-SSIM
profile-sequential = JPEG sequencial
profile-tip-adaptive = Qualidade JPEG adaptativa · { $low }–{ $high }
    Até { $count } recodificações + 2 testes sem perdas
    Subamostragem original · Tabelas Robidoux
    JPEG sequencial e progressivo
profile-tip-lossless = Píxeis idênticos · Sem requantização
    Subamostragem e tabelas originais
    2 testes · JPEG sequencial e progressivo
profile-tip-custom = Qualidade fixa · { $quality }
    Subamostragem · { $sampling }
    Tabelas · { $tables } · { $coding }
profile-tip-score = SSIMULACRA2 ≥ { $score } · Regiões ≥ { $region }
profile-tip-savings = Economia mínima · { $percent }% e { $kib } KiB
profile-tip-savings-percent = Economia mínima · { $percent }%
summary-files =
    { $count ->
        [one] { $count } arquivo
       *[other] { $count } arquivos
    }
onboarding-title = Bem-vindo ao { $app }
onboarding-body = Escolha onde salvar as cópias otimizadas. O { $app } mantém a estrutura das pastas.
onboarding-choose = Escolher pasta de saída
onboarding-later = Mais tarde
notice-output-required = Escolha uma pasta de saída antes de otimizar.
session-counts = Otimizados { $optimized } · Ignorados { $skipped } · Cancelados { $cancelled } · Falhas { $failed }
notice-settings-recovered = Não foi possível ler o arquivo de configurações. Os valores padrão estão em uso. Quando possível, o arquivo danificado é salvo como settings.invalid.toml na mesma pasta.
notice-dialog-failed = Não foi possível abrir a caixa de diálogo de arquivos do sistema.
close-busy-title = Parar o trabalho e fechar?
close-busy-detail = O { $app } ainda está processando imagens. Se você fechar agora, o trabalho para: os arquivos concluídos são mantidos, os inacabados não são gravados e os originais nunca são alterados.
close-busy-close = Fechar mesmo assim
close-busy-keep = Continuar trabalhando
notice-closing = Parando o trabalho em andamento antes de fechar…
about-title = Acerca do { $app }
about-version = Versão { $version }
about-provisional = “{ $app }” é um nome de trabalho provisório.
about-copyright = Copyright { $years } © { $publisher }
about-author = Autor: { $author }
about-license = Licenciado sob a Licença Apache 2.0.
about-description = O { $app } otimiza e converte imagens localmente e salva cópias por padrão.
about-section-system = Sistema
about-section-components = Componentes
about-version-label = Versão
about-build-release = Build de lançamento
about-build-debug = Build de depuração
about-os = Sistema operacional
about-target = Plataforma de compilação
about-cpu = Processador
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } threads
    }
about-memory = Memória
about-graphics = Placa de vídeo
about-graphics-software = renderização por software
about-unknown = Desconhecido
about-displays = Telas
about-display-primary = principal
about-display-current = esta janela
about-data-folder = Pasta de dados
about-data-folder-none = Indisponível
about-ui = Interface
about-decoder = Decodificador JPEG
about-encoder = Codificador JPEG
about-transcoder = Transcodificador JPEG sem perdas
about-metric = Métrica de qualidade
about-schema = Esquema de resultados
about-copy = Copiar informações
about-copied = Informações copiadas para a área de transferência.
about-open-data = Abrir pasta de dados
notice-history-unavailable = O lote terminou, mas não foi possível atualizar o histórico local: { $error }
preview-before = Original · { $size }
preview-after = Cópia otimizada · { $size }
preview-after-convert = Cópia convertida · { $size }
preview-loading = Carregando a pré-visualização…
preview-failed = Não foi possível mostrar a pré-visualização: { $error }
preview-icon-no-picture = Este ícone só tem imagens JPEG 2000 ou de formatos antigos, que não podem ser mostradas.
preview-note = Pré-visualização SDR, cores mostradas como sRGB
preview-gestures = Vistas sincronizadas · Use a roda para ampliar e arraste para mover
preview-slider-gestures = Use a roda para ampliar e arraste para mover · Arraste o divisor para comparar
preview-slider = Comparar com um divisor deslizante
preview-divider = Divisor da comparação
quick-toggles-title = Configurações rápidas
quick-toggles-hint = Ctrl duas vezes ou Esc para fechar
preview-zoom-in = Ampliar
preview-zoom-out = Reduzir
preview-fit = Ajustar
preview-fit-hint = Ajustar a foto inteira ao painel
preview-native = 1:1
preview-size-mismatch = O original e a cópia têm dimensões diferentes.
preview-native-hint = Tamanho real · Um pixel da imagem por pixel da tela
preview-zoom = { $percent }%
preview-close = Fechar pré-visualização
preview-open-row = Abrir a pré-visualização antes e depois de { $name }
settings-section-history = Histórico
settings-history-enabled = Manter um histórico local (reconhece cópias já feitas pelo { $app })
settings-history-privacy = Modo de privacidade: não salvar caminhos de arquivos
settings-history-retention = Manter registros durante
settings-history-days = { $days ->
        [one] { $days } dia
       *[other] { $days } dias
    }
settings-history-forever = Sempre
settings-history-loading = Carregando o histórico…
settings-history-unavailable = O histórico não está disponível: { $error }
settings-history-empty = O histórico está vazio.
settings-history-recent = Registros recentes (mais recentes primeiro, horário local)
settings-history-search = Buscar nomes ou caminhos de arquivos
settings-history-matches = Mostrando { $count } de { $total } resultados
action-history-load-more = Carregar mais
settings-history-stats = { $entries ->
        [one] { $entries } registro
       *[other] { $entries } registros
    }, { $optimized ->
        [one] { $optimized } otimizado
       *[other] { $optimized } otimizados
    }, { $saved } economizados no total.
action-clear-history = Limpar histórico
action-clear-history-confirm = Clique de novo para excluir todo o histórico
notice-history-cleared = { $count ->
        [one] { $count } registro do histórico excluído.
       *[other] { $count } registros do histórico excluídos.
    }
action-restore-original = Restaurar original
action-restore-original-for = Restaurar o original de { $name }
history-restore-title = Restaurar o original?
history-restore-detail = A versão otimizada de { $name } será substituída pelo original do backup.
history-restore-done = O original de { $name } foi restaurado.
history-restore-failed = { $name } não foi restaurado. { $reason }
history-restore-already = Este original já foi restaurado.
history-restore-replaced-again = O arquivo foi substituído novamente depois. Restaure primeiro essa substituição mais recente.
history-restore-no-backup = Não há backup deste original.
history-restore-backup-missing = O arquivo de backup está faltando.
history-restore-file-missing = O arquivo não está mais onde foi substituído.
history-restore-changed = O arquivo mudou depois de ser substituído, por isso fica como está. O original continua no backup.
history-restore-busy = Aguarde o processamento atual terminar.

## Help menu

help-menu = Ajuda
help-about = Sobre o { $app }
help-user-guide = Guia do usuário
help-whats-new = Novidades
help-check-updates = Verificar atualizações
help-report-issue = Relatar um problema
help-ask-question = Fazer uma pergunta
help-suggest = Sugerir uma melhoria ou novo recurso
help-report-compatibility = Relatar um arquivo HDR ou Motion Photo
help-report-security = Relatar uma vulnerabilidade de segurança
help-copy-system-info = Copiar informações do sistema
help-open-settings-folder = Abrir pasta de configurações
help-website = Site (GitHub)
help-donate = Doar
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compressão
profile-mode-help = A compressão adaptativa procura a menor qualidade, até o seu máximo, que ainda atinge a pontuação SSIMULACRA2 mínima. Desligada, a foto é codificada uma vez na qualidade escolhida.
profile-adaptive = Compressão adaptativa
profile-group-all = Todos os formatos
profile-group-formats = Qualidade por formato
profile-group-formats-help = Cada codificador tem sua própria escala de qualidade, por isso o mesmo número dá resultados diferentes. Ative um formato para dar a ele uma qualidade própria. Os demais usam a qualidade acima.
profile-format-shared = Usa a qualidade acima
profile-quality-range = Faixa de qualidade
profile-quality-range-help = A busca começa no topo e desce enquanto a foto atingir a pontuação mínima, nunca abaixo do limite inferior. Um limite inferior mais alto garante mais detalhes.
profile-summary-adaptive = Adaptativo · Qualidade { $min }–{ $quality } · SSIMULACRA2 mínimo { $score }
profile-tip-custom-adaptive = Qualidade adaptativa · { $min }–{ $quality }
    Subamostragem · { $sampling }
    Tabelas · { $tables } · { $coding }
label-resize = Redimensionar
resize-none = Sem redimensionamento
resize-none-desc = As cópias mantêm as dimensões originais.
resize-needs-copies = O redimensionamento vale só para cópias. Desative a substituição dos originais para usá-lo.
resize-default-name = Redimensionar { $count }
resize-unlimited = Sem limite
resize-editor = Perfil de redimensionamento
resize-help = Estas regras valem apenas para cópias. As fotos nunca são ampliadas, e as que já estão dentro dos limites são otimizadas normalmente.
resize-long-edge = Lado maior
resize-long-edge-help = Limita o lado mais longo, qualquer que seja a orientação. Deixe vazio para não limitar.
resize-box = Caixa delimitadora
resize-box-help = Largura e altura máximas. Qualquer uma pode ficar vazia. A caixa gira com a foto, exceto com orientação fixa.
resize-box-width = Largura máxima
resize-box-height = Altura máxima
resize-megapixels = Megapixels
resize-megapixels-help = Limita o total de pixels, por exemplo 12 para 12 MP. Deixe vazio para não limitar.
resize-aspect = Proporção
resize-aspect-help = Recorta o centro da foto nesta proporção antes de redimensionar. Original mantém a foto inteira.
resize-aspect-original = Original
resize-aspect-custom = Personalizada
resize-orientation = Orientação
resize-orientation-help = Por padrão, a proporção e a caixa acompanham a foto: 4:5 vira 5:4 em uma foto horizontal. Fixe a orientação para aplicá-las exatamente como foram digitadas.
resize-fixed-orientation = Orientação fixa
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Digite pixels inteiros até 65.535 e megapixels até 1.000, ou deixe o campo vazio.
resize-invalid-aspect = Digite a proporção como largura:altura, por exemplo 3:4.
resize-empty = Defina pelo menos uma regra.
resize-rule-long-edge = Lado maior ≤ { $px } px
resize-rule-width = Largura ≤ { $px } px
resize-rule-height = Altura ≤ { $px } px
resize-rule-box = Dentro de { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Recorte { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = E-mail (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapixels
resize-preset-square = Quadrado 1:1 (1080 px)
resize-preset-portrait-4-5 = Retrato 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Papel de parede 16:9 (4K)
resize-preset-print-3-2 = Impressão 3:2

## Updates

update-check-now = Verificar atualizações
update-checking = Verificando atualizações…
update-up-to-date = O { $app } está atualizado ({ $version }).
update-current = Você tem a versão { $version }.
update-available-title = O { $app } { $version } está disponível
update-badge = Atualização disponível
update-badge-progress = Atualizando…
update-whats-new = Novidades
update-install = Instalar e reiniciar
update-skip = Pular esta versão
update-later = Mais tarde
update-close = Fechar
update-cancel = Cancelar
update-retry = Tentar de novo
update-release-page = Página da versão
update-downloading = Baixando { $done } de { $total }
update-installing = Instalando. O { $app } reinicia sozinho quando terminar.
update-cancelled = O download foi cancelado.
update-manual = Esta cópia não consegue se atualizar sozinha. Baixe a versão { $version } na página da versão.
update-admin-prompt = O sistema vai pedir a senha de administrador para instalar o pacote.
update-wait-batch = Termine ou pare a otimização em andamento antes de atualizar.
update-error-network = Não foi possível acessar o GitHub. Verifique a conexão e tente mais tarde.
update-error-unsupported = Esta cópia não consegue se atualizar sozinha. Baixe a nova versão na página da versão.
update-error-checksum = Não foi possível verificar o download, então ele não foi instalado.
update-error-not-writable = Não é possível gravar em { $path }. Mova o { $app } para uma pasta com permissão de gravação, ou atualize pela página da versão.
update-error-elevation = São necessários direitos de administrador e não há como pedir a senha. Instale o pacote pela página da versão.
update-error-install = A instalação falhou ({ $detail }). A versão atual não foi alterada.
profile-formats =
    A qualidade e a busca adaptativa se aplicam a AVIF, HEIC, JPEG, JPEG XL com perdas e WebP com perdas.
    GIF, JPEG XL sem perdas, ICNS, ICO, PNG, TIFF e WebP sem perdas continuam sem perdas.
    O SVG fica exato com Sem perdas; os outros perfis podem arredondar seus números.

nav-convert = Converter
convert-files = Arquivos para converter ({ $count })
convert-drop-hint = Converta imagens para outro formato e mantenha os originais.
convert-status-running = Convertendo…
convert-status-done = Convertida
convert-output-required = Escolha uma pasta de saída antes de converter.
convert-copy-queue-files = Copiar arquivos de “{ nav-queue }”
convert-use-queue-quality = Usar o perfil de “{ nav-queue }”
convert-retry-skipped = Tentar ignorados novamente
convert-retry-skipped-tooltip = Devolver os arquivos ignorados à lista de conversão ({ $count })
convert-discard-hdr = Converter HDR em SDR
convert-drop-unknown-metadata = Remover metadados não reconhecidos
convert-drop-unknown-metadata-hint = Remove dados privados da câmera e outros metadados não reconhecidos em vez de pular a foto. Dados após a imagem continuam sendo pulados.
convert-only-smaller = Manter só arquivos menores
convert-only-smaller-hint = Pula uma cópia que não seja menor que o original ou que não atinja a pontuação mínima. Desligado, todas as fotos são convertidas, na qualidade máxima se a pontuação estiver fora de alcance.
convert-replace-transparency = Substituir a transparência por uma cor
convert-background-colour = Cor de fundo
convert-same-folder = Mesma pasta
convert-another-folder = Outra pasta
convert-heic-unavailable = O formato HEIC requer as Extensões de Imagem HEIF e as Extensões de Vídeo HEVC no Windows, o ImageIO no macOS ou a libheif com libde265 e x265 no Linux.
settings-format-heic = HEIC
settings-format-auto = Automático (o menor)
convert-auto-hint = Testa formatos compatíveis que preservam a imagem, incluindo a transparência, e salva a menor cópia. O modo automático demora mais do que escolher um único formato.
convert-gif-hint = GIF guarda até 256 cores por quadro e aceita pixels totalmente transparentes ou opacos. A transparência parcial exige uma cor de fundo. GIF mantém XMP. Ative “{ settings-strip-metadata }” para arquivos com EXIF.
convert-target-format = Formato de destino
convert-target-format-hint =
    O tipo de arquivo das cópias. Para que serve cada um:
    Automático: a menor cópia entre os formatos adequados à imagem.
    AVIF: fotos pequenas para a web.
    BMP: programas antigos do Windows; sem compressão e grande.
    GIF: gráficos simples e animações, até 256 cores.
    HEIC: fotos para dispositivos Apple.
    ICNS: ícones para apps e pastas no macOS.
    ICO: ícones para programas, sites e atalhos.
    JPEG: fotos que abrem em qualquer lugar.
    JPEG XL: a melhor qualidade para o tamanho; poucos apps abrem ainda.
    PNG: capturas de tela, logotipos e transparência, sem perdas.
    TIFF: impressão, edição e arquivamento, sem perdas.
    WebP: Para páginas da web, com transparência e animações GIF ou APNG.
convert-profile = Perfil
convert-profile-hint = Os mesmos perfis de “{ nav-queue }”, incluindo os personalizados. Cada cópia fica com o menor arquivo que ainda atinge a pontuação SSIMULACRA2 mínima do perfil: a partir de cerca de 90 é difícil notar a diferença e 70 fica bom no tamanho normal. Um perfil personalizado também define a qualidade, ou a faixa que ele busca, e as configurações JPEG valem para cópias JPEG. Sem perdas mantém cada pixel, nos formatos que permitem.
convert-quality-range = Qualidade adaptativa · { $low }–{ $high }
convert-png-lossless = O PNG é sempre sem perdas. Animações GIF e WebP são convertidas para APNG com os mesmos pixels e o tamanho original.
convert-tiff-lossless = O TIFF é sempre sem perdas.
convert-bmp-lossless = O BMP usa RGB de 8 bits sem compressão e pode manter a transparência.
convert-ico-hint = Os ícones recebem cada um dos tamanhos 256, 128, 64, 48, 32, 24 e 16 para os quais a imagem é grande o bastante. Uma imagem que não seja quadrada é centralizada em um quadrado transparente. Ative “{ settings-strip-metadata }” para arquivos com EXIF ou XMP.
convert-icns-hint = Os ícones recebem cada um dos tamanhos 16, 32, 64, 128, 256, 512 e 1024 para os quais a imagem é grande o bastante, com as entradas para telas Retina. Uma imagem que não seja quadrada é centralizada em um quadrado transparente. Ative “{ settings-strip-metadata }” para arquivos com EXIF ou XMP.
convert-svg-hint = Os arquivos SVG são desenhados no tamanho definido pelas configurações de redimensionamento e podem ser ampliados. O texto usa as fontes instaladas neste computador; um arquivo que precise de uma fonte ausente é ignorado. Sem tamanho definido, um ícone do Windows é desenhado com 256 pixels no lado maior e um do macOS com 1024.
convert-alpha-hint = As imagens com transparência serão ignoradas.
convert-discard-hdr-hint = Usa a base SDR das fotos Ultra HDR JPEG e Apple HEIF com mapa de ganho compatíveis e descarta o mapa de ganho. Quando desligado, essas fotos são ignoradas.
convert-replace-transparency-hint = Preenche as áreas transparentes com a cor escolhida, para que a cópia fique totalmente opaca. Quando desligado, a transparência é mantida se o formato de destino a suportar; caso contrário, a imagem é ignorada.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Deixa os dados EXIF e XMP (câmera, data e localização) fora das cópias. O perfil de cor é mantido e a orientação já é aplicada aos pixels.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Remove das cópias o local onde as fotos foram tiradas e mantém os demais metadados. Uma foto cuja localização não possa ser removida com segurança é ignorada. Textos como legendas e palavras-chave não são verificados.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Adiciona às cópias JPEG, PNG e GIF um breve comentário indicando que foram convertidas pelo { $app }, com a versão, o formato de destino e o tamanho. Ajuda a identificar cópias convertidas, inclusive em outras ferramentas. O comentário ocupa cerca de 60 bytes. As cópias WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO e ICNS não o recebem.

statistics-conversions = Conversões
statistics-conversions-none = Ainda não há conversões de formato.
statistics-converted-files = Arquivos convertidos
statistics-conversions-size = Tamanho de entrada → saída
statistics-conversions-change = Variação de tamanho
settings-section-watched = Pastas monitoradas
watch-description = As novas imagens são otimizadas enquanto o { $app } estiver aberto, mesmo minimizado ou oculto na bandeja. Cada pasta salva cópias em uma pasta de saída ou substitui os originais.
watch-enable-path = Monitorar { $path }
watch-off = Monitoramento desativado
watch-active = Aguardando novas imagens
watch-paused = Monitoramento pausado
watch-waiting = Aguardando o lote atual
watch-starting = Iniciando o monitoramento…
watch-folder-unavailable = Pasta indisponível
watch-folders-required = Adicione uma pasta para começar a monitorar.
watch-output-required = Escolha uma pasta de saída antes de iniciar o monitoramento.
watch-output-unavailable = A pasta de saída está indisponível.
watch-output-contains-source = A pasta de saída não pode ser uma pasta monitorada nem conter uma.
watch-output-changed = A pasta de saída mudou de lugar. Selecione-a novamente nas configurações.
watch-start-failed = Não foi possível iniciar o monitoramento. Verifique se as pastas estão acessíveis.
watch-source-folders = Pastas para monitorar
watch-output-folder = Pasta de saída das imagens monitoradas
watch-recursive = Incluir subpastas
watch-initial = Processar também as imagens que já estão na pasta
watch-remove-path = Remover a pasta monitorada { $path }
watch-open-path = Abrir a pasta monitorada { $path }
watch-open-output = Abrir a pasta de saída { $path }
watch-edit-path = Editar a pasta monitorada { $path }
watch-editor = Pasta monitorada
watch-editor-new = Adicionar uma pasta monitorada
watch-editor-help = Estas configurações valem apenas para esta pasta e começam com as configurações de Otimizar.
watch-formats-all = Selecionar todos
watch-formats-none = Desmarcar todos
watch-format-disabled = Desativado nas Configurações.
watch-formats-empty = Esta pasta não fará nada até que um formato ativo nas Configurações seja selecionado.
watch-source-no-backup = Arquivos SVG, ICO e ICNS costumam ser arquivos de origem. Ao regravá-los aqui, nenhuma cópia de segurança é salva.
watch-replace-hint = Cada nova imagem é substituída quando a versão otimizada é menor. Antes disso, um backup é salvo.
watch-replace-no-backup = Cada nova imagem é substituída sem perguntar quando a versão otimizada é menor. Não é possível desfazer.
watch-replace-unavailable = O registro de substituições não está disponível. Os originais não foram alterados.
watch-save = Salvar
watch-remove-title = Parar de monitorar esta pasta?
watch-remove-note = { $path } e suas configurações serão removidas da lista. Nenhum arquivo será excluído.
watch-cancel-batch = Cancelar lote atual
watch-indicator = Pastas monitoradas · { $state } · { $count } processadas
watch-recent = Resultados recentes
watch-no-results = Nenhuma imagem monitorada foi processada nesta sessão.
compare-formats = Comparar formatos
compare-close = Fechar comparação
compare-profile = Perfil de conversão
compare-waiting = Aguardando o fim do lote das pastas monitoradas…
compare-reading = Lendo o original…
compare-original = Original
compare-original-format = Formato original
compare-picture = Imagem original: { $name }
compare-queued = Na fila
compare-running = Convertendo…
compare-column-size = Tamanho final
compare-column-score = SSIMULACRA2
compare-sorted =
    { $direction ->
        [ascending] { $label }, ordem crescente
       *[descending] { $label }, ordem decrescente
    }
compare-saving =
    { $direction ->
        [larger] { $change } maior
        [smaller] { $change } menor
       *[same] Mesmo tamanho
    }
compare-exact = Pixels idênticos
compare-below-target = Abaixo da meta de { $score }
compare-heic-colour-warning = As cores podem variar em outros aplicativos
compare-smallest = Menor cópia
compare-preview = Prévia
compare-preview-format = Ver prévia de { $format }
compare-preview-unavailable = Não foi possível decodificar a imagem para a prévia.
compare-use-format = Converter para este formato
compare-convert-format = Converter para { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Abrir o { $app }
tray-watch = Monitorar pastas
tray-quit = Sair do { $app }
