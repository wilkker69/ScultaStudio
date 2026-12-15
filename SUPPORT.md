# Support

[Interface tour](docs/TOUR.md) · [Connect an agent](mcp/README.md) · [Português](#suporte)

## Troubleshooting

| Symptom | First check |
| --- | --- |
| The demo launcher cannot find Studio | [Build the release executable](README.md#quick-start). For linker errors, check Visual Studio C++ Build Tools and the Windows SDK. |
| The model is out of view | Open the GLB from **Arquivo** and press Home to reset the camera. |
| Orbiting looks slow or changes the lighting | Try **Econômico** and check the GPU time. Check whether simplified lighting during camera movement is enabled. |
| An object stays selected | Press Esc to cancel an active transform, then press Esc again or click empty space. |
| Effects are missing | Check the loaded `.scultafx` file, visibility, Solo and playback in the VFX workspace. |
| MP4 export fails | Run `ffmpeg -version` in the same environment used to launch Studio. |
| The agent reaches the wrong window | List instances and pass the selected `instance_id` with every call. |
| The agent cannot open Studio | Check `SCULTA_STUDIO_BIN` and the absolute MCP script path. Restart Studio after installing the runtime. |

## Ask the community

[Search issues](https://github.com/wilkker69/ScultaStudio/issues) · [Get help](https://github.com/wilkker69/ScultaStudio/issues/new?template=help.yml) · [Report a bug](https://github.com/wilkker69/ScultaStudio/issues/new?template=bug.yml) · [Suggest a feature](https://github.com/wilkker69/ScultaStudio/issues/new?template=feature.yml)

Include the commit from `git rev-parse --short HEAD`, Windows version, GPU, graphics profile and steps to reproduce. Try the bundled demo if possible. Remove personal information, private paths and credentials. Support is community-based. Follow the [security policy](SECURITY.md) for private reports.

---

# Suporte

[Guia do editor](docs/GUIA.md) · [Configurar MCP](mcp/README.md) · [Abrir uma solicitação](https://github.com/wilkker69/ScultaStudio/issues/new/choose)

## Diagnóstico rápido

| Sintoma | Primeira verificação |
| --- | --- |
| O atalho não encontra o programa | Na raiz, execute `cargo build --release --locked` e confira `target/release/sculta-studio.exe`. |
| Erro de linker no Windows | Confira a instalação das ferramentas C++ do Visual Studio e do Windows SDK. |
| A janela abre sem o modelo | Abra o GLB pelo menu Arquivo. Pressione Home para restaurar a câmera. |
| Câmera lenta ou imagem oscilando | Experimente o perfil Econômico e verifique a resolução e o tempo de GPU. Confira a opção de simplificar a iluminação ao girar. |
| A seleção ficou presa | Pressione Esc para cancelar a operação ativa. Pressione novamente ou clique no fundo vazio para limpar. |
| Os efeitos sumiram | Confira o arquivo `.scultafx`, os controles de olho e Solo e a reprodução da aba VFX. |
| Não consigo exportar MP4 | Verifique `ffmpeg -version` no mesmo ambiente que abriu o Studio. |
| O agente controla outra janela | Liste as instâncias e indique o `instance_id` desejado em cada chamada. |
| O agente não encontra o programa | Confira `SCULTA_STUDIO_BIN` e o caminho absoluto do script MCP. |
| A operação Forma falha | Instale o pacote no diretório mcp e reinicie o aplicativo. Consulte o [guia do servidor](mcp/README.md). |

## Pedir ajuda

Procure primeiro nas [issues existentes](https://github.com/wilkker69/ScultaStudio/issues). Se necessário, use o formulário de bug ou sugestão. Para uma dúvida, abra uma issue com o que tentou fazer e o ponto em que parou. O suporte é comunitário, sem prazo garantido.

Informe o commit com `git rev-parse --short HEAD`, Windows, GPU, modo de visualização e os passos para reproduzir. Se possível, reproduza com Lua de Íris. Remova dados pessoais, caminhos privados e segredos. Para vulnerabilidades, siga a [política de segurança](SECURITY.md).
