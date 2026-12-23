# Guia do usuário do Spacewise

> Versão em inglês: [guide.en.md](guide.en.md). As duas versões dizem a mesma coisa; se algum dia forem diferentes, vale a versão em espanhol ([guide.es.md](guide.es.md)).

Este guia é para quem não é técnico. Ele explica, tela por tela, o que o Spacewise faz e como usá-lo sem preocupação. Os nomes de botões e telas são os que você vê na versão em português do aplicativo.

## Conteúdo

1. [O que o Spacewise é e o que ele não faz](#1-o-que-o-spacewise-é-e-o-que-ele-não-faz)
2. [Instalação](#2-instalação)
3. [Primeira análise e a tela Resumo](#3-primeira-análise-e-a-tela-resumo)
4. [Explorar](#4-explorar)
5. [Limpeza](#5-limpeza)
6. [Limpeza agendada](#6-limpeza-agendada)
7. [Configurações](#7-configurações)
8. [Atualizações](#8-atualizações)
9. [A linha de comando (spacewise-cli)](#9-a-linha-de-comando-spacewise-cli)
10. [Privacidade, problemas e relatórios](#10-privacidade-problemas-e-relatórios)

## 1. O que o Spacewise é e o que ele não faz

O Spacewise mostra o que está ocupando espaço nos seus discos e ajuda você a liberar o que não precisa: arquivos temporários, caches de programas, downloads de atualizações e coisas parecidas.

O que ele **faz**:

- Mede seus discos e mostra o resultado em gráficos e listas.
- Sugere o que pode ser limpo, com uma explicação de **o que você perde** em cada caso.
- Mostra uma **prévia** antes de tocar em qualquer coisa. Até você confirmar, nada é movido nem apagado.

O que ele **não faz**:

- **Ele nunca apaga nada fora das suas regras.** Só limpa lugares conhecidos, guardados em uma lista fechada dentro do programa. Seus documentos e fotos não estão nessa lista (em Downloads ele só pode sugerir instaladores, para você conferir). As áreas do sistema aparecem como protegidas, com um cadeado: só são medidas. Só se você pedir (duplicados ou modo avançado) é que qualquer outra coisa vai para a Lixeira.
- **O que o Spacewise mesmo limpa vai para a Lixeira,** e você pode recuperar de lá. O que as ferramentas externas (npm, pnpm…) e as limpezas de administrador removem não vai para lá e **não pode ser recuperado**; o aplicativo avisa antes de você confirmar. A exclusão permanente do resto é opcional, só para algumas regras seguras, e pede uma confirmação extra (veja [Limpeza](#5-limpeza)).
- **Ele não usa a rede,** a não ser para procurar uma versão nova (e isso pode ser desativado em Configurações) e, só se você permitir, para enviar relatórios de erro.
- O aplicativo sempre roda sem direitos de administrador. Só quando você pede algo que os exige é que o Windows pergunta antes (veja [Limpar como administrador](#limpar-como-administrador)).
- **Ele não limpa discos de rede,** embora os analise. **Nos discos removíveis** (um pen drive, por exemplo) só limpa se forem NTFS com a Lixeira ativada: só arquivos, sempre para a Lixeira e depois de uma confirmação separada que diz o nome do disco; nada vem marcado, e ali não agem as limpezas de ferramentas nem as de administrador. Os outros discos removíveis são analisados, mas não são limpos. Unidades de CD e discos RAM não são analisados.

## 2. Instalação

### Antes de começar

- O Spacewise é para **Windows 10 (versão 22H2 ou posterior) e Windows 11, 64 bits**.
- Ele precisa do **WebView2** (o mecanismo de páginas da Microsoft). Se não estiver instalado, o aplicativo avisa e não abre nenhuma janela.

### Instalador

O instalador instala o Spacewise **só para o seu usuário**, em `C:\Users\usuario\AppData\Local\Programs\Spacewise`. Ele não pede direitos de administrador e não deixa escolher outra pasta.

Enquanto a assinatura paga não existir, o Windows pode mostrar um aviso do **SmartScreen** (“O Windows protegeu seu computador”) ao abrir o instalador. Isso é normal para um programa sem assinatura paga. Para continuar, clique em “Mais informações” e depois em “Executar assim mesmo”. Se preferir verificar o download antes, o [guia de assinatura](signing.en.md) explica como olhar o hash dele (SHA-256).

### Versão portátil

A versão portátil é um zip que não se instala. Descompacte-o em uma pasta própria, vazia, e abra `Spacewise.exe`.

**Você pode colocá-la em qualquer pasta**: a Área de Trabalho, Downloads, `D:\Tools`, um pen drive. A versão portátil não se recusa a iniciar por causa das permissões da pasta ou do disco em que está. A pasta `data\` dela recebe permissões próprias sempre que possível (em um disco FAT32 ou exFAT não é possível, então ela fica sem proteção). O que precisa mesmo de NTFS é o disco fixo que você **analisa**: um disco fixo em FAT32 ou exFAT aparece na lista, marcado como “Formato não compatível”. Pen drives e discos removíveis são analisados em qualquer formato, mas a análise como administrador só existe em NTFS.

O que é diferente na versão portátil:

- **Tarefas agendadas só em uma pasta própria em um disco fixo.** Com o arquivo `portable`, em um disco fixo (não um pen drive nem um disco de rede) e em uma pasta em que só o seu usuário possa gravar, a seção [Limpeza agendada](#6-limpeza-agendada) funciona com o `spacewise-cli.exe` dessa pasta. Se você mover a pasta, essas tarefas não fazem nada e o Spacewise avisa na próxima vez que você o abrir.
- **Ela só se atualiza quando você confirma.** Se houver uma versão nova, ele avisa. Quando a versão traz o zip portátil assinado, “Baixar” o baixa, verifica a assinatura e troca os programas na próxima vez que você abrir o Spacewise; se a troca falhar, os programas anteriores ficam. Caso contrário, oferece “Abrir a página de downloads”.
- **Ela não acrescenta sua pasta ao caminho de busca de DLLs:** o programa nunca carrega bibliotecas de lá.

**Onde ela guarda seus dados.** Depende de um **arquivo** chamado `portable` (sem extensão) que deve estar na mesma pasta que `Spacewise.exe`:

- **Com o arquivo `portable`:** os dados vão para a pasta `data` ao lado do `.exe`. Se não conseguir gravar lá, ou se `data` for um link ou um arquivo, o aplicativo não inicia e avisa; ele nunca troca em silêncio para o outro local.
- **Sem ele:** os dados vão para `C:\Users\usuario\AppData\Local\Spacewise`, igual à versão instalada.

**Como atualizar a versão portátil à mão.** Baixe o zip novo na página de downloads, descompacte-o em uma pasta nova e vazia, copie para lá o seu arquivo `portable` e, se quiser manter seus dados, a pasta `data`. Quando você tiver conferido que a nova funciona, apague a pasta antiga.

## 3. Primeira análise e a tela Resumo

Ao abrir o Spacewise, você vê à esquerda a lista de **Discos** (com quanto espaço livre cada um tem), a **Nuvem** se você usa o Google Drive para computador, e as seções **Resumo**, **Explorar**, **Limpeza**, **Duplicados**, **Histórico**, **Configurações** e **Sobre**. Pelo teclado, Alt e um número de 1 a 7 abre cada uma.

Na primeira vez, as boas-vindas deixam você analisar logo, **Fazer o tour** ou **Ler o guia**. O tour mostra cada função clique a clique, com um disco de exemplo: ele não lê nem toca no seu. Este guia também está dentro do aplicativo, sem internet: clique em **?** no canto superior direito, ou aperte F1, e ele abre no tópico da tela em que você está. De lá você pode buscar, repetir o tour ou fazer só o de um tópico.

A janela lembra o tamanho e o lugar dela. Se aquele monitor não estiver mais conectado, ela abre centralizada no principal.

1. Escolha um disco.
2. Clique em **Analisar agora**. Você vê quanto já foi lido e “Os maiores até agora”. Você pode clicar em **Cancelar análise** a qualquer momento; se cancelar, nada é salvo e a análise anterior do disco é mantida.
3. Quando terminar, o Resumo mostra:
   - **Para que o disco é usado:** uma barra por categoria (Jogos, Aplicativos, Sistema, Desenvolvimento, Outros, Arquivos temporários e caches, Arquivos pessoais, Nuvem, “Sistema e não contabilizado” e Livre). **Ver como tabela** mostra o mesmo em uma tabela com o tamanho e a parte do disco.
   - **Quanto poderia ser liberado:** uma frase com o que volta sozinho e outra com o que vale a pena conferir antes. **Escolher o que limpar** leva você a [Limpeza](#5-limpeza).
   - **Na Lixeira:** o que a Lixeira desse disco ocupa, com **Esvaziar a Lixeira…**.
   - **O que mudou:** as pastas que mais cresceram (em vermelho, com um sinal de mais) ou diminuíram (em verde, com um sinal de menos) desde a análise anterior. Clique em uma para vê-la no mapa. Aparece a partir da segunda análise do disco.

A análise só lê nomes e tamanhos: ela não abre seus arquivos. Arquivos da nuvem (o OneDrive, por exemplo) que não estão baixados contam como 0 byte no seu disco e não são baixados.

Um tamanho com **até** na frente é um máximo: parte dele é decidida pela ferramenta que limpa (npm, pnpm, Windows…) e não pode ser conhecida de antemão.

### Diferenças com o Windows

A soma do que foi analisado quase nunca coincide, ao byte, com o que o Windows diz que está usado, e isso é normal:

- **A análise soma mais.** Alguns arquivos compartilham o mesmo espaço no disco: o Windows guarda uma cópia e a mostra em várias pastas (comum com componentes do Windows e algumas ferramentas de desenvolvimento). Outros vivem na nuvem e só ocupam espaço quando você os abre. O Spacewise soma cada arquivo onde ele aparece; o Windows conta o que realmente está usado. O Resumo diz isso com a frase “O que foi analisado soma … a mais do que o Windows conta”.
- **O Windows conta mais.** São pastas do sistema e pastas de outras contas que o seu usuário não pode abrir, além do que o Windows reserva para si. Elas aparecem como **Sistema e não contabilizado**. [Analisar como administrador](#analisar-como-administrador) inclui essas pastas.

Não falta nem sobra nada no seu disco: são duas formas de contar.

### Análises salvas

Quando uma análise termina, o Spacewise a salva no seu computador, uma por disco. Na próxima vez que você abrir o aplicativo, o Resumo desse disco mostra a última análise com a data, e **Explorar** pode abrir o mapa dela.

Uma análise salva serve para olhar, não para limpar: os arquivos podem ter mudado desde então. Para limpar, clique em **Analisar agora**.

Enquanto o aplicativo fica aberto, as análises feitas nele ficam na memória: você pode ir de um disco para outro e voltar sem esperar, e elas continuam valendo para limpar. Com discos enormes, a mais antiga pode ter de ser aberta de novo.

### Analisar como administrador

A seta ao lado de **Analisar agora** abre **Analisar como administrador…**. Ela lê o índice de arquivos do disco em vez de ir pasta por pasta, e o Windows pergunta a você antes. Ela também inclui as pastas que o seu usuário não consegue ler, e costuma ser mais rápida. Se o índice de um disco não puder ser lido, o Spacewise faz a análise normal.

A próxima análise como administrador do mesmo disco lê só o que mudou desde a última, desde que o Windows ainda guarde o registro dessas mudanças; senão, ele lê o índice inteiro de novo.

Enquanto lê o índice de um disco grande, o programa que trabalha como administrador pode usar várias centenas de MB de memória (cerca de 770 MB com sete milhões de arquivos); ele os devolve quando termina.

Se a pasta onde o Spacewise está puder ser gravada por outras contas do PC (por exemplo `D:\Tools` em muitos PCs, uma pasta compartilhada ou um pen drive em exFAT), a opção aparece desativada e diz por quê: de lá o Spacewise não pede direitos de administrador, para que ninguém mais possa trocar o programa que os receberia. Mova o Spacewise para uma pasta que só você possa alterar, por exemplo dentro da sua pasta de usuário; a versão instalada já fica em uma.

Se você tem o Windows Sandbox ou contêineres do Windows, as camadas deles (`C:\ProgramData\Microsoft\Windows\Containers\Layers` e `BaseImages`) só são medidas assim. A análise normal não entra nelas, porque abri-las faz o Windows acumular memória até você reiniciar, e elas aparecem em “Sistema e não contabilizado”.

### Nuvem

Se um disco guarda o cache do Google Drive, o Resumo diz quanto ele ocupa e como reduzi-lo. O Spacewise não toca nesse cache. Nas pastas do OneDrive que permitem, **Liberar espaço (continua na nuvem)** deixa o conteúdo só na internet: os arquivos continuam aparecendo e são baixados quando você os abre.

Escolher **Google Drive** à esquerda mostra o que ele usa neste PC. O mapa distingue a soma dos arquivos que o Google Drive mostra, o que o Windows diz que está usado (em geral, toda a sua conta do Google) e o que está baixado aqui. **Ver o mapa** mostra as pastas dele por tamanho, lendo só nomes e tamanhos e sem baixar nada; nada pode ser limpo a partir dali. **Abrir no Google** abre o armazenamento da sua conta no navegador.

## 4. Explorar

**Explorar** deixa você ver, pasta por pasta, o que ocupa mais espaço. Ele precisa de uma análise do disco; se só houver uma salva, clique em **Abrir o mapa salvo**.

- Escolha entre **Blocos** e **Anéis**.
- **Um clique seleciona e dois cliques abrem.** Pelo teclado, as setas movem, Espaço seleciona, Enter abre e Backspace sobe um nível. O caminho no alto leva você a qualquer nível anterior.
- O painel da direita trata do que está selecionado: tamanho, caminho, quais categorias há dentro e suas pastas, da maior para a menor. Se a pasta tiver algo para limpar, **Adicionar à limpeza** está lá.
- **Copiar caminho**, ao lado do caminho, copia-o para colar no Explorador de Arquivos ou num console.
- O que é pequeno demais para desenhar fica junto como “N itens pequenos”.
- O cadeado marca o que é protegido: o Spacewise não mexe nisso.

### Duplicados

**Duplicados** tem a própria seção na barra da esquerda. Ele encontra arquivos com o mesmo conteúdo no disco escolhido. Cada grupo vem fechado, com o nome do arquivo, quantas cópias há e quanto libera; abra-o para ver onde está cada cópia e marque as que você não precisa. Nada é tocado até você escolher e confirmar, pelo menos uma cópia sempre fica e o que você escolheu vai para a Lixeira. Ele precisa de uma análise feita agora.

## 5. Limpeza

Limpar exige uma análise feita desde que você abriu o aplicativo. Se não houver nenhuma, a tela avisa e oferece **Analisar agora**.

### Escolher o que limpar

Cada linha é uma limpeza, com o que acontece se você a fizer e o tamanho dela. Se ela abrange várias pastas, você pode abri-la e deixar algumas de fora. Elas vêm em grupos:

- **Volta sozinho:** os programas o criam de novo quando precisam. Vem marcado. Em **Pasta temporária do usuário**, o que foi criado ou alterado nas últimas 24 horas é mantido.
- **Confira antes:** você ainda pode precisar disso. Você mesmo o marca.
- **Lixeira:** o que você já apagou e ainda ocupa espaço.
- **Precisa de administrador:** é limpo à parte (veja [abaixo](#limpar-como-administrador)).
- **Para fazer à mão:** o Spacewise não executa nada; ele dá o comando oficial com um botão **Copiar**, ou **Abrir Configurações** para ir à tela correspondente do Windows.
- **Protegidas:** só são medidas.

As limpezas que usam uma ferramenta (npm, pnpm, uv…) dizem aqui mesmo se o Spacewise a executa por conta própria, porque ela está verificada, ou por que não: ela precisa da sua permissão (com **Permitir…** na própria linha), não é confiável, um arquivo de configuração a bloqueia ou ela não está instalada. O que não pode ser feito não tem caixa de seleção e não entra na conta do total.

Embaixo você vê quantas escolheu e quanto elas somam. Clique em **Continuar**.

### Revisar e limpar

A tela **Isto é o que será limpo** mostra a lista exata. Ainda não foi apagado nada.

- No alto, dois números separados: o que **Vai para a Lixeira** e o que ficará **Liberado quando você confirmar**.
- **Ver arquivos** abre a lista de arquivos de uma limpeza, por pasta e com uma caixa de busca. Se um arquivo não libera nada, ela diz por quê: protegido, só na nuvem ou compartilhado com outra pasta. Quando uma ferramenta faz a limpeza, não há lista, porque a ferramenta decide o que não é necessário.
- Uma limpeza feita por uma ferramenta fica de fora, com o motivo, se dentro da pasta dela houver algo que você excluiu: a ferramenta esvazia a pasta inteira e não saberia poupá-lo. Se dentro houver um lugar protegido (uma pasta pessoal ou da nuvem), essa limpeza não é oferecida.
- **Detalhes** mostra como é limpo, as pastas e, se usa uma ferramenta, o **comando exato**.
- **Remover** deixa uma limpeza de fora, e **Voltar à escolha** mantém o que você tinha marcado.
- **Simular sem apagar** confere tudo sem mudar nada.

O botão que limpa diz o que está para acontecer, por exemplo “Mover 5,5 GB para a Lixeira”.

Enquanto limpa, você vê o andamento e uma lista do que já foi feito, com o que cada etapa liberou. **Parar** encerra na hora a ferramenta que está rodando; se uma pasta estiver sendo movida, ele termina essa pasta, e nada mais começa. Se uma ferramenta fica esperando porque outro programa está usando o cache dela (por exemplo o uv com outros programas uv abertos), o Spacewise a interrompe depois de alguns segundos e avisa que ela estava em uso. Se você fechar a janela durante a limpeza, o Spacewise pergunta antes: **Continuar limpando** ou **Parar e fechar**. Uma limpeza de administrador que já começou termina sozinha.

O título, os tempos, a barra de andamento e **Parar** ficam sempre no alto; só a lista rola.

Quando uma ferramenta faz a limpeza, a **visão do terminal** mostra o comando dela e o que ela responde. Se ela trabalha sem escrever nada, diz há quanto tempo está rodando e quanto espaço já liberou; o uv pode levar vários minutos. Se você a interromper no meio, o resultado diz o que ela liberou até ali. Você pode ir para outra tela: um aviso no alto diz como está indo e deixa você voltar.

### O resultado

Quando termina, você vê o espaço que realmente ganhou, medido no disco, e o que está na Lixeira, que **continua ocupando espaço até você esvaziá-la**. O que não pôde ser limpo vem primeiro, com o motivo em palavras simples e **Tentar de novo o que falhou**. Se uma pasta foi limpa só em parte, por exemplo porque um programa a estava usando, ele diz isso e conta só o que saiu.

### Lixeira e exclusão permanente

- Normalmente o que o Spacewise limpa vai para a Lixeira, e pode ser restaurado de lá. O que as ferramentas e as limpezas de administrador removem, não.
- **Esvaziar a Lixeira…** apaga **tudo** o que há na Lixeira **desse disco**, não só o que o Spacewise moveu. As de outros discos não são tocadas. Primeiro ele diz quanto há e depois o Windows pede a confirmação final. Se outra coisa chegou à Lixeira nesse meio-tempo, ele não apaga nada e avisa.
- A Lixeira de cada disco tem um limite. Se um item sozinho não couber, ele não é apagado em silêncio: fica onde está. Se o que você envia, somado, passar do limite, o Windows apaga de vez o que não couber, sem perguntar; por isso a tela de revisão avisa antes e oferece apagar de vez, ciente disso, ou enviar menos. Se acontecer mesmo assim, o resultado diz que foi apagado de vez, não “na Lixeira”.
- Só para algumas limpezas seguras, **Apagar para sempre, sem passar pela Lixeira** aparece dentro de **Detalhes**. Ele pede que você confirme no aplicativo e depois em uma janela do Windows em que o aplicativo não pode clicar por você.

### Limpar como administrador

O que pertence ao Windows (seus arquivos temporários, downloads do Windows Update que já estão instalados, relatórios de erro, a instalação anterior…) fica em **Precisa de administrador**, e nunca vem marcado: quem marca é você.

1. Marque o que quiser e clique em **Limpar como administrador…**. Cada uma dessas limpezas é executada como um todo: não é possível deixar pastas de fora.
2. Confirme a lista. **Nada disso vai para a Lixeira**: não pode ser desfeito. Os itens mais delicados (hibernação e o repositório de componentes do Windows) também pedem que você marque uma caixa, e são feitos com a ferramenta oficial do Windows.
3. O Windows mostra o próprio aviso para `spacewise-helper.exe`, um programa pequeno que fica ao lado do aplicativo. Enquanto não houver assinatura paga, ele diz “Editor desconhecido”. Se você disser não, nada é feito.

O auxiliar se fecha sozinho quando termina, ou depois de um minuto sem trabalho: não fica nenhum serviço nem tarefa com direitos de administrador. Se o aviso do Windows pedir a senha de **outra** conta, a ação não é feita: o auxiliar só responde à conta que abriu o Spacewise.

### Ferramentas externas e permissões

Algumas limpezas usam um programa oficial (por exemplo npm, pip ou uv). O Spacewise o executa com argumentos fixos, sem passar por um shell, e antes o **verifica** (assinatura e versão):

- **Ferramenta verificada:** é executada normalmente.
- **Precisa da sua permissão:** o programa parece genuíno, mas não é uma versão que o aplicativo conhece. A limpeza fica de fora até você clicar em **Permitir…** e confirmar na janela do Windows. A permissão vale só para aquele arquivo exato, e você pode removê-la em **Configurações → O que é limpo → Ferramentas permitidas**.
- **Não confiável ou não verificada:** nunca é executada. Isso acontece se a assinatura não for válida, se o editor não for o esperado ou se os arquivos não corresponderem à versão conhecida.

Três casos que vale a pena entender:

- **`cargo-cache` instalado com `cargo install`** sempre pede permissão. Isso é normal: ele é compilado na sua máquina, sem assinatura nem hash publicado que o Spacewise pudesse conhecer de antemão. Nas limpezas agendadas, que rodam sem ninguém na frente, ele é ignorado.
- **Atalhos do corepack.** Se `pnpm` ou `yarn` forem envoltórios (shims) instalados pelo corepack, o Spacewise não inicia o corepack: ele procura o pacote real no cache do corepack e verifica esse.
- **Revogação não verificada.** A assinatura parece válida, mas o Spacewise não pôde saber se o certificado foi revogado (ele só olha o cache local do Windows, sem se conectar). Ele pede a sua permissão nesse caso também.

### Histórico

O **Histórico** mostra como o disco foi enchendo e cada limpeza. Um gráfico no alto, com uma coluna por limpeza, distingue o que já está livre (verde) do que foi para a Lixeira (azul): escolha uma para abri-la. Dentro, cada coisa tem a sua barra, a maior primeiro, com o que foi limpo, o que não foi e por quê. Cada barra se abre para mostrar seus caminhos. As pastas que cresceram ou diminuíram estão no [Resumo](#3-primeira-análise-e-a-tela-resumo).

**Exportar registro…** salva o registro inteiro em um arquivo.

O que o Spacewise moveu para a Lixeira é restaurado como qualquer arquivo apagado: clique em **Abrir a Lixeira**, encontre o item e escolha “Restaurar”. Se você já a esvaziou, isso não é possível. O registro fica na sua pasta de dados (`<data>\operations\`, veja [a linha de comando](#9-a-linha-de-comando-spacewise-cli)) e começa um arquivo novo a cada 10 MB, com no máximo 5 arquivos.

## 6. Limpeza agendada

Fica em **Limpeza**, no botão **Agendar…**. **O Spacewise não fica aberto:** o Windows executa a limpeza na hora escolhida, só como o seu usuário e sem direitos de administrador. Ela exige a versão instalada, ou a portátil nas condições explicadas em [Versão portátil](#versão-portátil).

Uma tarefa é para o disco escolhido. Clique em **Nova tarefa** e escolha:

- a **Frequência** (**Todos os dias** ou **Dias escolhidos**) e a **Hora**;
- o **Modo**: **Só analisar e avisar** (não move nada) ou **Limpar** (envia os arquivos para a Lixeira; o que uma ferramenta limpa não vai para lá). Ao salvar uma tarefa que limpa, o Windows pede que você a confirme em uma janela separada, toda vez que você a salvar;
- **O que ela pode limpar**, entre os itens seguros. Você precisa ter analisado o disco antes. Os itens que usam uma ferramenta externa só rodam se ela estiver verificada naquele momento.

Ao salvar, a tarefa **aprova o que a prévia mostra naquele momento**. Quando for executada, limpa só isso: qualquer coisa nova ou em outra pasta é ignorada e informada. Você pode **Editar** ou **Apagar** uma tarefa.

**Se estiver para mover demais.** Uma limpeza que está para mover muito mais do que o normal é pulada. Em **Ajustar** você muda quantas **vezes o normal** são permitidas, o **mínimo em GB** e o número de **limpezas para comparar**. Ela só é pulada se as duas coisas acontecerem: passar dessa quantidade de vezes e também do mínimo.

**Último resultado.** Cada tarefa mostra a sua **Última execução**, com quanto foi movido para a Lixeira ou poderia ser liberado, e o motivo se não foi feita. Se uma pasta estava em uso e foi limpa só em parte, conta o que realmente foi movido. Quando você abre o aplicativo, um aviso mostra o resultado que você ainda não viu.

## 7. Configurações

Tudo fica em uma única tela. Os links à esquerda levam você a cada grupo.

**Geral**

- **Idioma:** Español, English, Português, Français ou Italiano. Na primeira vez usa o do Windows, ou o inglês se ele não estiver na lista.
- **Tema:** Sistema (o padrão, segue o modo claro ou escuro do Windows), Claro ou Escuro.
- **Cor de destaque:** a dos links, do que está selecionado e do tom de toda a janela. Pode ser o verde do Spacewise ou a que você tem no Windows.
- **Fundo da janela:** **Sólido**, **Mica** ou **Acrílico**. O Mica usa as cores do seu papel de parede e o acrílico mostra um desfoque do que está atrás, na barra lateral e na barra de título; o conteúdo fica sobre um fundo liso, para ler bem. Eles precisam do Windows 11 22H2 e dos efeitos de transparência do Windows ativados; caso contrário o sólido continua e o aplicativo diz por quê.
- **Padrões além da cor:** acrescenta listras e pontos às barras e ao mapa, para você distingui-los sem depender da cor. Com um tema de alto contraste do Windows, eles ficam sempre ativados.

**O que é limpo**

- **Pastas que não são tocadas:** elas são medidas, mas o Spacewise nunca sugere limpá-las nem as apaga.
- **Ferramentas permitidas:** os programas a que você deu permissão, com **Remover permissão**.
- **Limpeza agendada:** um link para a tela dela, em Limpeza.

Os projetos e as pastas da Steam são detectados automaticamente. Se a Steam ou suas ferramentas de desenvolvimento estiverem instaladas e a pasta delas não for encontrada, **Limpeza** avisa com um botão **Escolher pasta**.

**Privacidade**

- **Enviar relatórios de erro:** **Perguntar**, **Sempre** ou **Nunca**, e o que é enviado. Veja [Privacidade](privacy.en.md#error-reports).
- **Procurar atualizações ao abrir o aplicativo:** veja [Atualizações](#8-atualizações).

**Mais opções**

- **Tamanho mostrado:** “No disco” (o que realmente ocupa) ou “Lógico” (a soma dos bytes de cada arquivo).
- **Modo avançado:** deixa você enviar para a Lixeira, a partir de Explorar, pastas pessoais que normalmente são protegidas (Documentos, Imagens, Downloads…). Cada envio pede confirmação de novo, e ele se desativa quando o aplicativo é fechado.
- **Análises salvas:** quantas há e quanto ocupam, com **Apagar análises…**. Não toca em nada dos seus discos.
- **Apagar dados locais…:** apaga as preferências, as pastas que não são tocadas, as permissões, as análises salvas, o histórico e o registro de operações. Também remove as tarefas agendadas do Spacewise no Windows; na versão portátil, só as que executam essa mesma cópia. Ele **não apaga** o que você já enviou para a Lixeira e não desinstala o programa.

## 8. Atualizações

Em Configurações, “Procurar atualizações ao abrir o aplicativo” fica ativado ou desativado como você preferir, e **Procurar agora** verifica na hora. Quando está desativado, o aplicativo não procura nada por conta própria. **Nada é instalado sem a sua confirmação:** se houver uma versão nova, você vê as novidades e escolhe **Instalar** ou **Agora não**. Cada atualização é assinada e o aplicativo rejeita as que não corresponderem.

A versão portátil pode baixar a nova e aplicá-la na próxima vez que você abrir o Spacewise, também só se você confirmar (veja [Versão portátil](#versão-portátil)).

## 9. A linha de comando (spacewise-cli)

`spacewise-cli.exe` é a versão de console do motor. É para quem quer usá-lo a partir de um script ou de uma janela do PowerShell; senão, você pode ignorá-lo.

**Como iniciá-lo.** É um programa do subsistema `windows`, então, a partir do `cmd.exe` ou do PowerShell, ele **não espera nem imprime de forma confiável**. A partir de um console, inicie-o assim:

```bat
start /wait spacewise-cli.exe <subcommand>
```

Digite `spacewise-cli --help` (ou `spacewise-cli <command> --help`) para ver a ajuda.

| Comando | O que faz |
| --- | --- |
| `spacewise-cli scan C:` | Analisa um disco ou pasta, somente leitura. Escreve um relatório JSON. `--top 10` muda quantos itens grandes ele lista (20 por padrão). |
| `spacewise-cli plan C:` | Analisa e salva um plano de limpeza com os candidatos seguros. Dá um id de plano. |
| `spacewise-cli clean <plan-id>` | Executa esse plano salvo (para a Lixeira). Com `--dry-run` ele só conta o que faria, sem tocar em nada. |
| `spacewise-cli clean --task <id>` | Executa uma tarefa agendada. É o que o Windows inicia; normalmente você não o usa. |
| `spacewise-cli bench <drive>` | Mede uma análise completa, somente leitura. **Imprime o resultado como JSON** quando está ligado ao console. |
| `spacewise-cli wait-idle` | Espera até que nenhum outro `spacewise-cli` esteja rodando (`--timeout <seconds>`, 60 por padrão; `--kill-on-timeout` encerra esses processos quando o prazo passa). O instalador o usa. |
| `spacewise-cli tasks remove-all` | Apaga as tarefas agendadas desta cópia do Spacewise (as de uma cópia portátil ficam). O desinstalador o usa. Só na versão instalada: a portátil o recusa. |
| `spacewise-cli data clear --yes` | Apaga o que o app guarda (configurações, histórico, registro e análises). O desinstalador o usa quando você marca a caixa de apagar os dados. Só na versão instalada: a portátil o recusa. |

Exemplo de uma limpeza manual, simulada primeiro:

```powershell
spacewise-cli plan C:
spacewise-cli clean <plan-id> --dry-run
spacewise-cli clean <plan-id>
```

Códigos de saída: 0 tudo certo, 1 erro, 2 uso incorreto (nada foi tocado), 5 outra limpeza em andamento.

O `wait-idle` usa códigos diferentes: **0** ficou livre (nada precisou ser encerrado), **3** o prazo passou e os processos que o seguravam foram encerrados, **4** o prazo passou e não foi possível liberá-lo (o instalador cancela a atualização com uma mensagem).

O registro de problemas da CLI fica em `<data>\logs\spacewise-cli.log`, onde `<data>` é `C:\Users\usuario\AppData\Local\Spacewise` (instalada, ou portátil sem o arquivo `portable`) ou a pasta `data` ao lado do programa (portátil com o arquivo `portable`). As operações de limpeza são registradas em `<data>\operations\`.

## 10. Privacidade, problemas e relatórios

**Privacidade.** Sem telemetria. As únicas coisas que saem do seu computador são a verificação de atualizações, que pode ser desativada, e um relatório de erro, se você permitir. Todo o resto fica no seu PC. Detalhes em [Privacidade](privacy.en.md).

**Se o Spacewise falhar**, na próxima vez que você o abrir (ou na hora, se ainda estiver aberto) um aviso conta isso e pergunta se você quer enviar o erro para que seja corrigido: **Nunca enviar**, **Só desta vez** ou **Sempre enviar**. **Ver tudo o que é enviado** mostra o texto exato. Ele não inclui caminhos, nomes de arquivos nem quem você é, e é publicado na página do Spacewise no GitHub. Fechar o aviso sem escolher não envia nada.

**Solução de problemas**

- **O antivírus reclama ou bloqueia algo.** O Spacewise move arquivos e usa um instalador sem assinatura paga, e alguns antivírus desconfiam disso. Confira o hash do seu download com o [guia de assinatura](signing.en.md) e, se coincidir, adicione a pasta do programa às exceções do antivírus.
- **Avisos da nuvem.** Os arquivos do OneDrive ou de outras nuvens que não estão baixados contam como 0 byte local, e o Spacewise não os toca nem os baixa. Liberar espaço desses arquivos se faz no próprio programa da nuvem.
- **A versão portátil não inicia.** Quase sempre é porque ela não consegue gravar na pasta `data`. Mova-a para uma pasta do seu perfil, como `C:\Users\usuario\Apps\Spacewise`.
- **“Outra limpeza está em andamento.”** Só uma limpeza pode rodar por vez; espere ela terminar.

**Relatar um erro ou sugerir uma ideia.** Em **Sobre**, **Relatar um problema** e **Sugerir uma ideia** abrem o GitHub com o formulário iniciado; você precisa de uma conta. Você também pode abrir uma issue à mão nas [Issues do GitHub de `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues). Diga o que você estava fazendo, o que esperava e o que aconteceu, sem caminhos nem dados pessoais. Se o problema for de **segurança**, não o publique: use os Security Advisories do GitHub como explica o [SECURITY.md](../SECURITY.md).
