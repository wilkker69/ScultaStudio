# Arquitetura e testes

[Início](../README.md) · [Guia do editor](GUIA.md) · [Contribuir](../CONTRIBUTING.md)

## Caminho de uma cena

1. [sculta-app](../crates/sculta-app/src/app.rs) recebe a ação do usuário ou uma solicitação da ponte. A interface usa eframe, egui e egui_dock.
2. [sculta-core](../crates/sculta-core/src/lib.rs) importa a cena, organiza malhas e materiais e calcula dados de geometria, LOD, UV e animação. O runtime opcional usa wasmi.
3. [sculta-vfx](../crates/sculta-vfx/src/system.rs) atualiza emissores, trilhas e temporização. Confira a [serialização de efeitos](../crates/sculta-vfx/src/format.rs) para entender a reconstrução do estado da simulação.
4. [sculta-render](../crates/sculta-render/src/renderer.rs) organiza buffers e chamadas de desenho, aplica iluminação e pós-processamento e entrega o resultado para a viewport ou exportação.
5. [sculta-bridge](../crates/sculta-bridge/src/lib.rs) entrega as respostas ao cliente local. O [servidor MCP separado](../mcp/README.md) gerencia sessões e instâncias para o agente.

## Testes locais

Na raiz do repositório, execute

```powershell
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
npm --prefix mcp ci --ignore-scripts
npm --prefix mcp test
```

O teste de integração [gpu_draw_check](../crates/sculta-vfx/tests/gpu_draw_check.rs) abre um adaptador gráfico. Em um ambiente sem adaptador, use `cargo test --workspace --locked --lib --bins` e `cargo test --workspace --locked --doc`. A [automação no GitHub](../.github/workflows/checks.yml) usa esse conjunto sem GPU, além de compilar os alvos de teste e verificar o servidor MCP.

## Desempenho

Depois da compilação em release, execute

```powershell
.\target\release\sculta-studio.exe --bench .\bench\out\resultado.json --profile Equilibrado
```

A demo Lua de Íris está incluída. Para adicionar as cenas dos relatórios históricos, configure `SCULTA_WORKSPACE` com uma pasta que tenha as subpastas esperadas em [bench.rs](../crates/sculta-app/src/bench.rs). Os modelos privados não são distribuídos. Os modos `--bench-interactive` e `--bench-vfx` também recebem um caminho JSON e abrem a interface.

Compare execuções com a mesma cena, resolução, GPU e perfil. Verifique os tempos P50, P95 e P99, além do FPS médio. A cadência da janela visível pode acompanhar o monitor. O modo sem interface mede outro cenário.

## Relatórios históricos

| Documento | O que consultar |
| --- | --- |
| [Auditoria inicial](AUDIT_AND_BENCHMARKS.md) | Comparação com o visualizador web e decisões iniciais |
| [Revisão 2](REVISION_2_BENCHMARKS.md) | Desempenho interativo, materiais e seleção |
| [VFX e medições](V3_VFX_MANUAL_AND_BENCHMARKS.md) | Presets, simulação, exportação e custos de GPU |
| [Múltiplas janelas](V4_MCP_MULTI_INSTANCE_ARCHITECTURE.md) | Descoberta, autenticação e roteamento de ações |

Os documentos refletem versões anteriores. Os scripts Python em `bench/` reproduzem experimentos específicos dessas versões e dependem de modelos externos. Os testes antigos que usam a porta fixa sem autenticação são apenas referências históricas. Rode testes de janelas em uma sessão sem trabalho pendente.
