use crate::LlmProvider;
use std::collections::HashMap;
use std::sync::Arc;

/// Registry of available LLM providers.
///
/// Holds named providers and tracks which one is the default.
/// Used by the application to look up providers by name and
/// support runtime switching.
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn LlmProvider>>,
    default_name: String,
}

impl ProviderRegistry {
    /// Create an empty registry with the given default provider name.
    pub fn new(default_name: impl Into<String>) -> Self {
        Self {
            providers: HashMap::new(),
            default_name: default_name.into(),
        }
    }

    /// Register a provider under its own name.
    pub fn register(&mut self, provider: Arc<dyn LlmProvider>) {
        let name = provider.name().to_string();
        self.providers.insert(name, provider);
    }

    /// Register a provider under a custom name.
    pub fn register_as(&mut self, name: impl Into<String>, provider: Arc<dyn LlmProvider>) {
        self.providers.insert(name.into(), provider);
    }

    /// Look up a provider by name.
    pub fn get(&self, name: &str) -> Option<Arc<dyn LlmProvider>> {
        self.providers.get(name).cloned()
    }

    /// Get the default provider.
    pub fn default_provider(&self) -> Option<Arc<dyn LlmProvider>> {
        self.providers.get(&self.default_name).cloned()
    }

    /// Get the default provider name.
    pub fn default_name(&self) -> &str {
        &self.default_name
    }

    /// Set the default provider name.
    pub fn set_default(&mut self, name: impl Into<String>) {
        self.default_name = name.into();
    }

    /// List registered provider names.
    pub fn list(&self) -> Vec<&str> {
        self.providers.keys().map(|s| s.as_str()).collect()
    }

    /// Number of registered providers.
    pub fn len(&self) -> usize {
        self.providers.len()
    }

    /// Whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::StreamResult;
    use crate::types::*;
    use async_trait::async_trait;
    use futures::stream;

    struct FakeProvider {
        name: String,
    }

    #[async_trait]
    impl LlmProvider for FakeProvider {
        fn name(&self) -> &str {
            &self.name
        }
        async fn stream_completion(
            &self,
            _req: CompletionRequest,
        ) -> Result<StreamResult, ProviderError> {
            Ok(Box::pin(stream::empty()))
        }
        fn context_window(&self, _model: &str) -> u32 {
            100_000
        }
        fn max_output_tokens(&self, _model: &str) -> u32 {
            4_000
        }
    }

    #[test]
    fn register_and_lookup() {
        let mut reg = ProviderRegistry::new("test");
        reg.register(Arc::new(FakeProvider {
            name: "test".into(),
        }));
        assert!(reg.get("test").is_some());
        assert!(reg.get("other").is_none());
        assert_eq!(reg.default_name(), "test");
        assert!(reg.default_provider().is_some());
    }

    #[test]
    fn list_providers() {
        let mut reg = ProviderRegistry::new("a");
        reg.register(Arc::new(FakeProvider { name: "a".into() }));
        reg.register(Arc::new(FakeProvider { name: "b".into() }));
        assert_eq!(reg.len(), 2);
        let names = reg.list();
        assert!(names.contains(&"a"));
        assert!(names.contains(&"b"));
    }
}
