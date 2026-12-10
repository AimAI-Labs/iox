import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { OverlayMode } from '@/state/overlayReducer';
import type { FileMenuLayout } from '@/lib/file-drop';

interface SelectionEventPayload {
  text: string;
  cursorX: number;
  cursorY: number;
}

interface UseSelectionEventsProps {
  isPinned: boolean;
  mode: OverlayMode;
  visible: boolean;
  onSelectionTriggered: (text: string) => void;
  onFilesSelected: (files: string[], dragId: number, layout: FileMenuLayout) => void;
  onRequestHide: () => void;
  cancelCloseTimer: () => void;
  updateWindowSize: (mode: OverlayMode, allowFocus?: boolean) => Promise<void>;
}

export function useSelectionEvents({
  isPinned,
  mode,
  visible,
  onSelectionTriggered,
  onFilesSelected,
  onRequestHide,
  cancelCloseTimer,
  updateWindowSize,
}: UseSelectionEventsProps) {
  const isPinnedRef = useRef(isPinned);
  isPinnedRef.current = isPinned;
  const modeRef = useRef(mode);
  modeRef.current = mode;
  const visibleRef = useRef(visible);
  visibleRef.current = visible;

  useEffect(() => {
    const unlistenSelection = listen<SelectionEventPayload>('selection-triggered', (event) => {
      // 钉住且可见的卡片：划词由独立弹泡窗口承接（bubble_popup），
      // overlay 不重置工作区、不切换形态，卡片内容零打扰。
      // 隐藏后的残留 pin 不拦截划词：原生此刻会用 present_bubble 接管本窗口，
      // 前端必须同样接管，否则旧卡片会被塞进 46px 的气泡尺寸。
      if (isPinnedRef.current && modeRef.current === 'card' && visibleRef.current) return;
      cancelCloseTimer();
      onSelectionTriggered(event.payload.text);
      // 钉住是跨会话偏好：划词不重置后端 Pin 状态。
      // 后端以「钉住 && 可见 && 卡片态」判定零打扰，气泡态划词照常刷新且 Pin 保留
      updateWindowSize('bubble', false);
    });

    const unlistenRequestHide = listen('request-overlay-hide', () => {
      onRequestHide();
    });

    const unlistenFiles = listen<{ files: string[]; dragId: number; layout: FileMenuLayout }>('files-selected', (event) => {
      if (!event.payload.files.length) return;
      cancelCloseTimer();
      onFilesSelected(event.payload.files, event.payload.dragId, event.payload.layout);
      // Native selection already sizes and places the menu without taking focus.
    });

    return () => {
      unlistenSelection.then((fn) => fn());
      unlistenRequestHide.then((fn) => fn());
      unlistenFiles.then((fn) => fn());
    };
  }, [onSelectionTriggered, onFilesSelected, onRequestHide, cancelCloseTimer, updateWindowSize]);
}

