# 08 - Menus e jogos gravados

## 1. Telas do menu [CONFIRMADO nos arquivos; posições DERIVADO]

- As telas ficam em `DATA\GFX\MENU`, em BMP de 8 bits 320×200, com o texto dos itens já desenhado.
  O exe carrega as telas em 0x489300 (nomes a partir de 0x4c6054).
  - `menu.bmp`: novo jogo, carregar, salvar, multijogador, opções, sair.
  - `menu_t.bmp` (inglês) / `skill.bmp` (polonês): as 4 dificuldades.
  - `option.bmp`: 8 itens (controles, resolução, som, sensibilidade do mouse, posição do painel, mira, controle dos pais, avançadas).
  - `loadg.bmp` / `saveg.bmp`: fundo das listas de lugares.
  - `quit.bmp` (200×320): 8 frases de 200×40 para "sair?".
  - `menu_z.bmp` (192×48) e `menu_x.bmp` (96×24): cursor girando, em 8 quadros por linha. A cor do canto (azul) é transparente [DERIVADO].
- `TEXT.STD` traz as frases curtas da interface, uma por linha ("yes", "no", "skill:", "select slot for load game..." etc.).
- Centro das linhas medido nas imagens [DERIVADO]:
  - menu principal: x 101; y 58, 73, 90, 106, 122 e 138.
  - dificuldade: x 87; y 64, 81, 101 e 120.
  - opções: x 42; passo de cerca de 15 a partir de y 36.
- O código do menu no exe (lógica de seleção, sons, animação) não foi lido [SUPOSIÇÃO: segue o mesmo esquema de cima/baixo/Enter/Esc].

No port (`mortyr-pc/src/menu.rs`): `MenuState` não desenha nada e tem testes. `Menu` desenha a área 320×200 em 4:3, centrada, com faixas.
Multijogador fica desligado, e salvar só aparece com um jogo em andamento.

## 2. Jogo gravado do original [CONFIRMADO em parte]

- São 12 lugares: `game00.sav` a `game11.sav` (0x4c3320...). A leitura fica em 0x46b2d0, uma função de 7 KB que copia as tabelas do jogo da memória para o arquivo e de volta.
- As mensagens de erro são "Unable to open savegame file for reading" e "Incorrect data version. Please remove old *.sav and *.dem files".
- Um `game00.sav` original tem 1.292.134 bytes: começa com o nome do lugar (64 bytes); em +0x4c fica 14 e em +0x50 fica 2 [SUPOSIÇÃO: nível e dificuldade].
- Ler esse arquivo exigiria saber o lugar de cada tabela do original na memória. **Não foi feito**: o port não lê `.sav` original.

## 3. Jogo gravado do port [DERIVADO]

`Game` é determinístico: o mesmo nível, a mesma dificuldade, o mesmo `Loadout` de entrada e os mesmos comandos e a mesma câmera a cada tique levam ao mesmo estado. Isso está testado em `tests/game.rs`, `a_saved_game_replays_to_the_same_state`.
Por isso o port grava só isso (`mortyr-engine/src/game/save.rs`), e carregar refaz os tiques (perto de 45 mil tiques por segundo).

```
"MORTYRSV" | versão u32 (1) | nome (u32 n + n bytes) | nível i32 | dificuldade u32
| tem_carga u32 [| n u32 | n × i32: energia, escudo, arsenal]
| total de tiques u32 | corridas u32 | corridas × (repetições u32, tique 28 bytes)
tique: bits u16 (frente, trás, esq., dir., pulo, agacha, andar, mochila, tiro, chute, usar)
       | arma u8 (255 = nada) | efeito u8 (0 = nada) | roda i8 | item i8 | 2 zeros
       | câmera: x, y, z, giro, inclinação (f32)
```

- Pasta: `MORTYR_SAVES` ou `saves\` ao lado do executável; arquivos `jogo00.sav` a `jogo11.sav`.
- Limite: um arquivo gravado só vale para a mesma versão das regras do port. Se uma regra mudar, refazer os tiques leva a outro estado; não há como notar isso ao carregar.
- Linha de comando para testes: `--roteiro ... --gravar ARQ` e `--carregar ARQ`.

## 4. Ações de tecla do original [CONFIRMADO, nomes em 0x4bb9f4]

Os nomes ficam em ordem inversa no exe: attack, kick, walk/run, crouch, turn left, turn right, sidestep, walk forward, backpedal, step left, step right, look up, look down, save screen, booster, jump, use item, prev item, next item, zooming, center view.
Antes deles vêm os textos de opção: qualidade low/medium/high (e em polonês), 11025/22050/44100 Hz.

## 5. Veículos e armas fixas (D3) [CONFIRMADO: não existem no original]

- Só o ator 0 (`gracz_mortyr`) usa `ruch_bohatera`/`animacja_bohatera`, as operações que leem os comandos do jogador.
- Nenhuma operação do ZINF (tabela completa em `mortyr-formats/src/script.rs`) passa o controle para outro objeto.
- Nenhuma das ações de tecla (§4) é de entrar ou sair.
- O tanque Tiger (ator 111, `czolg_tygrys`), o sdkfz, as torres (`wieza1`, `mwieza`, `wiezmala`) e o trem blindado são inimigos ou cenário, guiados pelo `sternik`, e o port já os trata assim.
- Conclusão: não há nada a portar no D3.

## 6. Vídeos (D4) [CONFIRMADO nos cabeçalhos; ordem pelo IC.STD]

- O `IC.STD` lista `front_logo NOME a b`: Interplay.avi 20 0, HD.avi 20 5, mirage.avi 20 0, intro.avi 20 5 e outro.avi 20 0. Os números `a b` têm sentido desconhecido [SUPOSIÇÃO: tempo ou modo].
- O exe toca os vídeos pelo Video for Windows (AVIFileOpenA, DrawDib) e pelos codecs instalados no Windows.
- Os arquivos ficam na pasta `Data` do CD, ao lado do MAIN.HAL, e não dentro dele.

| arquivo | tamanho | q/s | vídeo | áudio | no port |
|---|---|---|---|---|---|
| Interplay.avi | 640×320 | 15 | Indeo 3.2 `IV32` | PCM 22050 mono | toca |
| HD.AVI | 320×240 | 30 | Cinepak `cvid` | PCM 11025 mono | toca |
| MIRAGE.AVI | 640×480 | 15 | Cinepak | PCM 22050 estéreo | toca |
| INTRO.AVI | 400×300 | 15 | Indeo 5 `IV50` | PCM 22050 estéreo | toca |
| OUTRO.AVI | 512×384 | 15 | Indeo 5 | PCM 22050 mono | toca |

- O port tem leitor de AVI (`mortyr-formats/src/avi.rs`) e decodificador Cinepak (`cinepak.rs`) em Rust puro, testados com os arquivos reais (`tests/videos.rs`).
- `mortyr-pc/src/video.rs` toca a lista na abertura (menos o outro) e o outro no fim do jogo. Qualquer tecla pula; `--sem-videos` desliga.
- Indeo 3.2 (`indeo3.rs`) e Indeo 5 (`indeo5.rs`) também são Rust puro (G4). [CONFIRMADO por comparação]
  - Os planos Y, U e V são iguais, ponto a ponto, aos do ffmpeg 9.1 em todos os quadros distintos: 232 do Interplay, 2082 do INTRO e 438 do OUTRO.
    `tests/videos.rs` guarda a soma de controle (no INTRO, dos 400 primeiros quadros) e testa quadros estragados.
  - As constantes dos dois formatos (deltas, códigos, quantização) estão em `indeo_tables.rs`. Foram tiradas do FFmpeg (LGPL-2.1-or-later; ver THIRD-PARTY-LICENSES.md); o código é próprio.
  - Indeo 5: só as variantes que estes vídeos usam (YUV 4:1:0, 1 ou 4 bandas no Y, sem transparência). Outra variante dá erro e o quadro anterior fica.
  - Custo no PC: perto de 1,7 ms por quadro no INTRO e 2,3 ms no Interplay e no OUTRO.
  - A cor vai para RGB por BT.601, sem suavizar U e V [SUPOSIÇÃO: o codec da Intel pode suavizar].
- Um codec sem decodificador é pulado com aviso.

## 7. Opções do port (D5) [DERIVADO]

- `mortyr.cfg` fica ao lado do executável (ou em `MORTYR_CFG`): texto `chave = valor`, reescrito pelo menu.
  Chaves: `hal`, `tamanho`, `tela_cheia`, `widescreen`, `sensibilidade`, `inverter_mouse`, `volume`, `mira_tipo`, `mira`, `zoom`, `zoom_maximo`, `reflexos`, `painel`, `neblina`, `chuva_neve`, `nivelar_visao`, `sem_sangue`, `senha` e `tecla <ação> = <nome SDL>`.
- Menu de opções (option.bmp):
  - customize controls → tela KLAWISZ (inverter mouse e as 17 teclas; Enter e depois a tecla nova; trocar para uma tecla já usada faz a troca entre as duas);
  - video resolution → tela MODES (7 resoluções em janela, tela cheia e widescreen);
  - sound → volume 0..10 (←/→);
  - mouse sensitivity → 1..10 (←/→);
  - crosshair: ←/→ troca o tipo da mira (0 a 3); Enter abre a tela "crosshair and zoom", que só existe no port (10 §1.1 e §3.1);
  - hud position [CONFIRMADO, 0x789094 e 0x446260]: 0 sem painel, 1 embaixo (altura − 40; efeito em uso em altura − 80), 2 no alto (8 e 48). O ic.set original traz 0, mas em gravações do jogo ele aparece embaixo: o port começa embaixo;
  - parental lock → tela MENU_D "Adult mode" [CONFIRMADO, 0x789018 e 0x46b2d0]. Travar é livre; destravar pede a senha, se houver. A senha (até 10 letras) só se define uma vez. Travado, o exe não cria sangue nem a explosão de carne; o port não cria o sangue. A senha fica em texto no mortyr.cfg: apagar a linha destrava [escolha];
  - advanced options → tela ADVANC [CONFIRMADO, 0x46a7d0]:

    | Item | Variável no exe | No port |
    |---|---|---|
    | autolevel view | 0x4c2274 (inclina a visão com a rampa, 0x455e60) | não |
    | lookspring | 0x4c2270 (andando, a inclinação × 3/4 por tique) | sim; ligado no exe, desligado no port [escolha] |
    | fog | 0x4c22c4 | sim; dentro de líquido ela fica [escolha] |
    | mirrors | 0x4c22a4 | sim (`reflexos`) |
    | rain/snow | 0x4bb32c | sim |
    | underwater effects | 0x4bb330 (a cena desenhada de novo por cima, 0x40ddf0) | não: o port não tem esse efeito |
    | dithering, multitextures | 0x4bb208, 0x4bb210 | não se aplicam |
    | record game | 0x48f8f0 (grava uma demonstração) | não |
- Widescreen desligado = imagem 4:3 com faixas pretas (`RenderOptions.origin` e scissor no `clear`). Ligado = a imagem ocupa a janela, com o mesmo campo vertical (Hor+).
- Controle (SDL GameController):
  - analógico esquerdo anda e o direito olha;
  - RT atira e LT chuta; A pula, B agacha, X usa o item, Y troca de arma, LB/RB trocam de item;
  - clique no analógico esquerdo anda devagar e no direito liga a mochila; Start ou Back abrem o menu.
  - No menu: direcional, A confirma e B volta.
- Caminho do MAIN.HAL, nesta ordem: `--hal`, `MORTYR_MAIN_HAL`, `hal =` do cfg, `MAIN.HAL` ao lado do exe e `Data\MAIN.HAL` ao lado do exe. Se nada existir, uma mensagem diz o que copiar.
