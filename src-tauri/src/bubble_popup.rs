//! 独立划词弹泡 module。
//!
//! 钉住且可见的卡片不再被新划词打扰：取词成功后在光标旁弹出独立的 `bubble` 窗口
//! （与 overlay 悬浮窗互不隶属），卡片保持原样。动作选择经 `bubble-action`
//! 事件转发给 overlay 窗口，由对话工作区在卡片里开新标签执行。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tauri::AppHandle;

use crate::window_manager;

// Zero is hidden. A delayed click must never consume a newer selection.
static SELECTION: AtomicU64 = AtomicU64::new(0);
static BUBBLE_DRAGGING: AtomicBool = AtomicBool::new(false);

/// 在光标位置显示弹泡；不抢焦点，置顶显示。
pub fn show(app: &AppHandle, id: u64, cursor: (i32, i32), size: (i32, i32)) {
    SELECTION.store(id, Ordering::SeqCst);
    window_manager::show_bubble_popup_at(app, cursor.0, cursor.1, size.0, size.1);
}

fn claim(current: &AtomicU64, id: u64) -> bool {
    id != 0
        && current
            .compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
}

pub fn consume(app: &AppHandle, id: u64) -> bool {
    if !claim(&SELECTION, id) {
        return false;
    }
    window_manager::hide_bubble_popup(app);
    crate::overlay::pinned_card_visible(app)
}

pub fn hide(app: &AppHandle) {
    if SELECTION.swap(0, Ordering::SeqCst) != 0 {
        // Avoid calling synchronous window APIs from the low-level input hook.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if SELECTION.load(Ordering::SeqCst) == 0 {
                window_manager::hide_bubble_popup(&handle);
            }
        });
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    SELECTION.load(Ordering::SeqCst) != 0 && window_manager::bubble_popup_is_visible(app)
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

#[test]
fn delayed_click_cannot_consume_new_or_dismissed_selection() {
    let current = AtomicU64::new(2);
    assert!(!claim(&current, 1));
    assert!(claim(&current, 2));
    assert!(!claim(&current, 2));
    assert!(!claim(&current, 0));
}
