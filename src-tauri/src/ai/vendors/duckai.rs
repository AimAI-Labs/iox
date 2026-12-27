//! Duck.ai (DuckDuckGo AI Chat) 受控组件注入适配器

use super::base::{build_standard_injection_script, HYBRID_INJECTION};
use super::VendorAdapter;

pub struct DuckAIAdapter;

impl DuckAIAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for DuckAIAdapter {
    fn default() -> Self {
        Self::new()
    }
}

fn is_duck_ai_host(host: &str) -> bool {
    host == "duck.ai" || host.ends_with(".duck.ai")
}

fn is_duckduckgo_host(host: &str) -> bool {
    host == "duckduckgo.com" || host.ends_with(".duckduckgo.com")
}

impl VendorAdapter for DuckAIAdapter {
    fn id(&self) -> &'static str {
        "duckai"
    }

    fn name(&self) -> &'static str {
        "Duck.ai"
    }

    fn matches(&self, action_id: &str, url: &str) -> bool {
        let lower_id = action_id.to_lowercase();
        if lower_id.contains("duckai") || lower_id.contains("duck_ai") {
            return true;
        }

        if let Ok(parsed) = tauri::Url::parse(url) {
            if let Some(host) = parsed.host_str().map(|h| h.to_lowercase()) {
                if is_duck_ai_host(&host) {
                    return true;
                }
                if is_duckduckgo_host(&host) {
                    let path = parsed.path().to_lowercase();
                    let query = parsed.query().unwrap_or("").to_lowercase();
                    return path.contains("aichat")
                        || path.contains("duckai")
                        || query.contains("ia=chat")
                        || query.contains("duckai")
                        || query.contains("aichat");
                }
            }
            return false;
        }

        let lower_url = url.to_lowercase();
        lower_url.contains("duck.ai")
            || (lower_url.contains("duckduckgo.com")
                && (lower_url.contains("aichat")
                    || lower_url.contains("ia=chat")
                    || lower_url.contains("duckai")))
    }

    fn default_input_selector(&self) -> &'static str {
        "textarea[name='user-prompt'], textarea[placeholder*='Ask' i], textarea, div[contenteditable='true'][role='textbox'], div[contenteditable='true']"
    }

    fn default_submit_selector(&self) -> Option<&'static str> {
        Some("button[type='submit'], button[aria-label*='Send' i], button[aria-label*='发送'], form button[type='submit']")
    }

    fn build_injection_script(
        &self,
        text: &str,
        custom_input_selector: Option<&str>,
        custom_submit_selector: Option<&str>,
        auto_submit: bool,
    ) -> String {
        let input_sel = custom_input_selector
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.default_input_selector());
        let submit_sel = custom_submit_selector
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.default_submit_selector());

        build_standard_injection_script(
            text,
            input_sel,
            submit_sel,
            auto_submit,
            HYBRID_INJECTION,
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_duckai_matching() {
        let adapter = DuckAIAdapter::new();
        assert!(adapter.matches("act_web_duckai", "https://example.com/"));
        assert!(adapter.matches("custom_duck_ai", "https://example.com/"));
        assert!(adapter.matches("custom", "https://duck.ai/"));
        assert!(adapter.matches("custom", "https://www.duck.ai/chat"));
        assert!(adapter.matches("custom", "https://duckduckgo.com/aichat"));
        assert!(adapter.matches(
            "custom",
            "https://duckduckgo.com/?q=DuckDuckGo+AI+Chat&ia=chat&duckai=1"
        ));
        assert!(!adapter.matches("custom", "https://duckduckgo.com/?q=rust"));
        assert!(!adapter.matches("custom", "https://evilduck.ai/"));
        assert!(!adapter.matches("custom", "https://chatgpt.com/"));
    }

    #[test]
    fn test_duckai_script_generation() {
        let adapter = DuckAIAdapter::new();
        let script = adapter.build_injection_script("Hello Duck.ai", None, None, true);
        assert!(script.contains("Hello Duck.ai"));
        assert!(script.contains("textarea[name='user-prompt']"));
        assert!(script.contains("button[type='submit']"));
    }
}
