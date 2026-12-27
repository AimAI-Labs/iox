import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { OverlayMode } from '@/state/overlayReducer';
import type { FileMenuLayout } from '@/lib/file-drop';

interface SelectionEventPayload {
  editSelectionId?: number;
  text: string;
  cursorX: number;
  cursorY: number;
}

interface UseSelectionEventsProps {
  onSelectionTriggered: (text: string, editSelectionId?: number) => void;
  onFilesSelected: (files: string[], dragId: number, layout: FileMenuLayout) => void;
  onRequestHide: () => void;
  cancelCloseTimer: () => void;
  updateWindowSize: (mode: OverlayMode, allowFocus?: boolean) => Promise<void>;
}

export function useSelectionEvents(props: UseSelectionEventsProps) {
  const latest = useRef(props);
  latest.current = props;

  useEffect(() => {
    const unlistenSelection = getCurrentWebviewWindow().listen<SelectionEventPayload>('selection-triggered', (event) => {
      // Native routing sends pinned selections only to the separate popup.
      const { cancelCloseTimer, onSelectionTriggered, updateWindowSize } = latest.current;
      cancelCloseTimer();
      onSelectionTriggered(event.payload.text, event.payload.editSelectionId);
      // 钉住是跨会话偏好：划词不重置后端 Pin 状态。
      // 后端以「钉住 && 可见 && 卡片态」判定零打扰，气泡态划词照常刷新且 Pin 保留
      updateWindowSize('bubble', false);
    });

    const unlistenRequestHide = listen('request-overlay-hide', () => {
      latest.current.onRequestHide();
    });

    const unlistenFiles = listen<{ files: string[]; dragId: number; layout: FileMenuLayout }>('files-selected', (event) => {
      if (!event.payload.files.length) return;
      latest.current.cancelCloseTimer();
      latest.current.onFilesSelected(event.payload.files, event.payload.dragId, event.payload.layout);
      // Native selection already sizes and places the menu without taking focus.
    });

    return () => {
      unlistenSelection.then((fn) => fn());
      unlistenRequestHide.then((fn) => fn());
      unlistenFiles.then((fn) => fn());
    };
  }, []);
}

