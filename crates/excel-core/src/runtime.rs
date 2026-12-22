use crate::{Document, transform::transform};
use anyhow::{Context as _, Result, anyhow, ensure};
use rquickjs::{
    CatchResultExt, Context, Ctx, Error, Module, Runtime,
    loader::{ImportAttributes, Loader, Resolver},
    module::Declared,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CORE: &str = "@excel-draw/core";
const EXTENSIONS: [&str; 5] = ["tsx", "ts", "jsx", "js", "json"];
type Cache = Arc<Mutex<HashMap<PathBuf, (String, String)>>>;

/// A workspace. Clones share transpiled modules, never evaluated JS state.
#[derive(Clone)]
pub struct Project {
    root: PathBuf,
    buffers: HashMap<PathBuf, String>,
    cache: Cache,
}

impl Project {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let root = path.as_ref().canonicalize()?;
        ensure!(root.is_dir(), "expected project directory");
        Ok(Self {
            root,
            buffers: Default::default(),
            cache: Default::default(),
        })
    }

    /// Override an existing module without changing its on-disk contents.
    pub fn set_buffer(&mut self, path: impl AsRef<Path>, source: Option<String>) -> Result<()> {
        let path = self.file(path.as_ref())?;
        if let Some(text) = source {
            self.buffers.insert(path, text);
        } else {
            self.buffers.remove(&path);
        }
        Ok(())
    }

    fn file(&self, path: &Path) -> Result<PathBuf> {
        let path = self
            .root
            .join(path)
            .canonicalize()
            .with_context(|| path.display().to_string())?;
        ensure!(
            path.starts_with(&self.root) && path.is_file(),
            "module outside workspace: {}",
            path.display()
        );
        ensure!(
            path.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| EXTENSIONS.contains(&s)),
            "unsupported module: {}",
            path.display()
        );
        Ok(path)
    }

    fn code(&self, path: &Path) -> Result<String> {
        let file = self.file(path)?;
        let text = match self.buffers.get(&file) {
            Some(text) => text.clone(),
            None => fs::read_to_string(&file)?,
        };
        if let Some((old, code)) = self.cache.lock().unwrap().get(&file)
            && old == &text
        {
            return Ok(code.clone());
        }
        let relative = file.strip_prefix(&self.root)?;
        let js =
            transform(relative, &text, true).with_context(|| relative.display().to_string())?;
        self.cache.lock().unwrap().insert(file, (text, js.clone()));
        Ok(js)
    }

    pub fn compile(&self, entry: impl AsRef<Path>, data: &Value) -> Result<Document> {
        let file = self.file(entry.as_ref())?;
        let filename = file
            .file_name()
            .and_then(|s| s.to_str())
            .context("invalid entry name")?;
        let import = serde_json::to_string(&format!("./{filename}"))?;
        let wrapper = format!(
            r#"import book from {import};
            import {{finalize}} from "@excel-draw/core";
            export default JSON.stringify(await finalize(book, JSON.parse({}))); "#,
            serde_json::to_string(&data.to_string())?
        );
        let rt = Runtime::new()?;
        rt.set_memory_limit(128 * 1024 * 1024);
        rt.set_max_stack_size(2 * 1024 * 1024);
        let deadline = Instant::now() + Duration::from_secs(10);
        rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
        rt.set_loader(Imports, self.clone());
        let context = Context::full(&rt)?;
        let raw: String = context.with(|ctx| {
            let execute = || {
                let (module, promise) = Module::declare(
                    ctx.clone(),
                    file.with_file_name("__excel_entry__.mjs")
                        .to_string_lossy()
                        .as_bytes(),
                    wrapper,
                )?
                .eval()?;
                promise.finish::<()>()?;
                module.get("default")
            };
            execute().catch(&ctx).map_err(|e| anyhow!("{e}"))
        })?;
        Document::from_ir(serde_json::from_str(&raw)?)
    }
}

struct Imports;
impl Resolver for Imports {
    fn resolve<'js>(
        &mut self,
        _: &Ctx<'js>,
        base: &str,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        if matches!(
            name,
            CORE | "xlsx-jsx"
                | "@excel-draw/core/jsx-runtime"
                | "@excel-draw/core/jsx-dev-runtime"
                | "xlsx-jsx/jsx-runtime"
                | "xlsx-jsx/jsx-dev-runtime"
        ) {
            return Ok(CORE.into());
        }
        if !name.starts_with("./") && !name.starts_with("../") {
            return Err(Error::new_resolving_message(
                base,
                name,
                "only relative imports and @excel-draw/core are supported",
            ));
        }
        let path = Path::new(base).with_file_name(name);
        let found = std::iter::once(path.clone())
            .chain(
                [path.clone(), path.join("index")]
                    .into_iter()
                    .flat_map(|stem| {
                        EXTENSIONS.map(|ext| {
                            let mut buf = stem.as_os_str().to_os_string();
                            buf.push(format!(".{ext}"));
                            PathBuf::from(buf)
                        })
                    }),
            )
            .find(|p| p.is_file());
        found
            .and_then(|p| p.canonicalize().ok())
            .and_then(|p| p.into_os_string().into_string().ok())
            .ok_or_else(|| Error::new_resolving(base, name))
    }
}
impl Loader for Project {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let code = if name == CORE {
            include_str!("jsx-runtime.js").to_string()
        } else {
            self.code(Path::new(name))
                .map_err(|e| Error::new_loading_message(name, format!("{e:#}")))?
        };
        Module::declare(ctx.clone(), name, code)
    }
}
