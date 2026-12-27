use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{Emitter, Manager};

use crate::window_manager::{WebCardFrame, WebToolbarRegion};
use crate::AppState;

pub const TITLEBAR_HEIGHT: f64 = 38.0;
/// Card border drawn by the local chrome, in logical pixels.
const CARD_BORDER: f64 = 2.0;
const MENU_BUTTON_SIZE: f64 = 44.0;
const MENU_MARGIN: f64 = 12.0;
const MENU_MIN_OPEN_HEIGHT: f64 = 160.0;
const BAR_LONG: f64 = 128.0;
const BAR_MIN: f64 = 88.0;
const BAR_MAX: f64 = 720.0;
const BAR_ROW: f64 = 54.0;
const BAR_THICKNESS: f64 = 20.0;
const BAR_BEVEL: f64 = 16.0;
const BAR_EDGE_INSET: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DockEdge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BarAnchor {
    edge: DockEdge,
    /// 沿贴边方向的中心相对比例 [0.0, 1.0]，默认 0.5（居中），窗口缩放与最大化时保持相对位置。
    ratio: f64,
    length: f64,
}

impl Default for BarAnchor {
    fn default() -> Self {
        Self {
            edge: DockEdge::Top,
            ratio: 0.5,
            length: BAR_LONG,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuLayout {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub expanded: bool,
    pub wheel: bool,
    pub button_x: f64,
    pub button_y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dock: Option<DockEdge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bar_panel: Option<BarPanel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct BarPanel {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    upward: bool,
    tabs: bool,
}

#[derive(Clone, Copy, serde::Deserialize)]
pub struct BarChange {
    resize: Option<BarResize>,
    tabs: Option<bool>,
}

#[derive(Clone, Copy, serde::Deserialize)]
struct BarResize {
    start: bool,
    length: f64,
}

fn content_layout(height: u32, scale: f64, headless: bool) -> (u32, u32) {
    let top = if headless {
        0
    } else {
        (TITLEBAR_HEIGHT * scale).round() as u32
    };
    (top, height.saturating_sub(top))
}

fn calculate_menu_layout_with_width(
    viewport: (f64, f64),
    previous: Option<MenuLayout>,
    expanded: Option<bool>,
    wheel: Option<bool>,
    position: Option<(f64, f64)>,
    hub: bool,
    reflow: bool,
    canvas_width: f64,
) -> Result<MenuLayout, String> {
    if !viewport.0.is_finite() || !viewport.1.is_finite() {
        return Err("Invalid menu viewport".into());
    }
    if position.is_some_and(|(x, y)| !x.is_finite() || !y.is_finite()) {
        return Err("Invalid menu position".into());
    }
    let wheel =
        wheel.unwrap_or_else(|| expanded.is_none() && previous.is_some_and(|layout| layout.wheel));
    let expanded = !wheel && expanded.unwrap_or(previous.is_some_and(|layout| layout.expanded));
    // Button and hover modes share the native canvas; in bar mode the canvas itself is the bar.
    let width = canvas_width;
    let height = if expanded {
        if hub {
            560.0
        } else {
            360.0
        }
    } else {
        280.0
    };
    let width = f64::min(width, (viewport.0 - MENU_MARGIN * 2.0).max(1.0));
    let mut height = f64::min(height, (viewport.1 - MENU_MARGIN * 2.0).max(1.0));
    let mut anchor = previous.map_or(
        (viewport.0 - MENU_BUTTON_SIZE - MENU_MARGIN, MENU_MARGIN),
        |old| (old.x + old.button_x, old.y + old.button_y),
    );
    if !expanded && !wheel {
        if let Some(button_position) = position {
            // Collapsed dragging still receives the button's coordinates, not canvas bounds.
            anchor = button_position;
        }
    }
    let mut upward = previous.is_some_and(|old| old.expanded && old.button_y > 0.0);
    if expanded {
        if let Some(old) = previous.filter(|old| old.expanded && !reflow) {
            // Keep an open panel's size stable while its header is dragged or queried.
            height = height.min(old.height);
        }
        if position.is_none() {
            let button_height = MENU_BUTTON_SIZE.min(height);
            let min_anchor_y = MENU_MARGIN.min((viewport.1 - button_height).max(0.0));
            anchor.1 = anchor.1.clamp(
                min_anchor_y,
                (viewport.1 - MENU_MARGIN - button_height).max(min_anchor_y),
            );
            let below = (viewport.1 - MENU_MARGIN - anchor.1).max(1.0);
            let above = (anchor.1 + button_height - MENU_MARGIN).max(1.0);
            let (available, opposite) = if upward {
                (above, below)
            } else {
                (below, above)
            };
            // Prefer opening below; reflow may switch sides to restore useful list space.
            if opposite > available
                && (available < MENU_MIN_OPEN_HEIGHT || (reflow && available < height))
            {
                upward = !upward;
            }
            height = height.min(if upward { above } else { below });
        }
    }
    let max_button_x = (width - MENU_BUTTON_SIZE).max(0.0);
    let max_button_y = (height - MENU_BUTTON_SIZE).max(0.0);
    if !expanded && position.is_none() {
        if let Some(old) = previous.filter(|old| {
            !old.expanded
                && old.width == width
                && old.height == height
                && old.x >= 0.0
                && old.y >= 0.0
                && old.x + width <= viewport.0.max(1.0)
                && old.y + height <= viewport.1.max(1.0)
        }) {
            return Ok(MenuLayout {
                expanded,
                wheel,
                ..old
            });
        }
    }
    let panel_position = position.filter(|_| expanded || wheel);
    let (x, y) = panel_position.unwrap_or_else(|| {
        if !expanded {
            (anchor.0 - max_button_x / 2.0, anchor.1 - max_button_y / 2.0)
        } else {
            // The header stays at the button, with scrollable content on the chosen side.
            (
                anchor.0 - max_button_x,
                anchor.1 - if upward { max_button_y } else { 0.0 },
            )
        }
    });
    let min_x = MENU_MARGIN.min((viewport.0 - width).max(0.0));
    let min_y = MENU_MARGIN.min((viewport.1 - height).max(0.0));
    let x = x.clamp(min_x, (viewport.0 - width - MENU_MARGIN).max(min_x));
    let y = y.clamp(min_y, (viewport.1 - height - MENU_MARGIN).max(min_y));
    let (button_x, button_y) = if !expanded {
        if panel_position.is_some() {
            // Drag positions describe the panel bounds, so its button moves with the panel.
            previous.filter(|old| !old.expanded).map_or(
                (max_button_x / 2.0, max_button_y / 2.0),
                |old| {
                    (
                        old.button_x.clamp(0.0, max_button_x),
                        old.button_y.clamp(0.0, max_button_y),
                    )
                },
            )
        } else {
            // Clamp the panel while retaining the trigger under the pointer whenever it fits.
            (
                (anchor.0 - x).clamp(0.0, max_button_x),
                (anchor.1 - y).clamp(0.0, max_button_y),
            )
        }
    } else {
        (max_button_x, if upward { max_button_y } else { 0.0 })
    };
    Ok(MenuLayout {
        x,
        y,
        width,
        height,
        expanded,
        wheel,
        button_x,
        button_y,
        dock: None,
        bar_panel: None,
    })
}

fn snap_bar_anchor(
    viewport: (f64, f64),
    point: (f64, f64),
    current_edge: Option<DockEdge>,
) -> BarAnchor {
    let w = viewport.0.max(1.0);
    let h = viewport.1.max(1.0);
    let px = point.0.clamp(0.0, w);
    let py = point.1.clamp(0.0, h);
    let distances = [
        (DockEdge::Top, py),
        (DockEdge::Bottom, h - py),
        (DockEdge::Left, px),
        (DockEdge::Right, w - px),
    ];
    let (mut edge, min_dist) = distances
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((DockEdge::Top, py));
    if let Some(current) = current_edge {
        if let Some((_, current_dist)) = distances.into_iter().find(|(e, _)| *e == current) {
            if current_dist - min_dist <= 0.5 {
                edge = current;
            }
        }
    }
    let ratio = match edge {
        DockEdge::Top | DockEdge::Bottom => (px / w).clamp(0.0, 1.0),
        DockEdge::Left | DockEdge::Right => (py / h).clamp(0.0, 1.0),
    };
    BarAnchor {
        edge,
        ratio,
        ..BarAnchor::default()
    }
}

/// The canvas spans both the handle and its panel even while closed. Switching the
/// native region then reveals the menu without moving the WebView under the pointer.
fn calculate_bar_layout(
    viewport: (f64, f64),
    previous_menu: Option<MenuLayout>,
    previous_anchor: Option<BarAnchor>,
    expanded: Option<bool>,
    position: Option<(f64, f64)>,
    hub: bool,
    change: Option<BarChange>,
) -> Result<(MenuLayout, BarAnchor), String> {
    if !viewport.0.is_finite() || !viewport.1.is_finite() {
        return Err("Invalid menu viewport".into());
    }
    let (w, h) = (viewport.0.max(1.0), viewport.1.max(1.0));
    let expanded = expanded.unwrap_or(previous_menu.is_some_and(|m| m.expanded));
    let mut anchor = previous_anchor.unwrap_or_default();
    if let Some(point) = position {
        if !point.0.is_finite() || !point.1.is_finite() {
            return Err("Invalid menu position".into());
        }
        let snapped = snap_bar_anchor(viewport, point, Some(anchor.edge));
        anchor.edge = snapped.edge;
        anchor.ratio = snapped.ratio;
    }
    let horizontal = matches!(anchor.edge, DockEdge::Top | DockEdge::Bottom);
    let span = if horizontal { w } else { h };
    let inset = BAR_EDGE_INSET.min(((span - BAR_MIN) / 2.0).max(0.0));
    let limit = span - inset * 2.0;
    let mut length = anchor.length.min(limit);
    let mut start =
        (anchor.ratio * span - length / 2.0).clamp(inset, (span - inset - length).max(inset));
    // Absolute length from pointer-down survives IPC coalescing. The opposite end stays fixed.
    if let Some(resize) = change.and_then(|c| c.resize) {
        if !resize.length.is_finite() {
            return Err("Invalid bar length".into());
        }
        let end = start + length;
        let room = if resize.start {
            end - inset
        } else {
            span - inset - start
        };
        length = resize.length.clamp(BAR_MIN, BAR_MAX).min(room);
        if resize.start {
            start = end - length;
        }
        anchor.length = length.max(BAR_MIN);
        anchor.ratio = (start + length / 2.0) / span;
    }
    let (x, y, width, height) = match anchor.edge {
        DockEdge::Top => (start, 0.0, length, BAR_THICKNESS.min(h)),
        DockEdge::Bottom => (
            start,
            (h - BAR_THICKNESS).max(0.0),
            length,
            BAR_THICKNESS.min(h),
        ),
        DockEdge::Left => (0.0, start, BAR_THICKNESS.min(w), length),
        DockEdge::Right => (
            (w - BAR_THICKNESS).max(0.0),
            start,
            BAR_THICKNESS.min(w),
            length,
        ),
    };
    let tabs = expanded
        && hub
        && change.and_then(|c| c.tabs).unwrap_or_else(|| {
            previous_menu
                .and_then(|m| m.bar_panel)
                .is_some_and(|p| p.tabs)
        });
    let gap = BAR_THICKNESS + 6.0;
    let space_x = if horizontal {
        MENU_MARGIN * 2.0
    } else {
        gap + MENU_MARGIN
    };
    let space_y = if horizontal {
        gap + MENU_MARGIN
    } else {
        MENU_MARGIN * 2.0
    };
    let pw = (if hub { 400.0_f64 } else { 358.0 }).min((w - space_x).max(1.0));
    let row = BAR_ROW.min((h - space_y).max(1.0));
    let center_y = y + height / 2.0;
    let upward = anchor.edge == DockEdge::Bottom || (!horizontal && center_y > h / 2.0);
    let clamp_origin = |pos: f64, span: f64, size: f64, margin: f64| {
        let min = margin.min((span - size).max(0.0));
        pos.clamp(min, (span - margin - size).max(min))
    };
    let px = match anchor.edge {
        DockEdge::Left => gap.min(w - pw),
        DockEdge::Right => (w - gap - pw).max(0.0),
        _ => clamp_origin(x + width / 2.0 - pw / 2.0, w, pw, MENU_MARGIN),
    };
    let row_y = match anchor.edge {
        DockEdge::Top => gap.min(h - row),
        DockEdge::Bottom => (h - gap - row).max(0.0),
        _ => clamp_origin(center_y - row / 2.0, h, row, MENU_MARGIN),
    };
    let room = if upward { row_y } else { h - row_y - row };
    let extra = if tabs {
        (room - MENU_MARGIN).clamp(0.0, 300.0)
    } else {
        0.0
    };
    let py = if upward { row_y - extra } else { row_y };
    let (left, top) = (x.min(px), y.min(py));
    Ok((
        MenuLayout {
            x,
            y,
            width,
            height,
            expanded,
            wheel: false,
            button_x: x - left,
            button_y: y - top,
            dock: Some(anchor.edge),
            bar_panel: Some(BarPanel {
                x: px - left,
                y: py - top,
                width: pw,
                height: row + extra,
                upward,
                tabs,
            }),
        },
        anchor,
    ))
}

/// The pure geometry tests keep the historical fixed 280px canvas.
#[cfg(test)]
fn calculate_menu_layout(
    viewport: (f64, f64),
    previous: Option<MenuLayout>,
    expanded: Option<bool>,
    wheel: Option<bool>,
    position: Option<(f64, f64)>,
    hub: bool,
    reflow: bool,
) -> Result<MenuLayout, String> {
    calculate_menu_layout_with_width(
        viewport, previous, expanded, wheel, position, hub, reflow, 280.0,
    )
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebChromeLayout {
    pub revision: u64,
    pub headless: bool,
    /// Committed headless-bar policy projected for the local toolbar WebView.
    pub bar: bool,
    pub menu: MenuLayout,
}

/// Native toolbar geometry applied to one window. It stays beside the serialized layout so
/// resizes re-clip the card frame without touching the menu contract or the menu anchor.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ToolbarShape {
    /// Headless menu canvas, positioned in logical client coordinates.
    Menu {
        menu: MenuLayout,
        region: WebToolbarRegion,
    },
    /// Non-headless card: the toolbar canvas covers the whole client area.
    Card {
        width: u32,
        height: u32,
        region: WebToolbarRegion,
    },
}

impl ToolbarShape {
    fn bounds(self) -> tauri::Rect {
        match self {
            ToolbarShape::Menu { menu, .. } if menu.bar_panel.is_some() => {
                let panel = menu.bar_panel.unwrap();
                tauri::Rect {
                    position: tauri::LogicalPosition::new(
                        menu.x - menu.button_x,
                        menu.y - menu.button_y,
                    )
                    .into(),
                    size: tauri::LogicalSize::new(
                        (menu.button_x + menu.width).max(panel.x + panel.width),
                        (menu.button_y + menu.height).max(panel.y + panel.height),
                    )
                    .into(),
                }
            }
            ToolbarShape::Menu { menu, .. } => tauri::Rect {
                position: tauri::LogicalPosition::new(menu.x, menu.y).into(),
                size: tauri::LogicalSize::new(menu.width, menu.height).into(),
            },
            ToolbarShape::Card { width, height, .. } => tauri::Rect {
                position: tauri::PhysicalPosition::new(0, 0).into(),
                size: tauri::PhysicalSize::new(width, height).into(),
            },
        }
    }

    fn region(self) -> WebToolbarRegion {
        match self {
            ToolbarShape::Menu { region, .. } | ToolbarShape::Card { region, .. } => region,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct WindowLayout {
    layout: WebChromeLayout,
    toolbar: ToolbarShape,
    bar_anchor: Option<BarAnchor>,
}

/// Card corners belong to the floating window only. Maximized cards fill the work area and
/// native chrome supplies its own frame, so both must stay square and unclipped.
fn card_radius(maximized: bool, headless: bool, native_chrome: bool, scale: f64) -> Option<i32> {
    if maximized || (!headless && native_chrome) {
        None
    } else {
        Some((12.0 * scale).round() as i32)
    }
}

fn headless_frame(size: tauri::PhysicalSize<u32>, scale: f64, radius: Option<i32>) -> WebCardFrame {
    let border = (CARD_BORDER * scale).ceil() as i32;
    WebCardFrame {
        width: size.width as i32,
        height: size.height as i32,
        page_top: border,
        border,
        radius: radius.unwrap_or(0),
    }
}

/// The card frame keeps the toolbar canvas transparent outside the titlebar band, so the
/// native region is the only thing that decides where the border paints and receives input.
fn toolbar_shape(
    size: tauri::PhysicalSize<u32>,
    scale: f64,
    menu: MenuLayout,
    headless: bool,
    page_top: u32,
    radius: Option<i32>,
    bar: bool,
) -> ToolbarShape {
    if headless {
        // Button, bar and hover modes share one canvas; only the visible region changes.
        let region = if bar {
            WebToolbarRegion::Trapezoid {
                edge: menu.dock.unwrap_or(DockEdge::Top),
                width: (menu.width * scale).round() as i32,
                height: (menu.height * scale).round() as i32,
                bevel: (BAR_BEVEL * scale).round() as i32,
                offset: (
                    (menu.button_x * scale).round() as i32,
                    (menu.button_y * scale).round() as i32,
                ),
                panel: menu.bar_panel.filter(|_| menu.expanded).map(|p| {
                    let radius = if p.tabs { 18.0 } else { BAR_ROW / 2.0 };
                    (
                        (p.x * scale).round() as i32,
                        (p.y * scale).round() as i32,
                        ((p.x + p.width) * scale).round() as i32,
                        ((p.y + p.height) * scale).round() as i32,
                        (radius * scale).round() as i32,
                    )
                }),
            }
        } else if menu.expanded || menu.wheel {
            WebToolbarRegion::Full
        } else {
            WebToolbarRegion::Button {
                x: (menu.button_x * scale).round() as i32,
                y: (menu.button_y * scale).round() as i32,
                width: (MENU_BUTTON_SIZE.min(menu.width) * scale).round() as i32,
                height: (MENU_BUTTON_SIZE.min(menu.height) * scale).round() as i32,
            }
        };
        ToolbarShape::Menu { menu, region }
    } else {
        ToolbarShape::Card {
            width: size.width,
            height: size.height,
            region: WebToolbarRegion::CardFrame(WebCardFrame {
                width: size.width as i32,
                height: size.height as i32,
                page_top: page_top as i32,
                border: (CARD_BORDER * scale).ceil() as i32,
                radius: radius.unwrap_or(0),
            }),
        }
    }
}

pub struct WebChromeState {
    // Native projection of committed config. Resize callbacks must never reenter ConfigStore:
    // publishing config effects can synchronously trigger window events while its lock is held.
    headless: AtomicBool,
    bar: AtomicBool,
    windows: Mutex<HashMap<String, WindowLayout>>,
}

impl WebChromeState {
    pub fn new(headless: bool, bar: bool) -> Self {
        Self {
            headless: AtomicBool::new(headless),
            bar: AtomicBool::new(headless && bar),
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn headless(&self) -> bool {
        self.headless.load(Ordering::Relaxed)
    }

    pub fn set_headless(&self, enabled: bool) {
        self.headless.store(enabled, Ordering::Relaxed);
    }

    pub fn bar(&self) -> bool {
        self.headless() && self.bar.load(Ordering::Relaxed)
    }

    pub fn set_bar(&self, enabled: bool) {
        self.bar.store(enabled, Ordering::Relaxed);
    }
}

pub fn is_web_window(label: &str) -> bool {
    label == "web_hub" || label.starts_with("web_win_")
}

pub fn headless(app: &tauri::AppHandle) -> bool {
    app.state::<AppState>().web_chrome.headless()
}

fn caller_window(webview: &tauri::Webview) -> Result<tauri::Window, String> {
    let window = webview.window();
    if !is_web_window(window.label()) || webview.label() != format!("{}_bar", window.label()) {
        return Err("Only the owning local Web toolbar may control its menu".into());
    }
    Ok(window)
}

fn apply_layout(
    window: &tauri::Window,
    expanded: Option<bool>,
    wheel: Option<bool>,
    position: Option<(f64, f64)>,
    bar_change: Option<BarChange>,
    relayout_content: bool,
) -> Result<WebChromeLayout, String> {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let headless = state.web_chrome.headless();
    let bar = state.web_chrome.bar();
    // Creation may have started from a config snapshot before a concurrent commit.
    // Reconcile decorations from current native policy before measuring the client area.
    let decorated = crate::window_manager::is_native_chrome() && !headless;
    if window.is_decorated().map_err(|e| e.to_string())? != decorated {
        window
            .set_decorations(decorated)
            .map_err(|e| e.to_string())?;
    }
    let size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let hub = window.label() == "web_hub";
    let viewport = (size.width as f64 / scale, size.height as f64 / scale);
    let (top, height) = content_layout(size.height, scale, headless);
    let radius = card_radius(
        crate::window_manager::window_is_maximized(window),
        headless,
        crate::window_manager::is_native_chrome(),
        scale,
    );
    let (layout, toolbar, previous_toolbar, relayout_content) = {
        let mut windows = state.web_chrome.windows.lock().map_err(|e| e.to_string())?;
        let previous = windows.get(window.label()).copied();
        let (menu, bar_anchor) = if headless && bar {
            let previous_bar = previous.filter(|old| old.layout.bar);
            let (menu, anchor) = calculate_bar_layout(
                viewport,
                previous_bar.map(|old| old.layout.menu),
                previous_bar.and_then(|old| old.bar_anchor),
                expanded,
                position,
                hub,
                bar_change,
            )?;
            (menu, Some(anchor))
        } else {
            let previous_round = previous.filter(|old| !old.layout.bar);
            let menu = calculate_menu_layout_with_width(
                viewport,
                previous_round.map(|old| old.layout.menu),
                if headless { expanded } else { Some(false) },
                if headless { wheel } else { Some(false) },
                position,
                hub,
                relayout_content,
                280.0,
            )?;
            (menu, None)
        };
        let layout = WebChromeLayout {
            revision: previous.map_or(1, |old| old.layout.revision + 1),
            headless,
            bar,
            menu,
        };
        let toolbar = toolbar_shape(size, scale, menu, headless, top, radius, bar);
        windows.insert(
            window.label().to_string(),
            WindowLayout {
                layout,
                toolbar,
                bar_anchor,
            },
        );
        (
            layout,
            toolbar,
            previous.map(|old| old.toolbar),
            relayout_content || previous.is_none_or(|old| old.layout.headless != headless),
        )
    };
    let active_label = if hub {
        state
            .web_hub_state
            .lock()
            .map_err(|e| e.to_string())?
            .active_tab_id
            .as_ref()
            .map(|id| {
                let id: String = id
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!("web_hub_tab_{id}")
            })
    } else {
        Some(format!("{}_web", window.label()))
    };
    // No config, menu or Hub lock is held while touching native views.
    if relayout_content {
        if let Ok(hwnd) = window.hwnd() {
            crate::window_manager::set_window_corner_preference(hwnd.0 as _, radius.is_some());
        }
    }
    let bar_label = format!("{}_bar", window.label());
    let frame_label = format!("{}_frame", window.label());
    for view in window.webviews().into_iter().filter(|_| relayout_content) {
        if view.label() == bar_label || view.label() == frame_label {
            continue;
        }
        let visible = active_label.as_deref() == Some(view.label());
        view.set_bounds(tauri::Rect {
            position: tauri::PhysicalPosition::new(
                if visible { 0 } else { -20000 },
                if visible { top as i32 } else { -20000 },
            )
            .into(),
            size: tauri::PhysicalSize::new(size.width, height).into(),
        })
        .map_err(|e| e.to_string())?;
        // Clip from the bounds we just committed. Reading the child's client rect here can
        // still observe the pre-resize geometry and leave stale rounded corners.
        crate::window_manager::set_web_content_round(&view, radius, headless, size.width, height);
    }
    if let Some(frame) = app.get_webview(&frame_label) {
        if headless {
            if relayout_content {
                frame
                    .set_bounds(tauri::Rect {
                        position: tauri::PhysicalPosition::new(0, 0).into(),
                        size: size.into(),
                    })
                    .map_err(|e| e.to_string())?;
                crate::window_manager::set_web_outline(&frame, headless_frame(size, scale, radius));
            }
            crate::window_manager::raise_web_toolbar(&frame);
        } else {
            let _ = frame.hide();
        }
    }
    if let Some(bar) = app.get_webview(&bar_label) {
        let reshaped = previous_toolbar != Some(toolbar);
        if reshaped {
            bar.set_bounds(toolbar.bounds())
                .map_err(|e| e.to_string())?;
            crate::window_manager::set_web_toolbar_region(&bar, toolbar.region());
        }
        // Content webviews are added after the toolbar, so a newly created Hub tab would
        // otherwise cover the frame. Raising only reorders siblings of this window.
        crate::window_manager::raise_web_toolbar(&bar);
        let _ = app.emit_to(
            tauri::EventTarget::webview(&bar_label),
            "web_chrome_layout_changed",
            layout,
        );
    }
    Ok(layout)
}

pub fn layout_window(window: &tauri::Window) {
    let window = window.clone();
    let dispatch = window.clone();
    let _ = dispatch.run_on_main_thread(move || {
        // Windows can report zero client bounds while minimized. Preserve the menu anchor.
        if window.is_minimized().unwrap_or(false) {
            return;
        }
        if let Err(error) = apply_layout(&window, None, None, None, None, true) {
            eprintln!("Web window layout failed: {error}");
        }
    });
}

pub fn layout_all(app: &tauri::AppHandle) {
    for (label, window) in app.windows() {
        if is_web_window(&label) {
            layout_window(&window);
        }
    }
}

async fn menu_layout(
    webview: tauri::Webview,
    expanded: Option<bool>,
    wheel: Option<bool>,
    position: Option<(f64, f64)>,
    bar_change: Option<BarChange>,
    require_headless: bool,
) -> Result<WebChromeLayout, String> {
    let window = caller_window(&webview)?;
    let dispatch = window.clone();
    let (send, receive) = tokio::sync::oneshot::channel();
    dispatch
        .run_on_main_thread(move || {
            let result = if require_headless && !headless(window.app_handle()) {
                Err("Web headless mode is disabled".into())
            } else {
                apply_layout(&window, expanded, wheel, position, bar_change, false)
            };
            let _ = send.send(result);
        })
        .map_err(|e| e.to_string())?;
    receive.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_web_chrome(webview: tauri::Webview) -> Result<WebChromeLayout, String> {
    menu_layout(webview, None, None, None, None, false).await
}

#[tauri::command]
pub async fn layout_web_menu(
    webview: tauri::Webview,
    expanded: Option<bool>,
    wheel: Option<bool>,
    position: Option<(f64, f64)>,
    bar_change: Option<BarChange>,
) -> Result<WebChromeLayout, String> {
    menu_layout(webview, expanded, wheel, position, bar_change, true).await
}

fn validate_window_icon(width: u32, height: u32, length: usize) -> Result<(), String> {
    if width != height
        || !(16..=128).contains(&width)
        || length != width as usize * height as usize * 4
    {
        return Err("Invalid Web window icon image".into());
    }
    Ok(())
}

fn icon_action_matches(label: &str, action_id: &str, active_tab: Option<&str>) -> bool {
    if label == "web_hub" {
        return active_tab == Some(action_id);
    }
    let id: String = action_id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    label == format!("web_win_{id}")
}

/// Only the owning local toolbar may submit its rendered action icon.
#[tauri::command]
pub async fn set_web_window_icon(
    webview: tauri::Webview,
    action_id: String,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<bool, String> {
    let window = caller_window(&webview)?;
    validate_window_icon(width, height, rgba.len())?;
    let dispatch = window.clone();
    let (send, receive) = tokio::sync::oneshot::channel();
    dispatch
        .run_on_main_thread(move || {
            let result = (|| {
                let active = if window.label() == "web_hub" {
                    window
                        .app_handle()
                        .state::<AppState>()
                        .web_hub_state
                        .lock()
                        .map_err(|_| "Web Hub state unavailable".to_string())?
                        .active_tab_id
                        .clone()
                } else {
                    None
                };
                if !icon_action_matches(window.label(), &action_id, active.as_deref()) {
                    return Ok(false);
                }
                // All state locks are released before calling the native window dispatcher.
                crate::window_manager::set_web_window_icon(
                    &window,
                    tauri::image::Image::new_owned(rgba, width, height),
                )?;
                Ok(true)
            })();
            let _ = send.send(result);
        })
        .map_err(|e| e.to_string())?;
    receive.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_web_menu_action_pinned(
    webview: tauri::Webview,
    action_id: String,
    pinned: bool,
) -> Result<Vec<String>, String> {
    let window = caller_window(&webview)?;
    window
        .app_handle()
        .state::<AppState>()
        .config
        .set_web_menu_action_pinned(&action_id, pinned)
}

#[tauri::command]
pub async fn open_web_page_in_browser(webview: tauri::Webview) -> Result<(), String> {
    let window = caller_window(&webview)?;
    let app = window.app_handle();
    let label = if window.label() == "web_hub" {
        let state = app.state::<AppState>();
        let id = state
            .web_hub_state
            .lock()
            .map_err(|e| e.to_string())?
            .active_tab_id
            .clone()
            .ok_or("No active tab")?;
        let id: String = id
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("web_hub_tab_{id}")
    } else {
        format!("{}_web", window.label())
    };
    let content = app.get_webview(&label).ok_or("Webview not found")?;
    let url = content.url().map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "https" | "http") {
        return Err("Only HTTP and HTTPS pages may be opened".into());
    }
    open::that_detached(url.as_str()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_rejects_invalid_image_buffers() {
        assert!(validate_window_icon(64, 64, 64 * 64 * 4).is_ok());
        for (width, height, length) in [
            (0, 0, 0),
            (256, 256, 256 * 256 * 4),
            (64, 32, 64 * 32 * 4),
            (64, 64, 64 * 64 * 4 - 1),
        ] {
            assert!(validate_window_icon(width, height, length).is_err());
        }
    }

    #[test]
    fn window_icon_only_accepts_the_current_action() {
        assert!(icon_action_matches("web_win_alpha", "alpha", None));
        assert!(!icon_action_matches("web_win_alpha", "beta", None));
        assert!(icon_action_matches("web_hub", "beta", Some("beta")));
        assert!(!icon_action_matches("web_hub", "alpha", Some("beta")));
        assert!(!icon_action_matches("web_hub", "alpha", None));
    }

    #[test]
    fn headless_frame_reserves_all_four_edges_at_each_dpi() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let frame = headless_frame(tauri::PhysicalSize::new(860, 640), scale, Some(12));
            let border = (CARD_BORDER * scale).ceil() as i32;
            assert_eq!(frame.page_top, border);
            assert_eq!(frame.border, border);
            assert_eq!((frame.width, frame.height), (860, 640));
        }
    }

    #[test]
    fn card_radius_is_square_when_maximized_or_natively_framed() {
        assert_eq!(card_radius(true, true, false, 1.0), None);
        assert_eq!(card_radius(true, false, false, 2.0), None);
        assert_eq!(card_radius(false, false, true, 1.0), None);
        assert_eq!(card_radius(false, true, true, 1.0), Some(12));
        assert_eq!(card_radius(false, true, false, 1.25), Some(15));
        assert_eq!(card_radius(false, false, false, 2.0), Some(24));
    }

    #[test]
    fn headless_content_fills_client_area_at_every_dpi() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            assert_eq!(content_layout(801, scale, true), (0, 801));
            let (top, height) = content_layout(801, scale, false);
            assert_eq!(top, (38.0 * scale).round() as u32);
            assert_eq!(top + height, 801);
        }
        assert_eq!(content_layout(0, 1.5, true), (0, 0));
    }

    #[test]
    fn headless_bar_defaults_to_top_center_trapezoid_and_scales_with_dpi() {
        use crate::window_manager::WebToolbarRegion;

        let (collapsed, anchor) =
            calculate_bar_layout((860.0, 640.0), None, None, None, None, false, None).unwrap();
        assert_eq!(anchor.edge, DockEdge::Top);
        assert_eq!(anchor.ratio, 0.5);
        assert_eq!(collapsed.dock, Some(DockEdge::Top));
        assert_eq!(
            (collapsed.x, collapsed.y, collapsed.width, collapsed.height),
            (366.0, 0.0, 128.0, 20.0)
        );
        let size = tauri::PhysicalSize::new(860u32, 640u32);
        match toolbar_shape(size, 1.0, collapsed, true, 0, Some(12), true).region() {
            WebToolbarRegion::Trapezoid {
                edge,
                width,
                height,
                bevel,
                ..
            } => assert_eq!((edge, width, height, bevel), (DockEdge::Top, 128, 20, 16)),
            other => panic!("expected a trapezoid region, got {other:?}"),
        }
        assert!(matches!(
            toolbar_shape(size, 1.0, collapsed, true, 0, Some(12), false).region(),
            WebToolbarRegion::Button { .. }
        ));
        assert!(matches!(
            toolbar_shape(size, 1.0, collapsed, false, 0, None, true).region(),
            WebToolbarRegion::CardFrame(_)
        ));
        let scaled = toolbar_shape(
            tauri::PhysicalSize::new(1720u32, 1280u32),
            2.0,
            collapsed,
            true,
            0,
            Some(24),
            true,
        );
        match scaled.region() {
            WebToolbarRegion::Trapezoid {
                edge,
                width,
                height,
                bevel,
                ..
            } => assert_eq!((edge, width, height, bevel), (DockEdge::Top, 256, 40, 32)),
            other => panic!("expected a trapezoid region, got {other:?}"),
        }
    }

    #[test]
    fn bar_snaps_to_all_four_edges_clamps_corner_inset_and_resists_corner_jitter() {
        let viewport = (860.0, 640.0);
        let (bottom, bottom_anchor) = calculate_bar_layout(
            viewport,
            None,
            None,
            None,
            Some((430.0, 635.0)),
            false,
            None,
        )
        .unwrap();
        assert_eq!(bottom_anchor.edge, DockEdge::Bottom);
        assert_eq!(
            (bottom.x, bottom.y, bottom.width, bottom.height),
            (366.0, 620.0, 128.0, 20.0)
        );
        let (left, left_anchor) = calculate_bar_layout(
            viewport,
            Some(bottom),
            Some(bottom_anchor),
            None,
            Some((10.0, 320.0)),
            false,
            None,
        )
        .unwrap();
        assert_eq!(left_anchor.edge, DockEdge::Left);
        assert_eq!(
            (left.x, left.y, left.width, left.height),
            (0.0, 256.0, 20.0, 128.0)
        );
        let (right, right_anchor) = calculate_bar_layout(
            viewport,
            Some(left),
            Some(left_anchor),
            None,
            Some((855.0, 10.0)),
            false,
            None,
        )
        .unwrap();
        assert_eq!(right_anchor.edge, DockEdge::Right);
        assert_eq!(right.x, 840.0);
        assert_eq!(right.y, BAR_EDGE_INSET);
        // 等距角落优先保持当前边，防止来回抖动
        let kept = snap_bar_anchor((600.0, 600.0), (10.0, 10.0), Some(DockEdge::Top));
        assert_eq!(kept.edge, DockEdge::Top);
        let kept_left = snap_bar_anchor((600.0, 600.0), (10.0, 10.0), Some(DockEdge::Left));
        assert_eq!(kept_left.edge, DockEdge::Left);
    }

    #[test]
    fn bar_preserves_ratio_across_resize_and_handles_tiny_viewports() {
        let (initial, anchor) = calculate_bar_layout(
            (800.0, 600.0),
            None,
            None,
            None,
            Some((600.0, 5.0)),
            false,
            None,
        )
        .unwrap();
        assert!((anchor.ratio - 0.75).abs() < 1e-9);
        assert_eq!(initial.x + initial.width / 2.0, 600.0);
        let (resized, _) = calculate_bar_layout(
            (1200.0, 900.0),
            Some(initial),
            Some(anchor),
            None,
            None,
            false,
            None,
        )
        .unwrap();
        assert_eq!(resized.x + resized.width / 2.0, 900.0);
        assert_eq!(resized.y, 0.0);

        for tiny in [(40.0, 30.0), (0.0, 0.0)] {
            let (layout, _) =
                calculate_bar_layout(tiny, Some(initial), Some(anchor), None, None, false, None)
                    .unwrap();
            assert!(layout.width >= 1.0 && layout.height >= 1.0);
            assert!(layout.x >= 0.0 && layout.y >= 0.0);
            assert!(layout.x.is_finite() && layout.y.is_finite());
        }
    }

    #[test]
    fn bar_resize_keeps_the_other_end_fixed_and_does_not_change_dock() {
        let viewport = (860.0, 640.0);
        let resize = |anchor, start, length| {
            calculate_bar_layout(
                viewport,
                None,
                Some(anchor),
                None,
                None,
                false,
                Some(BarChange {
                    resize: Some(BarResize { start, length }),
                    tabs: None,
                }),
            )
        };
        let (left, anchor) = resize(BarAnchor::default(), true, 200.0).unwrap();
        assert_eq!((left.x, left.width), (294.0, 200.0));
        let (right, anchor) = resize(anchor, false, 300.0).unwrap();
        assert_eq!((right.x, right.width), (294.0, 300.0));
        let (limited, _) = resize(anchor, true, 9999.0).unwrap();
        assert_eq!(limited.x, BAR_EDGE_INSET);
        assert_eq!(limited.x + limited.width, right.x + right.width);
        assert!(resize(anchor, false, f64::NAN).is_err());

        let (side, anchor) = calculate_bar_layout(
            viewport,
            Some(right),
            Some(anchor),
            None,
            Some((0.0, 320.0)),
            false,
            None,
        )
        .unwrap();
        assert_eq!((side.y, side.height), (170.0, 300.0));
        let (short, _) = resize(anchor, false, -10.0).unwrap();
        assert_eq!((short.y, short.height), (170.0, BAR_MIN));
        assert_eq!(short.dock, Some(DockEdge::Left));
    }

    #[test]
    fn hub_tab_panel_preserves_the_action_row_and_resets_on_close() {
        let viewport = (800.0, 640.0);
        let (row, anchor) = calculate_bar_layout(
            viewport,
            None,
            None,
            Some(true),
            Some((400.0, 640.0)),
            true,
            None,
        )
        .unwrap();
        let (tabs, _) = calculate_bar_layout(
            viewport,
            Some(row),
            Some(anchor),
            None,
            None,
            true,
            Some(BarChange {
                resize: None,
                tabs: Some(true),
            }),
        )
        .unwrap();
        let bottom = |m: MenuLayout| {
            let panel = m.bar_panel.unwrap();
            m.y - m.button_y + panel.y + panel.height
        };
        assert_eq!(bottom(row), bottom(tabs));
        assert!(tabs.bar_panel.unwrap().tabs);
        let (closed, _) = calculate_bar_layout(
            viewport,
            Some(tabs),
            Some(anchor),
            Some(false),
            None,
            true,
            None,
        )
        .unwrap();
        assert_eq!(closed.bar_panel, row.bar_panel);
    }

    #[test]
    fn bar_expands_inward_and_follows_the_handle_while_open() {
        use crate::window_manager::WebToolbarRegion;

        let viewport = (860.0, 640.0);
        let (top, top_anchor) =
            calculate_bar_layout(viewport, None, None, None, None, false, None).unwrap();
        let (top_open, _) = calculate_bar_layout(
            viewport,
            Some(top),
            Some(top_anchor),
            Some(true),
            None,
            false,
            None,
        )
        .unwrap();
        assert!(top_open.expanded && top_open.button_y == 0.0);
        assert_eq!(top_open.bar_panel.unwrap().y, BAR_THICKNESS + 6.0);
        assert_eq!(top_open.bar_panel, top.bar_panel);
        assert!(matches!(
            toolbar_shape(
                tauri::PhysicalSize::new(860, 640),
                1.0,
                top_open,
                true,
                0,
                Some(12),
                true
            )
            .region(),
            WebToolbarRegion::Trapezoid { panel: Some(_), .. }
        ));
        let (top_closed, _) = calculate_bar_layout(
            viewport,
            Some(top_open),
            Some(top_anchor),
            Some(false),
            None,
            false,
            None,
        )
        .unwrap();
        assert_eq!(top_closed, top);

        let (bottom, bottom_anchor) = calculate_bar_layout(
            viewport,
            None,
            None,
            None,
            Some((430.0, 635.0)),
            false,
            None,
        )
        .unwrap();
        let (bottom_open, _) = calculate_bar_layout(
            viewport,
            Some(bottom),
            Some(bottom_anchor),
            Some(true),
            None,
            false,
            None,
        )
        .unwrap();
        assert!(bottom_open.expanded && bottom_open.button_y > 0.0);
        assert_eq!(bottom_open.y + bottom_open.height, viewport.1);
        assert!(bottom_open.bar_panel.unwrap().upward);

        // 左侧靠下时，标签管理位于操作行上方
        let (left_low, left_anchor) =
            calculate_bar_layout(viewport, None, None, None, Some((5.0, 580.0)), false, None)
                .unwrap();
        let (left_open, _) = calculate_bar_layout(
            viewport,
            Some(left_low),
            Some(left_anchor),
            Some(true),
            None,
            false,
            None,
        )
        .unwrap();
        assert_eq!(left_open.bar_panel.unwrap().x, BAR_THICKNESS + 6.0);
        assert!(left_open.bar_panel.unwrap().upward);

        // 展开状态下长按把手拖至右侧后收起，应保持吸附右边
        let (moved, moved_anchor) = calculate_bar_layout(
            viewport,
            Some(top_open),
            Some(top_anchor),
            None,
            Some((850.0, 140.0)),
            false,
            None,
        )
        .unwrap();
        assert_eq!(moved_anchor.edge, DockEdge::Right);
        let (resnapped, resnapped_anchor) = calculate_bar_layout(
            viewport,
            Some(moved),
            Some(moved_anchor),
            Some(false),
            None,
            false,
            None,
        )
        .unwrap();
        assert_eq!(resnapped_anchor.edge, DockEdge::Right);
        assert_eq!(resnapped.dock, Some(DockEdge::Right));
        assert_eq!(resnapped.x, viewport.0 - BAR_THICKNESS);
    }

    #[test]
    fn menu_starts_in_top_right_and_expands_without_leaving_window() {
        let collapsed =
            calculate_menu_layout((860.0, 640.0), None, None, None, None, false, false).unwrap();
        assert_eq!(trigger(collapsed), (804.0, 12.0));
        let open = calculate_menu_layout(
            (860.0, 640.0),
            Some(collapsed),
            Some(true),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        assert!(open.expanded);
        assert_eq!(open.x + open.width, collapsed.x + collapsed.width);
        assert_eq!(open.width, 280.0);
        let closed = calculate_menu_layout(
            (860.0, 640.0),
            Some(open),
            Some(false),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(closed, collapsed);
    }

    #[test]
    fn menu_serialization_exposes_presentation_and_button_offset() {
        let collapsed =
            calculate_menu_layout((860.0, 640.0), None, None, None, None, false, false).unwrap();
        let value = serde_json::to_value(collapsed).unwrap();
        assert_eq!(value["wheel"], false);
        assert_eq!(value["buttonX"], 236.0);
        assert_eq!(value["buttonY"], 0.0);
    }

    fn trigger(layout: MenuLayout) -> (f64, f64) {
        (layout.x + layout.button_x, layout.y + layout.button_y)
    }

    fn assert_button_inside(layout: MenuLayout) {
        assert!(layout.button_x >= 0.0 && layout.button_y >= 0.0);
        assert!(layout.button_x + MENU_BUTTON_SIZE.min(layout.width) <= layout.width);
        assert!(layout.button_y + MENU_BUTTON_SIZE.min(layout.height) <= layout.height);
    }

    #[test]
    fn full_menu_shrinks_below_its_anchor_in_short_windows() {
        for hub in [false, true] {
            let viewport = (860.0, 400.0);
            let button =
                calculate_menu_layout(viewport, None, None, None, Some((400.0, 180.0)), hub, false)
                    .unwrap();
            let open =
                calculate_menu_layout(viewport, Some(button), Some(true), None, None, hub, false)
                    .unwrap();
            assert_eq!(trigger(open), trigger(button));
            assert_eq!(open.y, 180.0);
            assert_eq!(open.height, 208.0);
            assert_eq!(open.button_y, 0.0);
            let closed =
                calculate_menu_layout(viewport, Some(open), Some(false), None, None, hub, false)
                    .unwrap();
            assert_eq!(trigger(closed), trigger(button));
        }
    }

    #[test]
    fn full_menu_opens_above_a_low_anchor_without_moving_its_header() {
        for hub in [false, true] {
            let viewport = (860.0, 400.0);
            let button =
                calculate_menu_layout(viewport, None, None, None, Some((400.0, 332.0)), hub, false)
                    .unwrap();
            let open =
                calculate_menu_layout(viewport, Some(button), Some(true), None, None, hub, false)
                    .unwrap();
            assert_eq!(trigger(open), trigger(button));
            assert!(open.button_y > 0.0);
            assert!(open.y >= MENU_MARGIN);
            assert!(open.y + open.height <= viewport.1 - MENU_MARGIN);
            assert_button_inside(open);
            let retained =
                calculate_menu_layout(viewport, Some(open), None, None, None, hub, false).unwrap();
            assert_eq!(retained, open);
            let closed =
                calculate_menu_layout(viewport, Some(open), Some(false), None, None, hub, false)
                    .unwrap();
            assert_eq!(trigger(closed), trigger(button));
        }
    }

    #[test]
    fn full_menu_dragging_keeps_its_size_and_opening_direction() {
        let viewport = (860.0, 400.0);
        for y in [180.0, 332.0] {
            let button =
                calculate_menu_layout(viewport, None, None, None, Some((400.0, y)), false, false)
                    .unwrap();
            let open =
                calculate_menu_layout(viewport, Some(button), Some(true), None, None, false, false)
                    .unwrap();
            let moved = calculate_menu_layout(
                viewport,
                Some(open),
                None,
                None,
                Some((200.0, 20.0)),
                false,
                false,
            )
            .unwrap();
            assert_eq!((moved.x, moved.y), (200.0, 20.0));
            assert_eq!(moved.height, open.height);
            assert_eq!(moved.button_y, open.button_y);
            let retained =
                calculate_menu_layout(viewport, Some(moved), None, None, None, false, false)
                    .unwrap();
            assert_eq!(retained, moved);
        }
    }

    #[test]
    fn resizing_an_open_menu_preserves_a_visible_anchor_and_scroll_room() {
        let button = calculate_menu_layout(
            (860.0, 400.0),
            None,
            None,
            None,
            Some((400.0, 180.0)),
            false,
            false,
        )
        .unwrap();
        let open = calculate_menu_layout(
            (860.0, 400.0),
            Some(button),
            Some(true),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        let resized =
            calculate_menu_layout((860.0, 300.0), Some(open), None, None, None, false, true)
                .unwrap();
        assert_eq!(trigger(resized), trigger(button));
        assert!(resized.button_y > 0.0);
        assert_eq!(resized.height, 212.0);
        assert!(resized.y >= MENU_MARGIN);
        assert!(resized.y + resized.height <= 288.0);
    }

    #[test]
    fn growing_the_window_restores_the_available_menu_height() {
        let button = calculate_menu_layout(
            (860.0, 400.0),
            None,
            None,
            None,
            Some((400.0, 220.0)),
            false,
            false,
        )
        .unwrap();
        let open = calculate_menu_layout(
            (860.0, 400.0),
            Some(button),
            Some(true),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(open.height, 168.0);
        let grown =
            calculate_menu_layout((860.0, 640.0), Some(open), None, None, None, false, true)
                .unwrap();
        assert_eq!(trigger(grown), trigger(open));
        assert_eq!(grown.height, 360.0);
    }

    #[test]
    fn a_tiny_window_does_not_lock_the_menu_to_a_clipped_height() {
        let open =
            calculate_menu_layout((860.0, 640.0), None, Some(true), None, None, false, false)
                .unwrap();
        let tiny =
            calculate_menu_layout((40.0, 30.0), Some(open), None, None, None, false, true).unwrap();
        assert!(tiny.height < MENU_BUTTON_SIZE);
        let restored =
            calculate_menu_layout((860.0, 640.0), Some(tiny), None, None, None, false, true)
                .unwrap();
        assert_eq!(restored.height, 360.0);
        assert_button_inside(restored);
    }

    #[test]
    fn wheel_keeps_trigger_in_place_at_all_corners_and_collapses_back() {
        for hub in [false, true] {
            for position in [
                (12.0, 12.0),
                (804.0, 12.0),
                (12.0, 584.0),
                (804.0, 584.0),
                (400.0, 300.0),
            ] {
                let button = calculate_menu_layout(
                    (860.0, 640.0),
                    None,
                    None,
                    None,
                    Some(position),
                    hub,
                    false,
                )
                .unwrap();
                let wheel = calculate_menu_layout(
                    (860.0, 640.0),
                    Some(button),
                    None,
                    Some(true),
                    None,
                    hub,
                    false,
                )
                .unwrap();
                assert!(wheel.wheel && !wheel.expanded);
                assert_eq!((wheel.width, wheel.height), (280.0, 280.0));
                assert_eq!(trigger(wheel), trigger(button));
                assert_eq!(
                    (
                        wheel.x,
                        wheel.y,
                        wheel.width,
                        wheel.height,
                        wheel.button_x,
                        wheel.button_y
                    ),
                    (
                        button.x,
                        button.y,
                        button.width,
                        button.height,
                        button.button_x,
                        button.button_y
                    ),
                    "Hover must never move or resize the WebView carrying the button"
                );
                assert!(wheel.x >= 12.0 && wheel.y >= 12.0);
                assert!(wheel.x + wheel.width <= 848.0 && wheel.y + wheel.height <= 628.0);
                assert_button_inside(wheel);
                let closed = calculate_menu_layout(
                    (860.0, 640.0),
                    Some(wheel),
                    None,
                    Some(false),
                    None,
                    hub,
                    false,
                )
                .unwrap();
                assert_eq!(closed, button);
            }
        }
    }

    #[test]
    fn all_presentation_transitions_keep_modes_exclusive_and_preserve_trigger() {
        let button = calculate_menu_layout(
            (860.0, 640.0),
            None,
            None,
            None,
            Some((500.0, 100.0)),
            false,
            false,
        )
        .unwrap();
        let full = calculate_menu_layout(
            (860.0, 640.0),
            Some(button),
            Some(true),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        let wheel = calculate_menu_layout(
            (860.0, 640.0),
            Some(button),
            None,
            Some(true),
            None,
            false,
            false,
        )
        .unwrap();
        for previous in [button, full, wheel] {
            let retained = calculate_menu_layout(
                (860.0, 640.0),
                Some(previous),
                None,
                None,
                None,
                false,
                false,
            )
            .unwrap();
            assert_eq!(retained, previous);
            for (expanded, wheel_flag, expected) in [
                (Some(true), None, full),
                (Some(false), None, button),
                (None, Some(true), wheel),
                (Some(true), Some(true), wheel),
                (Some(false), Some(true), wheel),
            ] {
                let layout = calculate_menu_layout(
                    (860.0, 640.0),
                    Some(previous),
                    expanded,
                    wheel_flag,
                    None,
                    false,
                    false,
                )
                .unwrap();
                assert_eq!(layout, expected);
                assert_eq!(trigger(layout), trigger(button));
                assert!(!(layout.expanded && layout.wheel));
            }
        }
        let no_headless = calculate_menu_layout(
            (860.0, 640.0),
            Some(wheel),
            Some(false),
            Some(false),
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(no_headless, button);
    }

    #[test]
    fn wheel_drag_positions_are_current_bounds_and_resize_clamps_button_inside() {
        let button =
            calculate_menu_layout((860.0, 640.0), None, None, None, None, false, false).unwrap();
        let wheel = calculate_menu_layout(
            (860.0, 640.0),
            Some(button),
            None,
            Some(true),
            None,
            false,
            false,
        )
        .unwrap();
        let moved = calculate_menu_layout(
            (860.0, 640.0),
            Some(wheel),
            None,
            None,
            Some((100.0, 140.0)),
            false,
            false,
        )
        .unwrap();
        assert_eq!((moved.x, moved.y), (100.0, 140.0));
        assert_eq!(
            (moved.button_x, moved.button_y),
            (wheel.button_x, wheel.button_y)
        );
        let closed = calculate_menu_layout(
            (860.0, 640.0),
            Some(moved),
            Some(false),
            None,
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(trigger(closed), trigger(moved));
        assert_eq!((closed.x, closed.y), (moved.x, moved.y));
        for viewport in [(640.0, 480.0), (240.0, 220.0), (40.0, 30.0), (0.0, 0.0)] {
            let resized =
                calculate_menu_layout(viewport, Some(wheel), None, None, None, false, false)
                    .unwrap();
            assert!(resized.wheel);
            assert_button_inside(resized);
            assert!(resized.x >= 0.0 && resized.y >= 0.0);
            assert!(resized.width <= (viewport.0 - 24.0).max(1.0));
            assert!(resized.height <= (viewport.1 - 24.0).max(1.0));
        }
    }

    #[test]
    fn wheel_geometry_uses_logical_client_coordinates_at_every_dpi() {
        let mut baseline = None;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let viewport = (860.0 * scale / scale, 640.0 * scale / scale);
            let button =
                calculate_menu_layout(viewport, None, None, None, None, false, false).unwrap();
            let wheel =
                calculate_menu_layout(viewport, Some(button), None, Some(true), None, false, false)
                    .unwrap();
            assert_eq!(trigger(wheel), (804.0, 12.0));
            if let Some(expected) = baseline {
                assert_eq!(wheel, expected);
            }
            baseline = Some(wheel);
        }
    }

    #[test]
    fn dragging_and_resizing_keep_the_whole_menu_reachable() {
        let open = calculate_menu_layout(
            (860.0, 640.0),
            None,
            Some(true),
            None,
            Some((5000.0, -50.0)),
            true,
            false,
        )
        .unwrap();
        assert_eq!(open.y, MENU_MARGIN);
        assert_eq!(open.x + open.width, 848.0);
        let smaller =
            calculate_menu_layout((240.0, 220.0), Some(open), None, None, None, true, false)
                .unwrap();
        assert_eq!((smaller.width, smaller.height), (216.0, 196.0));
        assert_eq!((smaller.x, smaller.y), (MENU_MARGIN, MENU_MARGIN));
        let tiny = calculate_menu_layout((0.0, 0.0), Some(smaller), None, None, None, true, false)
            .unwrap();
        assert_eq!((tiny.width, tiny.height), (1.0, 1.0));
        assert_eq!((tiny.x, tiny.y), (0.0, 0.0));
    }

    #[test]
    fn menu_rejects_non_finite_drag_coordinates() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(calculate_menu_layout(
                (860.0, 640.0),
                None,
                None,
                None,
                Some((value, 0.0)),
                false,
                false
            )
            .is_err());
            assert!(calculate_menu_layout(
                (860.0, 640.0),
                None,
                None,
                None,
                Some((0.0, value)),
                false,
                false
            )
            .is_err());
        }
    }
}
