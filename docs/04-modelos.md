# 04 — Modelos (.OBB)

Estado: Fase 3 concluída. Leitores em `mortyr-formats/src/{obb,morf,zinf,lem,ic}.rs`, desenho em `mortyr-engine/src/{model,entities}.rs`, visualizador em `mortyr-pc/src/models.rs`, exportador em `mortyr-tools/src/obj.rs`.

## 1. Arquivos [DERIVADO]

`DATA\OBKTS` tem 168 arquivos .OBB:
- 160 MORS, com versão 4 ou 5 e corpo BODY ou CODY; o layout é o mesmo em todos;
- 1 MORF (NUKE);
- 2 STAR (STAR, STARBIG);
- os outros 5 (`ZINF*.STD`) não são modelos: são texto, e o `ZINF.STD` é a tabela de atores (§5). Modelos de verdade são 163.

## 2. Carga (0x47dd50, chamada por `plik_anim = arq aninr ator` do ZINF em 0x480cc0) [CONFIRMADO]

- **Cabeçalho de 16 bytes:** tag (4 bytes), `size` (i32), versão (i32), "BODY"/"CODY".
- **Corpo:** os `size` bytes seguintes vão para um bloco, guardado na tabela `anim[aninr]` (0x754404, aninr < 160). A seguir o corpo é chamado `p` e lido em palavras i32/f32.
- **Limite:** `p[8]` (vértices) ≤ 1800.
- **Textura:** se `p[2] < 0`, ela segue o corpo no arquivo (0x445780).

## 3. Corpo MORS (palavras) [CONFIRMADO em 0x438330, 0x43ead0, 0x441680; DERIVADO nos dados]

| campo | significado |
|---|---|
| p[0] | número de quadros |
| p[2] | < 0: textura no arquivo; depois vira o slot da textura |
| p[3] | deslocamento dos vértices: `p[0] × p[8]` registros de 4 palavras (x, y, z em f32; índice de normal em i32, que indexa uma tabela global em 0x526290) |
| p[4] | deslocamento das normais das faces (só usadas para descartar faces de costas): `p[0] × p[9]` palavras; ângulo A no u16 baixo e ângulo B no alto; normal = (sinA·cosB, cosA·cosB, −sinB) |
| p[6] | LOD: quantos vértices podem ser descartados pela distância (≤ 0 = sem LOD) |
| p[7] | fim dos dados |
| p[8] | vértices por quadro |
| p[9] | número de faces |
| p[10] | faces: `p[9]` triângulos de 3 índices; **índice = 2 × vértice** (também é o índice no vetor de UV) |
| p[11] | UV: 2 f32 por vértice; v vem negativo (−1..0) |
| p[12] | 0xFFFFFF (cor?) [SUPOSIÇÃO] |
| p[13] | slot da textura depois da carga (negativo no arquivo) |
| p[14], p[15] | textura no nível 0: largura × altura |
| p[17] | número de skins |
| p[18..23] | níveis 1–3: largura × altura |
| p[24], p[25] | tabelas de LOD: limite por face e faces por nível de descarte |

- **Quadro de animação:** `(obj+0x20) >> 1`; o bit 0 liga a interpolação, a média entre o quadro k e k+1 (0x438330).
- **Posição na tela:** rotação pelos ângulos do objeto (+0x28, +0x2c) e escala em +0x3c.
- **Textura no arquivo:** para cada skin, os 4 níveis em ordem, cada um com `w·h` bytes de índices de 8 bits e 768 bytes de paleta. O jogo lê o nível de detalhe configurado e pula os outros. O tamanho fecha nos 160 MORS (ex.: MORTYR.OBB tem 6 skins = 1 296 384 bytes).
- **Caminho antigo (0x437d10/0x437fe0, quando p[5] ≥ 0):** vértices inteiros (escala 1/16) e faces de 9 palavras com UV planar, como no MAPA. Nenhum MORS usa esse caminho (p[5] = −1 em todos).
- **Paleta em B, G, R**, ao contrário dos `.PAL`. Conferido nos prints: com R, G, B a pele sai azul. [DERIVADO]
- **Tamanho da textura:** um nível só existe se largura × altura > 0. `KLUCZ.OBB` é o único sem textura própria.
- **UV além de 0..1** (até ±9,7): as texturas repetem. [DERIVADO]
- **Estáticos:** `p[0] = 0` quer dizer um só quadro.
- **Versões:** v4 BODY 5 arquivos, v4 CODY 16, v5 BODY 37, v5 CODY 102. A v4 não tem as tabelas de LOD (`p[6] = −1`). BODY/CODY não muda o layout. [DERIVADO]
- **Tabela de normais (0x526290)** [CONFIRMADO]: 128 × 128 direções; `índice = b·128 + a`, com passo de 360°/128: `(−sen a·cos b, −cos a·cos b, sen b)`.

### 3.1 MORF (NUKE.OBB) [CONFIRMADO em 0x438dc0 e 0x442940; conta fechada nos dados]

- `p[0]` = 32 quadros, `p[1]` = 2 partes, `p[8]` = 160 vértices, `p[9]` = 112 faces.
- `p[3]`: `32 × 160` vértices de 6 f32 (posição e normal).
- `p[4]`: `32 × 112` quadriláteros de 17 palavras: 4 índices (`vértice × 6 + 3`), 5 campos (o 7.º aponta para o UV) e 4 pares de UV. O UV também é animado.
- Sem textura no arquivo. A forma é um cogumelo com anel de choque.
- Nem o ZINF nem o exe citam o `NUKE.OBB`: é sobra do desenvolvimento. [DERIVADO]

### 3.2 STAR (STAR.OBB, STARBIG.OBB) [DERIVADO; a conta fecha nos dois]

- `p[0]` = 48 quadros, `p[8]` = 96 ou 160 estrelas, `p[3]` = início; 6 palavras por estrela e quadro: x, y, z, cor 0x00RRGGBB, 1, 0.
- É uma explosão de faíscas. O `star.obb` é a animação 92, sem ator ("gwiazdki małe"); o `STARBIG` não é citado.
- O port converte os dois tipos em malha só para o visualizador; as estrelas viram octaedros (escolha do port). O efeito no jogo fica para a fase das partículas.

## 4. Colocação e luz dos modelos no nível

### 4.1 Matriz (0x438330) [CONFIRMADO]

Com `A` = ângulo do objeto, `B` = inclinação e `s` = escala, o vértice `(x, y, z)` vira
`s·(x·cosA + y·cosB·senA + z·senB·senA, −x·senA + y·cosB·cosA + z·senB·cosA, −y·senB + z·cosB)` + posição.
Com ângulo 0 a frente do modelo é +y, como a câmera. O `add` do ZINF **não** desloca o modelo: ele só vale para a caixa de colisão e para a consulta de luz.

### 4.2 Luz (0x439250) [CONFIRMADO]

`luz = LEM + Σ cor · 64/(d²/512 + 2) · (0,9·N·L + 0,1)`, somada por vértice, com teto de 255 e multiplicada pela textura.

- `d` e `L` são medidos do **centro do objeto** à lâmpada; `N` é a normal do vértice. Lâmpada com `N·L ≤ 0` não conta, e não há piso de luz: uma face virada para longe de todas fica preta.
- **Lâmpadas** (0x465870): os registros de 16 bytes do VOXA do voxel onde o objeto está, até 32 (03-mapas §5). O termo `0x4dc95c` só recebe valor quando o jogo regera o LAM; em jogo normal é 0.
- **Cores**: `set_kolor_swiatla n = B G R` do `IC.STD`, por cima da tabela do exe em 0x4bb338.
- **LEM**: luz que vem de céu, janelas e superfícies (03-mapas §7.2). Em muitos voxels é zero; aí só as lâmpadas iluminam.
- `krajobraz` (cenário distante) usa luz cheia (0x4655f0).
- **Objetos totalmente pretos:** voxel sem lâmpada e com LEM zero (21 dos 82 voxels principais do nível 1; também há nos níveis 5, 11, 12 e 13). Ex.: soldado junto à escada do nível 1. É o que a fórmula dá, pois só entram as lâmpadas do próprio voxel (0x465069). Falta comparar com o jogo rodando. [DERIVADO]
- Os modos 1 a 3 de 0x560930 somam um piso de luz de 0x78 ou 0xA0, mas só durante efeitos temporários (0x46ea4e).
- O piscar das lâmpadas (bits 0–1, tabela 0x729970) só existe no desenho por software; no Direct3D a luz é fixa (0x465870). O port está certo sem ele. [CONFIRMADO]
- A força da lâmpada (`1 − (v >> 8)·2,5e-5`, 0x465870) não entra na luz dos objetos: 0x439250 usa só a distância. [CONFIRMADO]
- Entradas conferidas em 0x43e490 e 0x447310: a posição é a origem do objeto (não o centro) e a célula do LEM é a do voxel que o contém. O port faz igual, e mesmo assim as mesas dos níveis 1 e 34 saem mais claras que no jogo original. Causa não achada; só o jogo original rodando resolve.

## 5. ZINF.STD [CONFIRMADO]

- `plik_anim = arquivo.obb aninr ator`: aninr < 160; ator −1 = sem ator; 0 = arma ou efeito na primeira pessoa. São 138 linhas e 133 atores.
- Cada `aktor` tem operações numeradas (`operacja N`), e cada operação tem uma ou mais animações: `anim_nr`, `start`, `liczba_obr` (quantidade), `add_*` (centro da caixa em relação à posição), `szer_*` (meia-largura da caixa).
- **`start` e `liczba_obr` estão em meios-quadros**: o contador (+0x0E) soma 1 por tique (0x450c00), o quadro é `valor >> 1` e o bit 0 liga a média com o quadro seguinte. O **tique tem 40 ms** (25 por segundo).
- 529 das 552 animações cabem no modelo. As outras são dados soltos do jogo (atores 5, 23, 31, 46, 56, 61, 81, 92 e 113); quadro além do fim desenha o quadro 0.
- `utrata_energi a b c`: operação ao ser atingido (a, b) e ao morrer (c). `timeout T op`: depois de T tiques passa para `op`.
- **Nome da ação no visualizador:** o comentário polonês do ZINF traduzido, quando existe; senão é deduzido das regras acima e aparece como "(deduzido)". [DERIVADO]
- Outras chaves: `numer_animacji_gracz = 8`, `numer_animacji_ptak = 10`, `numer_animacji_szczur = 36`, `postac_sieciowa_k/m` com skins.

## 6. Objetos do nível (POZ, 64 bytes por entrada) [CONFIRMADO no exe]

| deslocamento | campo (i16) |
|---|---|
| +0x00 | ator |
| +0x02, +4, +6 | posição |
| +0x08, +0x0A | operação atual (zerada na carga) e próxima (−1 = nenhuma) |
| +0x0E | contador da animação |
| +0x10 | ângulo (1024 = uma volta) |
| +0x12, +14, +16 | velocidade em quartos de unidade por tique (0x461090) |
| +0x26 | marcas de chão e colisão |
| +0x28 | índice na tabela de IA (−1 = nenhum) |
| +0x2E | energia |
| +0x34 | voxel |
| +0x3E | estado: 0 = espera um gatilho, 1 = ativo, 2 = escondido |

- Nos 42 níveis: 3074 ativos, 2953 à espera de gatilho e 193 escondidos. O port mostra os ativos (F5); Shift+F5 ou `--todos-objetos` mostra todos.
- O ator 26 (fumaça branca, 67 vezes) não tem modelo.
- Não reproduzido: a escala sorteada dos inimigos (1 ± 0,15; 0x47dea0), a retirada de inimigos pela dificuldade (0x490bf0) e a sombra no chão.

## 7. Pendências

- Efeitos: STAR, sombra e piscar da luz das lâmpadas.
- LOD (`p[24]`, `p[25]`): não usado pelo port, que sempre desenha o modelo completo.
- Textura do MORF: o jogo usaria o slot 1, sem utilidade enquanto o modelo não for usado.
