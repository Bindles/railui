use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use railui_core::Schema;
use railui_data::{DataError, Repository};

/// Read-only context passed to synchronous custom Rust actions.
pub struct ActionContext<'a> {
    pub project_dir: &'a Path,
    pub schema: &'a Schema,
    pub resource_name: Option<&'a str>,
    pub record_id: Option<i64>,
}

impl ActionContext<'_> {
    /// Open a separate repository connection to `<project>/railui.db` with the
    /// loaded schema. The runtime applies migrations at startup; actions do not
    /// apply new migrations.
    pub fn open_repository(&self) -> Result<Repository, DataError> {
        Repository::open(self.project_dir.join("railui.db"), self.schema.clone())
    }
}

/// Owned context passed to asynchronous custom Rust actions.
#[derive(Clone, Debug)]
pub struct ActionTask {
    pub project_dir: PathBuf,
    pub schema: Schema,
    pub resource_name: Option<String>,
    pub record_id: Option<i64>,
}

impl ActionTask {
    /// Open a separate repository connection to `<project>/railui.db` with the
    /// loaded schema. The runtime applies migrations at startup; actions do not
    /// apply new migrations.
    pub fn open_repository(&self) -> Result<Repository, DataError> {
        Repository::open(self.project_dir.join("railui.db"), self.schema.clone())
    }

    /// Borrow this task as a regular `ActionContext` for shared helpers.
    pub fn context(&self) -> ActionContext<'_> {
        ActionContext {
            project_dir: &self.project_dir,
            schema: &self.schema,
            resource_name: self.resource_name.as_deref(),
            record_id: self.record_id,
        }
    }
}

/// What the runtime should do after a custom action succeeds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionOutcome {
    Stay,
    Refresh,
    OpenScreen(String),
    Message(String),
}

pub type ActionHandler =
    Arc<dyn Fn(&ActionContext<'_>) -> Result<ActionOutcome, String> + Send + Sync>;

/// Boxed future returned by an asynchronous action handler.
pub type AsyncActionHandler = Arc<
    dyn Fn(ActionTask) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send>>
        + Send
        + Sync,
>;

/// One registered action, kept in one map so a name has one handler.
#[derive(Clone)]
pub(crate) enum ActionEntry {
    Sync(ActionHandler),
    Async(AsyncActionHandler),
}

/// Serial guard for one pending asynchronous action. A newer action,
/// navigation, screen reload, or cancel rejects an older result.
#[derive(Debug, Default)]
pub(crate) struct PendingAction {
    next_serial: u64,
    pending: Option<u64>,
}

impl PendingAction {
    pub(crate) fn begin(&mut self) -> u64 {
        self.next_serial = self.next_serial.wrapping_add(1);
        self.pending = Some(self.next_serial);
        self.next_serial
    }

    pub(crate) fn cancel(&mut self) {
        self.pending = None;
    }

    pub(crate) fn accept(&mut self, serial: u64) -> bool {
        if self.pending == Some(serial) {
            self.pending = None;
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// Named custom actions registered by the generated app.
#[derive(Clone, Default)]
pub struct ActionRegistry {
    handlers: HashMap<String, ActionEntry>,
}

impl ActionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        name: impl Into<String>,
        handler: impl Fn(&ActionContext<'_>) -> Result<ActionOutcome, String> + Send + Sync + 'static,
    ) {
        self.handlers
            .insert(name.into(), ActionEntry::Sync(Arc::new(handler)));
    }

    /// Register an action that runs on GPUI's background executor. The handler
    /// gets an owned `ActionTask`; its future must be `Send`.
    pub fn register_async<F, Fut>(&mut self, name: impl Into<String>, handler: F)
    where
        F: Fn(ActionTask) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<ActionOutcome, String>> + Send + 'static,
    {
        let handler: AsyncActionHandler = Arc::new(move |task| {
            let future: Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send>> =
                Box::pin(handler(task));
            future
        });
        self.handlers
            .insert(name.into(), ActionEntry::Async(handler));
    }

    pub(crate) fn resolve(&self, name: &str) -> Option<ActionEntry> {
        self.handlers.get(name).cloned()
    }

    pub fn get(&self, name: &str) -> Option<ActionHandler> {
        match self.resolve(name) {
            Some(ActionEntry::Sync(handler)) => Some(handler),
            _ => None,
        }
    }

    pub fn get_async(&self, name: &str) -> Option<AsyncActionHandler> {
        match self.resolve(name) {
            Some(ActionEntry::Async(handler)) => Some(handler),
            _ => None,
        }
    }

    pub fn contains(&self, name: &str) -> bool {
        self.handlers.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_lookup() {
        let mut registry = ActionRegistry::new();
        assert!(registry.is_empty());
        registry.register("posts.hello", |ctx| {
            Ok(ActionOutcome::Message(format!(
                "{}:{:?}:{:?}",
                ctx.project_dir.display(),
                ctx.resource_name,
                ctx.record_id
            )))
        });
        assert_eq!(registry.len(), 1);
        assert!(registry.contains("posts.hello"));
        let schema = Schema::empty();
        let ctx = ActionContext {
            project_dir: Path::new("/tmp/project"),
            schema: &schema,
            resource_name: Some("Post"),
            record_id: Some(7),
        };
        let handler = registry.get("posts.hello").expect("handler registered");
        assert_eq!(
            handler(&ctx).unwrap(),
            ActionOutcome::Message("/tmp/project:Some(\"Post\"):Some(7)".to_string())
        );
        assert!(registry.get("missing").is_none());
    }

    #[test]
    fn handler_can_return_errors_and_outcomes() {
        let mut registry = ActionRegistry::new();
        registry.register("posts.fail", |_| Err("boom".to_string()));
        registry.register("posts.refresh", |_| Ok(ActionOutcome::Refresh));
        registry.register("posts.open", |_| {
            Ok(ActionOutcome::OpenScreen("posts.edit".to_string()))
        });
        let schema = Schema::empty();
        let ctx = ActionContext {
            project_dir: Path::new("."),
            schema: &schema,
            resource_name: None,
            record_id: None,
        };
        assert_eq!(
            registry.get("posts.fail").unwrap()(&ctx).unwrap_err(),
            "boom"
        );
        assert_eq!(
            registry.get("posts.refresh").unwrap()(&ctx).unwrap(),
            ActionOutcome::Refresh
        );
        assert_eq!(
            registry.get("posts.open").unwrap()(&ctx).unwrap(),
            ActionOutcome::OpenScreen("posts.edit".to_string())
        );
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        use std::sync::Arc;
        use std::task::{Context, Poll, Wake, Waker};

        struct ThreadWaker(std::thread::Thread);
        impl Wake for ThreadWaker {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }

        let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is after unix epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "railui-actions-{label}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn async_handler_gets_owned_task_and_can_open_repository() {
        let dir = temp_dir("async");
        let schema = Schema::empty();
        let mut registry = ActionRegistry::new();
        registry.register_async("posts.scan", |task| async move {
            let repo = task
                .open_repository()
                .map_err(|err| format!("open repository: {err}"))?;
            assert_eq!(repo.schema().resources.len(), 0);
            Ok(ActionOutcome::Message(format!(
                "{}:{:?}:{:?}",
                task.project_dir.display(),
                task.resource_name,
                task.record_id
            )))
        });
        assert_eq!(registry.len(), 1);
        assert!(registry.contains("posts.scan"));
        assert!(registry.get("posts.scan").is_none());
        let handler = registry
            .get_async("posts.scan")
            .expect("async handler registered");
        let task = ActionTask {
            project_dir: dir.clone(),
            schema,
            resource_name: Some("Post".to_string()),
            record_id: Some(7),
        };
        let outcome = block_on(handler(task)).expect("async handler succeeds");
        assert_eq!(
            outcome,
            ActionOutcome::Message(format!("{}:Some(\"Post\"):Some(7)", dir.display()))
        );
        assert!(dir.join("railui.db").is_file());
        std::fs::remove_dir_all(&dir).expect("cleanup temp dir");
    }

    #[test]
    fn async_handler_can_reuse_action_context_and_open_repository() {
        let dir = temp_dir("context");
        let schema = Schema::empty();
        let ctx = ActionContext {
            project_dir: &dir,
            schema: &schema,
            resource_name: Some("Post"),
            record_id: None,
        };
        let repo = ctx
            .open_repository()
            .expect("sync context opens repository");
        assert_eq!(repo.schema().resources.len(), 0);
        drop(repo);

        let mut registry = ActionRegistry::new();
        registry.register_async("posts.check", |task| async move {
            let ctx = task.context();
            assert_eq!(ctx.resource_name, Some("Post"));
            assert_eq!(ctx.record_id, None);
            let repo = ctx
                .open_repository()
                .map_err(|err| format!("open repository: {err}"))?;
            assert_eq!(repo.schema().resources.len(), 0);
            Ok(ActionOutcome::Stay)
        });
        let handler = registry
            .get_async("posts.check")
            .expect("async handler registered");
        let task = ActionTask {
            project_dir: dir.clone(),
            schema,
            resource_name: Some("Post".to_string()),
            record_id: None,
        };
        assert_eq!(block_on(handler(task)).unwrap(), ActionOutcome::Stay);
        std::fs::remove_dir_all(&dir).expect("cleanup temp dir");
    }

    #[test]
    fn sync_and_async_registration_replace_each_other() {
        let mut registry = ActionRegistry::new();
        registry.register("posts.x", |_| Ok(ActionOutcome::Stay));
        assert!(registry.get("posts.x").is_some());
        assert!(registry.get_async("posts.x").is_none());

        registry.register_async("posts.x", |_| async {
            Ok::<ActionOutcome, String>(ActionOutcome::Stay)
        });
        assert_eq!(registry.len(), 1);
        assert!(registry.get("posts.x").is_none());
        assert!(registry.get_async("posts.x").is_some());
        assert!(matches!(
            registry.resolve("posts.x"),
            Some(ActionEntry::Async(_))
        ));

        registry.register("posts.x", |_| Ok(ActionOutcome::Refresh));
        assert!(!registry.is_empty());
        assert!(registry.get("posts.x").is_some());
        assert!(registry.get_async("posts.x").is_none());
        assert!(matches!(
            registry.resolve("posts.x"),
            Some(ActionEntry::Sync(_))
        ));
    }

    #[test]
    fn pending_action_rejects_superseded_cancelled_and_finished_results() {
        let mut pending = PendingAction::default();
        let first = pending.begin();
        assert!(pending.is_pending());
        let second = pending.begin();
        assert!(!pending.accept(first));
        assert!(pending.accept(second));
        assert!(!pending.is_pending());
        assert!(!pending.accept(second));

        let third = pending.begin();
        pending.cancel();
        assert!(!pending.accept(third));
        assert!(!pending.is_pending());

        let fourth = pending.begin();
        assert!(pending.accept(fourth));
        assert!(!pending.is_pending());
    }
}
