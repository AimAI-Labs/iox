//! A one-use edit target belongs to the most recent selection, never to saved history.
use super::*;
use arboard::ImageData;
use windows::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::System::Variant::VT_BOOL;
use windows::Win32::UI::Accessibility::{
    IUIAutomationTextRange, IUIAutomationValuePattern, TextPatternRangeEndpoint_End,
    TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_EditControlTypeId,
    UIA_IsReadOnlyAttributeId, UIA_ValuePatternId,
};
use windows_sys::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_GETSEL, EM_REPLACESEL};

const MAX_UNITS: usize = 1_000_000;
const CONTEXT_CHARS: i32 = 64;
const EXPIRED: &str = "selectionChanged";
const MODIFIERS_HELD: &str = "modifiersHeld";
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
        is_richedit: bool,
    },
    AccessibleValue {
        runtime: Vec<i32>,
        start: usize,
        value: blake3::Hash,
    },
    AccessibleText {
        runtime: Vec<i32>,
        before_hash: blake3::Hash,
        after_hash: blake3::Hash,
        before_chars: usize,
        after_chars: usize,
    },
}

pub(super) struct Target {
    focus: Focus,
    anchor: Anchor,
    original: blake3::Hash,
    captured: Instant,
}

enum ClipboardBackup {
    Text(String),
    Image(ImageData<'static>),
    Empty,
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

fn target_matches(current: &Option<(u64, Target)>, id: u64, original: &str) -> bool {
    let Some((key, target)) = current.as_ref() else {
        return false;
    };
    *key == id
        && target.original == blake3::hash(original.as_bytes())
        && target.captured.elapsed() <= Duration::from_secs(600)
}

fn peek_target_focus(current: &Option<(u64, Target)>, id: u64, original: &str) -> Option<Focus> {
    target_matches(current, id, original).then(|| current.as_ref().unwrap().1.focus)
}

fn take_target(current: &mut Option<(u64, Target)>, id: u64, original: &str) -> Option<Target> {
    if !target_matches(current, id, original) {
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
        if thread == 0 || pid == std::process::id() || pid == 0 || IsWindowEnabled(root) == 0 {
            return None;
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        let control = if GetGUIThreadInfo(thread, &mut info) != 0
            && info.hwndActive == root
            && !info.hwndFocus.is_null()
            && IsWindowEnabled(info.hwndFocus) != 0
            && GetAncestor(info.hwndFocus, GA_ROOT) == root
        {
            info.hwndFocus as usize
        } else {
            // Hosted/windowless editors (e.g. cross-process frames) fall back to the root HWND;
            // UIA verifies the real focused element's PID and keyboard focus before acting.
            root as usize
        };
        Some(Focus {
            root: root as usize,
            control,
            pid,
            thread,
        })
    }
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// RichEdit counts `\r\n` as one unit in `EM_GETSEL`, whereas `WM_GETTEXT` returns `\r\n`.
fn richedit_range_in_crlf(raw: &[u16], start: usize, end: usize) -> Option<std::ops::Range<usize>> {
    if start > end {
        return None;
    }
    let mut pos = 0usize;
    let mut unit = 0usize;
    let mut start_idx = None;
    let mut end_idx = None;
    while pos <= raw.len() {
        if unit == start && start_idx.is_none() {
            start_idx = Some(pos);
        }
        if unit == end {
            end_idx = Some(pos);
            break;
        }
        if pos == raw.len() {
            break;
        }
        if raw[pos] == b'\r' as u16 && raw.get(pos + 1) == Some(&(b'\n' as u16)) {
            pos += 2;
        } else {
            pos += 1;
        }
        unit += 1;
    }
    Some(start_idx?..end_idx?)
}

fn edit_slice_range(
    raw: &[u16],
    start: u32,
    end: u32,
    is_richedit: bool,
) -> Option<std::ops::Range<usize>> {
    if is_richedit {
        richedit_range_in_crlf(raw, start as usize, end as usize)
    } else {
        let (s, e) = (start as usize, end as usize);
        (s < e && e <= raw.len()).then_some(s..e)
    }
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

fn edit_anchor(hwnd: HWND, expected: &str, is_richedit: bool) -> Option<Anchor> {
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
    let range = edit_slice_range(&text, start, end, is_richedit)?;
    let selected = String::from_utf16(text.get(range)?).ok()?;
    (start < end && normalize(&selected) == normalize(expected)).then_some(Anchor::Edit {
        start,
        end,
        is_richedit,
    })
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

fn with_uia_focus<T>(
    focus: Focus,
    read: impl FnOnce(&IUIAutomationElement, Option<String>) -> Option<T>,
) -> Option<T> {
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
        if element.CurrentProcessId().ok()? as u32 != focus.pid
            || element.CurrentIsPassword().ok()?.as_bool()
            || !element.CurrentIsEnabled().ok()?.as_bool()
            || !element.CurrentHasKeyboardFocus().ok()?.as_bool()
        {
            return None;
        }
        let value =
            match element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                Ok(field) => {
                    if field.CurrentIsReadOnly().ok()?.as_bool() {
                        return None;
                    }
                    let raw = field.CurrentValue().ok()?;
                    if raw.len() > MAX_UNITS {
                        return None;
                    }
                    Some(normalize(&raw.to_string()))
                }
                Err(_) => None,
            };
        read(&element, value)
    }
}

fn text_range_readonly(range: &IUIAutomationTextRange) -> Option<bool> {
    // SAFETY: `range` belongs to the caller's live UIA apartment; VARIANT clears on drop.
    unsafe {
        let variant = range.GetAttributeValue(UIA_IsReadOnlyAttributeId).ok()?;
        if variant.Anonymous.Anonymous.vt == VT_BOOL {
            Some(variant.Anonymous.Anonymous.Anonymous.boolVal.as_bool())
        } else {
            None
        }
    }
}

fn read_context_before(
    range: &IUIAutomationTextRange,
    max_chars: i32,
) -> Option<(blake3::Hash, usize)> {
    if max_chars <= 0 {
        return Some((blake3::hash(b""), 0));
    }
    // SAFETY: clones stay inside the active UIA apartment and are dropped before return.
    unsafe {
        let before = range.Clone().ok()?;
        before
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                range,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?;
        before
            .MoveEndpointByUnit(
                TextPatternRangeEndpoint_Start,
                TextUnit_Character,
                -max_chars,
            )
            .ok()?;
        let text = normalize(&before.GetText(-1).ok()?.to_string());
        let chars = text.chars().count();
        Some((blake3::hash(text.as_bytes()), chars))
    }
}

fn read_context_after(
    range: &IUIAutomationTextRange,
    max_chars: i32,
) -> Option<(blake3::Hash, usize)> {
    if max_chars <= 0 {
        return Some((blake3::hash(b""), 0));
    }
    // SAFETY: clones stay inside the active UIA apartment and are dropped before return.
    unsafe {
        let after = range.Clone().ok()?;
        after
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_Start,
                range,
                TextPatternRangeEndpoint_End,
            )
            .ok()?;
        after
            .MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, max_chars)
            .ok()?;
        let text = normalize(&after.GetText(-1).ok()?.to_string());
        let chars = text.chars().count();
        Some((blake3::hash(text.as_bytes()), chars))
    }
}

fn accessible_anchor(focus: Focus, expected: &str) -> Option<Anchor> {
    with_uia_focus(focus, |element, maybe_value| {
        // SAFETY: read exactly one selection and its surrounding text on the current UIA thread.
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
            if let Some(value) = maybe_value {
                if let Ok(before) = pattern.DocumentRange() {
                    if before
                        .MoveEndpointByRange(
                            TextPatternRangeEndpoint_End,
                            &range,
                            TextPatternRangeEndpoint_Start,
                        )
                        .is_ok()
                    {
                        if let Ok(prefix_raw) = before.GetText(-1) {
                            let prefix = normalize(&prefix_raw.to_string());
                            if value
                                .strip_prefix(&prefix)
                                .is_some_and(|rest| rest.starts_with(&text))
                            {
                                return Some(Anchor::AccessibleValue {
                                    runtime: runtime_id(element)?,
                                    start: prefix.len(),
                                    value: blake3::hash(value.as_bytes()),
                                });
                            }
                        }
                    }
                }
            }
            // Fallback for editors without a full ValuePattern (e.g. Word, contenteditable, Monaco).
            let readonly = text_range_readonly(&range);
            if readonly == Some(true) {
                return None;
            }
            if readonly.is_none() && element.CurrentControlType().ok()? != UIA_EditControlTypeId {
                return None;
            }
            let (before_hash, before_chars) = read_context_before(&range, CONTEXT_CHARS)?;
            let (after_hash, after_chars) = read_context_after(&range, CONTEXT_CHARS)?;
            Some(Anchor::AccessibleText {
                runtime: runtime_id(element)?,
                before_hash,
                after_hash,
                before_chars,
                after_chars,
            })
        }
    })
}

fn modifiers_held() -> bool {
    // SAFETY: stateless keyboard state query; no handles are borrowed.
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(*key as i32) < 0 })
}

fn backup_clipboard(clipboard: &mut Clipboard) -> ClipboardBackup {
    if let Ok(text) = clipboard.get_text() {
        return ClipboardBackup::Text(text);
    }
    if let Ok(image) = clipboard.get_image() {
        return ClipboardBackup::Image(image);
    }
    ClipboardBackup::Empty
}

fn restore_clipboard(clipboard: &mut Clipboard, backup: ClipboardBackup) {
    match backup {
        ClipboardBackup::Text(text) => {
            let _ = clipboard.set_text(text);
        }
        ClipboardBackup::Image(image) => {
            let _ = clipboard.set_image(image);
        }
        ClipboardBackup::Empty => {
            let _ = clipboard.clear();
        }
    }
}

fn paste_with_backup(
    focus: Focus,
    corrected: &str,
    mut verify: impl FnMut() -> bool,
) -> Option<()> {
    if modifiers_held() {
        return None;
    }
    let mut clipboard = Clipboard::new().ok()?;
    // SAFETY: sequence number query borrows no handles.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let backup = backup_clipboard(&mut clipboard);
    if focused_window()? != focus || unsafe { GetClipboardSequenceNumber() } != sequence {
        return None;
    }
    clipboard.set_text(corrected.to_owned()).ok()?;
    // SAFETY: sequence number query borrows no handles.
    let ours = unsafe { GetClipboardSequenceNumber() };
    let sent = simulate_ctrl_key(VK_V, || {
        !modifiers_held()
            && focused_window() == Some(focus)
            && unsafe { GetClipboardSequenceNumber() } == ours
    });
    let mut changed = false;
    if sent {
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(30));
            if focused_window() != Some(focus) {
                break;
            }
            if verify() {
                changed = true;
                break;
            }
        }
    }
    // SAFETY: sequence number query borrows no handles.
    if unsafe { GetClipboardSequenceNumber() } == ours {
        restore_clipboard(&mut clipboard, backup);
    }
    changed.then_some(())
}

fn paste_accessible_value(
    focus: Focus,
    original: &str,
    corrected: &str,
    runtime: &[i32],
    start: usize,
    value: blake3::Hash,
) -> Option<()> {
    let expected = normalize(corrected);
    let source = normalize(original);
    paste_with_backup(focus, corrected, || {
        with_uia_focus(focus, |element, current| {
            let mut current = current?;
            if runtime_id(element)? != runtime || !current.get(start..)?.starts_with(&expected) {
                return Some(false);
            }
            current.replace_range(start..start + expected.len(), &source);
            Some(blake3::hash(current.as_bytes()) == value)
        })
        .unwrap_or(false)
    })
}

fn range_matches_pasted(
    candidate: &IUIAutomationTextRange,
    corrected: &str,
    before_hash: blake3::Hash,
    after_hash: blake3::Hash,
    before_chars: usize,
    after_chars: usize,
) -> bool {
    // SAFETY: `candidate` belongs to the caller's live UIA apartment.
    let text = unsafe { candidate.GetText(-1) }
        .ok()
        .map(|s| normalize(&s.to_string()));
    if text.as_deref() != Some(corrected) {
        return false;
    }
    if before_chars > 0 {
        let Some((hash, _)) = read_context_before(candidate, before_chars as i32) else {
            return false;
        };
        if hash != before_hash {
            return false;
        }
    }
    if after_chars > 0 {
        let Some((hash, _)) = read_context_after(candidate, after_chars as i32) else {
            return false;
        };
        if hash != after_hash {
            return false;
        }
    }
    true
}

fn paste_accessible_text(
    focus: Focus,
    corrected: &str,
    runtime: &[i32],
    before_hash: blake3::Hash,
    after_hash: blake3::Hash,
    before_chars: usize,
    after_chars: usize,
) -> Option<()> {
    let expected = normalize(corrected);
    let char_len = expected.chars().count() as i32;
    let crlf_len = expected.replace('\n', "\r\n").chars().count() as i32;
    paste_with_backup(focus, corrected, || {
        with_uia_focus(focus, |element, _| {
            if runtime_id(element)? != runtime {
                return Some(false);
            }
            // SAFETY: selection queries remain scoped to this UIA apartment.
            unsafe {
                let pattern = element
                    .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                    .ok()?;
                let ranges = pattern.GetSelection().ok()?;
                if ranges.Length().ok()? != 1 {
                    return Some(false);
                }
                let selected = ranges.GetElement(0).ok()?;
                if range_matches_pasted(
                    &selected,
                    &expected,
                    before_hash,
                    after_hash,
                    before_chars,
                    after_chars,
                ) {
                    return Some(true);
                }
                for back in [char_len, crlf_len] {
                    if back <= 0 {
                        continue;
                    }
                    let Ok(candidate) = selected.Clone() else {
                        continue;
                    };
                    if candidate
                        .MoveEndpointByRange(
                            TextPatternRangeEndpoint_Start,
                            &selected,
                            TextPatternRangeEndpoint_End,
                        )
                        .is_err()
                        || candidate
                            .MoveEndpointByUnit(
                                TextPatternRangeEndpoint_Start,
                                TextUnit_Character,
                                -back,
                            )
                            .is_err()
                    {
                        continue;
                    }
                    if range_matches_pasted(
                        &candidate,
                        &expected,
                        before_hash,
                        after_hash,
                        before_chars,
                        after_chars,
                    ) {
                        return Some(true);
                    }
                }
                Some(false)
            }
        })
        .unwrap_or(false)
    })
}

fn anchor(focus: Focus, expected: &str) -> Option<Anchor> {
    let hwnd = focus.control as HWND;
    let class = class_name(hwnd).to_ascii_lowercase();
    let is_richedit = class.starts_with("richedit");
    let is_edit = class == "edit" || is_richedit || class.starts_with("windowsforms10.edit.");
    if is_edit {
        if let Some(found) = edit_anchor(hwnd, expected, is_richedit) {
            return Some(found);
        }
    }
    accessible_anchor(focus, expected)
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
            let mut current_pid = 0;
            GetWindowThreadProcessId(current, &mut current_pid);
            if current as usize != overlay && current_pid != std::process::id() {
                return false;
            }
            window_manager::bring_window_to_foreground(root);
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

fn replace_edit(
    focus: Focus,
    start: u32,
    end: u32,
    is_richedit: bool,
    original: &str,
    corrected: &str,
) -> Option<()> {
    let hwnd = focus.control as HWND;
    let mut doc = edit_text(hwnd)?;
    let range = edit_slice_range(&doc, start, end, is_richedit)?;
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
    if edit_anchor(hwnd, original, is_richedit)?
        != (Anchor::Edit {
            start,
            end,
            is_richedit,
        })
        || focused_window()? != focus
    {
        return None;
    }
    // TRUE makes the change undoable. No clipboard write or synthetic typing is needed.
    send(hwnd, EM_REPLACESEL, 1, wide.as_ptr() as isize)?;
    let actual = normalize(&String::from_utf16(&edit_text(hwnd)?).ok()?);
    let expected = normalize(&String::from_utf16(&doc).ok()?);
    (actual == expected).then_some(())
}

fn replace_with_state(
    id: u64,
    original: &str,
    corrected: &str,
    overlay: usize,
    held_modifiers: bool,
) -> Result<(), &'static str> {
    if corrected.trim().is_empty()
        || corrected.contains('\0')
        || corrected.len() > MAX_UNITS
        || normalize(original) == normalize(corrected)
    {
        return Err(FAILED);
    }
    if held_modifiers {
        return Err(MODIFIERS_HELD);
    }
    let _guard = CLIPBOARD_LOCK.lock().map_err(|_| FAILED)?;
    let target_focus = {
        let current = TARGET.lock().map_err(|_| FAILED)?;
        peek_target_focus(&current, id, original).ok_or(EXPIRED)?
    };
    if !restore_focus(target_focus, overlay) {
        let _ = take_target(&mut *TARGET.lock().map_err(|_| FAILED)?, id, original);
        return Err(EXPIRED);
    }
    let live_anchor = anchor(target_focus, original);
    let target =
        take_target(&mut *TARGET.lock().map_err(|_| FAILED)?, id, original).ok_or(EXPIRED)?;
    if live_anchor.as_ref() != Some(&target.anchor) {
        return Err(EXPIRED);
    }
    match target.anchor {
        Anchor::Edit {
            start,
            end,
            is_richedit,
        } => replace_edit(target.focus, start, end, is_richedit, original, corrected),
        Anchor::AccessibleValue {
            runtime,
            start,
            value,
        } => paste_accessible_value(target.focus, original, corrected, &runtime, start, value),
        Anchor::AccessibleText {
            runtime,
            before_hash,
            after_hash,
            before_chars,
            after_chars,
        } => paste_accessible_text(
            target.focus,
            corrected,
            &runtime,
            before_hash,
            after_hash,
            before_chars,
            after_chars,
        ),
    }
    .ok_or(FAILED)
}

fn replace(id: u64, original: &str, corrected: &str, overlay: usize) -> Result<(), &'static str> {
    replace_with_state(id, original, corrected, overlay, modifiers_held())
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
            anchor: Anchor::Edit {
                start: 2,
                end: 6,
                is_richedit: false,
            },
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
            assert_eq!(
                replace_with_state(1, "a\r\nb", replacement, 0, false),
                Err(FAILED)
            );
        }
    }

    #[test]
    fn held_modifiers_return_retryable_error_without_consuming_target() {
        remember(99, Some(target()));
        assert_eq!(
            replace_with_state(99, "text", "updated", 0, true),
            Err(MODIFIERS_HELD)
        );
        let guard = TARGET.lock().unwrap();
        assert!(target_matches(&guard, 99, "text"));
        drop(guard);
        clear();
    }

    #[test]
    fn richedit_maps_crlf_selection_offsets_accurately() {
        let raw: Vec<u16> = "a\r\n\r\n甲👩🏽‍💻\r\nb".encode_utf16().collect();
        // RichEdit units: 0:'a', 1:'\r\n', 2:'\r\n', 3:'甲', 4..11:emoji (7 UTF-16 units), 11:'\r\n', 12:'b'
        let range = richedit_range_in_crlf(&raw, 3, 11).unwrap();
        assert_eq!(String::from_utf16(&raw[range]).unwrap(), "甲👩🏽‍💻");
        let last = richedit_range_in_crlf(&raw, 12, 13).unwrap();
        assert_eq!(String::from_utf16(&raw[last]).unwrap(), "b");
        assert!(richedit_range_in_crlf(&raw, 12, 14).is_none());
        assert!(richedit_range_in_crlf(&raw, 4, 2).is_none());
        assert_eq!(richedit_range_in_crlf(&raw, 0, 1).unwrap(), 0..1);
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
            let original = edit_anchor(hwnd, "甲", false).unwrap();
            assert!(edit_anchor(hwnd, "乙", false).is_none());
            send(hwnd, EM_SETSEL, 3, 4).unwrap();
            assert!(edit_anchor(hwnd, "甲", false).unwrap() != original);
            send(hwnd, EM_SETREADONLY, 1, 0).unwrap();
            assert!(edit_anchor(hwnd, "甲", false).is_none());
            DestroyWindow(hwnd);
        }
    }
}
