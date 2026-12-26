# 06: Armas

Código: `mortyr-engine/src/game/weapons.rs` (bolsos, cadência, troca), `shots.rs` (projéteis), `effects.rs`, `actors.rs` (modelo na mão), `mixer.rs` (som). Os dados vêm dos blocos `narzedzie` do ZINF, lidos por `mortyr-formats/src/script.rs`.

## 1. Tabela [CONFIRMADO: valores do ZINF do CD]

| nº | arma | dano | munição (ferramenta) | veloc. (unid./tique) | cadência (tiques) | projéteis por disparo | dispersão inimigo/jogador | explosão |
|---|---|---|---|---|---|---|---|---|
| 0 | chute | 6 | – | 32 | 50 | 1 | 0 / 1 | – |
| 1 | faca | 30 | – | 32 | 30 | 1 | 0 / 1 | – |
| 2 | P-08 | 15 | 14 (máx. 150) | 128 | 20 | 1 | 0,8 / 0,8 | – |
| 3 | Mauser | 20 | 15 (máx. 200) | 196 | 45 | 1 | 0 / 0,4 | – |
| 4 | MP-40 | 10 | 14 | 256 | 15 | 5 | 1,5 / 1 | – |
| 5 | MG-42 | 15 | 15 | 256 | 12 | 12 | 3 / 0,7 | – |
| 6 | granada | 100 | 17 (máx. 20) | 32 | 64 | 1 | 0 / 1 | raio 200 |
| 7 | panzerfaust | 500 | 16 (máx. 6) | 48 | 40 | 1 | 0 / 0,5 | raio 400 |
| 8 | lança-chamas | 8 | 30 (máx. 160) | 32 | 80 | 12 | 3 / 2 | – |

As armas 9 em diante são dos inimigos do futuro ou não usadas.

## 2. Disparo

- **Tudo é projétil (0x4618b0)** [CONFIRMADO]: um ponto que anda `predkosc` por tique e vive 64 tiques; não há tiro instantâneo. A faca e o chute duram 1 tique. Alcance prático: 64 × velocidade.
- **Rajada**: cada `dane_strzalu` tem posição da boca, elevação e atraso em tiques. A MP-40 gasta 5 balas por toque de gatilho, a MG-42 gasta 12. [CONFIRMADO]
- **Dispersão**: direção + tabela 0x56260c (±0,01 a ±0,03) × dispersão da arma. A tabela é cíclica, não sorteada. [CONFIRMADO]
- **Comportamento** (bits): 1 cai, 2 quica, 4 um tique só, 8 curva. Ao quicar, a velocidade cai para 0,6. [CONFIRMADO; o fator 1,8 da reflexão é **escolha**]
- **Explosão**: `dano × (raio − distância) / raio`, sem testar paredes; atinge também quem atirou. [CONFIRMADO]
- **Vidro** (material frágil, códigos 1002 e 1025) quebra com qualquer tiro. [CONFIRMADO em 0x462360]
- **Interruptores de tiro** (chave −1) disparam quando acertados.
- Todo tiro e toda batida fazem **barulho** de 512 unidades, que alerta os inimigos (07 §2).

## 3. Troca, espera e recarga [CONFIRMADO]

- Trocar leva 33 tiques; a arma nova aparece no 16º. Recolher uma arma de número maior troca para ela.
- Sem munição, o gatilho clica (som 4) e vai para a melhor arma carregada que não exploda.
- `reload` = N: a cada N tiros a arma desce e volta. No ZINF do CD só a granada usa (N = 1): **não há pente nem tecla de recarga no jogo**.
- Depois de um tempo parado, a arma faz uma de duas animações de espera.
- Teclas: 1 a 9 e roda do mouse. Chute: X ou botão direito.

## 4. Na tela

O modelo fica preso ao olho e é desenhado por último, com a profundidade limpa. [CONFIRMADO em 0x45a4a0] Sem luz mínima; na troca a arma inclina (10 §4). [CONFIRMADO]

## 5. Efeitos

- Marca na parede: quadrado aditivo de 12 unidades, 128 no máximo, some em 256 tiques (0x4a2f50). [CONFIRMADO]
- Texturas do jogo: `zbra000` (explosão) e `zbra001` (fumaça, sangue, faísca). A tabela dos efeitos é montada em tempo de execução, então **número, cor e duração das partículas são escolha**.

## 5.1 Luz nas paredes [CONFIRMADO, 2026-12-22]

Três pares `tipo força` do ZINF, no registro de 500 bytes da arma (0x76c5c0..): `swiatlo_w_locie` (+0x5c0/+0x5c2), `blysk_startowy` (+0x5c4, força × 0,01 em +0x5c8) e `blysk_koncowy` (+0x5cc). O parser (0x486c37) multiplica a força por 0,01 (double em 0x4b8340).

- **Clarão** (0x754ef0, 8 lugares em roda): o tiro (0x454c30, 0x454ff0) acende `blysk_startowy` na boca; o fim do projétil (0x461ff8) acende `blysk_koncowy`. Tipo < 0 = nenhum. Cada tique (0x462e60) a luz vai para a lista com força × (1 − 0,05 × idade) (tabela 0x4c2610), desce 2 unidades e envelhece; some aos 16 tiques.
- **Em voo**: a cada tique do projétil (0x4618b0, em 0x461ca1) entra uma luz com `swiatlo_w_locie`, se o tipo ≥ 0.
- **Reforço de arma** [CONFIRMADO] (item 0x18, contador 0x570854): enquanto dura, 0x462cc0 desenha a arma de novo com o material 0x20 (aura) e acende uma luz de força 2,0 e tipo 12 (azul) junto dela; o dano do tiro vale 4 vezes (0x454650, bit 8). 0x462bc0 faz o mesmo para os outros jogadores em rede. Não são partículas de fogo, como este texto dizia.
  O port tem a luz e o dano; falta a aura. Com o ZINF do CD o item não pode ser recolhido (`bohater_ma_max 0`): na campanha não aparece.
- **Silenciador** [CONFIRMADO] (item 0x1A, contador 0x56f5cc; bit 4): o tiro não alerta ninguém e o som sai com metade do volume.
- Só no modo Direct3D (0x566e30 ≠ 0) a lista 0x4eba30 (até 32) é usada; o modo de software usa outra lista (0x774434), fora do port.
- **Na cor do vértice do mapa** (0x40e780): para cada luz com d² < 128 000 (d ≈ 358), k = int(força × 2 560 000 / (d² + 20)); soma-se `cor[tipo] × k >> 8` a cada canal, com teto 255. As cores (0x4bb338) são inteiros por tipo, o primeiro no canal do byte baixo da cor do LAM (azul na leitura do port): 0 branco, 1 (B255 G255 R64), 2 (B64 G64 R255), 3 (B255 G32 R32), 4 azul puro, 5 verde, 6 vermelho, 7 (B32 G64 R255, laranja); 8 em diante, branco.
- Assim, as armas de fogo (tipo 4) dão clarão azul e a granada (tipo 1) azul-claro. Parece estranho, mas é o que o código faz com a ordem de canais que o port usa no LAM. [CONFIRMADO no código; **a conferir na tela do original**]
- Port: `Game::lights` (até 16, as mais perto da câmera) e o shader do mapa (`render.rs`) com a mesma conta por vértice. Os modelos não recebem essa luz (o jogo usa outro caminho para eles, não conferido). Teste `a_shot_flashes_and_the_flash_fades`.

## 6. Som

- `GLOS.STD` liga evento a número e número a arquivo. Cada número tem uma voz só: tocar de novo recomeça. [CONFIRMADO]
- Volume: igual ao DirectSound3D, `alcance / distância` além do alcance do som; lado pela direção. [DERIVADO]
- Passos e batidas dependem do material (`TXMAT.STD`).
- Mixer próprio em Rust (`mixer.rs`) sobre o áudio do SDL2, 44100 Hz estéreo, WAV PCM de 8 ou 16 bits.

- **Escolhas**: chamas (`napalm`) e rastro de fumaça (`dymienie`) seguem os sinalizadores do ZINF, mas a forma é do port; o tremor da câmera na explosão também.

## 7. Falta

- Comparar a força do clarão e das explosões com o original rodando.
