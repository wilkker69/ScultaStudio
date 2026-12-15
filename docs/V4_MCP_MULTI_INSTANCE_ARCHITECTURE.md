# Sculta Studio — Integração MCP Multi-Instância, Segurança e Controle Completo (V4)

> Relatório histórico. As medições usaram modelos e arquivos de saída locais. Para instalar a versão atual, consulte o [guia do projeto](../README.md).

Documento técnico da correção definitiva da ponte MCP entre agentes de IA (`Codex`, `Gemini`) e o aplicativo desktop `Sculta Studio`.

---

## 1. Problema Raiz Resolvido

Na arquitetura anterior, o Studio tentava abrir fixamente `127.0.0.1:8787`, `bring_window_to_foreground_win32` / `capture_window_win32_rgba` utilizavam `FindWindowW` por título (colidindo quando múltiplas janelas compartilhavam o mesmo título) e `forma-mcp.mjs` falava com uma URL fixa `http://127.0.0.1:8787`. Com duas ou mais janelas abertas, as segundas instâncias ficavam sem bridge e o agente acabava manipulando outra janela (ou falhando no foco/captura).

---

## 2. Arquitetura `StudioInstanceManager` e Segurança Local

### Registro Dinâmico (`crates/sculta-bridge/src/manager.rs` e `lib.rs`)
- Cada instância inicia em `127.0.0.1` na porta preferencial (`--port`), ou automaticamente na faixa `8787..=8830` (ou porta efêmera `:0` caso todas estejam ocupadas).
- Cada instância possui metadados reais em tempo de execução (`InstanceRecord`):
  - `instance_id` único (`st-<pid>-<8hex>`)
  - `pid` real e `hwnd` próprio (extraído via `raw_window_handle` / `EnumWindows` por PID)
  - `port` local vinculada
  - `session_token` de 64 hex chars gerado com `BCryptGenRandom` (CSPRNG Windows)
  - `project_name`, `project_path`, `vfx_path`
  - `window_state` (`WindowStateInfo`: `hwnd`, `visible`, `minimized`, `maximized`, `fullscreen`, `focused`, `foreground_hwnd`, `foreground_pid`, `window_rect`, `client_size`, `title`, `render_ready`, `rendered_frame_count`)
  - `workspace`, `show_home`, `unsaved_changes`, `started_at_ms`, `last_active_ms`, `version` (`0.4.0`), `api_version` (`2`), `capabilities`
- Persistência atômica por instância em `%LOCALAPPDATA%\ScultaStudio\instances\<instance_id>.json`.
- Podas automáticas de registros obsoletos (`prune_stale`) verificam processos vivos via Win32 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `GetExitCodeProcess`, e o `Drop` de `StudioBridgeHandle` remove o registro ao fechar.

### Segurança da Bridge HTTP Local
- Ligação estrita em `127.0.0.1` sem `Access-Control-Allow-Origin: *` (CORS aberto removido).
- Descoberta local (`GET /studio/ping` e `/studio/identity`) retorna apenas metadados públicos (`auth_required: true`, **nunca** inclui `session_token`).
- Todas as ações operacionais `/studio/*` e `/vfx/*` exigem cabeçalho `X-Sculta-Token` (ou `Authorization: Bearer <token>`) validado em tempo constante (`constant_time_eq`), retornando `HTTP 401 Unauthorized` quando ausente ou inválido.
- `forma-mcp.mjs` (`studio-manager.mjs`) lê o token apenas internamente para autenticar as requisições e nunca expõe `session_token` nas respostas das ferramentas MCP.

---

## 3. Controle Real de Janela por `HWND` (`crates/sculta-app/src/win32_window.rs`)

- **Zero `FindWindowW` por título:** cada instância opera exclusivamente sobre o próprio `self.own_hwnd`.
- **`focus` honesto (`win32_window::focus_window`):**
  1. Exibe se oculta (`SW_SHOW`).
  2. Restaura se minimizada (`SW_RESTORE`).
  3. Aplica `AllowSetForegroundWindow(ASFW_ANY)` + `BringWindowToTop` + `SetForegroundWindow`, com fallback controlado via `AttachThreadInput` + `SetWindowPos(HWND_TOPMOST/NOTOPMOST)` + `SetActiveWindow` + `SetFocus`.
  4. Consulta `GetForegroundWindow()` e `GetWindowThreadProcessId()` reais após a operação — nunca retorna `focused: true` sem verificar o resultado verdadeiro.
- **Ciclo completo de janela:** `window_state`, `focus`, `maximize`, `minimize`, `restore`, `fullscreen`.
- **`nudge_window_loop`:** envia `WM_NULL` para o `HWND` no despertar da bridge, garantindo resposta imediata mesmo com janela minimizada ou oculta.
- **`capture_ui` por `HWND`:** captura exclusivamente a janela da instância selecionada, retornando erro `409 Conflict` se estiver minimizada ou oculta.

---

## 4. Ações MCP `studio` e `vfx` (Roteamento Multi-Instância)

Tanto `studio` quanto `vfx` no servidor [`forma-mcp.mjs`](../mcp/bin/forma-mcp.mjs) aceitam `instance_id` opcional (aceita `instance_id`, `pid`, `hwnd`, `port` ou nome do projeto) ou utilizam a instância conectada/visível selecionada na sessão MCP, evitando criar processos duplicados sem `new_instance: true`.

### Gerenciamento de instâncias e janela
- `instances`: lista instâncias vivas verificadas (removendo registros obsoletos) e indica `active_in_mcp`.
- `active_instance`: retorna a instância conectada na sessão MCP e sugestão visível.
- `connect` / `disconnect`: vincula ou desvincula uma instância específica na sessão MCP.
- `capabilities`: lista completa de ações, formatos suportados e versão da API.
- `window_state`, `focus`, `maximize`, `minimize`, `restore`, `fullscreen`, `wait_ready`.

### Abertura atômica de projeto (`open_project`)
```json
{
  "tool": "studio",
  "arguments": {
    "action": "open_project",
    "params": {
      "path": "C:/Projetos/VacaSaturno/VacaSaturno.glb",
      "vfx_path": "C:/Studio/demos/demo01_vacasaturno_cosmic.scultafx",
      "workspace": "VFX",
      "visible": true,
      "maximize": true,
      "focus": true,
      "play": true,
      "wait_ready": true,
      "show_grid": false,
      "frame_all": true
    }
  }
}
```
- Proteção contra perda de trabalho: se `dirty_scene` ou `dirty_vfx` for `true` ao trocar de projeto sem `force: true` nem `save_before_switch: true`, salva backup automático em `%LOCALAPPDATA%\ScultaStudio\recovery\` e retorna `HTTP 409` (`unsaved_changes: true`).
- Carrega modelo + materiais + texturas + animações + `.scultafx`, aplica workspace/visibilidade/câmera/reprodução e aguarda a renderização real do primeiro frame (`PendingReadyWaiter`) antes de responder.
- Correção de corrida no boot: suporte a `--no-auto-load` + contador geracional `async_load_gen` impede que o carregamento inicial padrão sobrescreva um `open_project` síncrono.

### Controle completo do editor (`crates/sculta-app/src/studio_bridge_actions.rs`)
- `workspace`: troca workspace (`Modelagem`, `Materiais`, `UV Editing`, `Animação`, `Renderização`, `IA`, `VFX`) e reset de layout.
- `panels`: controla `presentation_mode`, `show_home`, `open_tab`, `focus_tab`, `close_tab`.
- `viewport`: `show_grid`, `show_axes`, `show_gizmos`, `show_wire_overlay`, `shading`, `tex_channel`, `bg_color` (RGB ou hex), `transparent_bg`, `transform_tool`, `frame_all`.
- `lighting`: `exposure`, `key_azimuth_deg`, `key_elevation_deg`, `key_intensity`, `studio_hdri_intensity`, `ao_strength`.
- `post_processing`: controle completo de `VfxPostSettings` (bloom, exposição, contraste, saturação, temperatura, vinheta, aberração cromática, motion blur, distorção, tone mapping).
- `graphics_profile`: perfis (`IntelUhd730`, `Economico`, `Equilibrado`, `Alto`, `Ultra`, `Personalizado`) e `vfx_quality`.
- `timeline`: controle de reprodução + `list_keyframes` e `add_keyframe`.
- `capture` (com parâmetro opcional `time`) e `capture_sequence` (múltiplos tempos + contact sheet PNG inline).
- `import`, `export`, `uv` (`analyze`, `unwrap`, `pack`), `references`, `select`, `camera`, `transform`, `material`, `edit_mesh`, `forma_eval`, `tx`.

---

## 5. Sincronização Explícita Forma WASM ↔ Sculta Studio

- Todas as ferramentas Forma (`eval`, `inspect`, `tx`, `animate`, `export`) anexam linha explícita `[scene_context] engine=... rev=... parts=... last_part=... synced_studio=... active_studio=...`, eliminando ambiguidade sobre qual motor foi modificado.
- `eval` e `animate` aceitam `sync_studio: true` + `instance_id` opcional para enviar o `.glb` resultante automaticamente ao Studio com flags de preservação (`preserve_materials`, `preserve_animations`, `preserve_vfx`).
- `studio({ "action": "sync_forma", "params": { "direction": "status" | "push" | "pull", ... } })`:
  - `push`: exporta cena da sessão Forma WASM para o Studio conectado (`/studio/sync_scene_glb`), preservando materiais, animações e VFX conforme solicitado.
  - `pull`: exporta a cena ativa do Studio (`/studio/export_glb_bytes`) para o ativo `"__studio_active__.glb"` na sessão Forma WASM.
  - `status`: reporta revisão Forma, estado de sincronia e resumo da instância conectada.

---

## 6. Evidências de Validação E2E (100% via MCP JSON-RPC)

Suíte [`bench/test_mcp_multi_instance_v4.py`](../bench/test_mcp_multi_instance_v4.py) executada contra [`forma-mcp.mjs`](../mcp/bin/forma-mcp.mjs) e `sculta-studio.exe` (release):
1. **Fallback de porta ocupada:** com `127.0.0.1:8787` propositalmente ocupada, `open_project` abriu a instância em `port=8788` (`hwnd=3411122`) com janela visível e maximizada.
2. **Reinício + limpeza de obsoletos:** registro falso `st-9999999-deaddead.json` foi automaticamente podado na descoberta ao vivo.
3. **Autenticação local:** requisição HTTP sem `X-Sculta-Token` para `/studio/state` recebeu `HTTP 401 Unauthorized`; `session_token` jamais apareceu nas saídas MCP.
4. **Duas janelas simultâneas (`VacaSaturno` + `LuaDeIris`):**
   - Controle independente de câmera, viewport, iluminação, VFX, foco alternado e `capture_ui` verificado com correspondência exata de `pid`, `hwnd` e `project_path` em cada captura (`v4_vaca_ui.png`, `v4_lua_ui.png`).
5. **Ciclo de janela e proteções:** testados `minimize` → `focus` (restauração automática), `restore`, `fullscreen` (on/off), `visible: false` → `focus`, guarda `409 unsaved_changes` no `open_project`, `panels`, `timeline` (`add_keyframe` / `list_keyframes`), `capture_sequence` (`v4_lua_seq_sheet.png`) e `sync_forma` bidirecional com `[scene_context]`.
6. **Clientes MCP** — veja a [configuração local](../mcp/README.md).
