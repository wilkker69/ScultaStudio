# Segurança

O Studio é uma ferramenta desktop local. A ponte escuta em `127.0.0.1` e usa um token por instância para ações de controle. Os arquivos de registro podem conter caminhos, dados da janela e o token da sessão. Mantenha o diretório de instâncias privado. Evite expor a ponte pela rede.

Use modelos e scripts de procedência conhecida. Revise comandos de agentes que possam gravar arquivos, trocar projetos ou executar exportadores externos. Faça cópias do trabalho importante.

## Comunicação privada

Use [Report a vulnerability](https://github.com/wilkker69/ScultaStudio/security/advisories/new) na aba Security. Descreva a versão, o impacto e os passos mínimos para reprodução em uma instalação de teste. Não envie tokens reais, arquivos privados ou dados pessoais.

Se o formulário privado estiver indisponível, abra uma issue solicitando um canal privado, sem incluir detalhes da falha.
