# Checklist da Implementação

## Detalhes do que será implementado

- **Título do trabalho**: Slenderman Clone
- **Parágrafo curto descrevendo o que será implementado**:
  Clone do jogo Slenderman: Eight Pages. Será implementado todo o fluxo
  do jogo; desde a tela inicial até os finais possíveis. As tecnologias usadas
  serão Rust e WebGPU.

## Especificação visual

### Vídeo - Link

> [!IMPORTANT]
>
> - Coloque aqui um link para um vídeo que mostre a aplicação gráfica
>   de referência que você vai implementar. **Sua implementação deverá
>   ser o mais parecido possível com o que é mostrado no vídeo (mais
>   detalhes abaixo).**
> - **Você não pode escolher como referência: (1) algum trabalho realizado
>   por outros alunos desta disciplina, em semestres anteriores. (2) Minecraft.**
> - Por exemplo, você pode colocar um vídeo de um jogo que você gosta,
>   e seu trabalho final será uma re-implementação do jogo.
> - O vídeo pode ser um link para YouTube, Google Drive, ou arquivo mp4 dentro
>   do próprio repositório. Mas, garanta que qualquer um tenha
>   permissão de acesso ao vídeo através deste link.

https://www.youtube.com/watch?v=0BswJKtn_9o

### Vídeo - Timestamp

> [!IMPORTANT]
>
> - Coloque aqui um **intervalo de ~30 segundos** do vídeo acima, que
>   será a base de comparação para avaliar se o seu trabalho final
>   conseguiu ou não reproduzir a referência.

- **Timestamp inicial**: 0:21
- **Timestamp final**: 0:51

### Imagens

> [!IMPORTANT]
>
> - Coloque aqui **três imagens** capturadas do vídeo acima, que você
>   irá usar como ilustração para as explicações que vêm abaixo.
> - As imagens devem estar armazenadas neste repositório, no diretório
>   `images/spec/`, com os nomes `image1`, `image2` e `image3`.
> - Cada imagem deve usar o formato `.jpg` ou `.png`. Ajuste a extensão
>   nos vínculos abaixo para que corresponda ao arquivo armazenado.
> - Escolha imagens que correspondam a momentos do intervalo indicado
>   acima ou que sejam relevantes para a comparação com a implementação.

#### Imagem 1

- **Descrição**: Visão dos corredores internos da construção.

![Imagem 1](images/spec/image1.jpeg)

#### Imagem 2

- **Descrição**: Uma das páginas que o jogador precisa coletar.

![Imagem 2](images/spec/image2.jpeg)

#### Imagem 3

- **Descrição**: O próprio antagonista 'Slenderman' encarando o jogador.

![Imagem 3](images/spec/image3.jpeg)

## Especificação textual

Para cada um dos requisitos abaixo (detalhados no [Enunciado do Trabalho final - Moodle](https://moodle.ufrgs.br/mod/assign/view.php?id=6302370)), escreva um parágrafo **curto** explicando como este requisito será atendido, apontando itens específicos do vídeo/imagens que você incluiu acima que atendem estes requisitos.

### Malhas poligonais complexas: COMPLETE

O mapa inclui modelos poligonais complexos, como carros, árvores, e o antagonista.

### Transformações geométricas controladas pelo usuário: PROGRESS

DONE:

- abrir e fechar portas.

TODO:

- pegar as páginas.

### Diferentes tipos de câmeras: PROGRESS

DONE:

- Durante a jogatina, o jogador possui uma câmera livre first-person.

TODO:

- Durante a tela inicial, teremos uma look-at camera orbitando pontos de interesse do mapa.

### Instâncias de objetos: DONE

- O mapa possui várias árvores que são instâncias do mesmo modelo e alguns outros objetos repetidos.

### Testes de intersecção: DONE

- O jogador irá colidir contra objetos físicos (paredes, carros, árvores), e não poderá atravessá-los.

### Modelos de Iluminação em todos os objetos: DONE

O jogador possui uma lanterna que pode iluminar os objetos do mapa.

### Mapeamento de texturas em todos os objetos: DONE

Todos os objetos do mapa possuem texturas.

### Movimentação com curva Bézier cúbica: DONE

Faremos vagalumes no jogo que se movimentarão utilizando curvas Bézier cúbicas.

### Animações baseadas no tempo ($\Delta t$): DONE

Todas as animações serão baseadas no delta t, como as folhas das árvores, portas abrindo e fechando,
movimentação do jogador etc.

### Funcionalidade extra obrigatória

DONE:
O jogador poderá abrir e fechar portas.
DONE:
objetos como janelas e poças mostrarão o reflexo do mapa/jogador/camera.

## Limitações esperadas

> [!IMPORTANT]
>
> - Coloque aqui uma lista de detalhes visuais ou de interação que
>   aparecem no vídeo e/ou imagens acima, mas que você **não pretende
>   implementar** ou que você **irá implementar parcialmente**.
> - Para cada item, **explique por que** não será implementado ou por
>   que será implementado parcialmente.

1. Modelo do Slenderman:
   O modelo do slenderman não será igual ao do jogo, pois não temos acesso ao modelo original.
   Portanto, iremos usar um modelo open-source ou criar o nosso modelo.
2. Mapa do jogo:
   Também não temos acesso ao mapa do jogo, então teremos que recriá-lo. Tentaremos deixar o mapa
   o mais fiel possível, mas talvez adicionemos alguns elementos para demonstrar melhor as funcionalidades
   do trabalho.
3. Páginas:
   As páginas não terão as mesmas ilustrações das originais. Faremos a nossa própria arte, ou pegaremos imagens
   do Google com as respectivas licenças, ou elas serão geradas por IA.
