# Guia do editor

[Início](../README.pt-BR.md) · [Suporte](../SUPPORT.md#suporte) · [Servidor MCP](../mcp/README.md#usar-o-studio-com-um-agente)

## Abrir uma cena

Depois de [compilar o editor](../README.pt-BR.md#primeiros-passos), abra a demo com o atalho ou use o comando abaixo, na raiz do repositório.

```powershell
.\target\release\sculta-studio.exe --open "$PWD\demos\LuaDeIris\LuaDeIris.glb" --vfx "$PWD\demos\LuaDeIris\LuaDeIris.scultafx" --workspace VFX --play --no-grid
```

1. Na biblioteca à esquerda, procure **Na cena**. Alterne o olho de um efeito para comparar o resultado. Em **… → Remover**, você exclui essa camada da cena atual.
2. Clique no nome do efeito. Ajuste a intensidade no painel de propriedades à direita. Use o botão **+** na biblioteca para experimentar outro preset.
3. Arraste a régua de tempo para conferir um instante. Na aba **Animação**, use o seletor de clipes do modelo. Na aba **VFX**, o controle de reprodução se refere à simulação.
4. Salve o efeito com outro nome para manter a demo. Ao reabrir, carregue o modelo e o arquivo de efeitos juntos.

A demo usa animação de vértices no GLB. As chamas e as pétalas que fazem parte desse clipe continuam aparecendo mesmo com os emissores desligados.

## Seus arquivos

Use **Arquivo** para abrir um modelo ou passe o caminho pelo argumento `--open`. Se usar glTF com recursos externos ou OBJ com MTL, mantenha os arquivos de material e texturas nos caminhos relativos originais.

Para personalizar a biblioteca, defina a pasta de projetos na sessão do PowerShell. Use uma subpasta por modelo. A descoberta automática procura um GLB representativo em cada uma.

```powershell
$env:SCULTA_WORKSPACE = "$HOME\Documents\MeusModelos"
.\target\release\sculta-studio.exe --no-auto-load
```

A pasta da demo acompanha a instalação. Recentes e configurações ficam em `%APPDATA%\ScultaStudio`. Para mover um projeto, leve os modelos e as referências associados. O arquivo de projeto registra caminhos para recursos externos.

## Controles

| Comando | Resultado |
| --- | --- |
| Ctrl+K, setas e Enter | Encontrar e executar um comando |
| Esc | Cancelar a transformação ou limpar a seleção |
| Ctrl ou Shift + clique | Alternar um objeto na seleção |
| G / R / S | Mover, girar ou redimensionar |
| X / Y / Z durante a transformação | Restringir o movimento a um eixo |
| F / Home | Enquadrar a seleção ou restaurar a câmera |
| Z / V | Alternar wireframe ou grade |
| Ctrl+Z / Ctrl+Y | Desfazer ou refazer conforme o histórico da área ativa |
| Espaço | Reproduzir ou pausar o clipe |

Atalhos podem ser personalizados. Ao editar texto, o campo ativo recebe as teclas. Em VFX, o histórico da biblioteca é separado do histórico de geometria.

## Texturas e UV

Confira a esfera de prévia de materiais e, em seguida, verifique o resultado na superfície do modelo. Na área de UV, a grade ajuda a enxergar estiramento e o vermelho sinaliza possíveis sobreposições. Para malhas grandes, a prévia usa uma textura reduzida. Confira os guias na resolução de exportação.

## Renderização e formatos

- **GLB** transporta geometria e dados compatíveis com glTF. A exportação VFX para GLB congela as formas em um instante. Para manter os emissores editáveis, guarde o arquivo `.scultafx`.
- **PNG e sequências** permitem composição externa. O fundo de estúdio e a sombra de apoio da interface podem diferir da captura de cena.
- **MP4** requer `ffmpeg` no PATH. Teste com `ffmpeg -version` antes de exportar.
- **Perfis** controlam resolução, sombras e texturas. Em GPU integrada, comece pelo perfil automático e reduza para Econômico se necessário.

Confira as [limitações e medições por versão](ARQUITETURA.md#relatórios-históricos).
