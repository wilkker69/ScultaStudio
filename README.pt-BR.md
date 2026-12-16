<h1 align="center">Sculta Studio</h1>

<p align="center">Editor 3D nativo para Windows. Inspecione uma malha, exporte guias UV, anime uma cena e veja os efeitos em tempo real.</p>

<p align="center">
  <a href="https://github.com/wilkker69/ScultaStudio/releases/download/v0.1.0/ScultaStudio-0.1.0-win64.msi"><b>Baixar para Windows x64</b></a> ·
  <a href="#primeiros-passos"><b>Primeiros passos</b></a> ·
  <a href="docs/TOUR.md">Tour da interface</a> ·
  <a href="#resultados">Resultados</a> ·
  <a href="#skills-recomendadas">Skills recomendadas</a> ·
  <a href="SUPPORT.md#suporte">Suporte</a> ·
  <a href="README.md">English</a>
</p>

[![Chalé aberto na área de Materiais do Sculta Studio, com a lista de objetos e o inspetor de mapas PBR](docs/art/studio.png)](docs/art/studio.png)

**Materiais** · Selecione uma peça na lista à esquerda, gire a câmera e confira o albedo, a normal e o mapa ORM no inspetor à direita.

| Animação | Grafo de nós VFX |
| :--- | :--- |
| [![Vista explodida do guincho na linha do tempo](docs/art/exploded.png)](docs/art/exploded.png) | [![Grafo de emissores da Lua de Íris](docs/art/nodes.png)](docs/art/nodes.png) |
| Arraste o cursor na linha do tempo e acompanhe uma peça do guincho enquanto o conjunto se separa. | Veja como os nós controlam as partículas enquanto o efeito roda na cena. |

[Ver as cinco telas em tamanho original →](docs/TOUR.md) · [Guia do editor em português](docs/GUIA.md)

## Primeiros passos

### Instalar no Windows

[Baixar o instalador MSI de 64 bits](https://github.com/wilkker69/ScultaStudio/releases/download/v0.1.0/ScultaStudio-0.1.0-win64.msi) · [Versão e checksum](https://github.com/wilkker69/ScultaStudio/releases/tag/v0.1.0)

Abra o MSI e procure **Sculta Studio** no menu Iniciar. Para ver os efeitos em movimento, abra **Sculta Studio - Lua de Iris**. A instalação é por usuário. O instalador ainda não tem assinatura digital e o Windows pode exibir um aviso. O servidor MCP, o runtime Forma e o FFmpeg são opcionais e vêm separadamente.

### Compilar a partir do código

Use Windows x64, Git, Rust estável com Cargo, as ferramentas de compilação C++ do Visual Studio com o Windows SDK e um driver com suporte a DirectX 12 ou Vulkan. O desenvolvimento foi testado com a Intel UHD 730.

No PowerShell, execute

```powershell
git clone https://github.com/wilkker69/ScultaStudio.git
cd ScultaStudio
cargo build --locked --release
.\demos\LuaDeIris\Abrir.cmd
```

Para abrir a tela inicial sem carregar uma cena, execute `.\target\release\sculta-studio.exe --no-auto-load`. Para explorar seus próprios arquivos, siga o [guia do editor](docs/GUIA.md).

## Resultados

O mesmo chalé em duas versões, visto do mesmo ângulo. Compare as telhas, os veios da madeira e as pedras sob a ilha. Além dos materiais, a quantidade de detalhes na geometria também muda.

| Low poly · 9.538 triângulos | PBR · 33.932 triângulos |
| :---: | :---: |
| [![Chalé com cores lisas e árvores facetadas](docs/art/cottage-low.png)](docs/art/cottage-low.png) | [![Chalé com texturas de telha, madeira e reboco](docs/art/cottage-pbr.png)](docs/art/cottage-pbr.png) |

Esses dois renders foram feitos com um script externo. O chalé, o guincho e a Vaca Saturno fazem parte da galeria. Para experimentar uma cena completa, a [demo Lua de Íris](demos/LuaDeIris/README.md#lua-de-íris-em-português) inclui o modelo, os efeitos e os scripts de geração.

## Skills recomendadas

As skills são instruções opcionais para agentes de IA. O [guia de skills em inglês](docs/SKILLS.md) reúne os links de instalação, os requisitos, um prompt por técnica e os resultados para conferir.

| Objetivo | Skill | O que observar |
| --- | --- | --- |
| Modelar a partir de uma referência | [`reference-modeling`](docs/SKILLS.md#reference-modeling) | A silhueta e as proporções da Vaca Saturno. |
| Pintar texturas seguindo as ilhas UV | [`uv-guided-texturing`](docs/SKILLS.md#uv-guided-texturing) | Os mapas de albedo, normal e ORM do chalé. |
| Planejar as camadas de um efeito | [`stylized-niagara-vfx`](docs/SKILLS.md#stylized-niagara-vfx) | A Lua de Íris ilustra o princípio no Studio. A skill é voltada ao Niagara da Unreal Engine. |

[![Guia UV, atlas pintado e render da Vaca Saturno](docs/art/saturn-atlas.png)](docs/SKILLS.md#reference-modeling)

*Vaca Saturno · Do guia UV ao atlas pintado e ao render final.*

## O que dá para fazer

| Área | Experimente |
| --- | --- |
| Modelagem | Importe GLB, glTF ou OBJ. Inspecione a topologia, posicione objetos e alterne entre sólido e wireframe. |
| Materiais | Confira albedo, normais e propriedades PBR. Compare a esfera de prévia com o objeto iluminado. |
| UV | Use projeção por caixa, empacotamento, visualização de sobreposições e exportação de guias. |
| Animação | Percorra clipes, ajuste chaves e confira curvas e deformações na linha do tempo. |
| VFX | Combine 25 presets, emissores, trilhas, gradientes e bloom. Salve as camadas em `.scultafx`. |
| Renderização | Ajuste qualidade e pós-processamento. Exporte imagens, sequências ou MP4 com FFmpeg. |
| IA | Conecte um cliente MCP por entrada e saída padrão. Controle uma janela específica do Studio. |

**Atalhos úteis** · `Ctrl+K` abre os comandos · `Esc` limpa a seleção ou cancela a transformação atual · `F` enquadra a seleção · `Espaço` alterna a reprodução do clipe.

## Documentação

- [Guia do editor](docs/GUIA.md) · instalação, controles, arquivos e exportação
- [Servidor MCP](mcp/README.md#usar-o-studio-com-um-agente) · configuração, exemplos e controle de instâncias
- [Arquitetura e testes](docs/ARQUITETURA.md) · crates, fluxo de dados, testes e relatórios históricos
- [Suporte](SUPPORT.md#suporte) · problemas de abertura, renderização, VFX e conexão
- [Contribuições](CONTRIBUTING.md#contribuir) · como propor uma alteração
- [Segurança](SECURITY.md#segurança) · como relatar um problema em privado

## Licenças

O código original do editor está disponível para estudo, uso e modificação. A [licença do Studio](LICENSE) proíbe a venda do programa e exige código correspondente público e gratuito ao redistribuir uma versão. Você pode vender as suas próprias criações feitas com o editor.

O servidor MCP em [`mcp/`](mcp/NOTICE.md) segue a [GPL-3.0-or-later](mcp/LICENSE). As dependências conservam suas licenças. O Sculta Studio é um projeto independente e utiliza opcionalmente o motor [Forma, hoje Sculta](https://github.com/wrong-nebula/sculta).
