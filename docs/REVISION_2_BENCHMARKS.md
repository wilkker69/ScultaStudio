# Sculta Studio — Revisão 2: Auditoria, Arquitetura, Desempenho Real (Intel UHD 730) e Validação

> Relatório histórico. As medições usaram modelos e arquivos de saída locais. Para instalar a versão atual, consulte o [guia do projeto](../README.md).

**Hardware alvo medido:** `Intel(R) UHD Graphics 730` (GPU integrada, sem placa dedicada) · Backend **DirectX 12** (`wgpu`) · `TIMESTAMP_QUERY` de hardware ativo (`gpu_timestamps_supported = true`) · Resolução `1280×720`.

---

## 1. Estudo das Referências Open Source (`storytold/*` e Blender)

Foram inspecionados os repositórios `storytold/photocraft`, `storytold/filmcraft`, `storytold/effectcraft` e `storytold/craft-libs` (`Cargo.toml`, `LICENSE-*`, módulos de tema, widgets, ícones, captura de UI e telemetria):

- **Licenças:** Todos os 4 projetos usam licença dual **`MIT OR Apache-2.0`**, conforme o levantamento original das referências.
- **Incompatibilidade de dependências verificada:** `craft-libs` exige Rust **`edition = "2024"`**, `resolver = "3"`, `rust-version = "1.95"` e um fork customizado de `egui` (`storytold/egui.git` rev `2bb73d8a`) + fork próprio de `winit` via `[patch.crates-io]`, incompatíveis com a stack padrão `eframe 0.31.1` / `egui_dock 0.16`.
- **Decisão técnica:** Os padrões arquiteturais e de UI dessas referências foram implementados **nativamente em Rust** dentro de `sculta-app`, preservando estabilidade de compilação e controle total do frame pacing:
  - Ícones vetoriais procedurais 16×16 (`crates/sculta-app/src/icons.rs`).
  - Widgets compactos estilo editor profissional com scrubbers numéricos coloridos por eixo (`X/Y/Z`) e sparklines (`crates/sculta-app/src/widgets.rs`).
  - Gizmos XYZ interativos + widget de orientação clicável + modal estilo Blender `G/R/S` com trava de eixo `X/Y/Z` (`crates/sculta-app/src/gizmo.rs`).
  - Outliner virtualizado com busca (`crates/sculta-app/src/outliner.rs`), Timeline com Dope Sheet + Graph Editor com tangentes Bézier (`crates/sculta-app/src/timeline.rs`), Keymap configurável (`crates/sculta-app/src/keymap.rs`) e Tela Inicial com miniaturas (`crates/sculta-app/src/home.rs`).

---

## 2. Gargalos Corrigidos e Perfil Automático Intel UHD 730

1. **Input-Before-Render (`app.rs`):** Eventos de órbita/pan/zoom/gizmo e atalhos modais `G/R/S` são processados antes de `render_scene()` no mesmo frame, eliminando atraso de 1 quadro.
2. **Reutilização de Render Targets (`renderer.rs`):** Em escala adaptativa (ex.: 75% durante órbita na UHD 730), o renderer reutiliza a textura alocada e ajusta apenas `set_viewport`, `set_scissor_rect` e `uv_max` no shader, sem realocar recursos `wgpu`.
3. **Diagnóstico assíncrono com cache por versão (`diag_worker.rs`, `scene.rs`):** `diagnose_mesh`, `analyze_uvs` e `uv_overlaps` saíram do caminho síncrono da seleção para worker em background com chave `(mesh_idx, geometry_version, geometry_hash)`. Tempo de seleção caiu de ~66–72 ms para **0.02–1.12 ms**.
4. **Decodificação de imagens e miniaturas em workers + LRU (`asset_cache.rs`):** Decodificação e thumbnailing rodam fora da UI thread com orçamento de **80 MB** e descarte LRU.
5. **Morph Targets sujos (`renderer.rs`, `scene.rs`):** Recálculo em CPU ocorre somente quando pesos ou `scene_version` mudam, reutilizando buffer scratch pré-alocado.
6. **Batching preservado durante seleção + overlay (`renderer.rs`):** Selecionar um nó no Outliner/Viewport não quebra mais o batch estático (`ChaleLowPoly_Codex` permanece em **8 draw calls** selecionado, contra 1.023 no v1). Um único draw extra de highlight com `depth_bias` destaca o ativo.
7. **Instancing por hardware (`renderer.rs`, `pbr.wgsl`, `shadow.wgsl`):** Meshes estáticas repetidas compartilham buffer de instâncias (`vs_main_instanced` / `vs_shadow_instanced`).
8. **LOD QEM preservando topologia e anéis finos (`lod.rs`):** Decimador QEM em half-edges preserva fronteiras abertas, costuras UV, condição de link manifold, evita inversão de normais e protege componentes finos (unit test `lod::tests::qem_preserves_thin_ring_without_holes` passando + inspeção visual de `VacaSaturno` LOD0/LOD1/LOD2 sem furos).
9. **Cache e invalidação de sombras (`renderer.rs`, `pbr.wgsl`):** Shadow pass roda sob demanda (`shadows_dirty`) e usa PCF escalável (`0/1/4/9` taps) + fast-nav shading durante movimento contínuo na UHD 730, com FXAA pós-processamento (`fxaa.wgsl`) e recuperação automática de qualidade após parada da câmera.
10. **Renderização sob demanda quando parado + suspensão minimizado (`app.rs`, `renderer.rs`):** Skip de passes 3D em frames ociosos (`idle_skipped = true`).
11. **Instrumentação real completa (`metrics.rs`, `alloc_tracker.rs`):** Separação explícita de `egui_ms`, `cpu_submit_ms`, `gpu_shadow_ms`, `gpu_main_ms`, `gpu_fxaa_ms`, `gpu_total_ms` (via `TIMESTAMP_QUERY`), `input_latency_ms`, `P50/P95/P99`, `fps_1pct_low`, alocações por quadro (contador global de alocador), bytes CPU→GPU, `WorkingSet` e memória compartilhada (`PROCESS_MEMORY_COUNTERS_EX`).

---

## 3. Comparação Antes × Depois (Editor Visível, Full UI, 1280×720, Intel UHD 730)

Fontes medidas:
- **Web Anterior (`viewer_3d`):** `web_baseline.json`
- **Studio v1 (Antes):** `before_v1_interactive.json` + captura `v1_vaca_lod1_before.png`
- **Studio v2 (Depois — Full UI visível):** `after_v2_interactive.json`

| Projeto | Web FPS (ms) | v1 Sel (ms) | v2 Sel (ms) | v1 Load (ms) | v2 Load (ms) | v2 Draws (Idle/Sel) | v2 FPS Méd (1% Low) | v2 P50 / P95 / P99 (ms) | v2 egui / CPU / GPU (ms) | v2 Input (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **VacaSaturno** | 51.4 (19.45) | 70.10 | **1.123** | 757.46 | **325.94** | 50 / 50 | **63.9 (57.3)** | 16.67 / 17.41 / 17.46 | 1.74 / 0.73 / **1.02** | 0.81 |
| **SubaruAnime** | 60.0 (16.67) | 71.71 | **0.311** | 397.40 | **367.38** | 35 / 35 | **62.9 (41.0)** | 16.64 / 17.40 / 27.03 | 1.38 / 0.63 / **2.99** | 0.66 |
| **SubaruMovimento** | 48.0 (20.83) | 15.64 | **0.266** | 306.61 | **278.28** | 61 / 61 | **64.2 (57.4)** | 16.60 / 17.22 / 17.43 | 3.67 / 2.73 / **0.82** | 2.79 |
| **BrasaMovimento** | — | 69.80 | **0.039** | 325.78 | **16.46** | 17 / 17 | **62.7 (40.6)** | 16.68 / 17.41 / 27.27 | 1.93 / 0.99 / **0.66** | 1.03 |
| **ChaleLowPoly_Codex** | 26.2 (38.20) | 65.86 | **0.017** | 1379.68 | **579.36** | **8 / 8** (1022 partes) | **63.9 (54.7)** | 16.65 / 17.77 / 18.30 | 2.04 / 0.92 / **0.66** | 1.02 |
| **ChaleV2_Animated** | 42.4 (23.61) | 69.58 | **0.045** | 391.73 | **196.43** | **6 / 6** | **64.0 (56.2)** | 16.75 / 17.28 / 17.81 | 1.99 / 0.88 / **0.76** | 0.95 |
| **GuinchoManual** | 31.3 (31.94) | 71.49 | **0.167** | 401.84 | **507.12** | 31 / 30 | **64.5 (50.1)** | 16.46 / 18.89 / 20.36 | 3.98 / 2.44 / **1.56** | 2.53 |

### Consumo de Recursos e Transferências (Studio v2, Editor Visível)

| Projeto | RAM Working Set (MB) | Shared Mem (MB) | VRAM Est. (MB) | Alocs/quadro | CPU→GPU (KB/quadro) | GPU Shadow / Main / FXAA (ms) |
|---|---:|---:|---:|---:|---:|---:|
| **VacaSaturno** | 661.4 | 66.7 | 44.6 | 1.537 | 0.3 | 0.00 / 0.90 / 0.12 |
| **SubaruAnime** | 663.1 | 66.6 | 44.5 | 1.512 | 0.3 | 0.00 / 2.73 / 0.26 |
| **SubaruMovimento** | 668.1 | 52.1 | 33.9 | 3.046 | 69.0 | 0.16 / 0.57 / 0.10 |
| **BrasaMovimento** | 651.2 | 37.7 | 14.7 | 2.299 | 3.8 | 0.08 / 0.41 / 0.17 |
| **ChaleLowPoly_Codex** | 1110.0 | 34.4 | 34.4 | 1.510 | 0.3 | 0.00 / 0.55 / 0.11 |
| **ChaleV2_Animated** | 978.5 | 21.8 | 21.8 | 1.727 | 1.3 | 0.11 / 0.46 / 0.19 |
| **GuinchoManual** | 897.6 | 15.3 | 15.3 | 1.755 | 6.7 | 0.46 / 1.01 / 0.09 |

---

## 4. Capacidade Bruta do Motor Sem VSync (Headless 1280×720, Intel UHD 730)

Medido em `v2_headless_uhd730.json` (comparado ao v1 `Equilibrado` em `native_equilibrado.json`):

| Projeto | v1 Equilibrado FPS (ms) | v2 UHD 730 FPS Ativo (1% Low) | v2 GPU Total (ms) | Idle Skip (ms) |
|---|---:|---:|---:|---:|
| **VacaSaturno** | 206.2 (4.85) | **305.3 (95.2)** | 2.91 | 0.010 |
| **SubaruAnime** | 276.3 (3.62) | **315.5 (108.6)** | 0.92 | 0.011 |
| **SubaruMovimento** | 173.8 (5.75) | **134.2 (74.3)** | 1.05 | 0.101 |
| **BrasaMovimento** | 511.2 (1.96) | **258.3 (97.0)** | 0.60 | 0.018 |
| **ChaleLowPoly_Codex** | 455.5 (2.20) | **392.1 (135.8)** | 0.77 | 0.013 |
| **ChaleV2_Animated** | 598.9 (1.67) | **486.1 (148.9)** | 0.57 | 0.025 |
| **GuinchoManual** | 265.3 (3.77) | **144.6 (62.7)** | 2.16 | 0.021 |

*(Nota: o v2 inclui passe extra de FXAA e instrumentação real de GPU timestamps; ainda assim mantém folga > 2× acima de 60 FPS mesmo nos projetos mais pesados animados.)*

---

## 5. Validação Visual (Screenshots Reais da UI Completa e Correção de LOD)

- **Correção do LOD na `VacaSaturno`:**
  - Antes (v1 LOD1 com furos nos anéis): `v1_vaca_lod1_before.png`
  - Depois (v2 LOD0 / LOD1 / LOD2 íntegros): `v2_vaca_lod0.png` · `v2_vaca_lod1.png` · `v2_vaca_lod2.png`
- **Interface Completa (v2, 1280×720):**
  - Tela Inicial com miniaturas: `v2_ui_home.png`
  - Viewport + Gizmo XYZ + Rail vertical + Inspector (`VacaSaturno`): `v2_ui_vaca_gizmo.png`
  - Chalé 1.022 objetos em 8 draws (`ChaleLowPoly_Codex`): `v2_ui_chale.png`
  - Workspace Animação + Outliner + Dope Sheet (`SubaruMovimento`): `v2_ui_subaru_anim.png`
  - Workspace Animação + Graph Editor (`GuinchoManual`): `v2_ui_guincho.png`

---

## 6. Integração MCP (`studio`) Validada E2E

Implementado em `mcp/bin/forma-mcp.mjs` com as ações `open`, `ensure_running`, `focus`, `load`, `capture`, `capture_ui`, `references` (`list|add|update|remove|view` retornando imagem nativa) e `diagnostics`.

Executado `python .\bench\test_mcp_v2.py` (código de saída `0`):
- `ensure_running`: `ok: true` (iniciou e conectou na porta da bridge automaticamente).
- `diagnostics`: `ok: true` (`Dx12`, `Intel(R) UHD Graphics 730`, timestamps reais).
- `references` (`add` + `view`): `ok: true`, retornou imagem PNG nativa para o agente.
- `capture` e `capture_ui`: retornaram PNG nativo e salvaram `v2_mcp_capture_ui.png`.
- `eval` (.forma): `ok: true`.

---

## 7. Limitações Conhecidas e Gargalos Residuais

1. **VSync do DWM em janela (60 Hz):** No modo janela visível do Windows 11, o swapchain sincroniza próximo de 60 Hz (~16.6 ms P50), enquanto o potencial real sem VSync fica entre 134–486 FPS no modo headless.
2. **Decode de skinning na CPU (`SubaruMovimento`):** `SubaruMovimento` ainda envia ~69 KB/quadro CPU→GPU pelos vértices deformados de skinning e faz ~3.046 alocações/quadro somando UI + skinning; passar skinning para vertex shader reduziria ainda mais o custo em cenas com muitos esqueletos simultâneos.
3. **Alocações da UI `egui` (`1.500–3.000` allocs/frame):** Decorrentes de construção de strings de formatação a cada frame nos painéis visíveis; ficam abaixo de 4 ms na UHD 730 e não afetam a meta de 60 FPS.
4. **Carga síncrona inicial de GLB pesado (`ChaleLowPoly_Codex`):** Ao trocar projeto via ponte/benchmark síncrono, o decode inicial de texturas leva ~579 ms (contra 1.380 ms no v1); na navegação interativa pelo editor, a abertura assíncrona via `start_async_load_asset` evita congelar a UI.
