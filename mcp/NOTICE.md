# Componentes do servidor MCP

Este diretório contém um programa de linha de comando separado do editor, distribuído sob a [GPL-3.0-or-later](LICENSE). A licença da raiz não restringe os direitos concedidos aqui.

- O servidor em `bin/forma-mcp.mjs` deriva de [forma-3d 0.4.6](https://www.npmjs.com/package/forma-3d/v/0.4.6), de wrong-nebula. A integração do Studio acrescentou controle de janelas, animação de GLB, VFX, comunicação HTTP local e seleção de instâncias. A adaptação para este repositório em 2026 usa o pacote npm e procura o executável por caminho relativo.
- `bin/blend-bridge.mjs` vem da mesma versão do Forma. O módulo WebAssembly e a biblioteca JavaScript são instalados pelo npm, conforme o arquivo de trava. O projeto de origem agora se chama [Sculta](https://github.com/wrong-nebula/sculta).
- `bin/studio-manager.mjs` e `bin/glb-anim.mjs` integram esta distribuição do servidor. O gerenciador de instâncias foi adaptado em 2026 para instalações portáteis.
- O editor Rust funciona sem o servidor. A comunicação entre os programas usa a interface HTTP local. A execução opcional de Forma no editor depende de um arquivo WASM instalado separadamente.

O nome do projeto identifica a integração. Este repositório é independente do projeto de origem.
