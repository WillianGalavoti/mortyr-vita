# 07: Inimigos

Código: `mortyr-engine/src/game/ai.rs` e `objects.rs`. O comportamento está no ZINF: cada ator tem operações, e cada operação traz animação, caixa e comandos. O comando `sternik` (0x45ba20) é a inteligência. [CONFIRMADO]

## 1. Máquina de estados

Um tique executa os comandos da operação atual, do último do arquivo para o primeiro (0x487700 insere no começo). `sternik` decide a próxima operação, nesta ordem; a última que valer ganha: [CONFIRMADO]

1. jogador morto → volta à operação 0;
2. tempo esgotado;
3. jogador visível num quadro dado;
4. sorteio (duas chances em %);
5. viu o jogador (§2);
6. troca conforme a munição;
7. novo tiro da mesma posição, cada vez menos provável;
8. ferido ou morto;
9. corpo a corpo ou tiro, se o jogador está na mira.

`tryb_pracy`: 1 anda pelo caminho, 2 encara o jogador, 3 patrulha sem alerta; +8 voa ou nada.

## 2. Ver e ouvir [CONFIRMADO]

- **Ver**: ângulo até 0x7F (45° para cada lado) e raio livre do olho ao centro do jogador. Sem limite de distância.
- **Notar por perto**: `|dx| + |dy|` menor que 192, 256, 320 ou 384, conforme a dificuldade.
- **Ouvir**: tiro, batida ou explosão a menos de 512 em cada eixo. Atravessa paredes.
- **Gritar**: quem percebe o jogador faz barulho de 512 e acorda os vizinhos, se `automatyczny_alarm` ≠ 0.
- O disfarce engana todos menos os de `dobry_wzrok` (05 §7).

## 3. Caminhos [CONFIRMADO]

- O registro do POZ tem até 16 pontos de ronda. Um ponto conta como alcançado a menos de 12 unidades.
- Alertado, o inimigo usa o `MAPAnnn.WAY`: uma tabela "próximo ponto de *i* até *j*". O alvo é o ponto melhor avaliado, com um oitavo da busca por tique (0x4a4b10): o mais perto do jogador, mas a pelo menos `trzymaj_dystans`. Pontos já usados são penalizados.
- Com pouca energia ele foge ou procura vida; sem munição, procura munição, e recolhe de verdade o item do ponto.
- **Emboscadas**: registros escondidos que aparecem quando o jogador entra numa caixa.

## 4. Tiro [CONFIRMADO em 0x454c30]

- Só começa a atirar com o jogador a menos de (20 + 5 × dificuldade) × 8 unidades de ângulo (1024 por volta), ou × 16 se já alertado; o disparo em si exige menos de 16.
- Sai da boca da arma no quadro do ZINF e mira o centro do corpo.
- Dispersão = precisão do ator × dispersão da arma × `rozrzut_pociskow` do IC.STD (7; 4,5; 2; 0,6).
- Com um companheiro na frente, segura o tiro em 7 de cada 8 vezes.

## 5. Dano e morte [CONFIRMADO]

- Mesma conta de armadura do jogador. `losowosc_zranienia` é a chance de parar ao ser atingido; abaixo de metade da energia, a textura muda para a ferida.
- Ao morrer roda a operação de morte, o corpo fica e deixa de colidir; pode largar itens (05 §7).

## 6. População [CONFIRMADO em 0x490bf0]

`redukcja_zaludnienia` = 4, 2, 1, 0 (fácil a difícil): 4 tira os de índice par, 1 ou 2 tiram os ímpares, 0 não tira ninguém. `zabron_redukcji` protege o ator. Por isso só a dificuldade máxima mostra todos.

## 7. Teste dos 42 níveis (`tests/enemies.rs`, `examples/inimigos.rs`)

Dificuldade máxima, todos alertados; o jogador vai de inimigo em inimigo, 200 tiques em cada um. Resultado: **982 inimigos, 42 mil tiros, nenhum fora do mapa, nenhum sem caminho**. Seis ficam parados numa passada:

| nível | quem | motivo |
|---|---|---|
| 2 | 2 | estão atrás de um portão que só o jogador abre |
| 34 | 3 | caem da passarela para o pátio e tentam voltar |
| 11 | 1 | dois se cruzam de frente num corredor; se soltam depois |

**O original faz o mesmo [CONFIRMADO, 2026-12-22]:** `sternik` (0x45ba20) só escolhe o ponto (0x45d360), converte em ângulo (0x460c30, tabela de tangentes em 0x754824), gira (0x45d590/0x45d620) e anda na velocidade da operação. Não há contador de travamento nem troca de ponto quando o corpo não avança. A chegada ao ponto mede só X e Y (menos de 12), sem Z: quem cai da passarela fica sob ela e avança quando passa por baixo de um ponto. No nível 2, o portão 289 espera o gatilho 7, que só se liga quando o elevador 158 termina a descida (botões 153/155 → gatilho 4/6 → 5 → 7) [CONFIRMADO no VOXA]; os dois inimigos de trás dele esperam o jogador, como no original. Nada a corrigir.

## 8. Fora do port

- "wadliwe" (controle mental) e multijogador.
- A maioria das balas não é desenhada: só as de `obraz` 2000 + n têm modelo (a animação n). As outras no original não foram conferidas na tela.
