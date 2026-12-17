use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use railui_core::Schema;

/// Read-only context passed to custom Rust actions.
pub struct ActionContext<'a> {
    pub project_dir: &'a Path,
    pub schema: &'a Schema,
    pub resource_name: Option<&'a str>,
    pub record_id: Option<i64>,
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

/// Named custom actions registered by the generated app.
#[derive(Clone, Default)]
pub struct ActionRegistry {
    handlers: HashMap<String, ActionHandler>,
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
        self.handlers.insert(name.into(), Arc::new(handler));
    }

    pub fn get(&self, name: &str) -> Option<ActionHandler> {
        self.handlers.get(name).cloned()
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
}
