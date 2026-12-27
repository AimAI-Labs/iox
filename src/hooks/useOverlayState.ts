import { useEffect, useReducer, useRef, useSyncExternalStore } from 'react';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import type { AppConfig } from '@/types/config';
import { overlayReducer, initialOverlayState } from '@/state/overlayReducer';
import { createConversationWorkspace, type ConversationWorkspace } from '@/conversation/workspace';
import { useOverlayLifecycle } from '@/hooks/useOverlayLifecycle';
import { useSelectionEvents } from '@/hooks/useSelectionEvents';
import { useActionStream } from '@/hooks/useActionStream';
import { useChatSessions } from '@/hooks/useChatSessions';

export type { OverlayMode } from '@/state/overlayReducer';

export function useOverlayState(config: AppConfig | null) {
  const [state, dispatch] = useReducer(overlayReducer, initialOverlayState);
  const workspaceRef = useRef<ConversationWorkspace | null>(null);
  if (!workspaceRef.current) workspaceRef.current = createConversationWorkspace();
  const workspace = workspaceRef.current;
  const snapshot = useSyncExternalStore(workspace.subscribe, workspace.getSnapshot);
  const conversation = snapshot.active;

  const { updateWindowSize, handleResetCardSize, executeGracefulHide, cancelCloseTimer,
    handlePinToggle, handleClose } = useOverlayLifecycle({
    actions: config?.actions, iconOnly: config?.general.iconOnlyBubble, apiCard: config?.apiCard,
    isPinned: state.isPinned,
    setIsPinned: (isPinned) => dispatch({ type: 'SET_PINNED', isPinned }),
    setIsClosing: (isClosing) => dispatch({ type: 'SET_CLOSING', isClosing }),
    onHideComplete: () => { workspace.reset(); dispatch({ type: 'HIDE_COMPLETE' }); },
    onHideStart: () => stream.handleDetachStream(),
  });
  const stream = useActionStream({ config, workspace, selectionText: state.selectedText, editSelectionId: state.editSelectionId,
    isPinned: state.isPinned, onShowCard: () => dispatch({ type: 'SHOW_CARD' }),
    updateWindowSize, executeGracefulHide });
  useSelectionEvents({
    onSelectionTriggered: (text, editSelectionId) => {
      stream.handleDetachStream(); workspace.reset(); dispatch({ type: 'SELECTION_TRIGGERED', text, editSelectionId });
    },
    onFilesSelected: (files, dragId, layout) => {
      stream.handleDetachStream(); workspace.reset(); dispatch({ type: 'FILES_SELECTED', files, dragId, layout });
    },
    onRequestHide: executeGracefulHide, cancelCloseTimer, updateWindowSize,
  });

  // 独立弹泡（bubble 窗口）选择动作后转发到这里：卡片开新标签执行。
  // 处理器每次渲染刷新（读取最新配置与服务商），监听只注册一次，避免重注册间隙漏掉事件。
  const bubbleActionRef = useRef<typeof stream.handleBubbleAction | null>(null);
  bubbleActionRef.current = state.isPinned && state.mode === 'card' && state.visible && !state.isClosing
    ? stream.handleBubbleAction : null;
  useEffect(() => {
    const unlisten = getCurrentWebviewWindow().listen<{ actionId: string; text: string; mode: 'click' | 'quote' | 'noText'; editSelectionId?: number }>(
      'bubble-action',
      ({ payload }) => { void bubbleActionRef.current?.(payload.actionId, payload.text, payload.mode, payload.editSelectionId); },
    );
    return () => { unlisten.then((fn) => fn()); };
  }, []);
  const chatSessions = useChatSessions({ workspace, actions: config?.actions ?? [],
    onNavigation: stream.handleStopActiveStream, onNewSession: stream.handleNewChat });

  const handleEditApplied = (turnId: string) => {
    const activeId = workspace.getSnapshot().activeId;
    if (activeId) workspace.markEditApplied(activeId, turnId);
  };
  const handleEditExpired = () => {
    const activeId = workspace.getSnapshot().activeId;
    if (activeId) workspace.clearEditSelection(activeId);
  };

  return {
    ...state, ...stream, conversation, chatSessions,
    activeTabId: snapshot.activeId,
    tabs: snapshot.tabs.map((tab) => ({ id: tab.id, title: tab.title, isLoading: Boolean(tab.generation) })),
    // 视图只读取结构化投影，旧版 streamText 编码不再出现在渲染路径上。
    selectedText: state.mode === 'card' && conversation ? conversation.selectedText : state.selectedText,
    handleClose, handlePinToggle, handleResetCardSize, updateWindowSize,
    handleEditApplied, handleEditExpired,
  };
}
