//! 独立划词弹泡 module。
//!
//! 钉住且可见的卡片不再被新划词打扰：取词成功后在光标旁弹出独立的 `bubble` 窗口
//! （与 overlay 悬浮窗互不隶属），卡片保持原样。动作选择经 `bubble-action`
//! 事件转发给 overlay 窗口，由对话工作区在卡片里开新标签执行。

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::AppHandle;

use crate::window_manager;

static BUBBLE_VISIBLE: AtomicBool = AtomicBool::new(false);
static BUBBLE_DRAGGING: AtomicBool = AtomicBool::new(false);

/// 在光标位置显示弹泡；不抢焦点，置顶显示。
pub fn show(app: &AppHandle, cursor: (i32, i32), size: (i32, i32)) {
    window_manager::show_bubble_popup_at(app, cursor.0, cursor.1, size.0, size.1);
    BUBBLE_VISIBLE.store(true, Ordering::SeqCst);
}

/// 隐藏弹泡（幂等：重复调用只是再隐藏一次）。
pub fn hide(app: &AppHandle) {
    BUBBLE_VISIBLE.store(false, Ordering::SeqCst);
    window_manager::hide_bubble_popup(app);
}

pub fn is_visible(app: &AppHandle) -> bool {
    BUBBLE_VISIBLE.load(Ordering::SeqCst) && window_manager::bubble_popup_is_visible(app)
}

/// 弹泡拖动循环进行中：拖动期间不取词。
pub fn is_dragging() -> bool {
    BUBBLE_DRAGGING.load(Ordering::SeqCst)
}

/// 在原生拖动循环期间持有「正在拖动」标记，只搬运弹泡窗口，不影响卡片。
pub fn drag(app: &AppHandle) {
    if BUBBLE_DRAGGING.swap(true, Ordering::SeqCst) {
        return;
    }
    window_manager::run_window_drag_loop(app, "bubble");
    BUBBLE_DRAGGING.store(false, Ordering::SeqCst);
}

/// 屏幕物理坐标是否落在弹泡窗口内（仅当它可见时）。
pub fn is_point_inside(app: &AppHandle, x: i32, y: i32) -> bool {
    is_visible(app) && window_manager::is_point_inside_window(app, "bubble", x, y)
}
