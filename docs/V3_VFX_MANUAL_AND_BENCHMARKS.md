# Sculta Studio V3 — Sistema de VFX em Tempo Real, Manual MCP e Benchmarks (Intel UHD 730)

> Relatório histórico. As medições usaram modelos e arquivos de saída locais. Para instalar a versão atual, consulte o [guia do projeto](../README.md).

## 1. Arquitetura `sculta-vfx` e Referências Estudadas

O crate `crates/sculta-vfx` (`.\crates\sculta-vfx`) integra simulação, renderização e autoria de efeitos visuais em tempo real sobre `wgpu 24.0.5` (DX12/Vulkan) e `egui 0.31.1`, preservando integralmente os fluxos V1/V2 (`Forma`, `.forma`, `.glb`/`.gltf`/`.obj`, animações e `viewer_3d`).

### Módulos principais (`crates/sculta-vfx/src/`)
- `system.rs` (`VfxSystem`, `VfxEffectInstance`): múltiplos efeitos simultâneos, loop, pausa, avanço quadro a quadro, `seek` determinístico por checkpoints (`VfxCache`), escala global e intensidade.
- `emitter.rs` (`VfxEmitter`, `EmissionShape`): 11 formas de emissão (`Point`, `Sphere`, `Hemisphere`, `Cone`, `Box`, `Circle`, `Ring`, `Cylinder`, `MeshSurface`, `Spline`, `BoneAttachment`), spawn rate, bursts, lifetime, velocidade, gravidade, aceleração, drag, turbulência, curl noise, vector fields, attractors, vortex e colisão no chão.
- `particle.rs`: representação compacta em GPU/CPU para instancing e storage buffers.
- `simulation.rs` (`VfxSimulation`): compute shaders WGSL (`shaders/vfx_particles_sim.wgsl`) com indirect drawing e fallback CPU determinístico com pool de partículas.
- `trails.rs` (`VfxTrailConfig`, `VfxRibbonKind`): geração procedural de ribbons dinâmicos para rastros de movimento, trilhas de energia, raios elétricos com ramificações e flicker, ondas circulares, espirais, tentáculos e arcos mágicos.
- `material.rs` (`VfxMaterial`, `VfxBlendMode`, `VfxRenderMode`, `VfxTextureKind`): billboards, stretch billboards, mesh particles, soft particles (`depth fade`), flipbooks/sprite sheets, emissive HDR, rim/Fresnel, dissolve, UV scroll e heat distortion.
- `curves.rs`: curvas Bézier (`FloatCurve`) e gradientes RGBA (`ColorGradient`) editáveis para tamanho, opacidade, cor e velocidade ao longo da vida.
- `graph.rs` (`VfxGraph`, `VfxNode`, `VfxNodeKind`, `VfxStage`, `VfxPortType`): grafo visual organizado em `Spawn → Initialize → Update → Render` com **30 tipos de nós**, detecção de ciclos e compilação direta para o simulador/renderizador:
  - Utilidade/Contexto/Matemática: `Time`, `Random`, `Noise`, `CurlNoise`, `Gradient`, `FloatCurve`, `Vector`, `Add`, `Multiply`, `Lerp`, `Normalize`, `TextureSample`
  - Spawn: `SpawnRate`, `Burst`
  - Initialize: `SetPosition`, `SetVelocity`, `SetColor`, `SetLifetime`, `SetSize`
  - Update: `Gravity`, `Drag`, `Vortex`, `Attractor`, `Collision`
  - Render/Material: `Fresnel`, `Dissolve`, `Distortion`, `ParticleOutput`, `TrailOutput`, `MeshOutput`
- `timeline.rs` (`VfxTimeline`, `VfxAttachTarget`, `VfxEvent`, `VfxEventKind`): vinculação a cena (`Global`, `Node`, `Bone`, `HandLeft`, `HandRight`, `Head`, `Feet`, `Vertex`, `Surface`) e eventos sincronizados (`FootstepDust`, `MotionTrail`, `TransformBurst`, `ShockwaveTrigger`, `CustomBurst`).
- `presets.rs` (`VfxPreset`, `VfxCategory`): **25 presets anime** estilizados em camadas (`BlueEnergyAura`, `ShadowAura`, `GoldenAscendingAura`, `ProceduralElectricity`, `DimensionalPortal`, `MagicCircle`, `Shockwave`, `EnergySphere`, `HandChargeEnergy`, `StylizedFlames`, `AnimatedSmoke`, `ShadowParticles`, `IceCrystals`, `CharacterDissolve`, `Teleport`, `AfterimageClones`, `SpeedLines`, `ImpactFrames`, `WindWhirlwind`, `FloatingFragments`, `HealingEffect`, `CosmicEnergy`, `RainParticles`, `WindLeaves`, `PowerTransformation`).
- `renderer.rs`: passes transparentes ordenados com leitura segura de depth (`depth_ops: None` para `soft particles` em DX12) + `shaders/vfx_particles_draw.wgsl` e `shaders/vfx_ribbon.wgsl`.
- `cache.rs`: atlas procedural de texturas lineares RGBA8 e cache de checkpoints determinísticos.
- `format.rs`: persistência `.scultafx` versionado + exportadores (`export_vfx_json`, `export_vfx_baked_glb`, sequência PNG transparente, sprite sheet, flipbook + `.flipbook.json`, MP4 via `ffmpeg`).

### Pipeline HDR & Pós-Processamento (`crates/sculta-render`)
- Render target HDR intermediário (`Rgba16Float`), downsample/upsample de Bloom configurável (`bloom_enabled`, `bloom_intensity`, `bloom_threshold`, `bloom_soft_knee`, `bloom_half_res`), Tone Mapping ACES, exposição, contraste, saturação, temperatura de cor, vinheta, aberração cromática e pass de pós (`shaders/post_hdr.wgsl`).
- Isolamento de render targets de captura (`capture_targets: RenderTargetBundle` em `crates/sculta-render/src/renderer.rs`): capturas via MCP em qualquer resolução (`640x480`, `1440x900`, etc.) não corrompem nem duplicam regiões da viewport principal.

### Referências e Licenças
Padrões arquiteturais adaptados respeitando as respectivas licenças open source (sem cópia incompatível):
- **bevy_hanabi** (`MIT OR Apache-2.0`): pipelines compute + indirect draw, buffers de partículas e blocos init/update/render.
- **Effekseer** (`MIT`): ribbons/trails procedurais, flipbooks e empilhamento multicamada estilo anime.
- **storytold/effectcraft**, **storytold/filmcraft**, **storytold/craft-libs** (`MIT OR Apache-2.0`): organização modular de ferramentas visuais, docking e responsividade em editor nativo Rust/egui.
- Conceitos conceituais de **Unreal Niagara**, **Unity VFX Graph**, **Godot GPUParticles3D**, **Blender Geometry Nodes** e **Houdini** para organização por estágios tipados e timeline sincronizada.

---

## 2. Formato `.scultafx` e Exportação

### `.scultafx` (v1, JSON versionado)
Armazena: `version`, `name`, `source_scene`, configurações de qualidade (`VfxQualityTier`), `post` (`VfxPostSettings`), lista de `effects` (`VfxEffectInstance` com `seed`, `attach_target`, `emitters`, `trails`, `curves`, `gradients`, `graph`, `timeline_events`) e timestamps/metadados de reprodução.

### Formatos de Exportação Suportados e Limitações Honestas
| Formato | Saída gerada | Limitações documentadas |
|---|---|---|
| `.scultafx` | Projeto VFX completo editável v1 | Específico do Sculta Studio V3 |
| `.json` | Estado completo dos sistemas e emissores | Não embute geometria 3D da cena base |
| `.png_sequence` | Quadros PNG RGBA com fundo transparente | Captura fixa na câmera/resolução configurada no export |
| `.sprite_sheet` | Grade única PNG combinada dos quadros | Resolução por célula limitada pelo tamanho total da grade |
| `.flipbook` | Sprite sheet PNG + arquivo auxiliar `.flipbook.json` (UV/colunas/linhas/FPS) | Consumidores externos devem ler os metadados `.flipbook.json` |
| `.mp4` | Vídeo H.264 renderizado via `ffmpeg` externo | Requer `ffmpeg` instalado no sistema (`PATH` ou WinGet Links) e não preserva canal alfa |
| `.glb` (`export_vfx_baked_glb`) | Cena base + **geometria estática assada** (quads de partículas e malhas dos ribbons/trails no instante do bake) | **NÃO preserva compute shaders WGSL personalizados, emissores dinâmicos em GPU, HDR bloom nem pós-processamento customizado.** Motores externos renderizam a malha PBR/unlit estática resultante |

---

## 3. Manual da Ferramenta MCP `vfx`

Registrada em `mcp/bin/forma-mcp.mjs` comunicando com a ponte HTTP local do Studio (`http://127.0.0.1:8787/vfx/<action>` e `/studio/<action>`). Ações em `vfx` integram-se ao histórico de transações `tx` (`begin` / `commit` / `rollback`) e Undo/Redo do Studio.

### Ações disponíveis (22 ações)
- Ciclo de vida de efeitos: `create`, `list`, `inspect`, `update`, `remove`, `duplicate`
- Vinculação à cena/ossos: `attach`, `detach`
- Emissores e propriedades visuais: `emitter_create`, `emitter_update`, `material`, `gradient`, `curve`, `graph`, `preset`
- Controle temporal: `play`, `pause`, `stop`, `seek`
- Verificação e saída: `capture`, `diagnostics`, `export`

### Exemplo 1 — Criar efeito completo por preset e parâmetros
```json
{
  "tool": "vfx",
  "arguments": {
    "action": "create",
    "name": "DarkAura",
    "preset": "shadow_aura",
    "target": "Character",
    "params": {
      "color": "#8B35FF",
      "secondary_color": "#160021",
      "intensity": 2.5,
      "radius": 1.2,
      "particles": 1500,
      "turbulence": 0.8,
      "lightning": true,
      "bloom": true,
      "loop": true,
      "seed": 42
    }
  }
}
```

### Exemplo 2 — Inspecionar em instante específico e capturar viewport isolada
```json
{
  "tool": "vfx",
  "arguments": { "action": "seek", "time": 1.25 }
}
```
```json
{
  "tool": "vfx",
  "arguments": {
    "action": "capture",
    "width": 640,
    "height": 480,
    "path": "C:/Studio/bench/out/preview.png"
  }
}
```

### Exemplo 3 — Exportar em todos os formatos ou reverter via `tx`
```json
{
  "tool": "vfx",
  "arguments": {
    "action": "export",
    "format": "mp4",
    "path": "C:/Studio/bench/out/dark_aura.mp4",
    "frames": 24,
    "fps": 24,
    "width": 640,
    "height": 360
  }
}
```
- Formatos aceitos em `export`: `scultafx`, `json`, `glb`, `png_sequence`, `sprite_sheet`, `flipbook`, `mp4`.

---

## 4. Demonstrações Reais Criadas (`demos\`)

Os projetos originais (`.glb` e `.forma`) e `<workspace>\viewer_3d` foram mantidos **intactos**:

1. **DEMO 01 — `VacaSaturno`** (`demos\demo01_vacasaturno_cosmic.scultafx` sobre `<workspace>\VacaSaturno\VacaSaturno.glb`, 71 objetos, 168.228 triângulos)
   - Energia cósmica e trilha orbital ao redor dos anéis (`CosmicEnergy`), brilho atmosférico suave, fragmentos orbitais flutuantes (`FloatingFragments`) e portal espacial estilizado ao fundo (`DimensionalPortal`).
2. **DEMO 02 — `BrasaMovimento`** (`demos\demo02_brasa_anime_vfx.scultafx` sobre `<workspace>\Roblox\EstilosAnime\Atelie\GLB\BrasaMovimento.glb`, 62 objetos, 22.066 triângulos, esqueleto animado)
   - Aura dourada ascendente (`GoldenAscendingAura`), eletricidade procedural (`ProceduralElectricity`), onda de choque (`Shockwave`), eventos sincronizados à animação (passos com poeira, motion trail nas mãos e transform burst).
3. **DEMO 03 — `Chalé v2`** (`demos\demo03_chale_atmosphere.scultafx` sobre `<workspace>\lowpoly_cottage_v2\cottage_v2_animated.glb`, 65 objetos, 10.928 triângulos, animado)
   - Fumaça animada na chaminé (`AnimatedSmoke`), folhas ao vento (`WindLeaves`), vaga-lumes/poeira iluminada (`HealingEffect`) e chuva configurável (`RainParticles`).

---

## 5. Benchmarks Reais — Intel(R) UHD Graphics 730 (DirectX 12)

Dados medidos pelo binário release (`target\release\sculta-studio.exe --bench-vfx bench\out\v3_vfx_30s_uhd730.json --profile IntelUhd730`) com janela do editor completa e visível:
- **GPU:** `Intel(R) UHD Graphics 730` | **Backend:** `Dx12` | **GPU Timestamps:** suportado (`true`)
- **Perfil ativo:** `Intel UHD 730 (Auto)` | **Tier VFX padrão dos demos:** `Equilibrado (10k)`
- **Resolução efetiva da viewport:** `757x490` | **Protocolo:** 3s de aquecimento prévio + **30,0 s** por execução (~1.770–1.772 amostras/execução), **2 repetições** por cenário (VFX OFF vs VFX ON).

### Resultados completos por repetição (`bench/out/v3_vfx_30s_uhd730.json`)

| Cenário / Cena | VFX | Rep | FPS Médio | 1% Low | P50 / P95 / P99 (ms) | GPU Total (ms) | GPU VFX (ms) | Bloom / Post (ms) | CPU Submit / egui (ms) | Draws (VFX) | Partículas Vivas | RAM / VRAM / Shared (MB) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **DEMO01 — VacaSaturno** (71 objs, 168.228 tris) | OFF | 1 | 60.9 | 57.8 | 16.92 / 17.39 / 17.62 | 2.74 | 0.00 | 0.00 / 0.25 | 0.65 / 1.16 | 51 (0) | 0 | 599.8 / 44.6 / 68.8 |
| **DEMO01 — VacaSaturno** | OFF | 2 | 61.0 | 57.6 | 16.93 / 17.39 / 17.70 | 2.65 | 0.00 | 0.00 / 0.25 | 0.66 / 1.16 | 51 (0) | 0 | 621.2 / 44.6 / 62.0 |
| **DEMO01 — VacaSaturno** | **ON** | 1 | **60.3** | **55.0** | 16.92 / 17.61 / 17.98 | 2.42 | 0.09 | 0.07 / 0.26 | 1.69 / 2.55 | 66 (8) | 344 | 620.4 / 44.6 / 65.7 |
| **DEMO01 — VacaSaturno** | **ON** | 2 | **59.9** | **54.9** | 16.93 / 17.55 / 17.87 | 2.46 | 0.09 | 0.07 / 0.26 | 1.68 / 2.53 | 66 (8) | 344 | 626.5 / 44.6 / 66.8 |
| **DEMO02 — BrasaMovimento** (62 objs, 22.066 tris) | OFF | 1 | 60.0 | 56.9 | 16.91 / 17.41 / 17.63 | 1.74 | 0.00 | 0.00 / 0.25 | 0.81 / 1.32 | 18 (0) | 0 | 602.9 / 14.7 / 37.2 |
| **DEMO02 — BrasaMovimento** | OFF | 2 | 60.8 | 56.6 | 16.92 / 17.43 / 17.75 | 1.89 | 0.00 | 0.00 / 0.25 | 0.81 / 1.33 | 18 (0) | 0 | 610.7 / 14.7 / 39.0 |
| **DEMO02 — BrasaMovimento** | **ON** | 1 | **60.1** | **56.0** | 16.91 / 17.58 / 17.86 | 1.43 | 0.13 | 0.07 / 0.26 | 1.44 / 2.38 | 37 (12) | 489 | 622.3 / 14.7 / 32.7 |
| **DEMO02 — BrasaMovimento** | **ON** | 2 | **60.0** | **55.4** | 16.93 / 17.59 / 17.94 | 1.42 | 0.12 | 0.07 / 0.26 | 1.44 / 2.35 | 37 (12) | 488 | 609.8 / 14.7 / 27.8 |
| **DEMO03 — Chalé v2** (65 objs, 10.928 tris) | OFF | 1 | 60.2 | 56.8 | 16.95 / 17.47 / 17.72 | 1.23 | 0.00 | 0.00 / 0.24 | 0.67 / 1.21 | 7 (0) | 0 | 606.8 / 21.8 / 35.9 |
| **DEMO03 — Chalé v2** | OFF | 2 | 60.6 | 57.0 | 16.93 / 17.40 / 17.71 | 1.18 | 0.00 | 0.00 / 0.24 | 0.66 / 1.19 | 7 (0) | 0 | 608.3 / 21.8 / 36.0 |
| **DEMO03 — Chalé v2** | **ON** | 1 | **60.0** | **55.4** | 16.92 / 17.65 / 18.03 | 1.56 | 0.10 | 0.09 / 0.27 | 1.28 / 2.25 | 20 (6) | 599 | 618.2 / 21.8 / 35.1 |
| **DEMO03 — Chalé v2** | **ON** | 2 | **60.0** | **56.0** | 16.92 / 17.58 / 17.91 | 1.55 | 0.09 | 0.09 / 0.27 | 1.22 / 2.13 | 20 (6) | 599 | 618.1 / 21.8 / 36.3 |

### Comparativo de Perfis VFX na `VacaSaturno` (`Equilibrado` vs `Econômico` vs `Alto`)
| Perfil VFX | FPS Médio | 1% Low | P50 / P95 / P99 (ms) | GPU Total / VFX / Bloom (ms) | Partículas Vivas |
|---|---|---|---|---|---|
| `Econômico (2k)` | **60.0** | 56.1 | 16.92 / 17.57 / 17.83 | 2.48 / 0.07 / 0.07 | 161 |
| `Equilibrado (10k)` (média Rep1+2) | **60.1** | 55.0 | 16.93 / 17.58 / 17.92 | 2.44 / 0.09 / 0.07 | 344 |
| `Alto (30k)` | **59.8** | 56.1 | 16.93 / 17.58 / 17.88 | 2.52 / 0.10 / 0.08 | 459 |

### Verificações Adicionais (MCP E2E e Workspace)
- `cargo check --workspace` e `cargo test --workspace`: **5/5 testes passando, 0 falhas** (inclui `gpu_particle_draw_sanity` validando renderização real em DX12, `qem_preserves_thin_ring_without_holes`, `graph_cycle_detection_and_compile`, `checkpoint_seek_matches_forward_sim`, `all_25_presets_simulate_deterministically`).
- `cargo build --release`: compilação release concluída com código 0 (`target\release\sculta-studio.exe`).
- `python bench\test_mcp_vfx_v3.py`: E2E completo contra o Studio ao vivo via ponte HTTP/JSON-RPC MCP (`studio ensure_running`, `vfx create DarkAura`, `list/inspect/update/attach/emitter_create/emitter_update/material/gradient/curve/graph/preset`, `play/pause/seek/diagnostics`, `vfx capture` em `640x480` seguido de `studio capture_ui` em `1440x900` concluído em `0.11s` sem duplicação de viewport ou timeout, todos os 7 formatos de exportação incluindo MP4 via `ffmpeg`, e `tx rollback`).

---

## 6. Limitações Honestas Conhecidas

1. **Limiar de ativação do Compute Shader na GPU (`vfx_gpu_compute_active`):** nos 3 demos padrão (`max_particles` entre `60` e `500` por emissor), `vfx_gpu_compute_active` permaneceu `false` porque o simulador aciona o caminho de compute GPU + indirect draw automaticamente quando o orçamento de um emissor ultrapassa `>= 2.000` partículas; abaixo desse limite utiliza a simulação CPU em pool para preservar checkpoints exatos no `seek` determinístico da timeline.
2. **Exportação `.glb`:** `export_vfx_baked_glb` grava a geometria estática dos ribbons/quads no instante do bake — shaders WGSL customizados, emissores contínuos, distorção e HDR bloom não são portáveis para `.glb` padrão.
3. **Captura de interface (`capture_ui`):** no Windows, utiliza captura da janela visível pelo `HWND` próprio da instância (`PrintWindow` / fallback `GetDIBits`); retorna erro `409 Conflict` se a janela estiver minimizada ou oculta.

> **Atualização V4 (Multi-Instância e Autenticação MCP):** Veja [`V4_MCP_MULTI_INSTANCE_ARCHITECTURE.md`](../docs/V4_MCP_MULTI_INSTANCE_ARCHITECTURE.md) para descoberta automática de portas (`StudioInstanceManager`), tokens `X-Sculta-Token`, controle real por `HWND`, `open_project`, e sincronização Forma ↔ Studio.
4. **Exportação MP4:** depende de binário externo `ffmpeg` acessível no ambiente Windows; sem `ffmpeg`, o usuário deve exportar em `png_sequence`, `sprite_sheet` ou `flipbook`.
5. **Escala máxima em hardware integrado (Intel UHD 730):** os testes validaram ~161 a ~599 partículas simultâneas com folga a ~60 FPS (`gpu_vfx_ms` entre `0.07 ms` e `0.13 ms`); cargas muito próximas ao teto de `30.000` partículas no perfil `Alto` tendem a ser limitadas por fill-rate/overdraw na GPU integrada e exigem ativação de redução por área de tela / `Econômico`.
