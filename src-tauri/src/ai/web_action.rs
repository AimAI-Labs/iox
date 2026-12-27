use super::template::render_url_template;
use super::vendors::get_vendor_adapter;
use crate::config::{ui_text, ActionConfig, AppConfig};
use crate::AppState;
use arboard::Clipboard;
use serde::{Deserialize, Serialize};
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl};

/// 官网内容页的初始化脚本：通用脚本 + 可选的自定义右键菜单。
fn content_init_script(config: &AppConfig, action: &ActionConfig) -> String {
    let mut script = super::scripts::build_initialization_script(&config.general.theme, None);
    if config.general.web_context_menu {
        script.push('\n');
        script.push_str(&context_menu_script(config, action));
    }
    script
}

fn context_menu_script(config: &AppConfig, action: &ActionConfig) -> String {
    // 与划词胶囊条的 enabledActions 同源：沿用 config.actions 的已提交顺序
    // （用户拖拽排序后自动一致），仅过滤非 Web / 禁用动作和当前动作。
    let choices: Vec<(String, String, String)> = config
        .actions
        .iter()
        .filter(|candidate| candidate.action_type == "web" && candidate.enabled)
        .map(|candidate| {
            (
                candidate.id.clone(),
                candidate.name.clone(),
                candidate.icon.clone(),
            )
        })
        .collect();
    super::scripts::build_web_context_menu_script(
        &config.general.theme,
        crate::config::resolve_language(&config.general.language),
        &action.id,
        &choices,
    )
}

/// 内容页 WebView 的 label 与动作 id 的稳定映射（动作 id 已按窗口命名规则白名单化）。
fn content_action_slug(label: &str) -> Option<&str> {
    if let Some(rest) = label.strip_prefix("web_win_") {
        return rest.strip_suffix("_web");
    }
    label.strip_prefix("web_hub_tab_")
}

fn sanitized_action_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 页面只能请求固定哨兵路径；动作 id 必须命中已提交配置中启用的 Web 动作。
#[cfg(test)]
fn menu_switch_action_id(url: &tauri::Url) -> Option<String> {
    menu_switch_payload(url).map(|(action_id, _)| action_id)
}

fn menu_switch_payload(url: &tauri::Url) -> Option<(String, String)> {
    if url.scheme() != "https" || url.host_str() != Some("iox.local") || url.path() != "/switch-ai"
    {
        return None;
    }
    let mut action_id = None;
    let mut selected_text = String::new();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "action" if !value.is_empty() => action_id = Some(value.into_owned()),
            "text" => selected_text = value.into_owned(),
            _ => {}
        }
    }
    action_id.map(|id| (id, selected_text))
}

fn intercept_menu_switch(app: &AppHandle, nav_url: &tauri::Url) -> bool {
    let Some((action_id, selected_text)) = menu_switch_payload(nav_url) else {
        return false;
    };
    eprintln!("[context-menu] switch requested: {action_id}");
    let dispatch = app.clone();
    // WRY's create_webview must run outside the event loop, otherwise its channel
    // deadlocks. run_on_main_thread executes the task inside that loop, so creating
    // a web card from it hangs and the click appears to do nothing. Use the same
    // async runtime thread as the trigger_web_action command instead.
    tauri::async_runtime::spawn(async move {
        let Some(state) = dispatch.try_state::<AppState>() else {
            eprintln!("[context-menu] switch dropped: app state unavailable");
            return;
        };
        // A short lock wait during a config broadcast must not silently discard the click.
        let config = state.config.snapshot();
        let Some(action) = config
            .actions
            .iter()
            .find(|action| action.action_type == "web" && action.enabled && action.id == action_id)
        else {
            eprintln!("[context-menu] switch dropped: unknown action {action_id}");
            return;
        };

        let trimmed_text = selected_text.trim();
        // When switching without selected text, focus the existing card or activate the
        // existing Hub tab instead of re-running the action URL. When selected text is
        // carried from the page, forward it to the target AI action like the bubble bar.
        if trimmed_text.is_empty() {
            if config.general.web_window_mode == "tabbed" {
                let open = state
                    .web_hub_state
                    .lock()
                    .map(|hub| hub.tabs.iter().any(|tab| tab.action_id == action.id))
                    .unwrap_or(false);
                if open {
                    let _ = switch_web_hub_tab(&dispatch, &state, &action.id);
                    return;
                }
            } else if focus_existing_web_action(&dispatch, action) {
                return;
            }
        }

        if let Err(error) = execute_web_action(&dispatch, &config, action, trimmed_text, None, None)
        {
            eprintln!("[context-menu] switch failed: {error}");
        }
    });
    true
}

/// 复用已打开的同名卡片：只唤醒窗口，不重新导航，保留当前会话。
fn focus_existing_web_action(app: &AppHandle, action: &ActionConfig) -> bool {
    let label = format!("web_win_{}", sanitized_action_id(&action.id));
    let Some(window) = app.get_window(&label) else {
        return false;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    true
}

/// 菜单内容只依赖这些字段；窗口尺寸等几何提交不应重建已展开的菜单。
pub fn context_menu_config_changed(previous: &AppConfig, current: &AppConfig) -> bool {
    let signature = |config: &AppConfig| -> Vec<(String, String, String, bool)> {
        config
            .actions
            .iter()
            .filter(|action| action.action_type == "web")
            .map(|action| {
                (
                    action.id.clone(),
                    action.name.clone(),
                    action.icon.clone(),
                    action.enabled,
                )
            })
            .collect()
    };
    previous.general.web_context_menu != current.general.web_context_menu
        || previous.general.theme != current.general.theme
        || previous.general.language != current.general.language
        || signature(previous) != signature(current)
}

const CONTEXT_MENU_DISPOSE: &str =
    "window.__ioxContextMenuDispose && window.__ioxContextMenuDispose();";

fn sync_webview_context_menu(webview: &tauri::Webview, config: &AppConfig) {
    let Some(slug) = content_action_slug(webview.label()) else {
        return;
    };
    let action = config
        .actions
        .iter()
        .find(|action| sanitized_action_id(&action.id) == slug);
    let script = match action {
        Some(action) if config.general.web_context_menu => context_menu_script(config, action),
        // A deleted or renamed action leaves a stale panel behind; dispose it instead of
        // leaving entries that the sentinel can no longer resolve.
        _ => CONTEXT_MENU_DISPOSE.to_string(),
    };
    let _ = webview.eval(&script);
}

/// 配置提交后把菜单脚本同步到已打开的内容页；关闭开关或动作被删除时清理旧菜单。
pub fn refresh_web_context_menus(app: &AppHandle, config: &AppConfig) {
    for webview in app.webviews().into_values() {
        sync_webview_context_menu(&webview, config);
    }
}

fn cancel_injection(app: &AppHandle, label: &str) {
    crate::web_shortcuts::interrupt();
    if let Ok(mut tasks) = app.state::<AppState>().web_injections.lock() {
        if let Some(token) = tasks.remove(label) {
            token.cancel();
        }
        if let Some(webview) = app.get_webview(label) {
            // Also invalidate JavaScript timers for same-document/hash navigation.
            let _ = webview
                .eval("window.__iox_injection_epoch = (window.__iox_injection_epoch || 0) + 1;");
        }
    }
}

fn add_web_frame(
    window: &tauri::Window,
    label: &str,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let path = format!("index.html?view=web_frame&label={label}");
    let frame = window
        .add_child(
            WebviewBuilder::new(format!("{label}_frame"), WebviewUrl::App(path.into()))
                .transparent(true),
            tauri::LogicalPosition::new(0.0, 0.0),
            tauri::LogicalSize::new(width, height),
        )
        .map_err(|e| format!("Failed to create web frame: {e}"))?;
    frame.hide().map_err(|e| e.to_string())
}

fn register_injection(webview: &tauri::Webview) -> Option<tokio_util::sync::CancellationToken> {
    let label = webview.label().to_string();
    let token = tokio_util::sync::CancellationToken::new();
    let state = webview.state::<AppState>();
    let mut tasks = state.web_injections.lock().ok()?;
    if let Some(old) = tasks.insert(label, token.clone()) {
        old.cancel();
    }
    Some(token)
}

fn schedule_injection(webview: &tauri::Webview, script: &str, delays: &[u64]) {
    let Some(token) = register_injection(webview) else {
        return;
    };
    let webview = webview.clone();
    let script = script.to_string();
    let delays = delays.to_vec();
    tauri::async_runtime::spawn(async move {
        for delay in delays {
            tokio::select! {
                biased;
                _ = token.cancelled() => return,
                _ = tokio::time::sleep(std::time::Duration::from_millis(delay)) => {}
            }
            if queue_site_injection(&webview, token.clone(), script.clone(), None).is_err() {
                return;
            }
        }
    });
}

type InjectionTask = Box<dyn FnOnce() + Send>;

fn queue_injection(
    token: tokio_util::sync::CancellationToken,
    dispatch: impl FnOnce(InjectionTask) -> tauri::Result<()>,
    evaluate: impl FnOnce() + Send + 'static,
) -> tauri::Result<()> {
    dispatch(Box::new(move || {
        if !token.is_cancelled() {
            evaluate();
        }
    }))
}

fn queue_site_injection(
    webview: &tauri::Webview,
    token: tokio_util::sync::CancellationToken,
    script: String,
    origin: Option<String>,
) -> tauri::Result<()> {
    let app = webview.app_handle().clone();
    let view = webview.clone();
    let current = token.clone();
    queue_injection(
        token,
        |task| app.run_on_main_thread(task),
        move || {
            let state = view.state::<AppState>();
            if let Ok(_tasks) = state.web_injections.lock() {
                // Check at execution, not enqueue: UI-thread new-chat navigation may run first.
                if current.is_cancelled() {
                    return;
                }
                if let Some(origin) = origin {
                    eval_attachment(&view, &script, &origin);
                } else {
                    let _ = view.eval(&script);
                }
            };
        },
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WebHubTab {
    pub action_id: String,
    pub name: String,
    pub icon: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebHubState {
    pub tabs: Vec<WebHubTab>,
    pub active_tab_id: Option<String>,
}

impl WebHubState {
    pub fn add_or_activate(&mut self, tab: WebHubTab) {
        if let Some(existing) = self.tabs.iter_mut().find(|t| t.action_id == tab.action_id) {
            *existing = tab.clone();
        } else {
            self.tabs.push(tab.clone());
        }
        self.active_tab_id = Some(tab.action_id);
    }

    pub fn remove_tab(&mut self, action_id: &str) -> Option<String> {
        let idx = self.tabs.iter().position(|t| t.action_id == action_id)?;
        self.tabs.remove(idx);
        if self.active_tab_id.as_deref() == Some(action_id) {
            if self.tabs.is_empty() {
                self.active_tab_id = None;
            } else if idx < self.tabs.len() {
                self.active_tab_id = Some(self.tabs[idx].action_id.clone());
            } else {
                self.active_tab_id = Some(self.tabs[self.tabs.len() - 1].action_id.clone());
            }
        }
        self.active_tab_id.clone()
    }
}

/// 智能规范化 Web Action URL，处理已废弃或重定向的官方历史 URL
pub fn normalize_web_action_url(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if trimmed.contains("tongyi.aliyun.com/qianwen") {
        "https://www.qianwen.com/".to_string()
    } else if trimmed.contains("kimi.moonshot.cn") {
        "https://www.kimi.com/".to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_bare_host_port(input: &str) -> bool {
    let (host, after_colon) = if input.starts_with('[') {
        let Some(end_bracket) = input.find("]:") else {
            return false;
        };
        (&input[..=end_bracket], &input[end_bracket + 2..])
    } else {
        let Some(colon_idx) = input.find(':') else {
            return false;
        };
        let host = &input[..colon_idx];
        if host.is_empty() || host.contains(['/', '?', '#']) {
            return false;
        }
        (host, &input[colon_idx + 1..])
    };
    if host.is_empty() {
        return false;
    }
    let digits_len = after_colon
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits_len == 0 || digits_len > 5 {
        return false;
    }
    match after_colon.as_bytes().get(digits_len) {
        None | Some(b'/') | Some(b'?') | Some(b'#') => true,
        Some(_) => false,
    }
}

fn is_local_host_prefix(input: &str) -> bool {
    let lower = input.to_lowercase();
    for prefix in ["localhost", "127.0.0.1", "[::1]"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with('/')
                || rest.starts_with('?')
                || rest.starts_with('#')
            {
                return true;
            }
        }
    }
    false
}

fn is_ip_host(host: &str) -> bool {
    let bare = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<std::net::IpAddr>().is_ok()
}

/// 校验并规范化用户输入的自定义 Web App URL（仅允许 http / https）
pub fn normalize_custom_web_app_url(raw: &str) -> Result<tauri::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ui_text("请输入网页地址", "Please enter a website URL").into());
    }

    let candidate = if trimmed.contains("://") {
        let parsed = tauri::Url::parse(trimmed).map_err(|_| {
            ui_text(
                "请输入有效的网址（例如 duck.ai）",
                "Please enter a valid URL (e.g. duck.ai)",
            )
            .to_string()
        })?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(ui_text(
                "仅支持 http 或 https 网址",
                "Only http and https URLs are supported",
            )
            .into());
        }
        parsed.to_string()
    } else {
        if !is_bare_host_port(trimmed) {
            if let Ok(parsed) = tauri::Url::parse(trimmed) {
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err(ui_text(
                        "仅支持 http 或 https 网址",
                        "Only http and https URLs are supported",
                    )
                    .into());
                }
            }
        }
        let scheme = if is_local_host_prefix(trimmed) {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{trimmed}")
    };

    let parsed = tauri::Url::parse(&candidate).map_err(|_| {
        ui_text(
            "请输入有效的网址（例如 duck.ai）",
            "Please enter a valid URL (e.g. duck.ai)",
        )
        .to_string()
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ui_text(
            "仅支持 http 或 https 网址",
            "Only http and https URLs are supported",
        )
        .into());
    }
    let Some(host) = parsed.host_str().filter(|h| !h.is_empty()) else {
        return Err(ui_text(
            "请输入有效的网址（例如 duck.ai）",
            "Please enter a valid URL (e.g. duck.ai)",
        )
        .into());
    };
    if host != "localhost" && !is_ip_host(host) && !host.contains('.') {
        return Err(ui_text(
            "请输入有效的网址（例如 duck.ai）",
            "Please enter a valid URL (e.g. duck.ai)",
        )
        .into());
    }

    let normalized = normalize_web_action_url(parsed.as_str());
    if normalized != parsed.as_str() {
        tauri::Url::parse(&normalized).map_err(|_| {
            ui_text(
                "请输入有效的网址（例如 duck.ai）",
                "Please enter a valid URL (e.g. duck.ai)",
            )
            .to_string()
        })
    } else {
        Ok(parsed)
    }
}

fn host_matches(host: &str, target: &str) -> bool {
    host == target || host.ends_with(&format!(".{target}"))
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// 根据 URL 域名推断默认显示名与图标名称
pub fn infer_web_app_metadata(url: &tauri::Url) -> (String, String) {
    let host = url.host_str().unwrap_or("").to_lowercase();
    let known: &[(&str, &str, &str)] = &[
        ("duck.ai", "Duck.ai", "DuckAI"),
        ("duckduckgo.com", "Duck.ai", "DuckAI"),
        ("chatgpt.com", "ChatGPT", "OpenAI"),
        ("openai.com", "ChatGPT", "OpenAI"),
        ("claude.ai", "Claude", "Claude"),
        ("deepseek.com", "DeepSeek", "DeepSeek"),
        ("gemini.google.com", "Gemini", "Gemini"),
        ("grok.com", "Grok", "Grok"),
        ("x.ai", "Grok", "Grok"),
        ("perplexity.ai", "Perplexity", "Perplexity"),
        ("kimi.com", "Kimi", "Kimi"),
        ("moonshot.cn", "Kimi", "Kimi"),
        ("kimi.ai", "Kimi", "Kimi"),
        ("qianwen.com", "Qwen", "Qwen"),
        ("tongyi.aliyun.com", "Qwen", "Qwen"),
        ("tongyi.cn", "Qwen", "Qwen"),
        ("doubao.com", "Doubao", "Doubao"),
        ("aistudio.xiaomimimo.com", "MiMo", "Xiaomi"),
        ("metaso.cn", "Metaso", "Metaso"),
        ("phind.com", "Phind", "Phind"),
        ("felo.ai", "Felo", "Felo"),
        ("mistral.ai", "Mistral", "Mistral"),
        ("chatglm.cn", "ChatGLM", "Zhipu"),
        ("zhipuai.cn", "ChatGLM", "Zhipu"),
        ("yuanbao.tencent.com", "Hunyuan", "Hunyuan"),
        ("yiyan.baidu.com", "Wenxin", "Wenxin"),
        ("deepl.com", "DeepL", "DeepL"),
    ];
    for (domain, name, icon) in known {
        if host_matches(&host, domain) {
            return ((*name).to_string(), (*icon).to_string());
        }
    }

    if host == "localhost" || is_ip_host(&host) {
        let display = match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host,
        };
        return (display, "Globe".to_string());
    }

    let mut stripped = host.as_str();
    for prefix in ["www.", "app.", "chat.", "web.", "m."] {
        if let Some(rest) = stripped.strip_prefix(prefix) {
            stripped = rest;
            break;
        }
    }

    let parts: Vec<&str> = stripped.split('.').filter(|s| !s.is_empty()).collect();
    let label = if parts.len() == 2 && parts[1] == "ai" {
        return (
            format!("{}.ai", capitalize_word(parts[0])),
            "Globe".to_string(),
        );
    } else if parts.len() >= 3 {
        let last_two = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        if ["com.cn", "net.cn", "org.cn", "gov.cn", "co.uk", "com.hk"].contains(&last_two.as_str())
        {
            parts[parts.len() - 3]
        } else {
            parts[0]
        }
    } else {
        parts.first().copied().unwrap_or(stripped)
    };

    let formatted = label
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(capitalize_word)
        .collect::<Vec<_>>()
        .join(" ");
    let name = if formatted.is_empty() {
        host
    } else {
        formatted
    };
    (name, "Globe".to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddWebActionResult {
    pub action: ActionConfig,
    pub created: bool,
}

fn web_url_compare_key(url: &tauri::Url) -> String {
    let scheme = url.scheme().to_lowercase();
    let host = url.host_str().unwrap_or("").to_lowercase();
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let path = if url.path() == "/" { "" } else { url.path() };
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    let fragment = url.fragment().map(|f| format!("#{f}")).unwrap_or_default();
    format!("{scheme}://{host}{port}{path}{query}{fragment}")
}

fn make_web_action_slug(host: &str, name: &str) -> String {
    let source = if !host.is_empty() { host } else { name };
    let mut slug = String::new();
    let mut prev_underscore = false;
    for ch in source.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !slug.is_empty() {
            slug.push('_');
            prev_underscore = true;
        }
        if slug.len() >= 24 {
            break;
        }
    }
    let trimmed = slug.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "site".to_string()
    } else {
        trimmed
    }
}

fn restore_url_placeholders(url: &str) -> String {
    url.replace("%7Btext%7D", "{text}")
        .replace("%7Bquery%7D", "{query}")
        .replace("%7Braw_text%7D", "{raw_text}")
}

/// 在动作列表中幂等添加或复用自定义 Web 动作，返回 `(action, created, config_changed)`
pub fn upsert_custom_web_action(
    actions: &mut Vec<ActionConfig>,
    raw_url: &str,
    name: Option<&str>,
    icon: Option<&str>,
) -> Result<(ActionConfig, bool, bool), String> {
    let parsed_url = normalize_custom_web_app_url(raw_url)?;
    let compare_key = web_url_compare_key(&parsed_url);

    if let Some(existing) = actions.iter_mut().find(|action| {
        if action.action_type != "web" {
            return false;
        }
        let Some(template) = action.url_template.as_deref() else {
            return false;
        };
        normalize_custom_web_app_url(template)
            .map(|url| web_url_compare_key(&url) == compare_key)
            .unwrap_or(false)
    }) {
        let mut changed = false;
        if !existing.enabled {
            existing.enabled = true;
            changed = true;
        }
        return Ok((existing.clone(), false, changed));
    }

    let (inferred_name, inferred_icon) = infer_web_app_metadata(&parsed_url);
    let final_name = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(inferred_name);
    let final_icon = icon
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(inferred_icon);

    let slug = make_web_action_slug(parsed_url.host_str().unwrap_or(""), &final_name);
    let base_id = format!("act_web_{slug}");
    let mut final_id = base_id.clone();
    let mut suffix = 2usize;
    while actions.iter().any(|action| action.id == final_id) {
        final_id = format!("{base_id}_{suffix}");
        suffix += 1;
    }

    let url_template = restore_url_placeholders(parsed_url.as_str());
    let has_placeholder = url_template.contains("{text}")
        || url_template.contains("{query}")
        || url_template.contains("{raw_text}");

    let new_action = ActionConfig {
        id: final_id,
        name: final_name,
        icon: final_icon,
        action_type: "web".to_string(),
        provider_id: None,
        prompt_template: None,
        url_template: Some(url_template),
        copy_to_clipboard: Some(false),
        input_selector: None,
        submit_selector: None,
        auto_submit: Some(true),
        use_url_template: if has_placeholder { Some(true) } else { None },
        enabled: true,
    };
    actions.push(new_action.clone());
    Ok((new_action, true, true))
}

/// Resolve from the actual owning window, even after the global window mode changes.
fn new_chat_target(
    config: &AppConfig,
    hub: &WebHubState,
    window_label: &str,
) -> Option<(String, tauri::Url)> {
    let action = config.actions.iter().find(|action| {
        action.action_type == "web"
            && if window_label == "web_hub" {
                hub.active_tab_id.as_deref() == Some(action.id.as_str())
            } else {
                window_label == format!("web_win_{}", sanitized_action_id(&action.id))
            }
    })?;
    let template = normalize_web_action_url(action.url_template.as_deref()?);
    let configured: tauri::Url = render_url_template(&template, "").parse().ok()?;
    if !matches!(configured.scheme(), "https" | "http") || configured.host_str().is_none() {
        return None;
    }
    let id = sanitized_action_id(&action.id);
    let label = if window_label == "web_hub" {
        format!("web_hub_tab_{id}")
    } else {
        format!("{window_label}_web")
    };
    Some((label, configured))
}

pub(crate) fn new_chat_in_window(app: &AppHandle, window: &tauri::Window) -> Result<(), String> {
    let state = app.state::<AppState>();
    // This runs on the UI thread: never wait on ConfigStore while its publisher applies native effects.
    let config = state.config.try_snapshot().ok_or("Configuration is busy")?;
    let hub = state
        .web_hub_state
        .try_lock()
        .map_err(|_| "Web Hub is busy")?
        .clone();
    let (label, configured) =
        new_chat_target(&config, &hub, window.label()).ok_or("No new chat target")?;
    let webview = app.get_webview(&label).ok_or("Webview not found")?;
    if webview.window().label() != window.label() {
        return Err("Webview belongs to another window".into());
    }
    let current = webview
        .url()
        .map_err(|_| "Could not read the website URL")?;
    if !matches!(current.scheme(), "http" | "https")
        || !is_allowed_internal_navigation(&configured.origin().ascii_serialization(), &current)
    {
        return Err("Website source changed".into());
    }
    // Cancel old input before clicking, including same-document SPA transitions.
    cancel_injection(app, &label);
    let script = super::vendors::new_chat::build_script(&current.origin().ascii_serialization());
    let app = app.clone();
    let toolbar = format!("{}_bar", window.label());
    webview
        .eval_with_callback(script, move |result| {
            let clicked = serde_json::from_str::<serde_json::Value>(&result)
                .ok()
                .and_then(|value| value.get("ok").and_then(|ok| ok.as_bool()))
                .unwrap_or(false);
            if !clicked {
                let _ = app.emit_to(&toolbar, "web-new-chat-failed", ());
            }
        })
        .map_err(|_| "Could not click new chat".into())
}

/// 提取域名的主域（例如 passport.aliyun.com -> aliyun.com）
pub fn get_registrable_domain(host: &str) -> &str {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        if parts.len() >= 3 {
            let last_two = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
            if ["com.cn", "net.cn", "org.cn", "gov.cn", "co.uk", "com.hk"]
                .contains(&last_two.as_str())
            {
                let start_idx = host.len() - parts[parts.len() - 3].len() - 1 - last_two.len();
                return &host[start_idx..];
            }
        }
        let start_idx =
            host.len() - parts[parts.len() - 2].len() - 1 - parts[parts.len() - 1].len();
        &host[start_idx..]
    } else {
        host
    }
}

/// 判断导航跳转是否应在当前 WebView 内部进行（允许重定向/认证），还是应在系统默认浏览器中打开（外部出站链接）
pub fn is_allowed_internal_navigation(initial_origin: &str, nav_url: &tauri::Url) -> bool {
    // 1. 非 HTTP/HTTPS 协议（例如 about:blank, data: 等）在内部处理
    let scheme = nav_url.scheme();
    if scheme != "http" && scheme != "https" {
        return true;
    }

    let nav_origin = nav_url.origin().ascii_serialization();
    // 2. 完全同源
    if nav_origin == initial_origin {
        return true;
    }

    let nav_host = match nav_url.host_str() {
        Some(h) => h.to_lowercase(),
        None => return true,
    };

    let initial_parsed = tauri::Url::parse(initial_origin).ok();
    let initial_host = initial_parsed
        .as_ref()
        .and_then(|u| u.host_str())
        .map(|h| h.to_lowercase())
        .unwrap_or_default();

    // 3. 同主域（例如 chat.deepseek.com 与 auth.deepseek.com）
    if !initial_host.is_empty() {
        let initial_domain = get_registrable_domain(&initial_host);
        let nav_domain = get_registrable_domain(&nav_host);
        if !initial_domain.is_empty() && initial_domain == nav_domain {
            return true;
        }
    }

    // 4. 常见 AI 官方重定向与多域名生态放行
    // 阿里 / 通义千问生态
    let is_ali_init = initial_host.contains("aliyun.com")
        || initial_host.contains("qianwen.com")
        || initial_host.contains("tongyi.cn");
    let is_ali_nav = nav_host.contains("aliyun.com")
        || nav_host.contains("qianwen.com")
        || nav_host.contains("tongyi.cn")
        || nav_host.contains("taobao.com")
        || nav_host.contains("alibaba.com");
    if is_ali_init && is_ali_nav {
        return true;
    }

    // OpenAI / ChatGPT 生态
    let is_openai_init =
        initial_host.contains("openai.com") || initial_host.contains("chatgpt.com");
    let is_openai_nav = nav_host.contains("openai.com")
        || nav_host.contains("chatgpt.com")
        || nav_host.contains("oaistatic.com")
        || nav_host.contains("auth0.com");
    if is_openai_init && is_openai_nav {
        return true;
    }

    // 字节 / 豆包生态
    let is_doubao_init = initial_host.contains("doubao.com");
    let is_doubao_nav = nav_host.contains("doubao.com")
        || nav_host.contains("volcengine.com")
        || nav_host.contains("bytedance.com");
    if is_doubao_init && is_doubao_nav {
        return true;
    }

    // Kimi / 月之暗面生态
    let is_kimi_init = initial_host.contains("kimi.com")
        || initial_host.contains("moonshot.cn")
        || initial_host.contains("kimi.ai")
        || initial_host.contains("moonshot.ai");
    let is_kimi_nav = nav_host.contains("kimi.com")
        || nav_host.contains("moonshot.cn")
        || nav_host.contains("kimi.ai")
        || nav_host.contains("moonshot.ai");
    if is_kimi_init && is_kimi_nav {
        return true;
    }

    // Duck.ai / DuckDuckGo 生态（duck.ai 与 duckduckgo.com/aichat 存在官方重定向）
    let is_duck_host = |host: &str| {
        host == "duck.ai"
            || host.ends_with(".duck.ai")
            || host == "duckduckgo.com"
            || host.ends_with(".duckduckgo.com")
    };
    if is_duck_host(&initial_host) && is_duck_host(&nav_host) {
        return true;
    }

    // 5. 身份认证与统一登录授权放行 (SSO, OAuth, CAS, Clerk, Auth0)
    if nav_host.starts_with("passport.")
        || nav_host.starts_with("auth.")
        || nav_host.starts_with("login.")
        || nav_host.starts_with("accounts.")
        || nav_host.starts_with("account.")
        || nav_host.starts_with("sso.")
        || nav_host.contains("clerk.com")
        || nav_host.contains("auth0.com")
    {
        return true;
    }

    // 6. 其他非同源外部链接在系统浏览器中打开
    false
}

/// 执行 Web 动作：根据配置以 Multi-Window 独立浮窗或 Multi-Tab Hub 统一浮窗形式调度 AI 官网
pub fn execute_web_action(
    app: &AppHandle,
    config: &AppConfig,
    action: &ActionConfig,
    text: &str,
    copy_override: Option<bool>,
    auto_submit_override: Option<bool>,
) -> Result<(), String> {
    let is_empty_text = text.trim().is_empty();

    // 1. 安全复制划选文本到剪贴板 (仅在非空文本时执行)
    let should_copy = if is_empty_text {
        false
    } else {
        copy_override.unwrap_or(false) || config.general.auto_copy_on_web_action
    };
    if should_copy {
        if let Ok(mut clipboard) = Clipboard::new() {
            let _ = clipboard.set_text(text);
        }
    }

    // 2. 提取并决定目标 URL 及注入脚本
    let raw_template = action.url_template.as_deref().unwrap_or("").trim();
    if raw_template.is_empty() {
        return Err(format!(
            "Web action '{}' has no configured URL template",
            action.name
        ));
    }

    let normalized_template = normalize_web_action_url(raw_template);
    let template = normalized_template.as_str();

    let is_url_template = template.contains("{text}")
        || template.contains("{query}")
        || template.contains("{raw_text}");
    let use_url_mode = action.use_url_template.unwrap_or(false);
    let auto_sub = auto_submit_override.unwrap_or_else(|| action.auto_submit.unwrap_or(true));

    let (target_url_str, injection_script) = if is_empty_text {
        // 1. 空文本直达模式：不注入任何 DOM 脚本与自动提交，直接直达原生官网首页
        let base_url = if is_url_template {
            render_url_template(template, "")
        } else {
            template.to_string()
        };
        (base_url, None)
    } else if is_url_template && use_url_mode && auto_sub {
        // 2. 仅在用户显式开启 use_url_template 且允许自动提交时：直接通过 URL 查询参数直达官网
        (render_url_template(template, text), None)
    } else {
        // 3. 默认统一走纯净基础 URL + 受控组件 DOM 注入模式 (支持精准聚焦、多行块引用与双击防自动发送)
        let base_url = if is_url_template {
            render_url_template(template, "")
        } else {
            template.to_string()
        };

        let adapter = get_vendor_adapter(&action.id, template);
        let script = adapter.build_injection_script(
            text,
            action.input_selector.as_deref(),
            action.submit_selector.as_deref(),
            auto_sub,
        );
        (base_url, Some(script))
    };

    let target_url: tauri::Url = target_url_str
        .parse()
        .map_err(|e| format!("Invalid target URL '{}': {}", target_url_str, e))?;

    let mode = config.general.web_window_mode.as_str();

    if mode == "tabbed" {
        execute_tabbed_hub_action(
            app,
            config,
            action,
            target_url,
            &target_url_str,
            injection_script,
            None,
        )
    } else {
        execute_multi_window_action(
            app,
            config,
            action,
            target_url,
            &target_url_str,
            injection_script,
            None,
        )
    }
}

fn show_attachment_origin_notice(webview: &tauri::Webview) {
    let theme = webview
        .state::<AppState>()
        .config
        .try_snapshot()
        .map(|config| config.general.theme)
        .unwrap_or_else(|| "system".into());
    let _ = webview.eval(&super::scripts::build_attachment_origin_notice(&theme));
}

fn eval_attachment(webview: &tauri::Webview, script: &str, origin: &str) {
    // Native guard prevents even passing file bytes to a login/foreign document.
    if webview
        .url()
        .map(|url| super::file_upload::is_attachment_destination(&url, origin))
        .unwrap_or(false)
    {
        let _ = webview.eval(script);
    } else {
        show_attachment_origin_notice(webview);
    }
}

fn site_view_readiness() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static READY: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    READY.get_or_init(Default::default)
}

fn site_view_is_ready(label: &str) -> bool {
    site_view_readiness()
        .lock()
        .map(|ready| ready.contains(label))
        .unwrap_or(false)
}

/// Track every site document, including views first opened through a text action.
fn attachment_on_page_load(
    app: &AppHandle,
    builder: WebviewBuilder<tauri::Wry>,
    label: &str,
    script: Option<String>,
    origin: Option<String>,
) -> WebviewBuilder<tauri::Wry> {
    if let Ok(mut ready) = site_view_readiness().lock() {
        ready.remove(label);
    }
    let has_attachment = script.is_some() && origin.is_some();
    let cancellation = tokio_util::sync::CancellationToken::new();
    if has_attachment {
        if let Ok(mut tasks) = app.state::<AppState>().web_injections.lock() {
            if let Some(old) = tasks.insert(label.to_string(), cancellation.clone()) {
                old.cancel();
            }
        } else {
            cancellation.cancel();
        }
    }
    let pending = std::sync::Arc::new(std::sync::Mutex::new(script.zip(origin)));
    if has_attachment {
        let expires = pending.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(60)).await;
            if let Ok(mut pending) = expires.lock() {
                *pending = None;
            };
        });
    }
    builder.on_page_load(move |webview, payload| {
        let finished = payload.event() == tauri::webview::PageLoadEvent::Finished
            && matches!(payload.url().scheme(), "http" | "https");
        if let Ok(mut ready) = site_view_readiness().lock() {
            if finished {
                ready.insert(webview.label().to_string());
            } else {
                ready.remove(webview.label());
            }
        }
        if !finished {
            return;
        }
        // Re-apply the latest committed context menu config on every document load so a reload
        // or cross-page navigation does not revert to the initial WebView creation snapshot.
        if let Some(state) = webview.try_state::<AppState>() {
            if let Some(config) = state.config.try_snapshot() {
                sync_webview_context_menu(&webview, &config);
            }
        }
        // Consume on the first completed document, including login redirects. No replay later.
        let attachment = pending.lock().ok().and_then(|mut pending| pending.take());
        if let Some((script, origin)) = attachment {
            if cancellation.is_cancelled() {
                return;
            }
            if super::file_upload::is_attachment_destination(payload.url(), &origin) {
                let _ = queue_site_injection(&webview, cancellation.clone(), script, Some(origin));
            } else {
                show_attachment_origin_notice(&webview);
            }
        }
    })
}

fn schedule_action_injection(
    webview: &tauri::Webview,
    script: &str,
    delays: &[u64],
    attachment_origin: Option<&str>,
) {
    if let Some(origin) = attachment_origin {
        if let Some(token) = register_injection(webview) {
            let _ =
                queue_site_injection(webview, token, script.to_string(), Some(origin.to_string()));
        }
    } else {
        schedule_injection(webview, script, delays);
    }
}

pub fn execute_web_file_action(
    app: &AppHandle,
    config: &AppConfig,
    action_id: &str,
    files: &[String],
) -> Result<(), String> {
    let action = super::file_upload::enabled_web_action(config, action_id)?;
    let template = normalize_web_action_url(action.url_template.as_deref().unwrap_or_default());
    let target_url_str = render_url_template(&template, "");
    let target_url: tauri::Url = target_url_str
        .parse()
        .map_err(|_| ui_text("官网地址无效", "Invalid site URL").to_string())?;
    if !matches!(target_url.scheme(), "https" | "http") || target_url.host_str().is_none() {
        return Err(ui_text(
            "官网地址必须为 HTTP 或 HTTPS",
            "The site URL must be HTTP or HTTPS",
        )
        .into());
    }
    let origin = target_url.origin().ascii_serialization();
    let sanitized_id: String = action
        .id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let content_label = if config.general.web_window_mode == "tabbed" {
        format!("web_hub_tab_{}", sanitized_id)
    } else {
        format!("web_win_{}_web", sanitized_id)
    };
    // Reject before reading bytes; evaluating into a loading document could discard the payload.
    if app.get_webview(&content_label).is_some() && !site_view_is_ready(&content_label) {
        return Err(ui_text(
            "官网正在加载，请稍后重试",
            "The site is still loading; try again later",
        )
        .into());
    }
    let attachments = super::file_upload::read_attachments(files)?;
    static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let request_id = format!(
        "file-{}",
        NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let script = super::file_upload::build_attachment_script(
        &origin,
        &attachments,
        &request_id,
        &config.general.theme,
    );
    if config.general.web_window_mode == "tabbed" {
        execute_tabbed_hub_action(
            app,
            config,
            action,
            target_url,
            &target_url_str,
            Some(script),
            Some(origin),
        )
    } else {
        execute_multi_window_action(
            app,
            config,
            action,
            target_url,
            &target_url_str,
            Some(script),
            Some(origin),
        )
    }
}

/// 恢复原始会话，不触发输入注入或自动提交。
pub fn resume_web_session(
    app: &AppHandle,
    config: &AppConfig,
    action: &ActionConfig,
    url: &str,
) -> Result<(), String> {
    let target_url = tauri::Url::parse(url).map_err(|e| e.to_string())?;
    // Exact saved conversation URL: never normalize to a homepage or inject a prompt.
    if config.general.web_window_mode == "tabbed" {
        execute_tabbed_hub_action(app, config, action, target_url, url, None, None)
    } else {
        execute_multi_window_action(app, config, action, target_url, url, None, None)
    }
}

/// 独立多窗口模式调度 (`multi_window`)
fn execute_multi_window_action(
    app: &AppHandle,
    config: &AppConfig,
    action: &ActionConfig,
    target_url: tauri::Url,
    target_url_str: &str,
    injection_script: Option<String>,
    attachment_origin: Option<String>,
) -> Result<(), String> {
    let sanitized_id: String = action
        .id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let label = format!("web_win_{}", sanitized_id);
    let content_label = format!("{}_web", label);
    let bar_label = format!("{}_bar", label);
    cancel_injection(app, &content_label);

    // 复用已存在的独立窗口
    if let Some(window) = app.get_window(&label) {
        if let Some(content_wv) = app.get_webview(&content_label) {
            if let Some(ref script) = injection_script {
                schedule_action_injection(
                    &content_wv,
                    script,
                    &[30, 300, 1000],
                    attachment_origin.as_deref(),
                );
            } else {
                content_wv.navigate(target_url).map_err(|e| e.to_string())?;
            }
        }
        let _ = window.set_title(&action.name);
        crate::web_chrome::layout_window(&window);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let (saved_w, saved_h) = config.general.web_window_size;
    let initial_width = if saved_w >= 520.0 { saved_w } else { 860.0 };
    let initial_height = if saved_h >= 400.0 { saved_h } else { 640.0 };
    let titlebar_height = if config.general.web_headless_mode {
        0.0
    } else {
        crate::web_chrome::TITLEBAR_HEIGHT
    };
    let native_chrome = crate::window_manager::ui_style_policy(&config.general.ui_style)
        .native_chrome
        && !config.general.web_headless_mode;

    let window = WindowBuilder::new(app, &label)
        .title(&action.name)
        .inner_size(initial_width, initial_height)
        .min_inner_size(520.0, 400.0)
        .resizable(true)
        .decorations(native_chrome)
        .transparent(true)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create web window: {}", e))?;

    crate::window_manager::apply_window_ui_style(
        &window,
        native_chrome,
        crate::window_manager::to_window_theme(&config.general.theme),
    );
    let icon = tauri::include_image!("icons/icon.png");
    if let Err(error) = crate::window_manager::apply_web_taskbar_identity(&window) {
        eprintln!("{error}");
    }
    let _ = window.set_icon(icon);

    let title_param = urlencoding::encode(&action.name);
    let url_param = urlencoding::encode(target_url_str);
    let bar_path = format!(
        "index.html?view=web_titlebar&label={}&title={}&url={}",
        label, title_param, url_param
    );

    let bar_builder =
        WebviewBuilder::new(&bar_label, WebviewUrl::App(bar_path.into())).transparent(true);

    let _titlebar_wv = window
        .add_child(
            bar_builder,
            tauri::LogicalPosition::new(0.0, 0.0),
            tauri::LogicalSize::new(initial_width, titlebar_height.max(1.0)),
        )
        .map_err(|e| format!("Failed to create titlebar webview: {}", e))?;

    add_web_frame(&window, &label, initial_width, initial_height)?;

    let init_script = content_init_script(config, action);
    let initial_origin = target_url.origin().ascii_serialization();
    let navigation_app = app.clone();
    let content_builder = WebviewBuilder::new(&content_label, WebviewUrl::External(target_url))
        .transparent(true)
        .zoom_hotkeys_enabled(true)
        .on_navigation(move |nav_url| {
            if intercept_menu_switch(&navigation_app, nav_url) {
                return false;
            }
            if is_allowed_internal_navigation(&initial_origin, nav_url) {
                true
            } else {
                let _ = open::that_detached(nav_url.as_str());
                false
            }
        })
        .initialization_script(&init_script);
    let content_builder = attachment_on_page_load(
        app,
        content_builder,
        &content_label,
        injection_script.clone(),
        attachment_origin.clone(),
    );

    let content_wv = window
        .add_child(
            content_builder,
            tauri::LogicalPosition::new(0.0, titlebar_height),
            tauri::LogicalSize::new(initial_width, initial_height - titlebar_height),
        )
        .map_err(|e| format!("Failed to create content webview: {}", e))?;

    if attachment_origin.is_none() {
        if let Some(script) = injection_script {
            schedule_injection(&content_wv, &script, &[800, 1800, 3500, 6000]);
        }
    }

    let window_clone = window.clone();
    let app_handle = app.clone();

    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if !window_clone.is_maximized().unwrap_or(false) {
                if let Ok(size) = window_clone.inner_size() {
                    let scale = window_clone.scale_factor().unwrap_or(1.0);
                    let w = (size.width as f64 / scale).round();
                    let h = (size.height as f64 / scale).round();
                    if w >= 520.0 && h >= 400.0 {
                        if let Some(state) = app_handle.try_state::<AppState>() {
                            let _ = state.config.commit(|config| {
                                if config.general.web_window_size == (w, h) {
                                    false
                                } else {
                                    config.general.web_window_size = (w, h);
                                    true
                                }
                            });
                        }
                    }
                }
            }
            let _ = window_clone.hide();
        }
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
            crate::web_chrome::layout_window(&window_clone);
        }
        _ => {}
    });

    crate::web_chrome::layout_window(&window);
    let _ = window.show();
    let _ = window.set_focus();

    Ok(())
}

/// 统一多标签 Hub 模式调度 (`tabbed`)
fn execute_tabbed_hub_action(
    app: &AppHandle,
    config: &AppConfig,
    action: &ActionConfig,
    target_url: tauri::Url,
    target_url_str: &str,
    injection_script: Option<String>,
    attachment_origin: Option<String>,
) -> Result<(), String> {
    let window_label = "web_hub";
    let bar_label = "web_hub_bar";
    let sanitized_id: String = action
        .id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let tab_content_label = format!("web_hub_tab_{}", sanitized_id);
    cancel_injection(app, &tab_content_label);

    let tab_info = WebHubTab {
        action_id: action.id.clone(),
        name: action.name.clone(),
        icon: action.icon.clone(),
        url: target_url_str.to_string(),
    };

    let (saved_w, saved_h) = config.general.web_window_size;
    let initial_width = if saved_w >= 520.0 { saved_w } else { 860.0 };
    let initial_height = if saved_h >= 400.0 { saved_h } else { 640.0 };
    let titlebar_height = if config.general.web_headless_mode {
        0.0
    } else {
        crate::web_chrome::TITLEBAR_HEIGHT
    };
    let native_chrome = crate::window_manager::ui_style_policy(&config.general.ui_style)
        .native_chrome
        && !config.general.web_headless_mode;

    let init_script = content_init_script(config, action);

    // 1. 如果 web_hub 窗口已存在
    if let Some(window) = app.get_window(window_label) {
        let scale = window.scale_factor().unwrap_or(1.0);
        let bar_physical_h = (titlebar_height * scale).round() as u32;
        let window_size = window.inner_size().unwrap_or(tauri::PhysicalSize::new(
            (initial_width * scale).round() as u32,
            (initial_height * scale).round() as u32,
        ));
        let content_physical_h = window_size.height.saturating_sub(bar_physical_h);

        // 检查该 Tab 的 child webview 是否已挂载
        if let Some(content_wv) = app.get_webview(&tab_content_label) {
            if let Some(ref script) = injection_script {
                schedule_action_injection(
                    &content_wv,
                    script,
                    &[30, 300, 1000],
                    attachment_origin.as_deref(),
                );
            } else {
                content_wv.navigate(target_url).map_err(|e| e.to_string())?;
            }
        } else {
            // 动态挂载新的 Tab Child Webview
            let initial_origin = target_url.origin().ascii_serialization();
            let navigation_app = app.clone();
            let content_builder =
                WebviewBuilder::new(&tab_content_label, WebviewUrl::External(target_url.clone()))
                    .transparent(true)
                    .zoom_hotkeys_enabled(true)
                    .on_navigation(move |nav_url| {
                        if intercept_menu_switch(&navigation_app, nav_url) {
                            return false;
                        }
                        if is_allowed_internal_navigation(&initial_origin, nav_url) {
                            true
                        } else {
                            let _ = open::that_detached(nav_url.as_str());
                            false
                        }
                    })
                    .initialization_script(&init_script);
            let content_builder = attachment_on_page_load(
                app,
                content_builder,
                &tab_content_label,
                injection_script.clone(),
                attachment_origin.clone(),
            );

            let new_wv = window
                .add_child(
                    content_builder,
                    tauri::LogicalPosition::new(0.0, titlebar_height),
                    tauri::LogicalSize::new(
                        window_size.width as f64 / scale,
                        content_physical_h as f64 / scale,
                    ),
                )
                .map_err(|e| format!("Failed to create tab content webview: {}", e))?;

            if attachment_origin.is_none() {
                if let Some(ref script) = injection_script {
                    schedule_injection(&new_wv, script, &[800, 1800, 3500, 6000]);
                }
            }
        }

        // 更新 AppState 中的 Hub 状态
        if let Some(state) = app.try_state::<AppState>() {
            if let Ok(mut hub_state) = state.web_hub_state.lock() {
                hub_state.add_or_activate(tab_info);
            }
            let _ = switch_web_hub_tab(app, &state, &action.id);
        }

        crate::web_chrome::layout_window(&window);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    // 2. 如果 web_hub 窗口不存在，创建新 Hub 窗口与 Tab 体系
    let window = WindowBuilder::new(app, window_label)
        .title("IOX Web Hub")
        .inner_size(initial_width, initial_height)
        .min_inner_size(520.0, 400.0)
        .resizable(true)
        .decorations(native_chrome)
        .transparent(true)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create web hub window: {}", e))?;

    crate::window_manager::apply_window_ui_style(
        &window,
        native_chrome,
        crate::window_manager::to_window_theme(&config.general.theme),
    );
    let icon = tauri::include_image!("icons/icon.png");
    if let Err(error) = crate::window_manager::apply_web_taskbar_identity(&window) {
        eprintln!("{error}");
    }
    let _ = window.set_icon(icon);

    // 构建顶部 Hub 专用多标签栏 Webview
    let bar_path = format!("index.html?view=web_titlebar&label={}", window_label);
    let bar_builder =
        WebviewBuilder::new(bar_label, WebviewUrl::App(bar_path.into())).transparent(true);

    let _titlebar_wv = window
        .add_child(
            bar_builder,
            tauri::LogicalPosition::new(0.0, 0.0),
            tauri::LogicalSize::new(initial_width, titlebar_height.max(1.0)),
        )
        .map_err(|e| format!("Failed to create hub titlebar webview: {}", e))?;

    add_web_frame(&window, window_label, initial_width, initial_height)?;

    // 构建首个 AI Tab Webview
    let initial_origin = target_url.origin().ascii_serialization();
    let navigation_app = app.clone();
    let content_builder = WebviewBuilder::new(&tab_content_label, WebviewUrl::External(target_url))
        .transparent(true)
        .zoom_hotkeys_enabled(true)
        .on_navigation(move |nav_url| {
            if intercept_menu_switch(&navigation_app, nav_url) {
                return false;
            }
            if is_allowed_internal_navigation(&initial_origin, nav_url) {
                true
            } else {
                let _ = open::that_detached(nav_url.as_str());
                false
            }
        })
        .initialization_script(&init_script);
    let content_builder = attachment_on_page_load(
        app,
        content_builder,
        &tab_content_label,
        injection_script.clone(),
        attachment_origin.clone(),
    );

    let content_wv = window
        .add_child(
            content_builder,
            tauri::LogicalPosition::new(0.0, titlebar_height),
            tauri::LogicalSize::new(initial_width, initial_height - titlebar_height),
        )
        .map_err(|e| format!("Failed to create hub initial tab content webview: {}", e))?;

    if attachment_origin.is_none() {
        if let Some(script) = injection_script {
            schedule_injection(&content_wv, &script, &[800, 1800, 3500, 6000]);
        }
    }

    // 记录 AppState 状态
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut hub_state) = state.web_hub_state.lock() {
            hub_state.add_or_activate(tab_info);
        }
        let hub_snapshot = state.web_hub_state.lock().unwrap().clone();
        let _ = app.emit("web_hub_state_changed", &hub_snapshot);
    }

    // 窗口尺寸与多 Webview 协同自适应监听
    let window_clone = window.clone();
    let app_handle = app.clone();

    window.on_window_event(move |event| match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if !window_clone.is_maximized().unwrap_or(false) {
                if let Ok(size) = window_clone.inner_size() {
                    let scale = window_clone.scale_factor().unwrap_or(1.0);
                    let w = (size.width as f64 / scale).round();
                    let h = (size.height as f64 / scale).round();
                    if w >= 520.0 && h >= 400.0 {
                        if let Some(state) = app_handle.try_state::<AppState>() {
                            let _ = state.config.commit(|config| {
                                if config.general.web_window_size == (w, h) {
                                    false
                                } else {
                                    config.general.web_window_size = (w, h);
                                    true
                                }
                            });
                        }
                    }
                }
            }
            let _ = window_clone.hide();
        }
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
            crate::web_chrome::layout_window(&window_clone);
        }
        _ => {}
    });

    crate::web_chrome::layout_window(&window);
    let _ = window.show();
    let _ = window.set_focus();

    Ok(())
}

/// 切换 Web Hub 当前激活的 Tab
pub fn switch_web_hub_tab(
    app: &AppHandle,
    state: &AppState,
    action_id: &str,
) -> Result<(), String> {
    crate::web_shortcuts::interrupt();
    let mut hub_state = state.web_hub_state.lock().map_err(|e| e.to_string())?;
    if !hub_state.tabs.iter().any(|t| t.action_id == action_id) {
        return Err(format!("Tab with action_id '{}' not found", action_id));
    }
    hub_state.active_tab_id = Some(action_id.to_string());
    drop(hub_state);

    if let Some(window) = app.get_window("web_hub") {
        crate::web_chrome::layout_window(&window);
    }

    let hub_state_snapshot = state.web_hub_state.lock().unwrap().clone();
    let _ = app.emit("web_hub_state_changed", &hub_state_snapshot);
    Ok(())
}

/// 关闭 Web Hub 中指定的 Tab
pub fn close_web_hub_tab(app: &AppHandle, state: &AppState, action_id: &str) -> Result<(), String> {
    crate::web_shortcuts::interrupt();
    let mut hub_state = state.web_hub_state.lock().map_err(|e| e.to_string())?;
    let new_active = hub_state.remove_tab(action_id);
    let is_empty = hub_state.tabs.is_empty();
    drop(hub_state);

    let sanitized_id: String = action_id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let tab_label = format!("web_hub_tab_{}", sanitized_id);
    if let Some(wv) = app.get_webview(&tab_label) {
        let _ = wv.close();
    }

    if is_empty {
        if let Some(window) = app.get_window("web_hub") {
            let _ = window.hide();
        }
    } else if let Some(ref active_id) = new_active {
        let _ = switch_web_hub_tab(app, state, active_id);
    }

    let hub_state_snapshot = state.web_hub_state.lock().unwrap().clone();
    let _ = app.emit("web_hub_state_changed", &hub_state_snapshot);
    Ok(())
}

/// 刷新 Web Hub 当前活跃 Tab
pub fn reload_web_hub_active_tab(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let active_id = {
        let hub_state = state.web_hub_state.lock().map_err(|e| e.to_string())?;
        hub_state.active_tab_id.clone()
    };
    if let Some(action_id) = active_id {
        let sanitized_id: String = action_id
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let tab_label = format!("web_hub_tab_{}", sanitized_id);
        if let Some(wv) = app.get_webview(&tab_label) {
            let _ = wv.eval("window.location.reload()");
            return Ok(());
        }
    }
    Err("No active tab to reload".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_injection_rechecks_cancellation_when_the_ui_executes_it() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        let token = tokio_util::sync::CancellationToken::new();
        let evaluated = Arc::new(AtomicBool::new(false));
        let result = evaluated.clone();
        let mut queue = Vec::new();
        queue_injection(
            token.clone(),
            |task| {
                queue.push(task);
                Ok(())
            },
            move || {
                result.store(true, Ordering::SeqCst);
            },
        )
        .unwrap();
        // The new-chat UI task cancels and navigates ahead of a previously queued eval.
        token.cancel();
        for task in queue {
            task();
        }
        assert!(!evaluated.load(Ordering::SeqCst));
    }

    #[test]
    fn queued_current_injection_waits_for_dispatch_and_evaluates_once() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        let token = tokio_util::sync::CancellationToken::new();
        let evaluated = Arc::new(AtomicUsize::new(0));
        let result = evaluated.clone();
        let mut queue = Vec::new();
        queue_injection(
            token,
            |task| {
                queue.push(task);
                Ok(())
            },
            move || {
                result.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap();
        assert_eq!(evaluated.load(Ordering::SeqCst), 0);
        for task in queue {
            task();
        }
        assert_eq!(evaluated.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn new_chat_routes_to_existing_window_or_active_hub_tab() {
        let mut config = AppConfig::default();
        let mut action = config
            .actions
            .iter()
            .find(|a| a.action_type == "web")
            .unwrap()
            .clone();
        action.id = "custom/claude".into();
        action.url_template = Some("https://claude.ai/chat/old".into());
        let mut other = action.clone();
        other.id = "other".into();
        other.url_template = Some("https://example.com/assistant?q={text}&mode=chat".into());
        config.actions = vec![action.clone(), other];
        let hub = WebHubState {
            tabs: vec![],
            active_tab_id: Some("other".into()),
        };
        let (label, url) = new_chat_target(&config, &hub, "web_win_custom_claude").unwrap();
        assert_eq!(label, "web_win_custom_claude_web");
        assert_eq!(url.as_str(), "https://claude.ai/chat/old");
        let (label, url) = new_chat_target(&config, &hub, "web_hub").unwrap();
        assert_eq!(label, "web_hub_tab_other");
        assert_eq!(url.as_str(), "https://example.com/assistant?mode=chat");
        for label in [
            "main",
            "overlay",
            "history",
            "floating_ball",
            "web_win_missing",
        ] {
            assert!(new_chat_target(&config, &hub, label).is_none());
        }
        assert!(new_chat_target(&config, &WebHubState::default(), "web_hub").is_none());
        config.actions[0].url_template = Some("javascript:alert(1)".into());
        assert!(new_chat_target(&config, &hub, "web_win_custom_claude").is_none());
    }

    #[test]
    fn test_web_hub_state_flow() {
        let mut state = WebHubState::default();
        assert!(state.tabs.is_empty());
        assert_eq!(state.active_tab_id, None);

        // 1. 添加 DeepSeek Tab
        let tab_ds = WebHubTab {
            action_id: "act_deepseek".into(),
            name: "DeepSeek".into(),
            icon: "bot".into(),
            url: "https://chat.deepseek.com".into(),
        };
        state.add_or_activate(tab_ds);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active_tab_id.as_deref(), Some("act_deepseek"));

        // 2. 添加 Kimi Tab
        let tab_kimi = WebHubTab {
            action_id: "act_kimi".into(),
            name: "Kimi".into(),
            icon: "moon".into(),
            url: "https://kimi.moonshot.cn".into(),
        };
        state.add_or_activate(tab_kimi);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.active_tab_id.as_deref(), Some("act_kimi"));

        // 3. 再次激活 DeepSeek Tab
        let tab_ds2 = WebHubTab {
            action_id: "act_deepseek".into(),
            name: "DeepSeek".into(),
            icon: "bot".into(),
            url: "https://chat.deepseek.com/a/chat/s/restored".into(),
        };
        state.add_or_activate(tab_ds2);
        assert_eq!(
            state.tabs.len(),
            2,
            "Duplicate tab should not increase count"
        );
        assert_eq!(
            state.tabs[0].url,
            "https://chat.deepseek.com/a/chat/s/restored"
        );
        assert_eq!(state.active_tab_id.as_deref(), Some("act_deepseek"));

        // 4. 关闭当前激活的 DeepSeek Tab，自动流转到 Kimi
        let next_active = state.remove_tab("act_deepseek");
        assert_eq!(next_active.as_deref(), Some("act_kimi"));
        assert_eq!(state.active_tab_id.as_deref(), Some("act_kimi"));
        assert_eq!(state.tabs.len(), 1);

        // 5. 关闭最后一个 Kimi Tab
        let next_active2 = state.remove_tab("act_kimi");
        assert_eq!(next_active2, None);
        assert_eq!(state.active_tab_id, None);
        assert!(state.tabs.is_empty());
    }

    #[test]
    fn test_normalize_web_action_url() {
        assert_eq!(
            normalize_web_action_url("https://tongyi.aliyun.com/qianwen/"),
            "https://www.qianwen.com/"
        );
        assert_eq!(
            normalize_web_action_url("https://tongyi.aliyun.com/qianwen/?q={text}"),
            "https://www.qianwen.com/"
        );
        assert_eq!(
            normalize_web_action_url("https://kimi.moonshot.cn/"),
            "https://www.kimi.com/"
        );
        assert_eq!(
            normalize_web_action_url("https://kimi.moonshot.cn/chat/"),
            "https://www.kimi.com/"
        );
        assert_eq!(
            normalize_web_action_url("https://chat.deepseek.com/"),
            "https://chat.deepseek.com/"
        );
    }

    #[test]
    fn test_is_allowed_internal_navigation() {
        // 同源导航放行
        let initial = "https://www.qianwen.com";
        let nav1: tauri::Url = "https://www.qianwen.com/chat/123".parse().unwrap();
        assert!(is_allowed_internal_navigation(initial, &nav1));

        // 阿里 / 千问跨域重定向与认证放行
        let nav_sso: tauri::Url = "https://passport.aliyun.com/login".parse().unwrap();
        assert!(is_allowed_internal_navigation(initial, &nav_sso));

        let initial_tongyi = "https://tongyi.aliyun.com";
        let nav_qw: tauri::Url = "https://www.qianwen.com/".parse().unwrap();
        assert!(is_allowed_internal_navigation(initial_tongyi, &nav_qw));

        // Kimi / Moonshot 跨域重定向放行
        let initial_kimi = "https://kimi.moonshot.cn";
        let nav_kimi_new: tauri::Url = "https://www.kimi.com/chat/".parse().unwrap();
        assert!(is_allowed_internal_navigation(initial_kimi, &nav_kimi_new));

        let initial_kimi_com = "https://www.kimi.com";
        let nav_moonshot: tauri::Url = "https://auth.moonshot.cn/login".parse().unwrap();
        assert!(is_allowed_internal_navigation(
            initial_kimi_com,
            &nav_moonshot
        ));

        // 外部无关第三方链接拦截（例如跳转到 wikipedia/github）
        let nav_ext: tauri::Url = "https://en.wikipedia.org/wiki/AI".parse().unwrap();
        assert!(!is_allowed_internal_navigation(initial, &nav_ext));

        let nav_github: tauri::Url = "https://github.com/rust-lang/rust".parse().unwrap();
        assert!(!is_allowed_internal_navigation(initial, &nav_github));

        // Duck.ai / DuckDuckGo 官方重定向互放行，严防仿冒域名绕过
        let duck_ai = "https://duck.ai";
        let ddg_chat: tauri::Url = "https://duckduckgo.com/?q=hi&ia=chat".parse().unwrap();
        assert!(is_allowed_internal_navigation(duck_ai, &ddg_chat));

        let ddg_origin = "https://duckduckgo.com";
        let duck_ai_url: tauri::Url = "https://duck.ai/chat".parse().unwrap();
        assert!(is_allowed_internal_navigation(ddg_origin, &duck_ai_url));

        let evil_duck: tauri::Url = "https://evilduck.ai/".parse().unwrap();
        assert!(!is_allowed_internal_navigation(duck_ai, &evil_duck));
        let example: tauri::Url = "https://example.com/".parse().unwrap();
        assert!(!is_allowed_internal_navigation(duck_ai, &example));
    }

    #[test]
    fn custom_web_app_url_normalization_and_validation() {
        assert_eq!(
            normalize_custom_web_app_url("duck.ai").unwrap().as_str(),
            "https://duck.ai/"
        );
        assert_eq!(
            normalize_custom_web_app_url("  https://Example.COM/chat  ")
                .unwrap()
                .as_str(),
            "https://example.com/chat"
        );
        assert_eq!(
            normalize_custom_web_app_url("localhost:3000/app")
                .unwrap()
                .as_str(),
            "http://localhost:3000/app"
        );
        assert_eq!(
            normalize_custom_web_app_url("127.0.0.1:8080")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:8080/"
        );
        assert_eq!(
            normalize_custom_web_app_url("tongyi.aliyun.com/qianwen/")
                .unwrap()
                .as_str(),
            "https://www.qianwen.com/"
        );

        for invalid in [
            "",
            "   ",
            "javascript:alert(1)",
            "file:///C:/Windows/System32",
            "data:text/html,hi",
            "mailto:test@example.com",
            "ftp://example.com/file",
            "notadomain",
        ] {
            assert!(
                normalize_custom_web_app_url(invalid).is_err(),
                "should reject {invalid}"
            );
        }
    }

    #[test]
    fn custom_web_app_metadata_inference() {
        let cases = [
            ("https://duck.ai/", ("Duck.ai", "DuckAI")),
            ("https://www.duckduckgo.com/aichat", ("Duck.ai", "DuckAI")),
            ("https://chatgpt.com/", ("ChatGPT", "OpenAI")),
            ("https://notion.so/", ("Notion", "Globe")),
            ("https://example.ai/", ("Example.ai", "Globe")),
            (
                "https://app.open-webui.example.com/",
                ("Open Webui", "Globe"),
            ),
            ("https://chat.demo.com.cn/", ("Demo", "Globe")),
            ("http://localhost:3000/", ("localhost:3000", "Globe")),
        ];
        for (raw, (expected_name, expected_icon)) in cases {
            let url: tauri::Url = raw.parse().unwrap();
            let (name, icon) = infer_web_app_metadata(&url);
            assert_eq!(name, expected_name, "name mismatch for {raw}");
            assert_eq!(icon, expected_icon, "icon mismatch for {raw}");
        }
    }

    #[test]
    fn upsert_custom_web_action_deduplicates_reenables_and_preserves_placeholders() {
        let mut actions = Vec::new();
        let (first, created, changed) =
            upsert_custom_web_action(&mut actions, "duck.ai", None, None).unwrap();
        assert!(created);
        assert!(changed);
        assert_eq!(first.id, "act_web_duck_ai");
        assert_eq!(first.name, "Duck.ai");
        assert_eq!(first.icon, "DuckAI");
        assert_eq!(first.url_template.as_deref(), Some("https://duck.ai/"));
        assert_eq!(first.use_url_template, None);
        assert!(first.enabled);

        // 重复添加相同网址（带大小写/斜杠差异）不会新建
        let (dup, created, changed) =
            upsert_custom_web_action(&mut actions, "https://DUCK.AI", Some("Other"), None).unwrap();
        assert!(!created);
        assert!(!changed);
        assert_eq!(dup.id, first.id);
        assert_eq!(actions.len(), 1);

        // 若原有动作已禁用，重新添加会自动启用
        actions[0].enabled = false;
        let (reenabled, created, changed) =
            upsert_custom_web_action(&mut actions, "https://duck.ai/", None, None).unwrap();
        assert!(!created);
        assert!(changed);
        assert!(reenabled.enabled);

        // ID 冲突时自动追加序号；含 {text} 占位符保留原文并启用 URL 模式
        let (search, created, changed) = upsert_custom_web_action(
            &mut actions,
            "https://duck.ai/?q={text}",
            Some("Duck Search"),
            None,
        )
        .unwrap();
        assert!(created);
        assert!(changed);
        assert_eq!(search.id, "act_web_duck_ai_2");
        assert_eq!(
            search.url_template.as_deref(),
            Some("https://duck.ai/?q={text}")
        );
        assert_eq!(search.use_url_template, Some(true));
    }

    #[test]
    fn menu_switch_only_accepts_the_reserved_endpoint() {
        let url: tauri::Url = format!(
            "{}{}",
            super::super::scripts::CONTEXT_MENU_SWITCH_PREFIX,
            "act_web_kimi"
        )
        .parse()
        .unwrap();
        assert_eq!(menu_switch_action_id(&url).as_deref(), Some("act_web_kimi"));

        for other in [
            "https://example.com/switch-ai?action=act_web_kimi",
            "http://iox.local/switch-ai?action=act_web_kimi",
            "https://iox.local/other?action=act_web_kimi",
            "https://iox.local/switch-ai",
        ] {
            let url: tauri::Url = other.parse().unwrap();
            assert_eq!(menu_switch_action_id(&url), None, "{other}");
        }

        let with_text: tauri::Url =
            "https://iox.local/switch-ai?action=act_web_kimi&text=hello%20world"
                .parse()
                .unwrap();
        assert_eq!(
            menu_switch_payload(&with_text),
            Some(("act_web_kimi".to_string(), "hello world".to_string()))
        );
    }

    #[test]
    fn context_menu_refresh_ignores_geometry_only_commits() {
        let previous = AppConfig::default_for_language("zh");
        let mut resized = previous.clone();
        resized.general.web_window_size = (900.0, 700.0);
        assert!(!context_menu_config_changed(&previous, &resized));

        let mut toggled = previous.clone();
        toggled.general.web_context_menu = !previous.general.web_context_menu;
        assert!(context_menu_config_changed(&previous, &toggled));

        let mut renamed = previous.clone();
        if let Some(action) = renamed
            .actions
            .iter_mut()
            .find(|action| action.action_type == "web")
        {
            action.name = "Renamed".into();
        }
        assert!(context_menu_config_changed(&previous, &renamed));

        let mut reiconed = previous.clone();
        if let Some(action) = reiconed
            .actions
            .iter_mut()
            .find(|action| action.action_type == "web")
        {
            action.icon = "Claude".into();
        }
        assert!(context_menu_config_changed(&previous, &reiconed));
    }

    #[test]
    fn content_labels_map_back_to_sanitized_action_slugs() {
        assert_eq!(
            content_action_slug("web_win_act_web_kimi_web"),
            Some("act_web_kimi")
        );
        assert_eq!(
            content_action_slug("web_hub_tab_act_web_kimi"),
            Some("act_web_kimi")
        );
        assert_eq!(content_action_slug("web_win_alpha_bar"), None);
        assert_eq!(content_action_slug("main"), None);
        assert_eq!(sanitized_action_id("act:web/kimi"), "act_web_kimi");
    }
}
