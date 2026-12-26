# 10. Fidelidade visual (Bloco F)

Fonte: `Mortyr.exe` v1.10 lido no REA e a comparação visual com gravações do jogo original.
Marcas: [CONFIRMADO] lido no exe ou nos dados; [DERIVADO] deduzido; [SUPOSICAO]; **escolha** = decisão do port.

## 0. Cor da tela: defeito antigo do port, corrigido [CONFIRMADO por medida]
O driver de PC dava ao contexto OpenGL ES uma tela sRGB: toda cor saía clareada e as somas aditivas eram feitas em outra escala.
Na carta de dificuldade (1:1 na tela), 0 de 2560 pontos eram iguais ao BMP; 2553 eram o BMP convertido para sRGB. Com
`FRAMEBUFFER_SRGB` desligado, 2553 de 2560 são iguais ao BMP. Prints anteriores a 2026-12-24 estão claros demais.

## 1. Mira (0x40a720) [CONFIRMADO]
- Não é um gráfico: são linhas em pixels da tela. Tipo em 0x4c2228 (0 a 3; padrão do exe 1); Backspace troca.
- Não muda com a arma, salvo índice >= 11 (sem mira) e 0x14 (cruz e octógono vermelhos).
- Cor pelo alvo (0x4bb2c0): nada 0x008000, parede 0x808000, corpo 0xff4040. Raio 0x454470, alcance 0x1000.
- Posição com `aim on` (0x4c2268 = 1, padrão do exe): onde o tiro bateria, projetado, média das 8 últimas posições (0x446a10). O port usa o tipo 2 (**escolha**).

### 1.1 Por que a mira "dançava" (v1.1)
Três causas somadas, medidas a 1080p com o personagem correndo de lado:
1. **A mira segue o ponto de impacto** [CONFIRMADO, 0x454470]. O tiro sai da boca da arma (6 a 14 unidades à direita do olho), paralelo ao
   olhar. Na tela, o ponto de impacto se afasta do centro quanto mais perto está a parede.
2. **Balanço do olho** [CONFIRMADO, 0x4c2388]: andando, o olho sobe e desce 8 unidades (52 a 44) e a boca da arma não. A mira sobe e desce.
3. **Defeito do port, corrigido**: a mira era medida a cada quadro com o olho entre dois tiques e a arma já no tique novo. Dava um tremor de
   13 pixels, 25 vezes por segundo. No exe os dois são do mesmo tique. Teste: `the_moving_aim_does_not_shake_when_strafing`.
Não havia suavização do mouse no port.

| `mira =` | Comportamento | Origem |
|---|---|---|
| `fixa` (padrão) | presa no centro | **escolha do port**; é também o `aim off` do console do exe (comando 0x13, 0x4c2268 = 0) [CONFIRMADO] |
| `original` | segue o impacto | o `aim on` do exe, agora sem o tremor do item 3 |

O `ic.set` do CD traz 0x4c2268 = 0 (posição 0xBC), ou seja, mira fixa. [CONFIRMADO]
Com a mira fixa o exe **não** muda o tiro: ele continua saindo da arma e bate até 14 unidades à direita do centro. O port faz igual. A cor
da mira continua vindo do ponto de impacto: vermelha = o tiro acerta alguém.
O balanço da câmera ao andar é do original e não foi mexido.

## 2. Painel e mensagens
- Painel (0x446260) [CONFIRMADO]: pixels reais, y = altura - 40, centros em 0,5 / 1 / 1,5 / 1,7 da meia largura; dígitos 16x32.
  O port multiplica por max(1, altura/768) (**escolha**).
- Registro (0x44c730, 0x44cb90) [CONFIRMADO]: 8 linhas de 8 px a partir de y = 6, 400 tiques (16 s), 2 letras por tique.
- Avisos centrais (0x44ed10) [CONFIRMADO]: BMP 160x100 no centro por 100 tiques. MENU_S segredo; KA, KB e KC = cartas
  A (dourada), B (prateada) e C (azul), na ordem dos itens KARTA_A/B/C do ZINF.
- O "30" laranja do canto não é do jogo: é o contador de quadros de um programa externo. [DERIVADO]

## 3. Zoom [CONFIRMADO]
- Tab (`zooming`), com qualquer arma; não há luneta desenhada. z vai de 128 a 2048 (1x a 16x), passo 8 + z/64 por tique.
- Foco f = 2z em 640x480; K = z/16. Em 1x o campo é 86,3° na vertical e 102,7° na horizontal. Os 70° de antes eram suposição.
- Mouse: 0x20000/z, ou seja, mais lento na proporção do zoom.

### 3.1 Opção de zoom (v1.1)
| `zoom =` | Comportamento | Origem |
|---|---|---|
| `rapido` (padrão) | Tab vai direto a `zoom_maximo` e Tab volta a 1x, sem transição | **escolha do port** |
| `original` | gradual, de 1x a 16x; Tab para no meio do caminho | exe [CONFIRMADO] |

- `zoom_maximo` (2 a 16; padrão 9.6 = 60% de 16) só vale no `rapido`. **Escolha do port.**
- Nos dois, mouse e controle giram divididos pela aproximação do momento: a imagem corre na tela à mesma velocidade com e sem zoom.

## 4. Arma na mão [CONFIRMADO]
- 0x442370 usa K em dobro (`deformacja_ogniskowej` 200) com o mesmo f/K. Na troca, a arma inclina 8/1024 de volta por tique (0x441480).
- 0x439250 não tem luz mínima no modo normal: o 0,35 e o clarão inventado saíram. Em voxel sem lâmpada a mão fica preta.
- As luzes dinâmicas (tiro, lanterna) iluminam a arma e os modelos.

## 5. Lanterna (0x455380) [CONFIRMADO]
- Não é cone: um raio de 1536 a partir de z - 50 acende uma luz pontual de intensidade 1 e cor 1 (242 149 26) onde bate.
  Sem batida, a luz fica na ponta do raio. A mancha segue a malha de 128 unidades do LAM.
- O teto de 255 vale por vértice (0x40e780), antes de interpolar; o port fazia por pixel.

## 6. Piso espelhado (código 1036, `set_lustro_data`) [CONFIRMADO]
- 0x41c640: cena refletida no plano do piso com metade da cor, depois o piso somado com metade da cor. Um plano por quadro.
- 0x40e780 (metade da cor, `>> 1`) é a rotina desse passe.
- Port: matriz espelhada e descarte abaixo do plano no shader, sem stencil nem textura extra (OpenGL ES 2.0).
- Custo no PC, nível 1, 1280x720, com PVS: 0,86 ms contra 0,57 ms sem reflexo. Opção `reflexos` no mortyr.cfg e no menu.

## 7. Neblina e feixes
- Neblina linear por distância (0x430910) nos níveis que a pedem; cor do ar no nível ou em `zamglenie_powietrze`; água, ácido e
  lava têm cores próprias (`zamglenie_woda`, `_kwas`, `_lawa`). [CONFIRMADO]
- Volumes de luz: elipsoides do VOXA, tabela 0x524870, também sobre os modelos (0x439250). Até 8 por quadro no port (**escolha**).
- Feixes das janelas (0x40abb0; no reflexo, 0x40b2e0): troncos de 4 lados gravados no fim do MAPA (03 §3). Aditivos, com a casa 12
  da folha `zbra002` (código 813), a cor da janela até a cor da ponta e sem tampas. O exe desenha só os dos voxels visíveis; o port
  desenha todos e deixa a profundidade esconder os outros. [CONFIRMADO] Conferido no nível 1.

## 8. Clima e vapor
- `opad` 1 = neve (0x43bfa0): 256 tiques, 4 unidades por tique, floco de 4. `opad` 2 = chuva (0x43c610): 64 tiques, 32 por tique,
  risco de 96, cores 0x111b16 a 0x22362c, mais escuras depois de 960 e nada depois de 1240. [CONFIRMADO]
- As gotas vêm prontas do LAM. Meia largura do risco, 0,6: **escolha** (o valor só existe em memória).
- Vapor (`emisja_dymu`): posição, velocidade e máscara de tiques vêm do ZINF [CONFIRMADO]; o ponto gira com o objeto [SUPOSICAO].
  Cada nuvem (0x40c730): vida 250 tiques, meio lado `4·(1 + 0,008·idade)`, cor `255 − idade`, balanço de seno e subida que
  se acomoda perto de 0,3 por tique. [CONFIRMADO] O modelo 1 (`dymek czarny`) é desenhado como o 0 (**escolha**).

## 9. Carta "Select your skill" [DERIVADO]
Não é objeto do nível: é a tela 5 do menu (MENU_T, 320x200) em pixels reais sobre o primeiro nível parado.
O primeiro nível é o 41, "First Steps" (`poziom = 41 50` no IC.STD), que leva ao 1. [CONFIRMADO] O port começava no 1; corrigido.

## 12. Prints
Só para teste: roteiro com `zoom`, `lugar=X/Y/Z`, `aviso=N`; opções `--carta-dificuldade`, `--mira N`, `--sem-reflexos`.

## 10. Céu [CONFIRMADO]
- Só o código de face 1012 (0x42f0f0 → 0x41ab00); o 1019 é face comum.
- Textura presa à câmera: `uv = (x, y do vértice − câmera) · 0,0008 + t`, com `t = (tique & 0x7ff) / 2048`.
- Cor por vértice: tabela de 256 cores entre as duas de `kolory_nieba` (B, G, R), índice `127 + (dx + dy)·0,1`, cortado nas pontas
  (0x44adc0). Padrão antes de ler a etapa: `128 128 0 128 128 255`.
- `model_nieba` 3: soma a textura seguinte à do céu, com `2t` (0x40dd20). `model_ksiezyc` (lua): não feito.

## 11. Brilho das lâmpadas
- Lâmpada do VOXA com o bit 2 apagado (0x465870 → lista 0x4dca68 → 0x42fc00…0x42fd60). [CONFIRMADO]
- Bits 0–1: 0 = `blik 95`, 1 = `blik 96` (tamanho fixo na tela, ±32 pixels, a mais de 16 unidades);
  2 = chama pequena (97 + tique & 15); 3 = chama grande (113 + tique mod 24), em pé no mundo. [CONFIRMADO]
- O port usa 32 pixels de uma tela de 640 em qualquer resolução (**escolha**; no jogo o brilho encolhe em telas maiores).
- As folhas mudam com o bloco de texturas: 997 = `zbra000`, 998 = `zbra001`/`f`/`g`/`k`, 818 = `zbra004`/`f` (0x4313a0). [CONFIRMADO]
