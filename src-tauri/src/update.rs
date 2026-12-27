//! 基于 Tauri Updater 与 GitHub Release 的更新检测、下载与安装。
//!
//! 自动检查是尽力而为的后台任务：网络、限流或响应解析失败时只返回 `unavailable`，
//! 不阻塞启动、不弹错误通知，也不会覆盖上一次成功的结果。
//! - 若配置了有效的 minisign 公钥，优先通过 `tauri-plugin-updater` 拉取 `latest.json`：
//!   仅 NSIS 安装版 (`installed`) 标记 `installable = true` 并支持应用内签名下载与安装；
//!   便携版 (`portable`) 与开发构建 (`debug`) 自动降级为发布页手动下载。
//! - 若公钥为空、清单缺失或 updater 不可达，自动回退到 GitHub Releases API 检测。

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;
use tokio_util::sync::CancellationToken;

use crate::AppState;

const RELEASES_API: &str = "https://api.github.com/repos/AimAI-Labs/iox/releases/latest";
const RELEASE_PAGE_URL: &str = "https://github.com/AimAI-Labs/iox/releases";
const RELEASE_TAG_URL_PREFIX: &str = "https://github.com/AimAI-Labs/iox/releases/tag/v";
const ALLOWED_RELEASE_URL_PREFIX: &str = "https://github.com/AimAI-Labs/iox/";
const STARTUP_DELAY: Duration = Duration::from_secs(10);
const CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
const UPDATER_CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// `UpdaterBuilder::timeout` 会同时作用于下载阶段，因此不能复用检查阶段的短超时。
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const PROGRESS_THROTTLE: Duration = Duration::from_millis(100);
const INSTALL_RENDER_DELAY: Duration = Duration::from_millis(150);
const MAX_RELEASE_NOTES_CHARS: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    Installed,
    Portable,
    Debug,
}

impl InstallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Portable => "portable",
            Self::Debug => "debug",
        }
    }
}

/// `state` 取值：
/// - `available`：远端版本更高；
/// - `current`：已是最新；
/// - `unknown`：请求成功但 tag 不是可比较的版本号，保留发布页链接；
/// - `unavailable`：请求失败，仅用于手动检查的即时反馈，不写入缓存。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub state: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub published_at: Option<String>,
    pub checked_at: u64,
    pub installable: bool,
    pub install_kind: String,
    pub release_notes: Option<String>,
}

/// 应用内下载与安装进度，由 `update_progress` 事件与 `get_update_progress` 命令共用。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub phase: String,
    pub version: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub error_code: Option<String>,
}

impl UpdateProgress {
    fn idle() -> Self {
        Self {
            phase: "idle".to_string(),
            version: None,
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            error_code: None,
        }
    }

    fn downloading(
        version: Option<String>,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    ) -> Self {
        Self {
            phase: "downloading".to_string(),
            version,
            downloaded_bytes,
            total_bytes,
            percent: calculate_percent(downloaded_bytes, total_bytes),
            error_code: None,
        }
    }

    fn installing(
        version: Option<String>,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    ) -> Self {
        Self {
            phase: "installing".to_string(),
            version,
            downloaded_bytes,
            total_bytes,
            percent: Some(100),
            error_code: None,
        }
    }

    fn canceled(version: Option<String>) -> Self {
        Self {
            phase: "canceled".to_string(),
            version,
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            error_code: None,
        }
    }

    fn failed(version: Option<String>, error_code: &str) -> Self {
        Self {
            phase: "failed".to_string(),
            version,
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            error_code: Some(error_code.to_string()),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
}

static LAST_STATUS: Mutex<Option<UpdateStatus>> = Mutex::new(None);
static LAST_PROGRESS: OnceLock<Mutex<UpdateProgress>> = OnceLock::new();
static PENDING_UPDATE: Mutex<Option<tauri_plugin_updater::Update>> = Mutex::new(None);
static ACTIVE_DOWNLOAD_CANCEL: Mutex<Option<CancellationToken>> = Mutex::new(None);

fn progress_store() -> &'static Mutex<UpdateProgress> {
    LAST_PROGRESS.get_or_init(|| Mutex::new(UpdateProgress::idle()))
}

fn check_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn wake_signal() -> &'static tokio::sync::Notify {
    static WAKE: OnceLock<tokio::sync::Notify> = OnceLock::new();
    WAKE.get_or_init(tokio::sync::Notify::new)
}

/// 保证任意退出路径（包括错误返回）都释放活跃下载占位。
struct DownloadGuard;

impl Drop for DownloadGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE_DOWNLOAD_CANCEL.lock() {
            *active = None;
        }
    }
}

/// 配置里打开自动检查时立即唤醒后台循环，而不是等满 12 小时。
pub fn wake() {
    wake_signal().notify_one();
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn strip_v_prefix(value: &str) -> &str {
    let trimmed = value.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
}

fn parse_semver(value: &str) -> Option<(u64, u64, u64, Option<&str>)> {
    let trimmed = strip_v_prefix(value);
    let without_build = trimmed.split('+').next()?;
    let (core, prerelease) = match without_build.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => (core, Some(pre)),
        Some(_) => return None,
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, prerelease))
}

/// Accept `v1.2.3`, `1.2`, `1.2.3-beta.1` and ignore build metadata.
fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    parse_semver(value).map(|(major, minor, patch, _)| (major, minor, patch))
}

fn compare_prerelease(left: &str, right: &str) -> std::cmp::Ordering {
    for (l, r) in left.split('.').zip(right.split('.')) {
        if l == r {
            continue;
        }
        let ord = match (l.parse::<u64>(), r.parse::<u64>()) {
            (Ok(ln), Ok(rn)) => ln.cmp(&rn),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => l.cmp(r),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    left.split('.').count().cmp(&right.split('.').count())
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some((l_maj, l_min, l_pat, l_pre)), Some((c_maj, c_min, c_pat, c_pre))) => {
            match (l_maj, l_min, l_pat).cmp(&(c_maj, c_min, c_pat)) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => match (l_pre, c_pre) {
                    (None, Some(_)) => true,
                    (Some(_), None) | (None, None) => false,
                    (Some(lp), Some(cp)) => {
                        compare_prerelease(lp, cp) == std::cmp::Ordering::Greater
                    }
                },
            }
        }
        _ => false,
    }
}

fn sanitize_release_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with(ALLOWED_RELEASE_URL_PREFIX) {
        trimmed.to_string()
    } else {
        RELEASE_PAGE_URL.to_string()
    }
}

fn sanitize_release_notes(notes: Option<&str>) -> Option<String> {
    let trimmed = notes?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let truncated: String = trimmed.chars().take(MAX_RELEASE_NOTES_CHARS).collect();
    Some(truncated)
}

/// 区分开发构建、NSIS 安装版（同目录含 `uninstall.exe`）与便携版。
fn detect_install_kind(exe_path: Option<&Path>, is_debug: bool) -> InstallKind {
    if is_debug {
        return InstallKind::Debug;
    }
    let has_uninstaller = exe_path
        .and_then(Path::parent)
        .is_some_and(|dir| dir.join("uninstall.exe").is_file());
    if has_uninstaller {
        InstallKind::Installed
    } else {
        InstallKind::Portable
    }
}

fn current_install_kind() -> InstallKind {
    let exe = std::env::current_exe().ok();
    detect_install_kind(exe.as_deref(), cfg!(debug_assertions))
}

/// 校验配置里的 minisign 公钥是否为非空、可解码且符合 Tauri 生成格式的内容。
fn has_valid_updater_pubkey(pubkey: Option<&str>) -> bool {
    let Some(raw) = pubkey.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(raw) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&decoded) else {
        return false;
    };
    let mut lines = text.lines().map(str::trim);
    let Some(first) = lines.next() else {
        return false;
    };
    let Some(second) = lines.next() else {
        return false;
    };
    first.starts_with("untrusted comment:") && !second.is_empty()
}

fn read_updater_pubkey(app: &AppHandle) -> Option<&str> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(|value| value.as_str())
}

fn is_updater_configured(app: &AppHandle) -> bool {
    has_valid_updater_pubkey(read_updater_pubkey(app))
}

fn calculate_percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|value| *value > 0)?;
    let clamped = downloaded.min(total);
    let percent = u128::from(clamped) * 100 / u128::from(total);
    Some(percent.min(100) as u8)
}

fn map_updater_error(error: &tauri_plugin_updater::Error) -> &'static str {
    use tauri_plugin_updater::Error;
    match error {
        Error::Reqwest(err) if err.is_timeout() => "timeout",
        Error::Reqwest(_) | Error::Network(_) | Error::ReleaseNotFound => "network",
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => "signature",
        Error::Io(_)
        | Error::Extract(_)
        | Error::BinaryNotFoundInArchive
        | Error::InvalidUpdaterFormat
        | Error::PackageInstallFailed
        | Error::TempDirNotFound => "install_failed",
        _ => "unknown",
    }
}

fn map_install_error(error: &tauri_plugin_updater::Error) -> &'static str {
    match map_updater_error(error) {
        "signature" => "signature",
        _ => "install_failed",
    }
}

fn status(
    state: &str,
    current: &str,
    latest_version: Option<String>,
    release_url: Option<String>,
    published_at: Option<String>,
    installable: bool,
    install_kind: InstallKind,
    release_notes: Option<String>,
) -> UpdateStatus {
    UpdateStatus {
        state: state.into(),
        current_version: current.to_string(),
        latest_version,
        release_url,
        published_at,
        checked_at: now_secs(),
        installable,
        install_kind: install_kind.as_str().to_string(),
        release_notes,
    }
}

fn unavailable(current: &str, install_kind: InstallKind) -> UpdateStatus {
    status(
        "unavailable",
        current,
        None,
        Some(RELEASE_PAGE_URL.to_string()),
        None,
        false,
        install_kind,
        None,
    )
}

fn store_pending_update(update: Option<tauri_plugin_updater::Update>) {
    if let Ok(mut pending) = PENDING_UPDATE.lock() {
        *pending = update;
    }
}

fn take_pending_update() -> Option<tauri_plugin_updater::Update> {
    PENDING_UPDATE.lock().ok().and_then(|mut slot| slot.take())
}

fn set_progress(app: &AppHandle, progress: UpdateProgress) {
    if let Ok(mut stored) = progress_store().lock() {
        *stored = progress.clone();
    }
    let _ = app.emit("update_progress", &progress);
}

fn reset_terminal_progress(app: &AppHandle) {
    let next = {
        let Ok(mut stored) = progress_store().lock() else {
            return;
        };
        if matches!(stored.phase.as_str(), "failed" | "canceled") {
            let idle = UpdateProgress::idle();
            *stored = idle.clone();
            Some(idle)
        } else {
            None
        }
    };
    if let Some(progress) = next {
        let _ = app.emit("update_progress", &progress);
    }
}

async fn check_via_updater(
    app: &AppHandle,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|_| "updater build failed".to_string())?;
    match tokio::time::timeout(UPDATER_CHECK_TIMEOUT, updater.check()).await {
        Ok(Ok(update)) => Ok(update),
        Ok(Err(error)) => Err(map_updater_error(&error).to_string()),
        Err(_) => Err("timeout".to_string()),
    }
}

async fn latest_release() -> Result<Release, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .connect_timeout(Duration::from_secs(4))
        .user_agent(concat!("IOX/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "update client unavailable".to_string())?;
    let response = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|_| "update request failed".to_string())?;
    if !response.status().is_success() {
        // Only the status line is kept; response bodies are never surfaced or logged.
        return Err(format!("github status {}", response.status().as_u16()));
    }
    response
        .json::<Release>()
        .await
        .map_err(|_| "update response invalid".to_string())
}

async fn resolve_fallback(current: &str, install_kind: InstallKind) -> UpdateStatus {
    store_pending_update(None);
    let release = match latest_release().await {
        Ok(release) => release,
        Err(reason) => {
            eprintln!("Update check unavailable: {reason}");
            return unavailable(current, install_kind);
        }
    };
    if release.draft || release.prerelease {
        return unavailable(current, install_kind);
    }

    let latest = release.tag_name.trim();
    let link = Some(sanitize_release_url(&release.html_url));
    let published = release.published_at;
    if parse_version(latest).is_none() {
        // A tag such as `nightly` must not be reported as "up to date".
        return status(
            "unknown",
            current,
            Some(latest.to_string()),
            link,
            published,
            false,
            install_kind,
            None,
        );
    }
    let available = is_newer(latest, current);
    let version = strip_v_prefix(latest).to_string();
    status(
        if available { "available" } else { "current" },
        current,
        Some(version),
        link,
        published,
        false,
        install_kind,
        None,
    )
}

async fn resolve_with_app(app: &AppHandle, current: &str) -> UpdateStatus {
    let install_kind = current_install_kind();

    if is_updater_configured(app) {
        match check_via_updater(app).await {
            Ok(Some(update)) => {
                let version = strip_v_prefix(&update.version).to_string();
                let link = Some(sanitize_release_url(&format!(
                    "{RELEASE_TAG_URL_PREFIX}{version}"
                )));
                let published = update
                    .raw_json
                    .get("pub_date")
                    .and_then(|value| value.as_str())
                    .map(str::to_string);
                let notes = sanitize_release_notes(update.body.as_deref());
                let installable = install_kind == InstallKind::Installed;
                store_pending_update(if installable { Some(update) } else { None });
                return status(
                    "available",
                    current,
                    Some(version),
                    link,
                    published,
                    installable,
                    install_kind,
                    notes,
                );
            }
            Ok(None) => {
                store_pending_update(None);
                return status(
                    "current",
                    current,
                    Some(current.to_string()),
                    None,
                    None,
                    false,
                    install_kind,
                    None,
                );
            }
            Err(reason) => {
                eprintln!("Updater check fallback: {reason}");
            }
        }
    }

    resolve_fallback(current, install_kind).await
}

fn cached() -> Option<UpdateStatus> {
    LAST_STATUS.lock().ok().and_then(|cached| cached.clone())
}

/// 只缓存成功的检查结果；瞬时失败保留上一次可用状态，避免徽标闪回消失。
/// 同时拒绝迟到的旧结果覆盖较新的检查。
fn should_replace(cached: Option<&UpdateStatus>, next: &UpdateStatus) -> bool {
    next.state != "unavailable" && cached.is_none_or(|old| old.checked_at <= next.checked_at)
}

fn store(status: &UpdateStatus) {
    let Ok(mut cached) = LAST_STATUS.lock() else {
        return;
    };
    if should_replace(cached.as_ref(), status) {
        *cached = Some(status.clone());
    }
}

async fn check_once(app: &AppHandle, emit: bool) -> UpdateStatus {
    let _guard = check_lock().lock().await;
    let current = app.package_info().version.to_string();
    let status = resolve_with_app(app, &current).await;
    store(&status);
    if status.state != "unavailable" {
        reset_terminal_progress(app);
        if emit {
            let _ = app.emit("update_status", &status);
        }
    }
    status
}

/// 手动检查；失败时返回降级状态而不是错误，前端可展示“暂时无法检查”。
#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> UpdateStatus {
    check_once(&app, true).await
}

/// 设置页首帧读取缓存，避免每次打开设置都请求 GitHub。
#[tauri::command]
pub fn get_update_status() -> Option<UpdateStatus> {
    cached()
}

/// 设置页重新挂载时恢复当前下载/安装状态。
#[tauri::command]
pub fn get_update_progress() -> UpdateProgress {
    progress_store()
        .lock()
        .map(|stored| stored.clone())
        .unwrap_or_else(|_| UpdateProgress::idle())
}

/// 下载并安装已检测到的签名更新包；仅允许设置窗口与 NSIS 安装版调用。
#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    webview: tauri::Webview,
) -> Result<(), String> {
    if webview.label() != "main" {
        return Err("forbidden".to_string());
    }
    if current_install_kind() != InstallKind::Installed {
        set_progress(&app, UpdateProgress::failed(None, "not_installable"));
        return Err("not_installable".to_string());
    }

    let cancel_token = {
        let mut active = ACTIVE_DOWNLOAD_CANCEL
            .lock()
            .map_err(|_| "unknown".to_string())?;
        if active.is_some() {
            return Err("busy".to_string());
        }
        let token = CancellationToken::new();
        *active = Some(token.clone());
        token
    };
    let _guard = DownloadGuard;

    let update = match take_pending_update() {
        Some(update) => update,
        None => {
            if !is_updater_configured(&app) {
                set_progress(&app, UpdateProgress::failed(None, "no_update"));
                return Err("no_update".to_string());
            }
            match check_via_updater(&app).await {
                Ok(Some(update)) => update,
                Ok(None) => {
                    set_progress(&app, UpdateProgress::failed(None, "no_update"));
                    return Err("no_update".to_string());
                }
                Err(code) => {
                    set_progress(&app, UpdateProgress::failed(None, &code));
                    return Err(code);
                }
            }
        }
    };

    let version = strip_v_prefix(&update.version).to_string();
    set_progress(
        &app,
        UpdateProgress::downloading(Some(version.clone()), 0, None),
    );

    let app_for_chunk = app.clone();
    let version_for_chunk = version.clone();
    let downloaded_shared = Arc::new(AtomicU64::new(0));
    let total_shared = Arc::new(AtomicU64::new(0));
    let downloaded_for_chunk = Arc::clone(&downloaded_shared);
    let total_for_chunk = Arc::clone(&total_shared);
    let mut last_percent: Option<u8> = Some(0);
    let mut last_emit = Instant::now();

    let app_for_finish = app.clone();
    let version_for_finish = version.clone();
    let downloaded_for_finish = Arc::clone(&downloaded_shared);
    let total_for_finish = Arc::clone(&total_shared);

    let download_result = tokio::select! {
        _ = cancel_token.cancelled() => None,
        result = update.download(
            move |chunk_length, content_length| {
                let downloaded = downloaded_for_chunk
                    .fetch_add(chunk_length as u64, Ordering::Relaxed)
                    .saturating_add(chunk_length as u64);
                let total = match content_length {
                    Some(value) if value > 0 => {
                        total_for_chunk.store(value, Ordering::Relaxed);
                        Some(value)
                    }
                    _ => match total_for_chunk.load(Ordering::Relaxed) {
                        0 => None,
                        value => Some(value),
                    },
                };
                let percent = calculate_percent(downloaded, total);
                let should_emit = last_emit.elapsed() >= PROGRESS_THROTTLE
                    || (percent.is_some() && percent != last_percent);
                if should_emit {
                    last_emit = Instant::now();
                    last_percent = percent;
                    set_progress(
                        &app_for_chunk,
                        UpdateProgress::downloading(
                            Some(version_for_chunk.clone()),
                            downloaded,
                            total,
                        ),
                    );
                }
            },
            move || {
                let final_downloaded = downloaded_for_finish.load(Ordering::Relaxed);
                let stored_total = total_for_finish.load(Ordering::Relaxed);
                let total = if stored_total == 0 {
                    Some(final_downloaded)
                } else {
                    Some(stored_total.max(final_downloaded))
                };
                set_progress(
                    &app_for_finish,
                    UpdateProgress::downloading(
                        Some(version_for_finish.clone()),
                        final_downloaded,
                        total,
                    ),
                );
            },
        ) => Some(result),
    };

    let bytes = match download_result {
        None => {
            store_pending_update(Some(update));
            set_progress(&app, UpdateProgress::canceled(Some(version)));
            return Ok(());
        }
        Some(Ok(bytes)) => bytes,
        Some(Err(error)) => {
            let code = map_updater_error(&error);
            if code != "signature" {
                store_pending_update(Some(update));
            }
            set_progress(&app, UpdateProgress::failed(Some(version), code));
            return Err(code.to_string());
        }
    };

    let size = bytes.len() as u64;
    set_progress(
        &app,
        UpdateProgress::installing(Some(version.clone()), size, Some(size)),
    );
    // 给设置页短暂渲染窗口，避免 Windows 下立即 exit(0) 让用户看不到安装态反馈。
    tokio::time::sleep(INSTALL_RENDER_DELAY).await;

    if let Err(error) = update.install(bytes) {
        let code = map_install_error(&error);
        if code != "signature" {
            store_pending_update(Some(update));
        }
        set_progress(&app, UpdateProgress::failed(Some(version), code));
        return Err(code.to_string());
    }

    Ok(())
}

/// 取消当前进行中的更新下载；仅允许设置窗口调用。
#[tauri::command]
pub fn cancel_update_download(webview: tauri::Webview) -> Result<bool, String> {
    if webview.label() != "main" {
        return Err("forbidden".to_string());
    }
    let token = ACTIVE_DOWNLOAD_CANCEL
        .lock()
        .map_err(|_| "unknown".to_string())?
        .clone();
    if let Some(token) = token {
        token.cancel();
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn spawn_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        loop {
            let enabled = app
                .state::<AppState>()
                .config
                .try_snapshot()
                .map(|config| config.general.auto_check_update)
                .unwrap_or(true);
            if enabled {
                check_once(&app, true).await;
            }
            tokio::select! {
                _ = wake_signal().notified() => {}
                _ = tokio::time::sleep(CHECK_INTERVAL) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_tags_with_optional_prefix_and_suffix() {
        assert_eq!(parse_version("v0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2.3+build.7"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.3-"), None);
        assert_eq!(parse_version("nightly"), None);
        assert_eq!(parse_version("v"), None);
    }

    #[test]
    fn only_newer_versions_offer_an_update() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("0.2.0", "0.2.0-beta.1"));
        assert!(is_newer("0.2.0-beta.2", "0.2.0-beta.1"));
        assert!(!is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("latest", "0.1.0"));
        assert!(!is_newer("0.2.0", "unknown"));
    }

    #[test]
    fn sanitizes_release_url_to_official_repo() {
        assert_eq!(
            sanitize_release_url("https://github.com/AimAI-Labs/iox/releases/tag/v0.2.0"),
            "https://github.com/AimAI-Labs/iox/releases/tag/v0.2.0"
        );
        assert_eq!(
            sanitize_release_url("https://evil.example.com/iox"),
            RELEASE_PAGE_URL
        );
    }

    #[test]
    fn only_successful_and_newer_results_replace_the_cache() {
        let mut older = status(
            "current",
            "0.1.0",
            Some("0.1.0".into()),
            None,
            None,
            false,
            InstallKind::Portable,
            None,
        );
        older.checked_at = 10;
        let mut newer = status(
            "available",
            "0.1.0",
            Some("0.2.0".into()),
            None,
            None,
            true,
            InstallKind::Installed,
            None,
        );
        newer.checked_at = 20;

        assert!(should_replace(None, &older));
        assert!(should_replace(Some(&older), &newer));
        assert!(!should_replace(Some(&newer), &older));
        assert!(!should_replace(
            Some(&older),
            &unavailable("0.1.0", InstallKind::Portable)
        ));
    }

    #[test]
    fn detects_debug_installed_and_portable_layouts() {
        assert_eq!(detect_install_kind(None, true), InstallKind::Debug);
        assert_eq!(detect_install_kind(None, false), InstallKind::Portable);

        let base = std::env::temp_dir().join(format!("iox-update-test-{}", std::process::id()));
        let installed_dir = base.join("installed");
        let portable_dir = base.join("portable");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&installed_dir).unwrap();
        std::fs::create_dir_all(&portable_dir).unwrap();
        std::fs::write(installed_dir.join("uninstall.exe"), b"").unwrap();

        let installed_exe = installed_dir.join("iox.exe");
        let portable_exe = portable_dir.join("iox.exe");
        assert_eq!(
            detect_install_kind(Some(&installed_exe), false),
            InstallKind::Installed
        );
        assert_eq!(
            detect_install_kind(Some(&installed_exe), true),
            InstallKind::Debug
        );
        assert_eq!(
            detect_install_kind(Some(&portable_exe), false),
            InstallKind::Portable
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn validates_minisign_pubkey_content() {
        assert!(!has_valid_updater_pubkey(None));
        assert!(!has_valid_updater_pubkey(Some("")));
        assert!(!has_valid_updater_pubkey(Some("   ")));
        assert!(!has_valid_updater_pubkey(Some("not-base64!!!")));

        let wrong_format = base64::engine::general_purpose::STANDARD.encode("just some text");
        assert!(!has_valid_updater_pubkey(Some(&wrong_format)));

        let missing_key =
            base64::engine::general_purpose::STANDARD.encode("untrusted comment: minisign key\n");
        assert!(!has_valid_updater_pubkey(Some(&missing_key)));

        let valid = base64::engine::general_purpose::STANDARD
            .encode("untrusted comment: minisign public key\nRWTexamplePublicKeyMaterial\n");
        assert!(has_valid_updater_pubkey(Some(&valid)));
    }

    #[test]
    fn calculates_clamped_download_percent() {
        assert_eq!(calculate_percent(0, None), None);
        assert_eq!(calculate_percent(10, Some(0)), None);
        assert_eq!(calculate_percent(0, Some(100)), Some(0));
        assert_eq!(calculate_percent(42, Some(100)), Some(42));
        assert_eq!(calculate_percent(150, Some(100)), Some(100));
    }

    #[test]
    fn maps_updater_errors_without_exposing_raw_details() {
        assert_eq!(
            map_updater_error(&tauri_plugin_updater::Error::Network("secret".into())),
            "network"
        );
        assert_eq!(
            map_updater_error(&tauri_plugin_updater::Error::ReleaseNotFound),
            "network"
        );
        assert_eq!(
            map_updater_error(&tauri_plugin_updater::Error::MissingSignedVersion),
            "signature"
        );
        assert_eq!(
            map_updater_error(&tauri_plugin_updater::Error::InvalidUpdaterFormat),
            "install_failed"
        );
        assert_eq!(
            map_install_error(&tauri_plugin_updater::Error::Network("secret".into())),
            "install_failed"
        );
        assert_eq!(
            map_install_error(&tauri_plugin_updater::Error::MissingSignedVersion),
            "signature"
        );
    }

    #[test]
    fn sanitizes_and_truncates_release_notes() {
        assert_eq!(sanitize_release_notes(None), None);
        assert_eq!(sanitize_release_notes(Some("   ")), None);
        let long = "a".repeat(MAX_RELEASE_NOTES_CHARS + 50);
        let sanitized = sanitize_release_notes(Some(&long)).unwrap();
        assert_eq!(sanitized.chars().count(), MAX_RELEASE_NOTES_CHARS);
    }
}
