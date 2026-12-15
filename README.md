<p align="center">
  <img src="docs/art/sculta.svg" width="100%" alt="Sculta Studio — modelagem, animação e efeitos visuais em Rust">
</p>

<p align="center">
  <a href="https://github.com/wilkker69/ScultaStudio/actions/workflows/checks.yml"><img alt="Verificações" src="https://github.com/wilkker69/ScultaStudio/actions/workflows/checks.yml/badge.svg"></a>
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-28344a?style=flat">
  <img alt="Rust e wgpu" src="https://img.shields.io/badge/Rust-wgpu-f28b35?style=flat">
  <a href="LICENSE"><img alt="Código disponível, sem venda" src="https://img.shields.io/badge/Código_disponível-sem_venda-894b30?style=flat"></a>
</p>

<p align="center">
  <a href="#primeiros-passos">Instalação</a> ·
  <a href="docs/GUIA.md">Guia do editor</a> ·
  <a href="mcp/README.md">Agentes e MCP</a> ·
  <a href="SUPPORT.md">Suporte</a> ·
  <a href="CONTRIBUTING.md">Contribuir</a>
</p>

**Sculta Studio** é um editor 3D para Windows. Abra um modelo, confira a malha e os materiais, ajuste uma animação e veja as partículas acompanharem a cena em tempo real. O editor roda no desktop com Rust e wgpu. A integração com agentes é opcional.

## Lua de Íris

A demo acompanha o projeto. Compare a ilustração que orientou o desenho com o modelo 3D renderizado. No Studio, você pode girar a câmera, percorrer o ciclo de seis segundos e desligar os efeitos, um por vez.

| Conceito | Render do modelo |
| :---: | :---: |
| [![Arte de referência da Lua de Íris](demos/LuaDeIris/Conceito.png)](demos/LuaDeIris/Conceito.png) | [![Render da Lua de Íris com filamentos e pétalas](demos/LuaDeIris/Capa.png)](demos/LuaDeIris/Capa.png) |

O render foi produzido por `Cinema.py`. A cena interativa usa o [modelo GLB](demos/LuaDeIris/LuaDeIris.glb) e as [camadas de VFX](demos/LuaDeIris/LuaDeIris.scultafx). [Conheça a demo](demos/LuaDeIris/README.md).

## Primeiros passos

Use Windows x64, Git, Rust estável com Cargo, as ferramentas de compilação C++ do Visual Studio com o Windows SDK e um driver com suporte a DirectX 12 ou Vulkan. O desenvolvimento foi testado com a Intel UHD 730. Esta versão é distribuída em código-fonte.

No PowerShell, execute

```powershell
git clone https://github.com/wilkker69/ScultaStudio.git
cd ScultaStudio
cargo build --locked --release
.\demos\LuaDeIris\Abrir.cmd
```

Para abrir a tela inicial sem carregar uma cena, execute `.\target\release\sculta-studio.exe --no-auto-load`. Para explorar seus próprios arquivos, siga o [guia do editor](docs/GUIA.md).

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
- [Servidor MCP](mcp/README.md) · configuração, exemplos e controle de instâncias
- [Arquitetura e testes](docs/ARQUITETURA.md) · crates, fluxo de dados, testes e relatórios históricos
- [Suporte](SUPPORT.md) · problemas de abertura, renderização, VFX e conexão
- [Contribuições](CONTRIBUTING.md) · como propor uma alteração
- [Segurança](SECURITY.md) · como relatar um problema em privado

## Licenças

O código original do editor está disponível para estudo, uso e modificação. A [licença do Studio](LICENSE) proíbe a venda do programa e exige código correspondente público e gratuito ao redistribuir uma versão. Você pode vender as suas próprias criações feitas com o editor.

O servidor MCP em [`mcp/`](mcp/NOTICE.md) segue a [GPL-3.0-or-later](mcp/LICENSE). As dependências conservam suas licenças. O Sculta Studio é um projeto independente e utiliza opcionalmente o motor [Forma, hoje Sculta](https://github.com/wrong-nebula/sculta).
