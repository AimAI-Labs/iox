import { useEffect, useState } from 'react';
import { emitTo, listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { BubbleBar } from '@/components/overlay/BubbleBar';
import type { AppConfig } from '@/types/config';

interface SelectionPayload {
  text: string;
  cursorX: number;
  cursorY: number;
}

/**
 * 独立划词弹泡视图（`bubble` 窗口）：钉住卡片可见时的划词弹泡。
 *
 * 取词事件由原生 selection 钩子广播；本窗口只展示胶囊条并转发动作，
 * 对话状态与流式请求始终归 overlay 窗口的对话工作区所有。
 */
export function BubblePopup({ config }: { config: AppConfig }) {
  const [selectedText, setSelectedText] = useState('');
  const [seq, setSeq] = useState(0);

  useEffect(() => {
    const unlisten = listen<SelectionPayload>('selection-triggered', (event) => {
      setSelectedText(event.payload.text);
      setSeq((n) => n + 1);
    });
    return () => { unlisten.then((fn) => fn()); };
  }, []);

  const hide = () => { void invoke('hide_bubble_popup').catch(() => {}); };

  const dispatch = (actionId: string, mode: 'click' | 'quote' | 'noText') => {
    void emitTo('overlay', 'bubble-action', { actionId, text: selectedText, mode }).catch(() => {});
    hide();
  };

  return (
    <div className="overlay-root">
      <BubbleBar
        key={seq}
        actions={config.actions}
        selectedText={selectedText}
        iconOnly={config.general.iconOnlyBubble}
        onActionClick={(action) => dispatch(action.id, 'click')}
        onActionDoubleClick={(action) => dispatch(action.id, 'quote')}
        onActionContextMenu={(action) => dispatch(action.id, 'noText')}
        onOpenSettings={() => { void invoke('show_main_window').catch(() => {}); hide(); }}
      />
    </div>
  );
}
