# Usar o Studio com um agente

[Início](../README.md) · [Licença do servidor](LICENSE) · [Origem do código](NOTICE.md)

O servidor é um processo Node.js separado. Ele troca mensagens JSON-RPC com o cliente por stdio e se comunica com a janela do Studio pela interface HTTP local. O aplicativo desktop pode ser usado sozinho.

## Instalação

Use Node.js 20 ou superior. Os testes locais foram feitos com Node 24. A partir da raiz do repositório, execute

```powershell
npm --prefix mcp ci --ignore-scripts
npm --prefix mcp test
(Resolve-Path .\mcp\bin\forma-mcp.mjs).Path
```

A instalação fixa `forma-3d@0.4.6` para reproduzir o runtime usado nos testes. O npm avisa que o pacote foi renomeado para `sculta-3d`. O arquivo WASM é instalado como dependência do servidor e pode ser carregado pelo editor. Reinicie o Studio após a instalação.

## Configurar um cliente

Use o caminho absoluto impresso acima no campo `args`. Este exemplo é para clientes que usam um objeto JSON `mcpServers`.

```json
{
  "mcpServers": {
    "sculta": {
      "command": "node",
      "args": ["C:/Projetos/ScultaStudio/mcp/bin/forma-mcp.mjs"]
    }
  }
}
```

Em clientes que usam TOML, a configuração equivalente é

```toml
[mcp_servers.sculta]
command = "node"
args = ["C:/Projetos/ScultaStudio/mcp/bin/forma-mcp.mjs"]
```

| Variável opcional | Finalidade |
| --- | --- |
| `SCULTA_STUDIO_BIN` | Caminho do executável. O padrão é `target/release/sculta-studio.exe` a partir da raiz do repositório. |
| `FORMA_WASM_PATH` | Local do runtime WebAssembly para o aplicativo Rust. Configure antes de iniciar o editor. |
| `SCULTA_WORKSPACE` | Diretório da biblioteca de modelos do editor. |

## Primeiro teste

Abra a [demo](../demos/LuaDeIris/README.md) e peça ao agente para listar instâncias, selecionar a janela LuaDeIris e mostrar uma captura. Em clientes que permitem chamadas diretas, use a ferramenta `studio` com os argumentos abaixo.

```json
{"action":"instances"}
```

Substitua o identificador pelos dados retornados.

```json
{"action":"capture","instance_id":"ID_DA_JANELA","params":{"width":960,"height":540}}
```

| Ferramenta | Aplicação |
| --- | --- |
| `studio` | Abrir uma janela, definir câmera, gerenciar referências, editar a cena e capturar a interface |
| `vfx` | Listar efeitos, criar emissores, ajustar propriedades e controlar o tempo |
| `eval` e `inspect` | Executar comandos Forma e consultar o estado do motor |
| `tx` | Controlar transações da sessão Forma |
| `animate` | Gravar clipes em um GLB a partir de trilhas e chaves |
| `export` | Exportar recursos da sessão Forma |

Consulte `tools/list` para ver os parâmetros atuais. Para uma transação da cena desktop, use a ação `tx` de `studio`. Em várias janelas, envie `instance_id` explicitamente para evitar alterar outra cena.

## Dados locais

O Studio procura uma porta disponível no endereço de loopback, começando por 8787. Os registros em `%LOCALAPPDATA%\ScultaStudio\instances` incluem informações de sessão. Não publique esses arquivos. Conecte apenas clientes confiáveis, pois as ferramentas podem ler e gravar arquivos na conta do usuário. [Orientações de segurança](../SECURITY.md).
