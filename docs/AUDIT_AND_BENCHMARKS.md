# Auditoria Técnica, Arquitetura e Benchmarks — Sculta Studio

> Relatório histórico. As medições usaram modelos e arquivos de saída locais. Para instalar a versão atual, consulte o [guia do projeto](../README.md).

**Hardware testado:**
- **CPU:** 11th Gen Intel(R) Core(TM) i5-11400 @ 2.60GHz (6 núcleos / 12 threads)
- **RAM:** 15.8 GB
- **GPU:** Intel(R) UHD Graphics 730 (driver `32.0.101.7085`) — API nativa **DirectX 12** (e suporte Vulkan)
- **SO / Toolchain:** Windows 11 · `rustc 1.99.1` (`stable-x86_64-pc-windows-msvc`)

---

## 1. Auditoria da Versão Anterior (`<workspace>\viewer_3d`)

A implementação anterior (`viewer_3d` em HTML/Three.js 0.170.0 + `serve.py` + `Node.js` via `npx`/MCP) apresentava gargalos estruturais claros ao abrir cenas complexas em GPU integrada:

1. **Loop contínuo sem demanda (`requestAnimationFrame`):** renderizava 60×/s mesmo com a cena e câmera completamente paradas.
2. **Sem batching por material:** `codex_cottage_skill/cottage_textured.glb` gerava **1.022 draw calls** individuais compartilhando apenas **5 materiais**, derrubando o navegador para **26.2 FPS (38.20 ms/quadro)**.
3. **Sem redução de textura / mipmaps controlados por perfil:** as 3 texturas `4096×4096` do `codex_cottage_skill` consumiam **192.0 MB** em RGBA8 bruto (mais **64.0–65.3 MB** em `VacaSaturno` e `SubaruAnime`).
4. **Dependências externas no fluxo local:** exigia servidor Python + browser + Node.js para rodar `forma-3d` e `glb-anim.mjs`.

---

## 2. Decisões Arquiteturais do Novo Sculta Studio (Rust Nativo)

| Camada | Escolha Técnica | Benefício Direto |
|---|---|---|
| Núcleo & Geometria | `sculta-core` (`glam`, `gltf`, `rayon`, `image`) | Decodificação paralela de texturas e cálculo de normais/tangentes/LOD1/LOD2 multi-thread; zero GC. |
| Motor Forma Nativo | `wasmi 0.44` hospedando `forma.wasm` (zero imports) | Compila `.forma` (`Forma-Pipe`) **em processo dentro do executável**, sem Node.js, Python ou browser. |
| Renderização GPU | `wgpu 24` (DirectX 12 / Vulkan) + WGSL PBR | Pipeline nativo sem WebGL overhead; skinning na GPU, sombras PCF cacheadas, frustum culling, batching estático por material e mipmapping automático. |
| Interface Desktop | `eframe 0.31` + `egui_dock 0.16` | Interface imediata nativa em grafite/laranja, painéis destacáveis/redimensionáveis com layout persistente e 6 workspaces dedicados. |
| Integração com IA | `sculta-bridge` (`127.0.0.1:8787`) + tool `studio` no MCP | Agentes (Codex, Antigravity, Gemini, Claude) consultam estado, capturam PNG real da viewport, editam materiais/malhas/transforms/timeline incrementalmente e aplicam rollback transacional. |

---

## 3. Benchmarks Reais Medidos (`1280×720`, Modelos Reais)

Todos os tempos nativos abaixo foram medidos com **sincronização explícita de GPU (`device.poll(Wait)`) por quadro** no modo `--bench` (não apenas submissão de comandos da CPU), rodando na **Intel UHD Graphics 730 (DX12)**. Os tempos web foram medidos no Chromium (`1280×720`) na mesma máquina.

### Comparativo Web Studio (Three.js) vs Sculta Studio Nativo (DX12 — Perfil `Equilibrado`)

| Modelo Real | Tris / Objetos | Web Load | Web FPS (Idle Loop) | Nativo Load | Nativo Draws (Raw → Batched) | Nativo FPS (`Equilibrado`) | Nativo Idle GPU | Nativo VRAM / RAM |
|---|---|---|---|---|---|---|---|---|
| `VacaSaturno` | 168.228 / 71 | 746.0 ms | 51.4 FPS (19.45 ms) | **181.6 ms** | 71 → **48** | **206.2 FPS** (4.85 ms) | **0.00 ms** | 43.6 MB / 551 MB |
| `SubaruAnime` | 148.387 / 59 | 1887.8 ms | 60.0 FPS (16.67 ms) | **175.1 ms** | 59 → **33** | **276.3 FPS** (3.62 ms) | **0.00 ms** | 44.8 MB / 620 MB |
| `SubaruMovimento` (Skin + 5 clips) | 148.387 / 59 | 2500.9 ms | 48.0 FPS (20.83 ms) | **185.8 ms** | 59 → **60** *(dinâmico)* | **173.8 FPS** (5.75 ms) | **0.00 ms** | 34.2 MB / 619 MB |
| `BrasaMovimento` (5 clips) | 22.066 / 62 | — | — | **14.1 ms** | 62 → **15** | **511.2 FPS** (1.96 ms) | **0.00 ms** | 14.7 MB / 601 MB |
| `ChaleLowPoly_Codex` (`cottage_textured`) | 33.932 / 1.022 | 3002.2 ms | 26.2 FPS (38.20 ms) | **353.9 ms** | 1.022 → **6** (**170×**) | **455.5 FPS** (2.20 ms) | **0.00 ms** | 34.3 MB / 1130 MB |
| `ChaleV2_Animated` | 10.964 / 65 | 1127.1 ms | 42.4 FPS (23.61 ms) | **132.8 ms** | 62 → **4** | **598.9 FPS** (1.67 ms) | **0.00 ms** | 21.8 MB / 576 MB |
| `GuinchoManual` (183k tris + 8 morphs) | 183.140 / 28 | 844.4 ms | 31.3 FPS (31.94 ms) | **42.1 ms** | 28 → **29** *(morph dinâmico)* | **265.3 FPS** (3.77 ms) | **0.00 ms** | 14.5 MB / 581 MB |

### Perfil `Econômico` (Intel UHD Graphics 730 Max FPS / Baixa VRAM)

- Reduz `max_texture_dim` para `512 px` e `shadow_map_size = 0`, reduzindo a VRAM alocada de `VacaSaturno` para **27.6 MB** (**231.0 FPS**, **475 MB RAM**), `ChaleLowPoly_Codex` para **22.3 MB** (**378.0 FPS**), `ChaleV2_Animated` para **9.8 MB** (**686.8 FPS**) e `GuinchoManual` para **283.4 FPS**.

---

## 4. Escopo Implementado vs Próximos Marcos (Transparência Técnica)

### Implementado, compilado e verificado nesta entrega
- **Executável standalone Windows:** `.\target\release\sculta-studio.exe` (~15 MB).
- **Motor Forma nativo (`wasmi` + `forma.wasm`)** integrado à UI (`Modelagem / Forma`) e à bridge HTTP/MCP (`forma_eval`).
- **Renderizador PBR `wgpu` DX12/Vulkan:** Metallic-Roughness, IBL procedural de estúdio, mapas Albedo/Normal/ORM com mipmaps, sombras PCF cacheadas, frustum culling, static material-bucket batching, LOD1/LOD2 automático, render sob demanda (`0.00 ms` parado), pausa quando minimizado e **11 modos de visualização** (`Solid`, `Material Preview`, `Rendered`, `Wireframe`, `X-Ray`, `Clay`, `MatCap`, `UV Checker`, `Normais`, `Orientação`, `Mapas individuais`).
- **Animação e Cinemática base:** avaliação de clips glTF (Translation/Rotation/Scale/MorphWeights), **skinning esqueletal na GPU** (`SubaruMovimento.glb`), **8 morph targets** (`GuinchoManual`), Timeline com scrubber, **Dope Sheet**, **Graph Editor**, inserção de keyframes e exportação para **sequência PNG + vídeo MP4 (`ffmpeg`)**.
- **Modelagem & UV:** Modos Objeto / Vértice / Aresta / Face, `Extrude`, `Inset`, `Bevel`, `Mirror`, `Subdivide`, `Smooth`/`Flat`, `Snap`, diagnóstico topológico (`non-manifold`, bordas abertas, dimensões em metros), Editor UV com detecção de sobreposição 2D SAT, `Unwrap Box`, `Pack Ilhas` e exportação de `uv-layout.png`/`uv-wire.png`, além de múltiplas **Referências** (sobreposição, lado a lado, silhueta).
- **Bridge MCP bidirecional (`127.0.0.1:8787` + tool `studio` em `forma-mcp.mjs`):** compatibilidade total com `eval`, `inspect`, `tx`, `animate`, `export` e controle incremental da cena aberta com rollback.
- **Preservação do ambiente legado:** `<workspace>\viewer_3d` permaneceu intocado e funcional.

### Marcos planejados (não simulados)
- Solver analítico **IK/FK** em tempo real e **retargeting** automático entre esqueletos distintos.
- Rigs faciais dedicados com **sincronização labial (lip-sync)** automática e piscar procedural.
- Simulação física de **cabelo e tecido** em tempo real.
- Decodificador de **áudio com waveform + detecção de batidas** e reprodutor de **vídeo sincronizado** na timeline.
- Codecs nativos diretos **FBX / USD** (atualmente o fluxo recomendado usa **GLB / glTF / OBJ / .forma / Blender bridge**).
