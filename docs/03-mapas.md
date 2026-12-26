# 03 — Mapas (Fase 2)

Formatos dos níveis do Mortyr v1.10. As marcas indicam o grau de certeza:

- **[CONFIRMADO]**: lido no código do `Mortyr.exe` (REA/Ghidra) **e** conferido nos dados.
- **[DERIVADO]**: deduzido dos dados com verificação estatística em todos os níveis, ou do código sem prova direta nos dados.
- **[SUPOSIÇÃO]**: hipótese plausível que ainda precisa ser testada.

Os leitores estão em `mortyr-formats/src/{ant,mapa,voxa,poz,lam,std_text,level}.rs`.
O teste `mortyr-formats/tests/levels.rs` roda contra os 42 níveis (421 422 faces).
Endereços citados referem-se ao `Mortyr.exe` v1.10.

---

## 1. Quais arquivos formam um nível

O `ICE.STD` (diretório DATA) tem um bloco `etap N` para cada nível, com comandos `chave = valor`: [CONFIRMADO]

| comando | significado |
|---|---|
| `sciany <mapa> <vox>` | arquivo MAPA (faces) e arquivo VOXA (voxels) |
| `tekstury <n>` | número do `blok` no `TXTAB.STD` |
| `pozycje <poz> 0` | arquivo de posições (POZC/POZB) |
| `model_nieba <n>` | modelo do céu |

- As etapas 1 a 42 são os níveis. Também existem a etapa 0 (`zmap.ant`/`zvox.ant`/`zpoz.ant`, sem número) e a 8000 (objetos). [CONFIRMADO]
- Os blocos de textura não seguem o número do nível: a etapa 1 usa o bloco 0, a 2 o 2, a 3 o 3, a 4 o 4, e as etapas 5, 6 e 8 usam o 5, por exemplo. [CONFIRMADO]
- O arquivo LAM tem o mesmo nome do MAPA com a extensão trocada para `.lam` (0x431520). [CONFIRMADO]
- O nível 22 não tem LAM. Nesse caso o jogo gera o arquivo. [CONFIRMADO]

## 2. Cabeçalho ANT (comum)

São 32 bytes: `tag[4]`, seis `u32` e a tag `"BODY"` no deslocamento 0x1C. [CONFIRMADO]

Não existe um bloco `CODY` nos `.ANT` de mapa. A tag `CODY` só aparece nos `.OBB` (objetos), que ficam para a próxima fase. [DERIVADO]

## 3. MAPA (`ZMAPnn.ANT`): faces

O leitor é 0x47edc0. [CONFIRMADO]

- Os campos do cabeçalho são: `nFaces`, `versão` e `nExtra`. O `nExtra` só é lido se a versão for maior que 2, com no máximo 64.
- O corpo tem `nFaces × 48` bytes de faces, seguidos de `nExtra × 128` bytes. O arquivo termina exatamente aí nos 42 níveis.
- O `ZMAPOBK.ANT` tem versão 2 e lixo no campo `nExtra`, que deve ser ignorado.

Layout de uma face (48 bytes):

| desloc. | tipo | campo | marca |
|---|---|---|---|
| 0x00 | i16 | código de textura | [CONFIRMADO] |
| 0x02 | 4×(i16 x,y,z) | vértices, **relativos ao centro do voxel** que contém a face | [CONFIRMADO] |
| 0x1A | u16 | ângulo A (1024 = volta) | [CONFIRMADO] |
| 0x1C | u16 | deslocamento de textura: byte baixo = U, byte alto = V, em 1/128 | [CONFIRMADO] |
| 0x1E | u16 | flags de textura (ver §4) | [CONFIRMADO] |
| 0x20 | u16 | ângulo B | [CONFIRMADO] |
| 0x22..0x27 | 3×i16 | **centro da caixa da face, em coordenadas do mundo** (não é a origem dos vértices). Usado no teste rápido de colisão (05-jogador §4) | [CONFIRMADO] |
| 0x28..0x2D | 3×i16 | meia-largura dessa caixa, com folga. Conferido em todas as faces dos níveis 1, 4, 10 e 26 | [CONFIRMADO] |
| 0x2E | i16 | vale 0, 224 ou 228 | [SUPOSIÇÃO] |

Outros fatos sobre as faces:

- **Triângulos**: 1235 das 5985 faces do nível 1 repetem um vértice. O leitor remove os vértices repetidos (`Face::polygon`). [DERIVADO]
- **Lado visível**: a frente da face é o lado da normal `(v1−v0)×(v2−v0)`. As faces do céu (código 1012) apontam todas para dentro. [DERIVADO]
- **Eixo vertical**: `z` aponta **para baixo**. Em 4 níveis, o `z` do início do jogador é igual ao do piso, e o piso tem normal −z. [DERIVADO]
- **Faces órfãs**: o nível 11 tem 5 e o nível 18 tem 87 faces que nenhum voxel referencia. O render percorre as faces pelos voxels, então essas faces não aparecem. O exportador também as omite. [DERIVADO]
- **Bloco extra de 128 bytes**: feixe de luz de janela (leitura em 0x47edc0, desenho em 0x40abb0). [CONFIRMADO]
  - `+0x04` centro no mundo (3 × i32); `+0x1C` e `+0x20` cores `0x00RRGGBB` na janela e na ponta; `+0x38` próximo feixe do mesmo voxel (−1 = fim); `+0x40` oito cantos (3 × i16) relativos ao centro, 4 na janela e 4 na ponta.
  - O campo 15 do voxel de primeiro nível (`+0x3C`) diz qual feixe ele acende: índice + 1, 0 = nenhum.
  - Há feixes nos níveis 1 (7), 6 (2), 10 (4), 17 (8), 22 (11), 29 (4), 32 (2) e 34 (6). O desenho está em 10 §7.

## 4. Como a face escolhe a textura

### 4.1 Código → atlas e quadrante [CONFIRMADO]

O `TXTAB.STD` é lido por 0x4879a0, que só processa o `blok` pedido. Dentro do bloco:

- Cada `mipmapa b a c d` (ou `tekstura x`) declara um **atlas** (contados a partir de 0, no máximo 35 por bloco).
- O jogo carrega só o **segundo** arquivo do `mipmapa` (`OBRA…`, 256×256), via 0x47c4d0.

O código de textura de uma face é `4 × atlas + quadrante`. Nos dados, os códigos vão de 0 a 119 (até 30 atlas).

- `material q nome` dá o material (som/impacto) do quadrante `q` do atlas declarado por último.
- **Quadrantes**: o carregador de BMP (0x47c5e0) inverte as linhas, então a memória fica de cima para baixo, como nos PNG. A tabela de deslocamentos do modo software (q0 +0, q1 +0x80, q2 +0x8000, q3 +0x8080, com linhas de 256 bytes) dá: **q0 = superior esquerdo, q1 = superior direito, q2 = inferior esquerdo, q3 = inferior direito**.
- **Códigos ≥ 1000** são especiais (céu, água etc.). Ver §4.4. O exportador OBJ ainda usa uma cor lisa para eles; o visualizador já os resolve.
- O atlas `OBRA0326` (com "NICHT RAUCHEN" e a placa "MILITÄRZONE") não é usado por nenhum nível: o nível 3 (o único com bloco 3) só chega ao código 100. [CONFIRMADO]

### 4.2 Coordenadas UV [CONFIRMADO]

A UV é calculada a partir do plano da face (0x433ce0), sem coordenadas por vértice:

- Seja `d = p − v0` (ponto menos o primeiro vértice, no espaço do voxel).
- **Escala** `s`: com `k = flags & 15`, `s = (8−k)/8` se `k < 8`, senão `(k−3)/4`. Os códigos 1014, 1015 e 1020 dobram a escala; o 1019 a divide por 2. Depois `s` é dividido por 128, ou seja, **UV 1.0 = 128 unidades de mundo = uma repetição do quadrante**.
- **Espelhos**: o bit 8 nega a escala de U e o bit 9 nega a de V.
- **Projeção** (`modo = (flags >> 10) & 3`), com `a = −A` e `b = −B`:
  - modo 0: `p = (dx·cos a + dy·sin a)`, `q = sin b·(dx·sin a − dy·cos a) + dz·cos b`;
  - modo 1: `p = dx`, `q = dy`; modo 2: `p = dx`, `q = dz`; modo 3: `p = dy`, `q = dz`.
- **Rotação** `R = ((flags >> 4) & 15) × 64` (dezesseis passos de 22,5°):
  - `u = su·p·cos R + sv·q·sin R + offU/128`
  - `v = sv·q·cos R − su·p·sin R + offV/128`

Esta fórmula (`Face::uv_at`) **reproduz as UV que o próprio jogo gravou nos `.LAM` em 2 446 997 vértices dos 41 níveis com LAM, sem nenhuma divergência** (erro máximo de 1,3e-6). É o teste `uv_formula_matches_lam`.

`u` corre ao longo das colunas da imagem e `v` ao longo das linhas, de cima para baixo. [DERIVADO: é a única leitura em que tijolos e pisos ficam alinhados]

### 4.3 O U é invertido? Lateralidade do mundo

Estatística em todas as paredes verticais dos 42 níveis, interpretando `(x, y, z)` como um sistema **destro** e vendo cada parede pela frente, com "para cima" = −z:

| U cresce para | V cresce para | paredes |
|---|---|---|
| direita | baixo | 230 067 |
| esquerda | cima | 29 |
| direita | cima | 1 |

Ou seja, numa leitura destra, as texturas aparecem **exatamente como no PNG**, sem espelhamento. [CONFIRMADO, nos dados]

Por outro lado, o texto dentro das texturas (`OBRA0326`) está **espelhado** no PNG. As duas observações só se conciliam se o jogo mostrar o mundo espelhado em relação à leitura destra. Isso é exatamente o que acontece com a convenção típica de um renderizador por software, x para a direita, y para a frente e z para baixo, que é um sistema **canhoto**. Conclusão:

- o U **não** é invertido em relação ao PNG no espaço `(x, y, z)` do arquivo;
- mas o jogo exibe o mundo espelhado, e por isso o texto desenhado ao contrário aparece legível. [DERIVADO]
- **Confirmação pela câmera do exe** (Fase 2, visualizador): a base da câmera é montada em 0x46ec40 a partir do ângulo `Y` (0x788f34) e da tabela de senos 0x564154, que guarda pares **(sin, cos)** ×4096. A função que vira um ator para um alvo (0x47e610) prova a ordem: com o alvo em +y o ângulo fica 0 e a velocidade sai `(16·sin a, 16·cos a)`. Daí:
  - frente = `(sin a, cos a, 0)`, com `a` = ângulo do POZ (o jogo guarda `Y = −a`);
  - o deslocamento lateral da arma (0x454650) usa `(cos a, −sin a, 0)` e só é negado quando a opção de canhoto está ligada (0x788fa4); com a arma à direita, **direita = (cos a, −sin a)**;
  - "cima" é −z (piso tem normal −z; o olho fica acima do z do piso).
  - x direita, y frente e z para baixo formam um sistema **canhoto**: o jogo mostra o mundo espelhado em relação à leitura destra. [DERIVADO, forte: depende só de a arma ficar à direita no modo padrão]
- Teste prático: no OBJ padrão (espelhado) e no visualizador (padrão, F1 alterna), placas e números devem ficar legíveis. Com `--sem-espelhar`/F1, devem aparecer invertidos. Falta comparar com o jogo original.

### 4.4 Códigos especiais (≥ 1000) [CONFIRMADO no exe; DERIVADO nos dados]

O parser do TXTAB (0x4879a0) trata os comandos `set_*_data` gravando um código de textura normal num **slot** (0x437c90, tabela 0x4f0c54, até 64 slots). A face com código `1000 + slot` usa essa textura. O código gravado é:

- `4·atlas + N` nos comandos com argumento `N` (atlas = o último `mipmapa`/`tekstura` declarado antes do comando);
- `4·atlas` (quadrante 0) nos comandos sem argumento; `set_klaws_data` usa também `4·atlas + 1`.

| comando | slots → códigos de face | mistura no exe (0x4ba698) | extra no visualizador |
|---|---|---|---|
| `set_szyba_data N` (vidro) | 2 → 1002 | aditiva | — |
| `set_film_data` (tela, "8 × 128×64") | 3, 20 | opaca | animação não feita |
| `set_klaws_data` (painel) | 4–7 | opaca | — |
| `set_podloga_data N` (piso de objetos móveis) | 8, 16–18 | opaca | — |
| `set_swiatlo_data` (luz) | 9 | opaca | — |
| `set_rusztowanie_data` (andaime) | 10 | opaca | recorte do preto (escolha) |
| `set_woda_data N` (água) | 11, 21–24 | aditiva | desliza (escolha) |
| `set_niebo_data` (céu) | 12, 19, 37 | opaca | — |
| `set_wentyl_data N` (ventilador) | 13, 14 | opaca | recorte do preto (escolha) |
| `set_plakat_data N` (cartaz) | 15 | opaca | — |
| `set_okno_data N` (janela) | 25 | opaca | — |
| `set_kwas_data N` (ácido) | 26–30 | aditiva | desliza (escolha) |
| `set_lawa_data N` (lava) | 31–35 | aditiva | desliza (escolha) |
| `set_lustro_data N` (espelho) | 36 | opaca | reflete a cena (10 §6) |
| `set_szyba_panc_data N` (vidro blindado) | 38 | aditiva | — |

- Os 13 códigos especiais usados nos 42 níveis (1002, 1003, 1011–1014, 1019, 1021, 1025, 1026, 1031, 1036, 1038) caem todos em slots definidos pelo bloco do nível, exceto o **1038 no nível 4** (8 faces). [CONFIRMADO no teste `specials_and_lam_polygons`]
- **O 1038 do nível 4:**
  - São vidraças: as faces 5870 e 5871 formam um par costas com costas, a 8 unidades uma da outra, e as 4531–4534 são janelas laterais.
  - Só o bloco 23 (korweta) tem `set_szyba_panc_data`.
  - A tabela de slots (0x4f0c54) está em memória zerada no início (BSS: os 256 bytes lidos são 0), e o parser não a limpa entre blocos.
  - Numa partida em ordem, o nível 4 vem antes do 23, então o slot 38 vale **0**: código de textura 0 (atlas 0, quadrante 0), com a mistura aditiva do tipo 0 da tabela 0x4ba698. O resultado é um vidro aditivo com a primeira textura do bloco. [DERIVADO]
  - `TxTab::special_or_default` reproduz isso, e o visualizador usa essa regra. Se o jogador carregar o nível 4 depois de passar pelo 23, o jogo mostraria a textura do bloco 23, que não reproduzimos.
- Os códigos 1014/1015/1020 dobram e o 1019 divide por 2 a escala de UV (§4.2), o que bate com ventilador, cartaz, tela e céu.
- A **mistura** (opaca/aditiva) e a luz vêm do exe (§7.1). Velocidades de deslizamento e o recorte por cor preta são **escolhas** do visualizador.

## 5. VOXA (`ZVOXnn.ANT`): voxels

O leitor é 0x47edc0; a versão nos níveis é 7. [CONFIRMADO]

- **Cabeçalho**: `nVox`, `versão`, `n16`, `n32`, `nA40` (≤32) e `nB40` (≤32, só se versão ≥ 7).
- **Ordem do corpo**:
  - se versão > 4: `nB40×40` (se versão ≥ 7), `nA40×40`, `n32×32`;
  - depois `nVox×64`;
  - depois `n16×16` (se versão ≥ 3).
- A versão mínima aceita é 2.
- **Sobra no fim**: vários níveis têm bytes depois do que essa função lê. No nível 1 são 1312 = 328 voxels × 4, todos zero; nada a aproveitar. [DERIVADO]

Voxel (64 bytes, 16 × i32):

| índice | campo | marca |
|---|---|---|
| 0–2 | centro (x, y, z) no mundo | [DERIVADO] |
| 3–5 | meia-extensão | [DERIVADO: todos os vértices das faces caem dentro dela, nos 42 níveis] |
| 6 | ≥ 0: voxel de primeiro nível com N filhos logo depois; −1: filho | [CONFIRMADO] |
| 7, 8 | primeira face e número de faces | [CONFIRMADO: cada face pertence a no máximo um voxel] |
| 10, 12 | nos voxels de primeiro nível: lâmpadas do voxel, registros de 16 bytes `[campo 10, campo 12)` | [CONFIRMADO em 0x465870] |
| 14 | `& 3`: líquido do voxel (1 água, 2 ácido, 3 lava); 17 voxels no nível 10 e 30 no 26 | [CONFIRMADO em 0x49c690] |
| 9–15 | nos voxels móveis, ver 5.1 | [CONFIRMADO] |

**Lâmpada (registro de 16 bytes)** [CONFIRMADO em 0x4340f0 e 0x465870]: posição (3 × i32, relativa ao centro do voxel) e uma palavra: bits 0–1 modo de piscar, bit 2 = sem brilho desenhado, bits 3–7 cor (0–31, tabela `set_kolor_swiatla` do `IC.STD`, em B, G, R), bits 8+ perda usada no LAM (`1 − valor/40000`). São elas que iluminam os modelos (04-modelos §4.2).

- **Posição de um vértice no mundo** = centro do voxel + vértice da face. [DERIVADO]

### 5.1 Voxels móveis (portas e elevadores)

- **Como o jogo os identifica** [CONFIRMADO no exe]: o gerador do LAM (0x431520 → 0x4323d0) percorre os voxels de primeiro nível e só processa um filho se o campo 11 (`+0x2c`) for 0. Os filhos com campo 11 ≠ 0 ficam sem LAM. No nível 1 são 5 voxels (17, 19, 89, 122, 189), com as 88 faces vazias. Exemplo: o voxel 122 tem 8 × 128 × 160 (uma porta) e o 19 tem 24 × 96 × 128.
- **Campos do voxel móvel** [CONFIRMADO no exe]:

| índice | campo |
|---|---|
| 9 | vínculo `& 0x1FF` com um gatilho de 32 bytes (§5.2); −1 = nenhum |
| 10 | curso, em unidades (no papel de parede, o número da imagem `noteNNN.bmp`) |
| 11 | **estado**: índice na tabela de rotinas 0x5672a0, chamada uma vez por tique (0x464da0) depois dos objetos |
| 12 | contador de tiques do estado |
| 13 | som: −1 = padrão (porta ou elevador), −2 = nenhum, ≥ 0 = número no GLOS.STD |
| 14 | chave pedida: 8, 9 ou 10 (cartões A, B, C); 0 = já destrancada |
| 15 | sub-estado: 2 movendo, 3 esperando toque, 4 tocado |

- **Acionamento** [CONFIRMADO em 0x459460]: **não há tecla de usar**. Quando uma face de um voxel móvel corta a velocidade do jogador (`tryb` 1) e o sub-estado é 3, ele vira 4 e a porta parte. Inimigos não abrem portas.
- **Espera de porta (0x467dd0)** [CONFIRMADO]: conta 17 tiques (0,68 s), para no 0x11 até o toque, pula para 0x1C e, 4 tiques depois (0x20), dispara o gatilho vinculado e muda de estado. Se o gatilho tem `+0xC ≠ 0`, espera ele ser ativado em vez do toque. A porta **não fecha sozinha**: a ponta que sobra aberta espera outro toque.
- **Espera com chave (0x467f10 + 0x468160)** [CONFIRMADO]: igual, mas o toque consome uma chave do tipo pedido. Sem ela, mostra um aviso por 100 tiques. Depois de aberta, não pede mais.
- **Espera de elevador (0x467c30)** [CONFIRMADO]: conta até 0x31 e espera. Embaixo (26, 30) espera o toque; em cima (24, 28) segue contando e desce sozinho depois de 64 tiques (2,56 s).

| estados | movimento | velocidade |
|---|---|---|
| 1, 14 | flutua em z (tabela 0x4c2660, 32 tiques) | ±2/tique |
| 2–5, 14–15 | viagem longa em x (135 tiques) ou y (85), com arranque e freada | até 24 ou 16/tique |
| 6–13 | desliza o voxel inteiro em x (6–9) ou y (10–13) | 4/tique; `curso/4 + 3` passos, rampa 1–4 nas pontas |
| 16–23 | porta que sobe dobrando as bordas (x: 20–23) | 8/tique, `curso/8` passos |
| 24–27 / 28–31 | elevador: espera em cima, desce, espera embaixo, sobe | 4 ou 8/tique |
| 32–39 / 40–47 | porta que encolhe em y / x: só a ponta anda (0x468260) | 4/tique com rampa |
| 48 | superfície de água ondulando (não usado) | |
| 50–65 | portas pesadas, como 32–47, sem chave | 1/tique, sem rampa |
| 66–81 | idem, com chave | 1/tique |
| 82, 83 | papel: ao toque mostra `noteNNN.bmp` (0x49e370), uma vez | |

  Usados nos 42 níveis: 16, 24, 26, 28, 30, 34, 38, 44, 52, 56, 58, 62, 68, 72, 74, 78 e 82. [DERIVADO]
  O estado 76 aponta para 61 em vez de 77: a porta com chave do nível 29 fecha e daí em diante abre sem chave. O port repete isso.
- **Empurrão** [CONFIRMADO, tabela 0x70a04c]: elevadores e plataformas somam a própria velocidade ao corpo que os toca (campos `+0x38..+0x3C` do objeto, aplicados no tique seguinte). As portas comuns não empurram; as pesadas empurram 2/tique nos 15 primeiros tiques ao voltar.
- As palavras 17–19 de cada face são o centro da caixa dela no mundo, e o movimento as atualiza junto com o centro do voxel. [CONFIRMADO]
- **No port**: `mortyr-engine/src/movers.rs`. Testes em `tests/movers.rs`: todos os voxels móveis dos 42 níveis abrem e voltam ao lugar, e o jogador atravessa a porta 122 do nível 1 nos dois sentidos. Prints `f4_a1_porta122_t*`.
- **Sons**: `drzwi_standard = 23` (`drzwi1.wav`) e `winda_standard = 22` (`winda1.wav`), em `SOUND/GLOS.STD`.
- A luz dessas faces não está no LAM. O port usa a luz dos objetos: LEM no centro do voxel mais as lâmpadas do voxel pai, por vértice. [ESCOLHA]
- A adjacência entre voxels (até 32 vizinhos) é calculada em tempo de execução por 0x47f350. [CONFIRMADO]

### 5.2 Gatilhos (32 bytes) e zonas (40 bytes)

**Gatilho** (0x70b8cc): `+0` ativo, `+8` próximo (−1 nenhum), `+0xC` "o voxel móvel espera este gatilho". Disparar o gatilho *g* faz `ativo[g] = 0` e `ativo[próximo[g]] = 1`. Só voxels móveis e zonas usam gatilhos. [CONFIRMADO]
Exemplo do nível 1: a fechadura (voxel 17, cartão A) dispara o gatilho 0, que ativa o 1, e a porta 19 (que espera o 1) abre.

**Zona** (`nA40`, 0x75314c, até 32): centro (3 × i32), meia-extensão (3 × i32), `+0x1C` gatilho, `+0x20` parâmetro, `+0x24` tipo. Age quando a caixa do jogador toca a dela (0x457460 → 0x457620). [CONFIRMADO]

| tipo | zonas nos 42 níveis | ação |
|---|---|---|
| 1 | 35 | **fim do nível**; o parâmetro é o próximo nível. Antes verifica o `warunek` do ICE.STD (ator morto ou item na mão, 0x457ad0) |
| 2 | 5 | segredo: aviso por 100 tiques, som, gatilho; uma vez |
| 3 | 0 | explosão no centro, gatilho; uma vez |
| 4 → 5 | 4 | revoada de pássaros |
| 6 | 8 | estouro de pássaros ou ratos (0x4a1aa0); uma vez |
| 10 → 11 | 1 | soma o parâmetro ao dano do tique enquanto o jogador está dentro |
| 16 → 17 | 12 | fala número *parâmetro* do GLOS.STD, gatilho; uma vez |
| 18 → 19 | 1 | fim do jogo (nível 23) |
| 12, 14 | 2 | bases do modo capture a bandeira |

A ordem dos níveis está, portanto, nas zonas de fim de nível, não no IC.STD (que tem só o nível inicial). [CONFIRMADO]

## 6. POZ (`ZPOZnn.ANT`, tag POZC ou POZB): posições

O leitor é 0x47dea0. [CONFIRMADO]

- **Cabeçalho**: `N` (≤ 240), `M` (≤ 200) e um parâmetro repassado a 0x4aaf60.
- **Corpo**:
  - `N × 64` bytes;
  - `M` objetos de 200 bytes (POZB) ou 328 bytes (POZC);
  - `P × 64` bytes (P = terceiro campo do cabeçalho), lidos por 0x4aaf60; conteúdo ainda não analisado; [DERIVADO: o tamanho fecha nos 42 níveis]
  - opcional: o **PVS** (§6.1).
- **Registro 0 = início do jogador**: i16 em +2, +4 e +6 (x, y, z) e ângulo em +0x10 (`& 0x3FF`). O teste confere que o início cai dentro de um voxel em todos os níveis.

### 6.1 PVS: visibilidade pré-calculada [CONFIRMADO no exe; DERIVADO nos dados]

O PVS está no fim do POZ (lido em 0x47dea0, gravado pelo editor em 0x47ebf0):

```text
i32 0x4D3, i32 nPalavras
i32 n, i32 ?          ; n x 32 bytes que o jogo pula
n x 32 bytes
nPalavras x i32       ; tabela (DAT_00788f1c)
```

Organização da tabela:
- `tabela[voxel*4 + q]` = deslocamento (em palavras) de um bloco `[c0..c7, lista0 (c0 itens), …, lista7]`.
- Cada item é o índice de um voxel de primeiro nível.

Uso em 0x463310, por quadro:
1. Acha o voxel de primeiro nível da câmera (AABB centro ± meia-extensão; senão busca por 0x44ba40).
2. Calcula `q = (cam.x > centro.x) + 2·(cam.y > centro.y)`.
3. Junta as 8 listas (até 400 voxels) e passa a 0x492c70, que desenha esses voxels.
4. Sem tabela, faz uma busca em largura de até 7 níveis na tabela de vizinhos (0x47f350: dois voxels são vizinhos se as caixas se tocam; a máscara diz por qual face, bits 1/2 = ±x, 4/8 = ±y, 0x10/0x20 = ±z). Depois recorta pelo frustum em 0x492d70.

Dados:
- O teste `pvs_in_poz` lê o PVS em 41 níveis (o nível 22 não tem); todas as listas apontam para voxels de primeiro nível.
- Nos 41 níveis só a lista 0 tem itens (383 781 no total; o maior conjunto tem 91 voxels). [DERIVADO] As outras 7 não mudam nada: 0x463310 junta as 8 numa só, sem repetir voxel, e não olha de qual lista cada um veio. [CONFIRMADO] Os `n × 32` bytes antes da tabela são pulados pelo jogo.

### 6.2 Recorte no visualizador e ganho medido

O visualizador agrupa os triângulos de cada lote por voxel de primeiro nível (faixas contíguas no VBO). A cada quadro:
- desenha só as faixas do voxel da câmera e da lista do PVS;
- faixas visíveis vizinhas viram uma chamada só;
- câmera fora de qualquer voxel ou nível sem PVS: desenha tudo;
- F7 liga/desliga; `--sem-pvs` começa desligado.

Medição (`--benchmark 100`, 960×544, início do jogador, GPU de desktop):

| nível | triângulos sem → com PVS | chamadas | voxels visíveis | ms/quadro sem → com |
|---|---|---|---|---|
| 1 | 23 742 → 3 182 | 64 → 26 | 11 de 82 | 0,27 → 0,21 |
| 7 | 105 598 → 6 472 | 67 → 16 | 19 de 228 | 0,24 → 0,21 |
| 13 | 72 666 → 10 073 | 73 → 33 | 24 de 364 | 0,32 → 0,18 |
| 37 | 72 326 → 9 857 | 69 → 21 | 21 de 362 | 0,29 → 0,27 |

- No desktop o tempo é dominado por custo fixo; o ganho real é de 7–16× menos triângulos, que é o que limita o Vita.
- Prints `b1_n01_pvs.png` e `b1_n07_pvs.png` (fundo magenta) mostram que nada some.

## 7. LAM (`ZMAPnn.LAM`): geometria de render pré-calculada

O leitor e gerador é 0x431520. [CONFIRMADO]

**Cabeçalho** (8 × u32):

| campo | conteúdo |
|---|---|
| 0 | versão (≥ 0x3D32; v1.10 grava 0x3D33) |
| 1 | `nFaces`, igual ao MAPA (senão o jogo regenera o arquivo) |
| 2 | `nWords` |
| 3 | base de subdivisão, igual a `podstawa_lamanej` (128) |
| 4, 7 | ? |
| 5 | blocos de 64 bytes de **chuva/precipitação** (ver abaixo) |
| 6 | palavras da tabela final |

**Corpo**:

- `nFaces × (u32 início, u32 nVértices)`;
- `nWords × 4` bytes de dados;
- se o campo 5 > 0: `campo5 × 64`, `nVox × 8` e `campo6 × 4`.

O tamanho fecha exatamente em todos os níveis, e o leitor exige isso. [CONFIRMADO]

**Dados de uma face**:

- `nVértices` registros de 6 palavras `(x, y, z, u, v: f32; cor: u32)` no espaço do voxel: a face subdividida em células de 128 unidades. [CONFIRMADO]
- A 6ª palavra é a **cor da luz** no vértice, `0x00RRGGBB` (lida como float parecia 0, porque é um denormal). Byte alto sempre 0 nos 42 níveis; 0 = escuro. Exemplos: `0xE4931F` (luz quente), `0x4A4E74` (azulada). [CONFIRMADO nos dados; o render de 0x4217d0 copia essa palavra do vértice para o vértice de tela]
- Depois: `nPolígonos`, uma palavra (0), e `nPolígonos` registros de 8 palavras `[nÍndices (3 a 6), 0, i0 … i5]`, índices nos vértices da face; as posições depois de `nÍndices` ficam 0. Nos 42 níveis: 74 700 triângulos, 811 523 quadriláteros, 18 937 pentágonos e 1 212 hexágonos. [CONFIRMADO nos dados: todos os índices válidos]
- **Correção (Fase 2, buracos):** a primeira versão lia no máximo 4 índices. Os pentágonos e hexágonos perdiam vértices e apareciam como triângulos escuros (buracos) nos níveis 7 e 10. Os prints com fundo magenta mostraram que era geometria faltando, e não culling: com `--sem-culling` o buraco continuava.
- **Polígonos não convexos:** 93 polígonos do LAM e 94 faces do MAPA são côncavos (ex.: nível 1, face 1926, canto reentrante). O leque a partir do vértice 0 gera triângulo invertido e cobre área fora do polígono. O motor usa `geom::triangulate` (recorte de orelhas; leque se convexo). [CONFIRMADO no teste `lam_triangulation_covers_faces`: nas 408 718 faces com LAM, a área triangulada bate com a face do MAPA, sem triângulo invertido]
- **Span (0, 0)**: face sem geometria no LAM. Ver §5.1: são as faces dos **voxels móveis** (portas, elevadores), que o gerador do LAM pula de propósito. O visualizador as desenha pelo polígono do MAPA, com luz branca e paradas na posição do arquivo.
- **Blocos de 64 bytes** (campo 5): posição (3 floats), raio, cor cinza (`0xA8A8A8`…), face, voxel e mais dois pontos. São lidos por 0x43c4c0, que os desenha por voxel conforme o modo; o gerador 0x443a70 só roda com a chuva ligada e as mensagens do gerador falam em "opady atmosferyczne" (precipitação). São gotas/trilhas de chuva, **não** luzes. [DERIVADO]
- A tabela `nVox × 8` dá, por voxel, o intervalo de blocos de chuva; a tabela final (campo 6) lista os voxels a percorrer. [DERIVADO]

### 7.1 Como o jogo combina a luz com a textura

- **Modo 3D (aceleradora), combinação [CONFIRMADO no exe]:**
  - A cor do vértice do LAM vai sem alteração para o campo `color` do D3DTLVERTEX (0x4217d0 copia `src[5]`; `specular = 0`). A projeção é `w = K / (K + z)`, `x' = w·x + cx`.
  - Inicialização (0x4075b0), via `IDirect3DDevice3::SetRenderState` (vtable +0x58):
    - SHADEMODE = Gouraud;
    - CULLMODE = `[0x4bb200]` = 1 (**NONE**);
    - TEXTUREPERSPECTIVE = 1;
    - **TEXTUREMAPBLEND = `[0x4bb214]` = 2 = D3DTBLEND_MODULATE**;
    - ALPHABLENDENABLE = 1, SRCBLEND = ONE, DESTBLEND = ZERO.
  - O valor vem da chave `texture_blend` do IC.STD (parser 0x47f680 → 0x4439e0; nomes BLEND_DECAL=1 … BLEND_ADD=8, exatamente o enum D3DTEXTUREBLEND). O IC.STD do CD traz `texture_blend = BLEND_MODULATE`.
  - Portanto: **cor final = textura × cor do LAM (1x)**. Não há gamma nem fator global (não há strings de gamma/brilho no exe).
  - Há um caminho (0x40e780) que grava `(cor >> 1) & 0x7F7F7F`, metade da cor; ainda não se sabe que objetos ele desenha. [SUPOSIÇÃO: não são as paredes, que passam por 0x40abb0 e copiam a cor inteira]
- **Mistura por código de textura (0x40e100)** [CONFIRMADO no exe]:
  - Códigos normais (< 240) e o 1000: opacos (ONE, ZERO), endereçamento WRAP.
  - Códigos especiais (> 1000): tipo pela tabela **estática** 0x4ba698[código] (só lida, nunca escrita):
    - tipo 0 = **aditiva (ONE, ONE)**: 1002 vidro, 1011 e 1021–1024 água, 1026–1030 ácido, 1031–1035 lava, 1038 vidro blindado;
    - tipo 1 = opaca: os demais, incluindo céu, janela (1025), ventilador e andaime.
  - Códigos 400–999 (sprites e efeitos) usam outros modos: color key (COLORKEYENABLE = 1, ligado pelos códigos 500–699 e nunca desligado nesse trecho), aditivo (999) e ZERO/INVSRCCOLOR.
- **Faces de costas:** o D3D fica com o culling desligado porque o motor descarta sozinho, pelo sinal de `N·(v0 − olho)` com a normal dos ângulos da face (0x429970, 0x42f0f0, 0x42f310). [CONFIRMADO]
  - Escapam do teste só os códigos que vão para a lista de faces translúcidas (0x42f4e0): 1002, 1011, 1021–1024, 1026–1036 e 1038. O port também não descarta as aditivas (água, ácido, lava, vidro).
  - Conclusão: o culling do port é o do jogo; nenhuma face de dois lados some.
- **Modo software (8 bits)**: os `.PAP` (`PAL*.PAP`, `PEL*.PAP`, 131 072 bytes) são **duas tabelas de 256 níveis × 256 cores**: cada linha remapeia o índice da paleta para a cor escurecida. A linha 0 é a identidade e a 255 é preta; **não há sobrebrilho**. `de_kolory`/`do_kolory` do TXTAB escolhem paleta e PAP por bloco. [CONFIRMADO nos dados]
- Os `.LEM` (`0x29A`, nVox, depois `nVox × 256` bytes) são gerados por 0x4a2530 ("render świateł od płaszczyzn do obiektów"): luz das superfícies para os **objetos** (modelos), um bloco por voxel. Não afetam as paredes. [CONFIRMADO no exe]
- O visualizador faz `textura × min(cor·k, 1)` com **k = 1 por padrão**, igual ao MODULATE do jogo. F3/F4 ajustam k de 0,25 em 0,25, só para comparação. (A versão anterior usava k = 2 por suposição; foi corrigida.)

### 7.2 LEM (`ZMAPnn.LEM`)

- Cabeçalho de 32 bytes (`0x29A`, número de voxels) e, por voxel, 64 cores `0x00RRGGBB`: uma grade 4 × 4 × 4 dentro da caixa, x mais rápido. [CONFIRMADO em 0x4a2530/0x4a27e0]
- Só os voxels de primeiro nível são gravados; nos filhos há lixo de memória. [CONFIRMADO no exe e nos dados]
- **Falha do original, reproduzida:** as células são gravadas na ordem 0, 1, 2, 3 e lidas como 1, 2, 3, 0 em cada eixo (0x4a2900). [CONFIRMADO]
- Guarda a luz de céu, janelas e superfícies. As lâmpadas são somadas à parte, e por isso muitos voxels são pretos (72 de 82 no nível 1). Leitor: `lem.rs`.

### 7.3 Câmera do jogo [CONFIRMADO no exe]

- Posição inicial: x, y do registro 0 do POZ; `z_olho = z_POZ − tabela[i]`, com a tabela 0x4c2388 = 52, 51, …, 44, 45, …, 51 (balanço da caminhada, 16 passos). O visualizador usa 52. O `z` do POZ é o piso (conferido em 5 níveis).
- Ângulo: `Y = (−a) & 0x3FF` (0x47dea0); frente e direita como em §4.3.
- Projeção: `w = K / (K + z_câmera)`; `K` (0x55978c) = zoom/16; em 1x o campo é 86,3° na vertical (10 §3). [CONFIRMADO]

## 8. Exportação OBJ (`mortyr-tools obj`)

```text
mortyr-tools obj 1                 # etapa 1 -> extraido\obj\nivel01\
mortyr-tools obj --all             # 42 níveis
mortyr-tools nivel 1               # resumo dos arquivos do nível
```

Opções:

- `--escala F` (padrão `1/128`: 1 unidade OBJ = 128 unidades do motor, cerca de um "metro" de textura);
- `--sem-especiais`;
- `--sem-espelhar`.

Como a exportação funciona:

- **Eixos**:
  - padrão: `X = x`, `Y = −z`, `Z = −y`, com a ordem dos vértices invertida para preservar a frente das faces;
  - com `--sem-espelhar`: `Z = y`, ordem original.
- **UV**: `vt = (u, −v)`, porque no OBJ o V cresce para cima.
- **Texturas**: cada quadrante usado é recortado do atlas em `texturas\bBB_aAA_qQ.png` (128×128), para repetir corretamente. O MTL anota o arquivo de origem e o `material` do jogo.
- A saída vai sempre para `extraido\`. A ferramenta recusa qualquer caminho que contenha `CD-original`.

## 9. Visualizador em tempo real (`mortyr-pc`)

### 9.1 Estrutura

- `mortyr-engine` (biblioteca): `camera` (convenção do jogo, §7.3), `scene` (monta geometria e texturas sem GPU), `render` (OpenGL ES 2.0). O mesmo código deve rodar no PS Vita com vitaGL.
- `mortyr-pc` (executável): janela, entrada e contexto GL com SDL2.
- Restrições do renderizador: só OpenGL ES 2.0 e GLSL ES 1.00 (VBO, `glDrawArrays`, texturas RGBA 128×128 com mipmap e `GL_REPEAT`, blending, depth test). Sem VAO, UBO, instancing ou índices de 32 bits. Se o driver não oferecer contexto ES 2.0, cai para OpenGL 2.1 de desktop com o mesmo GLSL (`#version 120`).
- O nível é lido direto do MAIN.HAL (sem OBJ). Só os atlas usados são carregados; cada quadrante usado vira uma textura 128×128 própria (necessário para repetir a textura em ES 2.0 sem truques de shader).
- Geometria: os vértices de render do LAM (UV e cor de luz prontos). Sem LAM (nível 22) ou com span vazio, usa o polígono do MAPA e a fórmula de UV.
- Faces: o mapeamento mundo→tela do jogo é uma reflexão, então a frente das faces aparece em sentido horário (`glFrontFace(GL_CW)`); com F1 volta a `GL_CCW`.

### 9.2 Como obter o SDL2 (Windows)

O SDL2 **não** vai para o git (fica em `third_party/`, ignorado).

1. Baixe `SDL2-devel-2.32.10-VC.zip` (ou outra 2.x) em <https://github.com/libsdl-org/SDL/releases>. O usado aqui tinha SHA-256 `af347939395a58b365846aaea27391e69f9ec9d4dd650d6ac40802159b418a6e`.
2. Descompacte em `third_party/`, ficando `third_party/SDL2-2.32.10/lib/x64/SDL2.lib` e `SDL2.dll`. Outra pasta pode ser indicada por `MORTYR_SDL2_DIR`.
3. `cargo build --release -p mortyr-pc`. O `build.rs` acha a biblioteca e copia o `SDL2.dll` para `target/release/`, ao lado do `mortyr-pc.exe`. Para levar o exe para outra pasta, leve o `SDL2.dll` junto.

### 9.3 Uso

```text
mortyr-pc [--hal MAIN.HAL] [--nivel N] [--tamanho 1280x720] [--sem-espelhar] [--sem-luz]
          [--prints PASTA] [--print-e-sair ARQ.png] [--girar GRAUS] [--olhar-codigo C]
          [--pos X,Y,Z] [--ang A] [--incl G] [--fundo-magenta] [--sem-culling]
          [--sem-pvs] [--benchmark QUADROS]
```

| tecla | ação |
|---|---|
| W A S D + mouse | andar e olhar (voo livre, sem colisão) |
| Shift | correr (×3) |
| Espaço / C ou Ctrl | subir / descer |
| F1 | espelhamento: como no jogo (padrão) ↔ espelhado |
| F2 | iluminação do LAM liga/desliga |
| F3 / F4 | intensidade da luz − / + |
| F7 | recorte por PVS liga/desliga |
| PageUp / PageDown | próximo / anterior nível (1–42) |
| Home | volta ao início do jogador |
| F12 | print em `prints\` |
| Esc | sair |

- A câmera começa na posição e no ângulo do início do jogador. A barra de título mostra nível, fps, contagens, modo e posição/ângulo no formato do jogo.
- `--print-e-sair` renderiza um quadro, salva e sai (usado nos testes). `--olhar-codigo C` aponta a câmera para as faces com o código C.
- Prints e saídas recusam qualquer caminho dentro de `CD-original`.

## 10. Pendências

1. Comparar espelhamento e intensidade da luz com prints do jogo original (§4.3, §7.1).
2. Achar no exe a combinação de luz × textura do modo Direct3D e o `K` da projeção.
3. Animação de `set_film_data` (8 quadros 128×64), ventilador, céu projetado.
4. Faces com span vazio no LAM (partes móveis?) e o 1038 sem slot no nível 4.
5. Decodificar:
   - os campos w17 a w23 da face;
   - os blocos 40/32 do VOXA;
   - os objetos de 200/328 bytes;
   - os `P × 64` bytes do POZ e os `n × 32` bytes antes da tabela do PVS.
