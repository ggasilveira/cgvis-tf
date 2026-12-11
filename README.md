# Slender: the seven pages - Relatório

## Descrição do jogo

O trabalho desenvolvido é uma recriação do jogo "Slender: the eight pages",
onde o jogador precisa andar por uma floresta coletando sete páginas enquanto é
perseguido pelo "slenderman", uma criatura sem rosto. O jogador dispõe apenas
de uma lanterna como meio de iluminação.

## Funcionalidades extras

Como funcionalidades extras, implementamos portas funcionais que podem ser
abertas e fechadas (não estão presentes no jogo original) e implementamos
superfícies refletivas, como poças, janelas e espelhos. Também foi implementado
model skinning com esqueletos para o movimento do personagem principal.

## Contribuições

### Guilherme

Implementou todo o sistema de renderização com webgpu, como importação de arquivos .glb,
diferentes tipos de materiais, shaders, refletividade, bloom, texturas emissivas etc.

### Eduardo

Implementou a lógica de colisão (colisores são formas 2D, pois o jogador não se move
no eixo Y) e a lógica do jogo (coletar páginas, comportamento do slenderman, progressão
de dificuldade etc.).

## Uso de IA

A dupla utilizou o Claude Opus 5.5 para o desenvolvimento do jogo, principalmente para implementar
funções de baixo nível com a biblioteca WebGPU, que necessitam de muito código boilerplate.
Algumas das funções implementadas com uso de IA:

- Superfícies emissivas e refletivas
- Múltiplas pipelines de renderização de acordo com o material
- Model Skinning do jogador

Os commits específicos que utilizaram IA podem ser encontrados no histórico do repositório.

### Análise Crítica

O uso de IA foi indispensável para o desenvolvimento do trabalho, principalmente devido ao volume
de código necessário para a entrega; o prazo também dificulta que a dupla pesquise a fundo todos
os conceitos necessários para implementar o jogo (reflexos, bloom, HDR, skyboxes, model skinning),
o que nos fez utilizar IA para conseguir colocar essas features no jogo dentro do prazo. Entretanto,
as decisões de alto nível tiveram todas que ser feitas pela equipe: features a serem implementadas,
modelos utilizados, ajustes na lógica do jogo etc. Então apesar da IA nos ajudar com o trabalho
de codificação "bruto", ela não consegue ter muita noção de direção artística e jogabilidade;
por isso os commits usam prompts direcionados com funcionalidades específicas a serem implementadas.

## Imagens do jogo

![Página encontrada](./images/screenshot_page.png)

![Slenderman encarando o jogador](./images/screenshot_slenderman.png)

![Poça d'água com reflexo](./images/screenshot_puddle.png)

![Espelho mostrando o jogador](./images/screenshot_mirror.png)

## Como jogar

O jogo quando aberto possui uma tela inicial. Clique em "Jogar" para começar uma rodada.

### Atalhos do teclado

- WASD: movimentação do jogador
- Shift esquerdo: pressione para correr
- E: interage com portas e coleta páginas
- Botão direito do mouse: liga e desliga a lanterna
- Movimentação do mouse: movimenta a câmera do jogador
- Esc: pausa o jogo

## Compilação e execução

O jogo é feito em Rust. Para compilar o código é necessário baixar uma toolchain adequada.
O gerenciador de toolchains oficial é rustup: https://rustup.rs/.

1. Instalar Rust com rustup. A versão mais recente é recomendada para compilar o projeto.
2. Clonar esse repositório: `git clone https://github.com/ggasilveira/cgvis-tf.git`
3. Compilar e rodar, na raíz do repositório: `cargo run --release`. A primeira vez
   baixa e compila as dependências, o que demora alguns minutos. As próximas vezes
   são mais rápidas

Todos arquivos necessários para a execução do jogo estão presentes no repositório.

Alternativamente, o repositório contém um Release com o binário já compilado para
Windows em https://github.com/ggasilveira/cgvis-tf/releases/tag/v1.0. Os passos são:

1. Baixar o release do github e extrair a pasta .zip
2. Abrir a pasta e rodar o .exe (importante que ele seja aberto dentro da raíz da pasta)

O binário foi testado dentro do Wine de uma instalação Linux; o grupo não conseguiu
acesso a uma máquina Windows para testar. Se o binário precompilado não funcionar,
tente compilar ele do código-fonte.

## Vídeo de demonstração

Um vídeo demonstrando o jogo pode ser acessado por esse link: https://youtu.be/_uRmQxwQyc4

## Assets

Modelos foram retirados do website SketchFab, todos com licença "Creative Commons":

Jogador: https://sketchfab.com/3d-models/man-player-4c7133dbb06e4136891d59231372d818
Slenderman: https://sketchfab.com/3d-models/slenderman-003e7050d16048e898da8f3d9954ee99
Lanterna: https://sketchfab.com/3d-models/old-flashlight-30dfe87c1c384781ad5630aba46a8cfc
Luz de teto: https://sketchfab.com/3d-models/ceiling-light-with-led-light-bulb-c5b56256f06f47739151bc38ea9fe038
Porta: https://sketchfab.com/3d-models/door-2738468b94d74c5f827e7e5df7be8359

Outros modelos do mapa foram recriados/inspirados nessa recriação do mapa do jogo original:
https://steamcommunity.com/sharedfiles/filedetails/?id=1924238206
