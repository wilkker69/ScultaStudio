use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use wasmi::{Engine, Instance, Linker, Memory, Module, Store, TypedFunc};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormaEvalResult {
    pub ok: bool,
    pub duration_ms: f64,
    pub eval_json: serde_json::Value,
    pub lint_json: serde_json::Value,
    pub summary_text: String,
    pub glb_bytes: Option<Vec<u8>>,
}

/// Native in-process host for Forma's pure-Rust WASM engine (`forma.wasm`).
/// Runs `.forma` geometry compilation directly inside Sculta Studio without Node.js or Python.
pub struct FormaRuntime {
    engine: Engine,
    module: Module,
    pub wasm_path: PathBuf,
}

impl FormaRuntime {
    pub fn discover_wasm_path() -> Option<PathBuf> {
        if let Ok(env_path) = std::env::var("FORMA_WASM_PATH") {
            let p = PathBuf::from(env_path);
            if p.is_file() {
                return Some(p);
            }
        }
        let mut candidates = vec![
            crate::project::studio_root().join("mcp/node_modules/forma-3d/wasm/forma.wasm"),
            PathBuf::from("wasm/forma.wasm"),
        ];
        if let Some(home) = std::env::var_os("USERPROFILE") {
            candidates.push(PathBuf::from(home).join(".codex/mcp/sculta-forma/wasm/forma.wasm"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("forma.wasm"));
                candidates.push(dir.join("wasm").join("forma.wasm"));
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    pub fn load_default() -> Result<Self> {
        let wasm_path = Self::discover_wasm_path()
            .ok_or_else(|| anyhow!("forma.wasm não encontrado. Configure FORMA_WASM_PATH ou instale as dependências em mcp/"))?;
        Self::from_file(&wasm_path)
    }

    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref().to_path_buf();
        let bytes = fs::read(&p).with_context(|| format!("Erro ao ler {}", p.display()))?;
        let engine = Engine::default();
        let module = Module::new(&engine, &bytes)
            .map_err(|e| anyhow!("Falha ao carregar módulo WASM {}: {e}", p.display()))?;
        Ok(Self {
            engine,
            module,
            wasm_path: p,
        })
    }

    pub fn eval_pipe(&self, code: &str, strict: bool) -> Result<FormaEvalResult> {
        let t0 = std::time::Instant::now();
        let mut inst = FormaInstance::new(&self.engine, &self.module)?;
        let sid = inst.session_new()?;

        let res = (|| -> Result<FormaEvalResult> {
            let eval_str = inst.session_eval(sid, code, 0, strict)?;
            let eval_json: serde_json::Value =
                serde_json::from_str(&eval_str).unwrap_or_else(|_| serde_json::json!({ "text": eval_str }));
            let lint_str = inst.session_lint(sid, false)?;
            let lint_json: serde_json::Value =
                serde_json::from_str(&lint_str).unwrap_or_else(|_| serde_json::json!({ "text": lint_str }));

            let glb_bytes = inst.session_export_scene(sid).ok();
            let summary_text = eval_json
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("Eval concluído")
                .to_string();

            Ok(FormaEvalResult {
                ok: true,
                duration_ms: t0.elapsed().as_secs_f64() * 1000.0,
                eval_json,
                lint_json,
                summary_text,
                glb_bytes,
            })
        })();

        let _ = inst.session_free(sid);
        res
    }

    pub fn spec(&self) -> Result<String> {
        let mut inst = FormaInstance::new(&self.engine, &self.module)?;
        inst.spec(0, false)
    }
}

struct FormaInstance {
    store: Store<()>,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    dealloc: TypedFunc<(i32, i32), ()>,
    result_ptr: TypedFunc<(), i32>,
    result_len: TypedFunc<(), i32>,
    result_is_err: TypedFunc<(), i32>,
    fn_spec: TypedFunc<(i32, i32), i32>,
    fn_session_new: TypedFunc<(), i32>,
    fn_session_free: TypedFunc<i32, ()>,
    fn_session_eval: TypedFunc<(i32, i32, i32, i32, i32), i32>,
    fn_session_lint: TypedFunc<(i32, i32), i32>,
    fn_session_export_scene: TypedFunc<i32, i32>,
}

impl FormaInstance {
    fn new(engine: &Engine, module: &Module) -> Result<Self> {
        let mut store = Store::new(engine, ());
        let linker = <Linker<()>>::new(engine);
        let pre = linker.instantiate(&mut store, module)?;
        let instance: Instance = pre.start(&mut store)?;

        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| anyhow!("Export 'memory' ausente em forma.wasm"))?;

        Ok(Self {
            alloc: instance.get_typed_func(&store, "forma_alloc")?,
            dealloc: instance.get_typed_func(&store, "forma_dealloc")?,
            result_ptr: instance.get_typed_func(&store, "forma_result_ptr")?,
            result_len: instance.get_typed_func(&store, "forma_result_len")?,
            result_is_err: instance.get_typed_func(&store, "forma_result_is_err")?,
            fn_spec: instance.get_typed_func(&store, "forma_spec")?,
            fn_session_new: instance.get_typed_func(&store, "forma_session_new")?,
            fn_session_free: instance.get_typed_func(&store, "forma_session_free")?,
            fn_session_eval: instance.get_typed_func(&store, "forma_session_eval")?,
            fn_session_lint: instance.get_typed_func(&store, "forma_session_lint")?,
            fn_session_export_scene: instance.get_typed_func(&store, "forma_session_export_scene")?,
            store,
            memory,
        })
    }

    fn with_utf8<R>(&mut self, s: &str, f: impl FnOnce(&mut Self, i32, i32) -> Result<R>) -> Result<R> {
        let bytes = s.as_bytes();
        let len = bytes.len() as i32;
        let ptr = self.alloc.call(&mut self.store, len)?;
        if !bytes.is_empty() {
            self.memory.write(&mut self.store, ptr as usize, bytes)?;
        }
        let res = f(self, ptr, len);
        let _ = self.dealloc.call(&mut self.store, (ptr, len));
        res
    }

    fn read_result_bytes(&mut self) -> Result<Vec<u8>> {
        let ptr = self.result_ptr.call(&mut self.store, ())? as usize;
        let len = self.result_len.call(&mut self.store, ())? as usize;
        let is_err = self.result_is_err.call(&mut self.store, ())? != 0;
        let mut buf = vec![0u8; len];
        if len > 0 {
            self.memory.read(&self.store, ptr, &mut buf)?;
        }
        if is_err {
            return Err(anyhow!("{}", String::from_utf8_lossy(&buf)));
        }
        Ok(buf)
    }

    fn read_result_string(&mut self) -> Result<String> {
        let bytes = self.read_result_bytes()?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn spec(&mut self, dialect: i32, gbnf: bool) -> Result<String> {
        let _ = self.fn_spec.call(&mut self.store, (dialect, if gbnf { 1 } else { 0 }))?;
        self.read_result_string()
    }

    fn session_new(&mut self) -> Result<i32> {
        Ok(self.fn_session_new.call(&mut self.store, ())?)
    }

    fn session_free(&mut self, sid: i32) -> Result<()> {
        self.fn_session_free.call(&mut self.store, sid)?;
        Ok(())
    }

    fn session_eval(&mut self, sid: i32, code: &str, dialect: i32, strict: bool) -> Result<String> {
        self.with_utf8(code, |me, ptr, len| {
            let _ = me.fn_session_eval
                .call(&mut me.store, (sid, ptr, len, dialect, if strict { 1 } else { 0 }))?;
            me.read_result_string()
        })
    }

    fn session_lint(&mut self, sid: i32, raw_box: bool) -> Result<String> {
        let _ = self.fn_session_lint
            .call(&mut self.store, (sid, if raw_box { 1 } else { 0 }))?;
        self.read_result_string()
    }

    fn session_export_scene(&mut self, sid: i32) -> Result<Vec<u8>> {
        let _ = self.fn_session_export_scene.call(&mut self.store, sid)?;
        self.read_result_bytes()
    }
}
