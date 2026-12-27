import { useEffect, useState } from 'react';
import { emitTo } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { invoke } from '@tauri-apps/api/core';
import { BubbleBar } from '@/components/overlay/BubbleBar';
import type { AppConfig } from '@/types/config';

interface SelectionPayload {
  selectionId: number;
  editSelectionId?: number;
  text: string;
}

/**
 * 独立划词弹泡视图（`bubble` 窗口）：钉住卡片可见时的划词弹泡。
 *
 * 取词事件由原生 selection 钩子定向发送；本窗口只展示胶囊条并转发动作，
 * 对话状态与流式请求始终归 overlay 窗口的对话工作区所有。
 */
export function BubblePopup({ config }: { config: AppConfig }) {
  const [selection, setSelection] = useState<SelectionPayload | null>(null);

  useEffect(() => {
    const unlisten = getCurrentWebviewWindow().listen<SelectionPayload>('selection-triggered', (event) => {
      setSelection(event.payload);
    });
    return () => { unlisten.then((fn) => fn()); };
  }, []);

  if (!selection) return null;
  const { selectionId, text } = selection;
  const consume = async () => {
    const accepted = await invoke<boolean>('hide_bubble_popup', { selectionId }).catch(() => false);
    setSelection(current => current?.selectionId === selectionId ? null : current);
    return accepted;
  };

  const dispatch = async (actionId: string, mode: 'click' | 'quote' | 'noText') => {
    if (await consume()) {
      await emitTo('overlay', 'bubble-action', { actionId, text, mode, editSelectionId: selection.editSelectionId });
    }
  };

  return (
    <div className="overlay-root">
      <BubbleBar
        key={selectionId}
        actions={config.actions}
        selectedText={text}
        iconOnly={config.general.iconOnlyBubble}
        onActionClick={(action) => action.actionType === 'copy' ? void consume() : void dispatch(action.id, 'click')}
        onActionDoubleClick={(action) => dispatch(action.id, 'quote')}
        onActionContextMenu={(action) => dispatch(action.id, 'noText')}
        onOpenSettings={async () => { if (await consume()) await invoke('show_main_window'); }}
      />
    </div>
  );
}
