# 12. PS Vita

O `.vpk` instala e abre num Vita de verdade; o `log.txt` do aparelho mostrou os níveis 41 e 1 carregando. O desempenho e a
campanha inteira não foram medidos no aparelho.

## 1. Gerar
1. `python baixar-vitasdk.py` monta o VitaSDK e as bibliotecas em `vitasdk/` (ou aponte `VITASDK` para o seu).
2. SDL2 2.24 com vitaGL, compilado uma vez (precisa de CMake e Ninja; no PowerShell, na raiz do repositório):

   ```powershell
   $env:VITASDK = "$PWD/vitasdk" -replace '\\', '/'
   $env:PATH = "$env:VITASDK/bin;$env:PATH"
   git clone https://github.com/Northfear/SDL third_party/SDL-vitagl
   git -C third_party/SDL-vitagl checkout f99bb638f7eb256fa812e9da15d4e295a170640c
   cmake -S third_party/SDL-vitagl -B third_party/SDL-vitagl/build -G Ninja -DCMAKE_BUILD_TYPE=Release `
     "-DCMAKE_TOOLCHAIN_FILE=$env:VITASDK/share/vita.toolchain.cmake" "-DCMAKE_INSTALL_PREFIX=$env:VITASDK/arm-vita-eabi" `
     -DVIDEO_VITA_VGL=ON -DVIDEO_VITA_PVR=OFF -DVIDEO_VITA_PIB=OFF -DSDL_SHARED=OFF -DSDL_TEST=OFF `
     -DCMAKE_POLICY_VERSION_MINIMUM=3.5 "-DCMAKE_C_FLAGS=-ffile-prefix-map=$($PWD -replace '\\', '/')/third_party/SDL-vitagl=SDL"
   cmake --build third_party/SDL-vitagl/build --target install
   ```
   O `-ffile-prefix-map` evita que o caminho desta pasta vá parar dentro do pacote.
3. `rustup toolchain install nightly --component rust-src` e `cargo install cargo-vita`.
4. `powershell -ExecutionPolicy Bypass -File empacotar-vita.ps1` → `release\mortyr.vpk`.

O programa é o mesmo do PC: o que muda está em `mortyr-pc/src/platform.rs`. As imagens da LiveArea são desenhadas por
`mortyr-pc/vita-imagens.py`; nenhum dado nem arte do jogo entra no pacote.

## 2. Pastas
Tudo em `ux0:data/mortyr/`: `MAIN.HAL` (obrigatório), vídeos `.AVI` (opcionais), `mortyr.cfg`, `saves/`, `log.txt`.
O pacote não é "safe" (`vita_make_fself_flags = []`): o vitaGL precisa abrir `ur0:data/libshacccg.suprx`. [DERIVADO]

## 3. Botões (escolha do port; o original é de teclado e mouse)
| botão | jogo | menu |
|---|---|---|
| analógico esquerdo | andar; inclinar menos de 3/4 = devagar | |
| analógico direito | olhar | |
| R / L | atirar / zoom | |
| Cruz | pular; com a mochila ligada, subir; fecha papel | confirmar |
| Círculo | agachar; fecha papel | voltar |
| Quadrado / Triângulo | usar item / chute | |
| cima, baixo | trocar arma | mover |
| esquerda, direita | escolher item | mudar valor |
| Select / Start | lanterna / menu | voltar |

Qualquer botão pula os vídeos. A tela "customize controls" só mostra a lista. O toque não é usado. A senha do controle
parental precisa de letras: não dá para digitar no Vita.
No Vita o piso espelhado começa desligado (`reflexos`), a tela é fixa em 960x544 e os relógios sobem para 444/222 MHz.

## 4. O que foi conferido
- **Regras:** com um `teste.txt` na pasta do jogo o programa lê os níveis 41, 1, 30 e 39 e roda 300 tiques de cada, sem tela.
  No Vita3K o jogador acaba na mesma posição e com a mesma energia que no PC. [CONFIRMADO]
- **Memória:** até 39 MB pedidos nesse teste, de 192 MB reservados; sem contar texturas, som e vitaGL. [CONFIRMADO no emulador]
- **Shaders:** o vitaGL traduz GLSL para Cg no aparelho. Os 8 shaders passaram pelo tradutor da própria `libvitaGL.a` e o
  resultado compilou no Cg da NVIDIA, sem as funções `vglUnpack` do cabeçalho, que só o
  compilador da Sony entende e o port não usa. O compilador da Sony pode divergir. [DERIVADO]
- **Defeito achado assim:** `a > n * n && b < 0.0` virava `vglMul(n, n && b) < 0.0`, que não compila. Produto dentro de
  comparação vai entre parênteses.
- **Funções de OpenGL:** todas as que o port chama existem no vitaGL. [CONFIRMADO]
- **Falta do `libshacccg.suprx`:** o programa para com mensagem e registra no `log.txt`. [CONFIRMADO no emulador]
- Os tempos do emulador não dizem nada sobre o aparelho. O pior tique (nível 41, 35 ms lá) é candidato a engasgo. [SUPOSIÇÃO]
