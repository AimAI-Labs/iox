//! A one-use edit target belongs to the most recent selection, never to saved history.
use super::*;
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::UI::Accessibility::{
    IUIAutomationValuePattern, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    UIA_ValuePatternId,
};
use windows_sys::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_GETSEL, EM_REPLACESEL};

const MAX_UNITS: usize = 1_000_000;
const EXPIRED: &str = "selectionChanged";
const FAILED: &str = "replaceFailed";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Focus {
    root: usize,
    control: usize,
    pid: u32,
    thread: u32,
}

#[derive(PartialEq, Eq)]
enum Anchor {
    Edit {
        start: u32,
        end: u32,
    },
    Accessible {
        runtime: Vec<i32>,
        start: usize,
        value: blake3::Hash,
    },
}

pub(super) struct Target {
    focus: Focus,
    anchor: Anchor,
    original: blake3::Hash,
    captured: Instant,
}

static TARGET: Mutex<Option<(u64, Target)>> = Mutex::new(None);

pub(crate) fn clear() {
    if let Ok(mut current) = TARGET.lock() {
        *current = None;
    }
}

pub(super) fn remember(id: u64, target: Option<Target>) {
    if let Ok(mut current) = TARGET.lock() {
        *current = target.map(|target| (id, target));
    }
}

fn take_target(current: &mut Option<(u64, Target)>, id: u64, original: &str) -> Option<Target> {
    let (key, target) = current.as_ref()?;
    if *key != id
        || target.original != blake3::hash(original.as_bytes())
        || target.captured.elapsed() > Duration::from_secs(600)
    {
        return None;
    }
    current.take().map(|(_, target)| target)
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: borrowed HWND and writable buffer, length supplied in UTF-16 units.
    let n = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..n.max(0) as usize])
}

pub(super) fn focused_window() -> Option<Focus> {
    // SAFETY: handles are borrowed for these queries. Only scalar identities cross threads.
    unsafe {
        let root = GetForegroundWindow();
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(root, &mut pid);
        if thread == 0 || pid == std::process::id() || pid == 0 {
            return None;
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(thread, &mut info) == 0
            || info.hwndActive != root
            || info.hwndFocus.is_null()
            || IsWindowEnabled(info.hwndFocus) == 0
            || GetAncestor(info.hwndFocus, GA_ROOT) != root
        {
            return None;
        }
        Some(Focus {
            root: root as usize,
            control: info.hwndFocus as usize,
            pid,
            thread,
        })
    }
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// Only system messages below WM_USER are used. Windows marshals their pointer arguments.
fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut result = 0;
    // SAFETY: private callers keep the matching message buffers live for this synchronous call.
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            w,
            l,
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            350,
            &mut result,
        )
    };
    (ok != 0).then_some(result)
}

fn edit_text(hwnd: HWND) -> Option<Vec<u16>> {
    let size = send(hwnd, WM_GETTEXTLENGTH, 0, 0)?;
    if size > MAX_UNITS {
        return None;
    }
    let mut text = vec![0u16; size + 1];
    let written = send(hwnd, WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
    if written > size {
        return None;
    }
    text.truncate(written);
    Some(text)
}

fn edit_anchor(hwnd: HWND, expected: &str) -> Option<Anchor> {
    // SAFETY: read-only style query on a borrowed handle.
    if unsafe { GetWindowLongW(hwnd, GWL_STYLE) } & (ES_READONLY | ES_PASSWORD) != 0 {
        return None;
    }
    let (mut start, mut end) = (0u32, 0u32);
    send(
        hwnd,
        EM_GETSEL,
        &mut start as *mut _ as usize,
        &mut end as *mut _ as isize,
    )?;
    let text = edit_text(hwnd)?;
    let selected = String::from_utf16(text.get(start as usize..end as usize)?).ok()?;
    (start < end && normalize(&selected) == normalize(expected))
        .then_some(Anchor::Edit { start, end })
}

fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    // SAFETY: UIA returns an owned one-dimensional SAFEARRAY of signed 32-bit IDs.
    // The closure keeps all early returns inside the lifetime of the array.
    unsafe {
        let array = element.GetRuntimeId().ok()?;
        if array.is_null() {
            return None;
        }
        let result = (|| {
            let lo = SafeArrayGetLBound(array, 1).ok()?;
            let hi = SafeArrayGetUBound(array, 1).ok()?;
            if !(0..64).contains(&hi.checked_sub(lo)?) {
                return None;
            }
            (lo..=hi)
                .map(|i| {
                    let mut value = 0i32;
                    SafeArrayGetElement(array, &i, (&mut value as *mut i32).cast()).ok()?;
                    Some(value)
                })
                .collect()
        })();
        let _ = SafeArrayDestroy(array);
        result
    }
}

fn with_editable<T>(read: impl FnOnce(&IUIAutomationElement, String) -> Option<T>) -> Option<T> {
    // SAFETY: all COM interfaces are scoped to this apartment. The worker may already
    // be initialized as MTA, in which case we reuse it without taking an extra reference.
    unsafe {
        let result = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if result.is_err() && result != windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return None;
        }
        let _apartment = result.is_ok().then(|| ComApartment);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        if element.CurrentIsPassword().ok()?.as_bool()
            || !element.CurrentIsEnabled().ok()?.as_bool()
            || !element.CurrentHasKeyboardFocus().ok()?.as_bool()
        {
            return None;
        }
        let field = element
            .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .ok()?;
        if field.CurrentIsReadOnly().ok()?.as_bool() {
            return None;
        }
        let value = field.CurrentValue().ok()?;
        if value.len() > MAX_UNITS {
            return None;
        }
        read(&element, normalize(&value.to_string()))
    }
}

fn accessible_anchor(expected: &str) -> Option<Anchor> {
    with_editable(|element, value| {
        // SAFETY: read exactly one selection and its prefix on the current UIA thread.
        unsafe {
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            let ranges = pattern.GetSelection().ok()?;
            if ranges.Length().ok()? != 1 {
                return None;
            }
            let range = ranges.GetElement(0).ok()?;
            let text = normalize(&range.GetText(-1).ok()?.to_string());
            if text != normalize(expected) {
                return None;
            }
            let before = pattern.DocumentRange().ok()?;
            before
                .MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &range,
                    TextPatternRangeEndpoint_Start,
                )
                .ok()?;
            let prefix = normalize(&before.GetText(-1).ok()?.to_string());
            if !value.strip_prefix(&prefix)?.starts_with(&text) {
                return None;
            }
            Some(Anchor::Accessible {
                runtime: runtime_id(element)?,
                start: prefix.len(),
                value: blake3::hash(value.as_bytes()),
            })
        }
    })
}

fn paste_accessible(
    focus: Focus,
    original: &str,
    corrected: &str,
    runtime: &[i32],
    start: usize,
    value: blake3::Hash,
) -> Option<()> {
    use windows_sys::Win32::System::DataExchange::CountClipboardFormats;
    // SAFETY: no pressed modifiers, no synthetic hotkeys sent to a different foreground window.
    if [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(*key as i32) < 0 })
    {
        return None;
    }
    let mut clipboard = Clipboard::new().ok()?;
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let backup = clipboard.get_text().ok();
    if backup.is_none() && unsafe { CountClipboardFormats() } != 0 {
        return None;
    }
    if focused_window()? != focus || unsafe { GetClipboardSequenceNumber() } != sequence {
        return None;
    }
    clipboard.set_text(corrected.to_owned()).ok()?;
    let ours = unsafe { GetClipboardSequenceNumber() };
    let sent = simulate_ctrl_key(VK_V, || {
        focused_window() == Some(focus) && unsafe { GetClipboardSequenceNumber() } == ours
    });
    let corrected = normalize(corrected);
    let original = normalize(original);
    let mut changed = false;
    if sent {
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(30));
            if focused_window() != Some(focus) {
                break;
            }
            changed = with_editable(|element, mut current| {
                if runtime_id(element)? != runtime || !current.get(start..)?.starts_with(&corrected)
                {
                    return Some(false);
                }
                current.replace_range(start..start + corrected.len(), &original);
                Some(blake3::hash(current.as_bytes()) == value)
            })
            .unwrap_or(false);
            if changed {
                break;
            }
        }
    }
    if unsafe { GetClipboardSequenceNumber() } == ours {
        if let Some(text) = backup {
            let _ = clipboard.set_text(text);
        } else {
            let _ = clipboard.clear();
        }
    }
    changed.then_some(())
}

fn anchor(focus: Focus, expected: &str) -> Option<Anchor> {
    let hwnd = focus.control as HWND;
    let class = class_name(hwnd).to_ascii_lowercase();
    if class == "edit" || class.starts_with("richedit") || class.starts_with("windowsforms10.edit.")
    {
        edit_anchor(hwnd, expected)
    } else {
        accessible_anchor(expected)
    }
}

pub(super) fn capture(focus: Focus, original: &str) -> Option<Target> {
    if focused_window()? != focus
        || original.trim().is_empty()
        || original.len() > MAX_UNITS
        || !can_simulate_copy(
            &class_name(focus.root as HWND),
            &trigger::foreground_process_name()?,
        )
    {
        return None;
    }
    let anchor = anchor(focus, original)?;
    Some(Target {
        focus,
        anchor,
        original: blake3::hash(original.as_bytes()),
        captured: Instant::now(),
    })
}

fn restore_focus(focus: Focus, overlay: usize) -> bool {
    // SAFETY: check the owning process and thread before activating the recorded top-level window.
    unsafe {
        let root = focus.root as HWND;
        let mut pid = 0;
        if GetWindowThreadProcessId(root, &mut pid) != focus.thread
            || pid != focus.pid
            || IsWindowVisible(root) == 0
            || IsIconic(root) != 0
        {
            return false;
        }
        let current = GetForegroundWindow();
        if current != root {
            if current as usize != overlay {
                return false;
            }
            // Activation across input queues can finish after SetForegroundWindow returns.
            // Only the verified foreground and focused child below authorize a write.
            SetForegroundWindow(root);
        }
    }
    let mut stable = false;
    for _ in 0..25 {
        if focused_window() == Some(focus) {
            if stable {
                return true;
            }
            stable = true;
        } else {
            stable = false;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn replace_edit(focus: Focus, start: u32, end: u32, original: &str, corrected: &str) -> Option<()> {
    let hwnd = focus.control as HWND;
    let mut doc = edit_text(hwnd)?;
    let range = start as usize..end as usize;
    if normalize(&String::from_utf16(doc.get(range.clone())?).ok()?) != normalize(original) {
        return None;
    }
    let text = normalize(corrected);
    // SAFETY: style is queried only while validating this same edit control.
    if text.contains('\n') && unsafe { GetWindowLongW(hwnd, GWL_STYLE) } & ES_MULTILINE == 0 {
        return None;
    }
    let mut wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().collect();
    doc.splice(range, wide.iter().copied());
    if doc.len() > MAX_UNITS || doc.len() > send(hwnd, EM_GETLIMITTEXT, 0, 0)? {
        return None;
    }
    wide.push(0);
    if edit_anchor(hwnd, original)? != (Anchor::Edit { start, end }) || focused_window()? != focus {
        return None;
    }
    // TRUE makes the change undoable. No clipboard write or synthetic typing is needed.
    send(hwnd, EM_REPLACESEL, 1, wide.as_ptr() as isize)?;
    (edit_text(hwnd)? == doc).then_some(())
}

fn replace(id: u64, original: &str, corrected: &str, overlay: usize) -> Result<(), &'static str> {
    if corrected.trim().is_empty()
        || corrected.contains('\0')
        || corrected.len() > MAX_UNITS
        || normalize(original) == normalize(corrected)
    {
        return Err(FAILED);
    }
    let _guard = CLIPBOARD_LOCK.lock().map_err(|_| FAILED)?;
    let target =
        take_target(&mut *TARGET.lock().map_err(|_| FAILED)?, id, original).ok_or(EXPIRED)?;
    if !restore_focus(target.focus, overlay)
        || anchor(target.focus, original).as_ref() != Some(&target.anchor)
    {
        return Err(EXPIRED);
    }
    match target.anchor {
        Anchor::Edit { start, end } => replace_edit(target.focus, start, end, original, corrected),
        Anchor::Accessible {
            runtime,
            start,
            value,
        } => paste_accessible(target.focus, original, corrected, &runtime, start, value),
    }
    .ok_or(FAILED)
}

#[tauri::command]
pub async fn replace_selection(
    webview: tauri::Webview,
    selection_id: u64,
    original: String,
    corrected: String,
) -> Result<(), &'static str> {
    if webview.label() != "overlay" || !window_manager::overlay_is_visible(webview.app_handle()) {
        return Err(FAILED);
    }
    let overlay = webview.window().hwnd().map_err(|_| FAILED)?.0 as usize;
    tauri::async_runtime::spawn_blocking(move || {
        replace(selection_id, &original, &corrected, overlay)
    })
    .await
    .map_err(|_| FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            focus: Focus {
                root: 1,
                control: 2,
                pid: 3,
                thread: 4,
            },
            anchor: Anchor::Edit { start: 2, end: 6 },
            original: blake3::hash(b"text"),
            captured: Instant::now(),
        }
    }

    #[test]
    fn replacement_requires_the_current_id_and_exact_source_once() {
        let mut live = Some((12, target()));
        assert!(take_target(&mut live, 11, "text").is_none());
        assert!(take_target(&mut live, 12, "other").is_none());
        assert!(take_target(&mut live, 12, "text").is_some());
        assert!(take_target(&mut live, 12, "text").is_none());
        let mut old = target();
        old.captured -= Duration::from_secs(601);
        assert!(take_target(&mut Some((13, old)), 13, "text").is_none());
    }

    #[test]
    fn refuse_empty_unchanged_and_embedded_nul_before_accessing_a_window() {
        for replacement in ["", "  ", "ab\0c", "a\nb"] {
            assert_eq!(replace(1, "a\r\nb", replacement, 0), Err(FAILED));
        }
    }

    #[test]
    fn native_edit_requires_the_original_range_and_a_writable_control() {
        use windows_sys::Win32::UI::Controls::{EM_SETREADONLY, EM_SETSEL};
        // SAFETY: private hidden control created and destroyed by this test thread.
        unsafe {
            let class = windows_sys::w!("EDIT");
            let hwnd = CreateWindowExW(
                0,
                class,
                windows_sys::w!("a甲a甲"),
                WS_POPUP,
                0,
                0,
                100,
                60,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            send(hwnd, EM_SETSEL, 1, 2).unwrap();
            let original = edit_anchor(hwnd, "甲").unwrap();
            assert!(edit_anchor(hwnd, "乙").is_none());
            send(hwnd, EM_SETSEL, 3, 4).unwrap();
            assert!(edit_anchor(hwnd, "甲").unwrap() != original);
            send(hwnd, EM_SETREADONLY, 1, 0).unwrap();
            assert!(edit_anchor(hwnd, "甲").is_none());
            DestroyWindow(hwnd);
        }
    }
}
