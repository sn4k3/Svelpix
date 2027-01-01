# Janela principal e etiquetas partilhadas. O nome do produto é sempre o
# marcador $app (de branding.toml); nunca o escreva literalmente.

app-tagline = Menos tamanho. O mesmo brilho.
image-filter = Imagens
replace-originals = Substituir originais
copy-destination-folder = Numa pasta à escolha
copy-name-example = Exemplo: { $name }
copy-name = Nome ou sufixo
copy-name-hint = Um texto sem {"{name}"} é acrescentado ao nome original: _web → IMG_1234_web.jpg. Com {"{name}"}, é o nome completo: {"{date}"}_{"{name}"} → 2026-07-14_IMG_1234.jpg. Ambos podem usar {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. {"{size}"} é a largura e a altura, como 1920x1080. {"{profile}"} é o perfil, como web-sharing. De {"{camera}"} a {"{focal}"} descrevem a captura e dão unknown quando a foto não o indica. A data é a da captura da foto ou, na sua falta, a que está no nome ou a da última alteração do ficheiro. {"{phone_name}"} também é um nome completo: IMG_20260714_183005. Uma data, pasta, câmara, objetiva ou dimensão que o nome original já tenha não é repetida. A extensão é acrescentada e um nome já usado recebe um número. Deixe vazio para o nome habitual.
copy-name-invalid = Use apenas os marcadores indicados, sem \ / : * ? " < > | e sem espaço ou ponto no fim
copy-name-presets = Nomes predefinidos
copy-name-preset-default = Predefinição
copy-name-preset-profile = Perfil
copy-name-preset-profile-quality = Perfil e qualidade
copy-name-preset-profile-score = Perfil e pontuação
copy-name-preset-size = Dimensões
copy-name-preset-date = Data e nome
copy-name-preset-date-time = Data, hora e nome
copy-name-preset-phone = Estilo de telemóvel
copy-name-preset-folder = Pasta e nome
copy-name-preset-camera = Câmara e nome
copy-limit = Tamanho máximo do ficheiro
copy-limit-hint = Uma cópia ainda maior é codificada de novo com menor qualidade até caber. As dimensões mantêm-se. Uma foto que ficaria visivelmente degradada com esse tamanho, ou sem qualidade para reduzir, é ignorada.
copy-limit-none = Sem limite
copy-limit-custom = Personalizado…
copy-limit-kb = { $size } KB
copy-limit-mb = { $size } MB
copy-limit-field = Tamanho em MB
copy-limit-invalid = Indique um tamanho entre { $low } e { $high } MB. Continua a ser usado o último tamanho válido.
copy-limit-needs-copies = O limite de tamanho aplica-se às cópias, não aos originais substituídos.
replace-hint = A otimização automática inicia a fila de imediato. Antes de cada substituição é guardada uma cópia de segurança.
backup-folder = Cópia de segurança numa pasta
backup-trash = Cópia na reciclagem
backup-none = Sem cópia de segurança
backup-default = Escolher pasta…
backup-trash-hint = A cópia fica na reciclagem até esta ser esvaziada.
backup-none-hint = A substituição é irreversível. A otimização automática inicia a fila de imediato.
backup-trash-error = Não foi possível confirmar o envio para a reciclagem. Verifique a cópia em { $path }.
action-replace = Otimizar e substituir
replace-store-required = A substituição requer uma pasta local de definições para as cópias de segurança.
app-provisional-name = Nome de trabalho provisório

drop-title = Arraste fotografias ou pastas para aqui
drop-hint = Otimize imagens sem alterar os originais.
drop-quick-toggles = Definições rápidas: SDR, metadados e mais
notice-dismiss = Fechar aviso
drop-active = Solte para adicionar

action-add-files = Adicionar ficheiros…
action-add-folder = Adicionar pasta…
action-optimize = Otimizar
action-preview-savings = Pré-visualizar poupança
action-preview-savings-tooltip = Experimenta os ficheiros em espera sem escrever nada. Demora quase tanto como a execução real. Desative a otimização automática para verificar os ficheiros antes de começarem.
estimate-running = A verificar { $done } de { $total }…
estimate-saved = Pouparia { $saved } ({ $percent })
estimate-none = Não há nada a poupar aqui.
estimate-larger = As cópias ocupariam mais { $size } do que os originais.
estimate-files = Ficheiros com resultado: { $count } de { $total }
action-cancel = Cancelar
action-pause = Pausa
action-resume = Retomar
action-stop = Parar
stop-title = Parar o trabalho?
stop-detail-batch = Os ficheiros concluídos são mantidos. Os que estão a ser processados agora não são escritos e os que estão em espera não são processados.
stop-detail-preview = A pré-visualização da poupança para. Nenhum ficheiro é escrito.
stop-detail-watched = Só o lote atual para. Os ficheiros concluídos são mantidos e os que estão a ser processados agora não são escritos. As pastas continuam vigiadas e os ficheiros em espera são processados a seguir.
stop-detail-update = A transferência para e nada é instalado.
notice-batch-crashed = O processamento parou inesperadamente. O que não foi concluído está novamente em espera.
notice-watch-crashed = O processamento parou inesperadamente. A vigilância está em pausa; retome-a para tentar de novo.
action-open-output = Abrir pasta
action-change-output = Alterar…
action-clear = Limpar lista
action-choose-output = Escolher pasta de saída…
action-settings = Definições
action-close = Fechar
action-done = Concluído

label-profile = Perfil de otimização
profile-show-list = Mostrar perfis em lista
option-changed = Diferente da predefinição
label-output = Saída
label-output-not-set = Não definida
label-auto-optimize = Otimizar automaticamente
label-recursive = Incluir subpastas
label-preservation = Proteção rigorosa de HDR e metadados

profile-lossless = Sem perdas
profile-lossless-desc = Preserva cada píxel da imagem. A poupança tende a ser menor.
profile-maximum-quality = Qualidade máxima
profile-maximum-quality-desc = Dá prioridade aos detalhes finos, mesmo que poupe menos espaço.
profile-balanced = Equilibrado
profile-balanced-desc = Recomendado para a maioria das fotos. Reduz o tamanho e preserva os detalhes.
profile-high-compression = Compressão elevada
profile-high-compression-desc = Ficheiros bem mais pequenos que continuam próximos do original.
profile-maximum-compression = Compressão máxima
profile-maximum-compression-desc = Dá prioridade a ficheiros mais pequenos. Pode perder algum detalhe.
profile-web-sharing = Web e partilha
profile-web-sharing-desc = Ficheiros muito mais pequenos para partilhar. Pode perder detalhe fino, por isso guarde os originais.
profile-tip-custom-desc = Usa as definições escolhidas, com uma codificação ou uma procura adaptativa.

summary-original = Tamanho original
summary-output = Tamanho final
summary-saved = Espaço poupado
summary-none = —
session-title = Resumo da sessão
session-optimized = { $count ->
        [one] { $count } ficheiro otimizado
       *[other] { $count } ficheiros otimizados
    }
profile-new = Novo…
profile-edit = Editar…
profile-default-name = Personalizado { $count }
profile-editor = Perfil personalizado
profile-name = Nome do perfil
profile-name-help = Escolha um nome único com 1 a 48 caracteres para identificar o perfil na lista.
profile-quality-help = De 1 a 100. Valores mais altos preservam mais detalhe, mas tendem a criar ficheiros maiores. Mesmo a 100 pode haver perdas.
profile-score-help = Compara a imagem otimizada com a original. Se a pontuação ficar abaixo deste valor, a fotografia é ignorada. Um mínimo mais alto é mais exigente.
profile-sampling-help = Original mantém a amostragem da fotografia. 4:4:4 preserva a resolução de cor. 4:2:2 reduz a resolução horizontal para metade e 4:2:0 reduz também a vertical.
profile-tables-help = Definem que detalhes o JPEG descarta. Comece com Robidoux. O Anexo K é a opção clássica e o MS-SSIM dá prioridade à semelhança visual.
profile-coding-help = O JPEG progressivo mostra primeiro uma versão pouco nítida e revela os detalhes à medida que a imagem carrega. Desative para carregar de cima para baixo.
profile-help = Este perfil codifica uma vez com as suas definições ou, se ativar, procura de forma adaptativa. As fotografias são ignoradas se a qualidade ou a poupança ficarem aquém. Os mapas de ganho HDR suportados são preservados.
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
profile-confirm-delete = Confirmar eliminação
profile-delete = Eliminar perfil
profile-save = Guardar e usar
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
profile-tip-savings = Poupança mínima · { $percent }% e { $kib } KiB
profile-tip-savings-percent = Poupança mínima · { $percent }%

summary-files =
    { $count ->
        [one] { $count } ficheiro
       *[other] { $count } ficheiros
    }

onboarding-title = Bem-vindo ao { $app }
onboarding-body = Escolha onde guardar as cópias otimizadas. O { $app } mantém a estrutura das pastas.
onboarding-choose = Escolher pasta de saída
onboarding-later = Mais tarde

notice-output-required = Escolha uma pasta de saída antes de otimizar.
session-counts = Otimizados { $optimized } · Ignorados { $skipped } · Cancelados { $cancelled } · Falhas { $failed }
notice-settings-recovered = Não foi possível ler o ficheiro de definições, pelo que estão em uso as predefinições. Sempre que possível, um ficheiro danificado é guardado como settings.invalid.toml na mesma pasta.
notice-dialog-failed = Não foi possível abrir a caixa de diálogo de ficheiros do sistema.
close-busy-title = Parar o trabalho e fechar?
close-busy-detail = O { $app } ainda está a processar imagens. Se fechar agora, o trabalho para: os ficheiros concluídos são mantidos, os inacabados não são escritos e os originais nunca são alterados.
close-busy-close = Fechar mesmo assim
close-busy-keep = Continuar a trabalhar
notice-closing = A parar o trabalho em curso antes de fechar…

about-title = Acerca do { $app }
about-version = Versão { $version }
about-provisional = “{ $app }” é um nome de trabalho provisório.
about-copyright = Copyright { $years } © { $publisher }
about-author = Autor: { $author }
about-license = Licenciado ao abrigo da Licença Apache 2.0.
about-description = O { $app } otimiza e converte imagens localmente e guarda cópias por predefinição.
about-section-system = Sistema
about-section-components = Componentes
about-version-label = Versão
about-build-release = Compilação de lançamento
about-build-debug = Compilação de depuração
about-os = Sistema operativo
about-target = Plataforma de compilação
about-cpu = Processador
about-cpu-threads =
    { $count ->
        [one] { $count } thread
       *[other] { $count } threads
    }
about-memory = Memória
about-graphics = Placa gráfica
about-graphics-software = renderização por software
about-unknown = Desconhecido
about-displays = Ecrãs
about-display-primary = principal
about-display-current = esta janela
about-data-folder = Pasta de dados
about-data-folder-none = Não disponível
about-ui = Interface
about-decoder = Descodificador JPEG
about-encoder = Codificador JPEG
about-transcoder = Transcodificador JPEG sem perdas
about-metric = Métrica de qualidade
about-schema = Esquema de resultados
about-copy = Copiar informação
about-copied = Informação copiada para a área de transferência.
about-open-data = Abrir pasta de dados
notice-history-unavailable = O lote terminou, mas não foi possível atualizar o histórico local: { $error }
preview-before = Original · { $size }
preview-after = Cópia otimizada · { $size }
preview-after-convert = Cópia convertida · { $size }
preview-loading = A carregar a pré-visualização…
preview-failed = Não foi possível mostrar a pré-visualização: { $error }
preview-icon-no-picture = Este ícone só tem imagens JPEG 2000 ou de formatos antigos, que não podem ser mostradas.
preview-note = Pré-visualização SDR, cores mostradas como sRGB
preview-gestures = Vistas sincronizadas · Use a roda para ampliar e arraste para mover
preview-slider-gestures = Use a roda para ampliar e arraste para mover · Arraste o divisor para comparar
preview-slider = Comparar com um divisor deslizante
preview-divider = Divisor da comparação
quick-toggles-title = Definições rápidas
quick-toggles-hint = Ctrl duas vezes ou Esc para fechar
preview-zoom-in = Ampliar
preview-zoom-out = Reduzir
preview-fit = Ajustar
preview-fit-hint = Ajustar a fotografia inteira ao painel
preview-native = 1:1
preview-size-mismatch = O original e a cópia têm dimensões diferentes.
preview-native-hint = Tamanho real · Um píxel da imagem por píxel do ecrã
preview-zoom = { $percent }%
preview-close = Fechar pré-visualização
preview-open-row = Abrir a pré-visualização antes e depois de { $name }
settings-section-history = Histórico
settings-history-enabled = Manter um histórico local (reconhece cópias já feitas pelo { $app })
settings-history-privacy = Modo de privacidade: não guardar caminhos de ficheiros
settings-history-retention = Manter registos durante
settings-history-days = { $days ->
        [one] { $days } dia
       *[other] { $days } dias
    }
settings-history-forever = Sempre
settings-history-loading = A carregar o histórico…
settings-history-unavailable = O histórico não está disponível: { $error }
settings-history-empty = O histórico está vazio.
settings-history-recent = Registos recentes (mais recentes primeiro, hora local)
settings-history-search = Pesquisar nomes ou caminhos de ficheiros
settings-history-matches = A mostrar { $count } de { $total } resultados
action-history-load-more = Carregar mais
settings-history-stats = { $entries ->
        [one] { $entries } registo
       *[other] { $entries } registos
    }, { $optimized ->
        [one] { $optimized } otimizado
       *[other] { $optimized } otimizados
    }, { $saved } poupados no total.
action-clear-history = Limpar histórico
action-clear-history-confirm = Clique de novo para eliminar todo o histórico
notice-history-cleared = { $count ->
        [one] { $count } registo do histórico eliminado.
       *[other] { $count } registos do histórico eliminados.
    }
action-restore-original = Repor original
action-restore-original-for = Repor o original de { $name }
history-restore-title = Repor o original?
history-restore-detail = A versão otimizada de { $name } vai ser substituída pelo original da cópia de segurança.
history-restore-done = O original de { $name } foi reposto.
history-restore-failed = { $name } não foi reposto. { $reason }
history-restore-already = Este original já foi reposto.
history-restore-replaced-again = O ficheiro voltou a ser substituído mais tarde. Reponha primeiro essa substituição mais recente.
history-restore-no-backup = Não existe cópia de segurança deste original.
history-restore-backup-missing = Falta o ficheiro da cópia de segurança.
history-restore-file-missing = O ficheiro já não está onde foi substituído.
history-restore-changed = O ficheiro foi alterado depois de ser substituído, por isso fica como está. O original continua na cópia de segurança.
history-restore-busy = Aguarde que o processamento em curso termine.

## Help menu

help-menu = Ajuda
help-about = Acerca do { $app }
help-user-guide = Guia do utilizador
help-whats-new = Novidades
help-check-updates = Procurar atualizações
help-report-issue = Reportar um problema
help-ask-question = Fazer uma pergunta
help-suggest = Sugerir uma melhoria ou nova funcionalidade
help-report-compatibility = Reportar um ficheiro HDR ou Motion Photo
help-report-security = Reportar uma vulnerabilidade de segurança
help-copy-system-info = Copiar informações do sistema
help-open-settings-folder = Abrir pasta das definições
help-website = Website (GitHub)
help-donate = Fazer um donativo
help-donate-github = GitHub Sponsors
help-donate-kofi = Ko-fi
help-donate-paypal = PayPal

profile-mode = Compressão
profile-mode-help = A compressão adaptativa procura a qualidade mais baixa, até ao seu máximo, que ainda cumpre a pontuação SSIMULACRA2 mínima. Desligada, a fotografia é codificada uma vez na qualidade escolhida.
profile-adaptive = Compressão adaptativa
profile-group-all = Todos os formatos
profile-group-formats = Qualidade por formato
profile-group-formats-help = Cada codificador tem a sua escala de qualidade, por isso o mesmo número dá resultados diferentes. Ative um formato para lhe dar uma qualidade própria. Os restantes usam a qualidade acima.
profile-format-shared = Usa a qualidade acima
profile-quality-range = Intervalo de qualidade
profile-quality-range-help = A procura começa no topo e desce enquanto a fotografia cumprir a pontuação mínima, nunca abaixo do limite inferior. Um limite inferior mais alto garante mais detalhe.
profile-summary-adaptive = Adaptativo · Qualidade { $min }–{ $quality } · SSIMULACRA2 mínimo { $score }
profile-tip-custom-adaptive = Qualidade adaptativa · { $min }–{ $quality }
    Subamostragem · { $sampling }
    Tabelas · { $tables } · { $coding }
label-resize = Redimensionar
resize-none = Sem redimensionamento
resize-none-desc = As cópias mantêm as dimensões originais.
resize-needs-copies = O redimensionamento só se aplica a cópias. Desative a substituição dos originais para o usar.
resize-default-name = Redimensionar { $count }
resize-unlimited = Sem limite
resize-editor = Perfil de redimensionamento
resize-help = Estas regras aplicam-se apenas a cópias. As fotografias nunca são ampliadas, e as que já estão dentro dos limites são otimizadas como habitualmente.
resize-long-edge = Lado maior
resize-long-edge-help = Limita o lado mais comprido, seja qual for a orientação. Deixe vazio para não limitar.
resize-box = Caixa delimitadora
resize-box-help = Largura e altura máximas. Qualquer uma pode ficar vazia. A caixa roda com a fotografia, exceto com orientação fixa.
resize-box-width = Largura máxima
resize-box-height = Altura máxima
resize-megapixels = Megapíxeis
resize-megapixels-help = Limita o total de píxeis, por exemplo 12 para 12 MP. Deixe vazio para não limitar.
resize-aspect = Proporção
resize-aspect-help = Recorta o centro da fotografia nesta proporção antes de redimensionar. Original mantém a fotografia inteira.
resize-aspect-original = Original
resize-aspect-custom = Personalizada
resize-orientation = Orientação
resize-orientation-help = Por predefinição, a proporção e a caixa acompanham a fotografia: 4:5 passa a 5:4 numa fotografia horizontal. Fixe a orientação para as aplicar tal como foram introduzidas.
resize-fixed-orientation = Orientação fixa
resize-unit-px = px
resize-unit-mp = MP
resize-invalid-number = Introduza píxeis inteiros até 65 535 e megapíxeis até 1000, ou deixe o campo vazio.
resize-invalid-aspect = Introduza a proporção como largura:altura, por exemplo 3:4.
resize-empty = Defina pelo menos uma regra.
resize-rule-long-edge = Lado maior ≤ { $px } px
resize-rule-width = Largura ≤ { $px } px
resize-rule-height = Altura ≤ { $px } px
resize-rule-box = Dentro de { $width } × { $height } px
resize-rule-megapixels = ≤ { $mp } MP
resize-rule-aspect = Recorte { $ratio }
resize-preset-web = Web (2560 px)
resize-preset-email = Email (1600 px)
resize-preset-full-hd = Full HD (1920 × 1080)
resize-preset-uhd-4k = 4K UHD (3840 × 2160)
resize-preset-max-12mp = 12 megapíxeis
resize-preset-square = Quadrado 1:1 (1080 px)
resize-preset-portrait-4-5 = Retrato 4:5 (1080 × 1350)
resize-preset-wallpaper-16-9 = Fundo de ecrã 16:9 (4K)
resize-preset-print-3-2 = Impressão 3:2

## Updates

update-check-now = Procurar atualizações
update-checking = A procurar atualizações…
update-up-to-date = O { $app } está atualizado ({ $version }).
update-current = Tem a versão { $version }.
update-available-title = Está disponível o { $app } { $version }
update-badge = Atualização disponível
update-badge-progress = A atualizar…
update-whats-new = Novidades
update-install = Instalar e reiniciar
update-skip = Ignorar esta versão
update-later = Mais tarde
update-close = Fechar
update-cancel = Cancelar
update-retry = Tentar novamente
update-release-page = Página da versão
update-downloading = A transferir { $done } de { $total }
update-installing = A instalar. O { $app } reinicia sozinho quando terminar.
update-cancelled = A transferência foi cancelada.
update-manual = Esta cópia não se consegue atualizar sozinha. Transfira a versão { $version } na página da versão.
update-admin-prompt = O sistema vai pedir a palavra-passe de administrador para instalar o pacote.
update-wait-batch = Termine ou pare a otimização em curso antes de atualizar.
update-error-network = Não foi possível contactar o GitHub. Verifique a ligação e tente mais tarde.
update-error-unsupported = Esta cópia não se consegue atualizar sozinha. Transfira a nova versão na página da versão.
update-error-checksum = Não foi possível verificar a transferência, por isso não foi instalada.
update-error-not-writable = Não é possível escrever em { $path }. Mova o { $app } para uma pasta com permissão de escrita, ou atualize a partir da página da versão.
update-error-elevation = São precisos direitos de administrador e não há forma de pedir a palavra-passe. Instale o pacote a partir da página da versão.
update-error-install = A instalação falhou ({ $detail }). A versão atual não foi alterada.
profile-formats =
    A qualidade e a procura adaptativa aplicam-se a AVIF, HEIC, JPEG, JPEG XL com perdas e WebP com perdas.
    GIF, JPEG XL sem perdas, ICNS, ICO, PNG, TIFF e WebP sem perdas mantêm-se sem perdas.
    O SVG mantém-se exato com Sem perdas; os outros perfis podem arredondar os seus números.

nav-convert = Converter
convert-files = Ficheiros a converter ({ $count })
convert-drop-hint = Converta imagens para outro formato e conserve os originais.
convert-status-running = A converter…
convert-status-done = Convertida
convert-output-required = Escolha uma pasta de destino antes de converter.
convert-copy-queue-files = Copiar ficheiros de «{ nav-queue }»
convert-use-queue-quality = Usar o perfil de «{ nav-queue }»
convert-retry-skipped = Repetir ignorados
convert-retry-skipped-tooltip = Voltar a colocar os ficheiros ignorados na lista de conversão ({ $count })
convert-discard-hdr = Converter HDR em SDR
convert-drop-unknown-metadata = Remover metadados não reconhecidos
convert-drop-unknown-metadata-hint = Remove dados privados da câmara e outros metadados não reconhecidos em vez de ignorar a fotografia. Dados após a imagem continuam a ser ignorados.
convert-only-smaller = Manter só ficheiros mais pequenos
convert-only-smaller-hint = Ignora uma cópia que não seja mais pequena do que o original ou que não atinja a pontuação mínima. Desligado, todas as fotografias são convertidas, na qualidade máxima se a pontuação estiver fora de alcance.
convert-replace-transparency = Substituir a transparência por uma cor
convert-background-colour = Cor de fundo
convert-same-folder = Mesma pasta
convert-another-folder = Outra pasta
convert-heic-unavailable = O formato HEIC requer as Extensões de Imagem HEIF e as Extensões de Vídeo HEVC no Windows, o ImageIO no macOS ou a libheif com libde265 e x265 no Linux.
settings-format-heic = HEIC
settings-format-auto = Automático (o mais pequeno)
convert-auto-hint = Experimenta formatos compatíveis que preservam a imagem, incluindo a transparência, e guarda a cópia mais pequena. O modo automático demora mais do que escolher um único formato.
convert-gif-hint = O GIF guarda até 256 cores por fotograma e aceita píxeis totalmente transparentes ou opacos. A transparência parcial requer uma cor de fundo. O GIF mantém XMP. Ative “{ settings-strip-metadata }” para ficheiros com EXIF.
convert-target-format = Formato de destino
convert-target-format-hint =
    O tipo de ficheiro das cópias. Para que serve cada um:
    Automático: a cópia mais pequena entre os formatos adequados à imagem.
    AVIF: fotografias pequenas para a web.
    BMP: programas antigos do Windows; sem compressão e grande.
    GIF: gráficos simples e animações, até 256 cores.
    HEIC: fotografias para dispositivos Apple.
    ICNS: ícones para apps e pastas no macOS.
    ICO: ícones para programas, sites e atalhos.
    JPEG: fotografias que abrem em qualquer lado.
    JPEG XL: a melhor qualidade para o tamanho; ainda poucas aplicações o abrem.
    PNG: capturas de ecrã, logótipos e transparência, sem perdas.
    TIFF: impressão, edição e arquivo, sem perdas.
    WebP: Para páginas web, com transparência e animações GIF ou APNG.
convert-profile = Perfil
convert-profile-hint = Os mesmos perfis de «{ nav-queue }», incluindo os personalizados. Cada cópia fica com o ficheiro mais pequeno que ainda atinge a pontuação SSIMULACRA2 mínima do perfil: a partir de cerca de 90 é difícil notar a diferença e 70 parece bem no tamanho normal. Um perfil personalizado define também a qualidade, ou o intervalo que procura, e as definições JPEG aplicam-se às cópias JPEG. Sem perdas mantém cada píxel, nos formatos que o permitem.
convert-quality-range = Qualidade adaptativa · { $low }–{ $high }
convert-png-lossless = O PNG é sempre sem perdas. As animações GIF e WebP são convertidas para APNG com os mesmos píxeis e o tamanho original.
convert-tiff-lossless = O TIFF é sempre sem perdas.
convert-bmp-lossless = O BMP usa RGB de 8 bits sem compressão e pode manter a transparência.
convert-ico-hint = Os ícones recebem cada um dos tamanhos 256, 128, 64, 48, 32, 24 e 16 para os quais a imagem tem dimensão suficiente. Uma imagem que não seja quadrada é centrada num quadrado transparente. Ative «{ settings-strip-metadata }» para ficheiros com EXIF ou XMP.
convert-icns-hint = Os ícones recebem cada um dos tamanhos 16, 32, 64, 128, 256, 512 e 1024 para os quais a imagem tem dimensão suficiente, com as entradas para ecrãs Retina. Uma imagem que não seja quadrada é centrada num quadrado transparente. Ative «{ settings-strip-metadata }» para ficheiros com EXIF ou XMP.
convert-svg-hint = Os ficheiros SVG são desenhados no tamanho dado pelas definições de redimensionamento e podem ser ampliados. O texto usa os tipos de letra instalados neste computador; um ficheiro que precise de um tipo de letra em falta é ignorado. Sem tamanho definido, um ícone do Windows é desenhado com 256 píxeis no lado maior e um do macOS com 1024.
convert-alpha-hint = As imagens com transparência serão ignoradas.
convert-discard-hdr-hint = Usa a base SDR das fotografias Ultra HDR JPEG e Apple HEIF com mapa de ganho suportadas e descarta o mapa de ganho. Quando desligado, estas fotografias são ignoradas.
convert-replace-transparency-hint = Preenche as áreas transparentes com a cor escolhida, para que a cópia fique totalmente opaca. Quando desligado, a transparência é mantida se o formato de destino a suportar; caso contrário, a imagem é ignorada.
convert-strip-metadata = { settings-strip-metadata }
convert-strip-metadata-hint = Deixa os dados EXIF e XMP (câmara, data e localização) fora das cópias. O perfil de cor é mantido e a orientação já é aplicada aos píxeis.
convert-strip-location = { settings-strip-location }
convert-strip-location-hint = Remove das cópias o local onde as fotos foram tiradas e mantém os restantes metadados. Uma foto cuja localização não possa ser removida em segurança é ignorada. Textos como legendas e palavras-chave não são verificados.
convert-comment = { settings-optimization-comment }
convert-comment-hint = Adiciona às cópias JPEG, PNG e GIF um breve comentário a indicar que foram convertidas pelo { $app }, com a versão, o formato de destino e o tamanho. Ajuda a identificar cópias convertidas, também noutras ferramentas. O comentário ocupa cerca de 60 bytes. As cópias WebP, AVIF, JPEG XL, HEIC, TIFF, BMP, ICO e ICNS não o recebem.

statistics-conversions = Conversões
statistics-conversions-none = Ainda não há conversões de formato.
statistics-converted-files = Ficheiros convertidos
statistics-conversions-size = Tamanho de entrada → saída
statistics-conversions-change = Variação de tamanho
settings-section-watched = Pastas vigiadas
watch-description = As novas imagens são otimizadas enquanto o { $app } estiver aberto, mesmo minimizado ou oculto na área de notificação. Cada pasta guarda cópias numa pasta de destino ou substitui os originais.
watch-enable-path = Vigiar { $path }
watch-off = Vigilância desativada
watch-active = À espera de novas imagens
watch-paused = Vigilância em pausa
watch-waiting = À espera que o lote atual termine
watch-starting = A iniciar a vigilância…
watch-folder-unavailable = Pasta indisponível
watch-folders-required = Adicione uma pasta para começar a vigiar.
watch-output-required = Escolha uma pasta de destino antes de iniciar a vigilância.
watch-output-unavailable = A pasta de destino está indisponível.
watch-output-contains-source = A pasta de destino não pode ser uma pasta vigiada nem conter uma.
watch-output-changed = A pasta de destino mudou de local. Selecione-a novamente nas definições.
watch-start-failed = Não foi possível iniciar a vigilância. Verifique se as pastas estão acessíveis.
watch-source-folders = Pastas a vigiar
watch-output-folder = Pasta de destino das imagens vigiadas
watch-recursive = Incluir subpastas
watch-initial = Processar também as imagens que já estão na pasta
watch-remove-path = Remover a pasta vigiada { $path }
watch-open-path = Abrir a pasta vigiada { $path }
watch-open-output = Abrir a pasta de destino { $path }
watch-edit-path = Editar a pasta vigiada { $path }
watch-editor = Pasta vigiada
watch-editor-new = Adicionar uma pasta vigiada
watch-editor-help = Estas definições aplicam-se apenas a esta pasta e começam com as definições de Otimizar.
watch-formats-all = Selecionar todos
watch-formats-none = Desmarcar todos
watch-format-disabled = Desativado nas Definições.
watch-formats-empty = Esta pasta não fará nada até que seja selecionado um formato ativo nas Definições.
watch-source-no-backup = Os ficheiros SVG, ICO e ICNS são muitas vezes ficheiros de origem. Ao reescrevê-los aqui, não é guardada uma cópia de segurança.
watch-replace-hint = Cada nova imagem é substituída quando a versão otimizada é mais pequena. Antes disso, é guardada uma cópia de segurança.
watch-replace-no-backup = Cada nova imagem é substituída sem perguntar quando a versão otimizada é mais pequena. Não é possível anular.
watch-replace-unavailable = O registo de substituições não está disponível. Os originais não foram alterados.
watch-save = Guardar
watch-remove-title = Deixar de vigiar esta pasta?
watch-remove-note = { $path } e as respetivas definições são removidas da lista. Nenhum ficheiro é eliminado.
watch-cancel-batch = Cancelar o lote atual
watch-indicator = Pastas vigiadas · { $state } · { $count } processadas
watch-recent = Resultados recentes
watch-no-results = Ainda não foram processadas imagens vigiadas nesta sessão.
compare-formats = Comparar formatos
compare-close = Fechar comparação
compare-profile = Perfil de conversão
compare-waiting = À espera que o lote das pastas vigiadas termine…
compare-reading = A ler o original…
compare-original = Original
compare-original-format = Formato original
compare-picture = Imagem original: { $name }
compare-queued = Em fila
compare-running = A converter…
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
        [smaller] { $change } mais pequeno
       *[same] Mesmo tamanho
    }
compare-exact = Píxeis idênticos
compare-below-target = Abaixo do objetivo de { $score }
compare-heic-colour-warning = As cores podem variar noutras aplicações
compare-smallest = Cópia mais pequena
compare-preview = Pré-visualizar
compare-preview-format = Pré-visualizar em { $format }
compare-preview-unavailable = Não foi possível descodificar a imagem para a pré-visualização.
compare-use-format = Converter para este formato
compare-convert-format = Converter para { $format }
compare-preview-title = { $name } · { $format }

## Tray icon menu

tray-open = Abrir o { $app }
tray-watch = Vigiar pastas
tray-quit = Sair do { $app }
