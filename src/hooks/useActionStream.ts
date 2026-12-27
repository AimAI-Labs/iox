import { useEffect, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { DEFAULT_CONTEXT_TURNS, type ActionConfig, type AppConfig } from '@/types/config';
import type { OverlayMode } from '@/state/overlayReducer';
import type { GenerationPlan } from '@/types/session';
import type { ConversationWorkspace } from '@/conversation/workspace';
import { exportMarkdown } from '@/conversation/transcript';
import { formatQuoteText } from '@/lib/formatQuote';
import { getThinkingRequestOptions, type ThinkingMode } from '@/lib/reasoning';
import { createActionStreamClient, type ActionStreamClient } from '@/lib/actionStreamClient';
import { isProviderSelectable, resolveProviderModel } from '@/lib/provider';
import { useTranslation } from '@/hooks/useTranslation';

interface UseActionStreamProps {
  config: AppConfig | null;
  workspace: ConversationWorkspace;
  selectionText: string;
  editSelectionId?: number;
  isPinned: boolean;
  onShowCard: () => void;
  updateWindowSize: (mode: OverlayMode, allowFocus?: boolean, customSize?: { width: number; height: number }) => Promise<void>;
  executeGracefulHide: () => void;
}

export function useActionStream({ config, workspace, selectionText, editSelectionId, isPinned, onShowCard,
  updateWindowSize, executeGracefulHide }: UseActionStreamProps) {
  const { t, resolvedLanguage } = useTranslation();
  const clientRef = useRef<ActionStreamClient | null>(null);
  const getStreamClient = useCallback(() => {
    if (!clientRef.current) clientRef.current = createActionStreamClient({
      invoke, listen, createRequestId: () => crypto.randomUUID(),
      onToken: (token, owner) => { if (owner) workspace.append(owner, token); },
      onDone: (canceled, owner) => { if (owner) workspace.finish(owner, { canceled }); },
      onError: (error, owner) => { if (owner) workspace.finish(owner, { error }); },
    });
    return clientRef.current;
  }, [workspace]);

  useEffect(() => {
    const client = getStreamClient();
    void client.connect().catch(() => {});
    return () => {
      workspace.stopAll();
      client.dispose();
      if (clientRef.current === client) clientRef.current = null;
    };
  }, [getStreamClient, workspace]);

  const handleDetachStream = useCallback(() => {
    workspace.stopAll();
    void clientRef.current?.detach();
  }, [workspace]);

  // A navigation can remove background tabs too. Only detach generations the workspace revoked.
  const detachFinished = useCallback(() => {
    const live = new Set(workspace.getSnapshot().tabs.flatMap((tab) => tab.generation ? [tab.generation.id] : []));
    void clientRef.current?.detach(true, live);
  }, [workspace]);

  // Stop only the active tab (e.g. when restoring a saved session into it), leaving background tabs running.
  const handleStopActiveStream = useCallback(() => {
    workspace.stop();
    detachFinished();
  }, [workspace, detachFinished]);

  const send = useCallback(async (plan: GenerationPlan | null, prepare?: () => Promise<void>) => {
    if (!plan) return;
    detachFinished();
    const provider = config?.providers.find((p) => p.id === plan.providerId);
    await getStreamClient().start({ actionId: plan.actionId, slotId: plan.tabId, text: plan.text,
      modelOverride: plan.modelOverride, providerOverride: plan.providerId, promptOverride: plan.promptOverride,
      ...getThinkingRequestOptions(plan.thinkingMode, provider),
    }, prepare, plan.generationId);
  }, [config?.providers, getStreamClient, detachFinished]);

  // 动作绑定的服务商即使已停用也照常执行；停用只影响选择器可见性。
  const defaultModel = (action: ActionConfig) =>
    resolveProviderModel(config?.providers.find((p) => p.id === action.providerId));
  const reportMissingModel = () => workspace.reportError(`⚠️ ${t('card.noModelAvailable')}`);

  async function triggerWeb(action: ActionConfig, text: string, autoSubmitOverride?: boolean) {
    try {
      await invoke('trigger_web_action', { actionId: action.id, text,
        copyToClipboard: action.copyToClipboard || false, ...(autoSubmitOverride === undefined ? {} : { autoSubmitOverride }) });
      if (!isPinned) executeGracefulHide();
    } catch (error) { workspace.reportError(String(error)); }
  }
  async function copyText(text: string) {
    try { await navigator.clipboard.writeText(text); }
    catch (error) { console.warn('Copy action failed:', error); }
  }

  const handleTriggerAction = async (action: ActionConfig) => {
    if (action.actionType === 'copy') {
      handleDetachStream();
      if (selectionText) await copyText(selectionText);
      if (!isPinned) executeGracefulHide();
      return;
    }
    if (action.actionType === 'web') {
      handleDetachStream();
      if (action.copyToClipboard && selectionText) await copyText(selectionText);
      await triggerWeb(action, selectionText); return;
    }
    const model = defaultModel(action);
    const thinkingMode = workspace.getSnapshot().active?.thinkingMode;
    if (!model.trim()) {
      handleDetachStream();
      const failed = workspace.startInitial(action, model, selectionText, thinkingMode, editSelectionId);
      workspace.finish(failed.generationId, { error: `⚠️ ${t('card.noModelAvailable')}` });
      onShowCard();
      await updateWindowSize('card', true); return;
    }
    const plan = workspace.startInitial(action, model, selectionText, thinkingMode, editSelectionId);
    onShowCard();
    await send(plan, () => updateWindowSize('card', true));
  };

  const handleTriggerActionWithoutText = async (action: ActionConfig) => {
    if (action.actionType === 'copy') return;
    handleDetachStream();
    if (action.actionType === 'web') {
      try {
        await invoke('trigger_web_action', { actionId: action.id, text: '', copyToClipboard: false });
        if (!isPinned) executeGracefulHide();
      } catch (error) { workspace.reportError(String(error)); }
      return;
    }
    workspace.openEmpty(action, defaultModel(action)); onShowCard();
    await updateWindowSize('card', true);
  };

  const handleTriggerQuoteAction = async (action: ActionConfig) => {
    if (action.actionType === 'copy') return;
    handleDetachStream();
    const quote = formatQuoteText(selectionText);
    if (action.actionType === 'web') {
      if (action.copyToClipboard && quote) await copyText(quote);
      await triggerWeb(action, quote, false); return;
    }
    workspace.openEmpty(action, defaultModel(action), quote); onShowCard();
    await updateWindowSize('card', true);
  };

  // 独立弹泡（钉住卡片可见时的划词弹泡）转发来的动作：卡片保持原样，动作在卡片里开新标签。
  // 不同动作或不同标签独立流式生成，需要输入时主动交接 overlay 焦点。
  const handleBubbleAction = async (
    actionId: string, text: string, mode: 'click' | 'quote' | 'noText',
    popupSelectionId?: number,
  ) => {
    const action = config?.actions.find((a) => a.id === actionId);
    if (!action?.enabled) return;
    const focusCard = () => invoke('focus_overlay').catch(() => {});
    const thinkingMode = workspace.getSnapshot().active?.thinkingMode ?? 'quick';
    if (action.actionType === 'copy') { await copyText(text); return; }
    if (mode === 'quote') {
      const quote = formatQuoteText(text);
      if (action.actionType === 'web') {
        if (action.copyToClipboard && quote) await copyText(quote);
        await triggerWeb(action, quote, false); return;
      }
      workspace.openEmptyAsNewTab(action, defaultModel(action), quote, thinkingMode);
      onShowCard();
      await focusCard(); return;
    }
    if (mode === 'noText') {
      if (action.actionType === 'web') { await triggerWeb(action, ''); return; }
      workspace.openEmptyAsNewTab(action, defaultModel(action), '', thinkingMode);
      onShowCard();
      await focusCard(); return;
    }
    if (action.actionType === 'web') {
      if (action.copyToClipboard && text) await copyText(text);
      await triggerWeb(action, text); return;
    }
    const model = defaultModel(action);
    if (!model.trim()) {
      const failed = workspace.startInitialAsNewTab(action, model, text, thinkingMode, popupSelectionId);
      workspace.finish(failed.generationId, { error: `⚠️ ${t('card.noModelAvailable')}` });
      onShowCard();
      if (config?.apiCard?.autoFocusInput) await focusCard();
      return;
    }
    const plan = workspace.startInitialAsNewTab(action, model, text, thinkingMode, popupSelectionId);
    onShowCard();
    if (config?.apiCard?.autoFocusInput) await focusCard();
    await send(plan);
  };

  const hasModel = () => {
    if (workspace.getSnapshot().active?.selectedModel.trim()) return true;
    reportMissingModel(); return false;
  };
  const maxTurns = () => config?.apiCard?.contextTurns ?? DEFAULT_CONTEXT_TURNS;
  const handleSendFollowUp = async (prompt: string) => {
    if (hasModel()) await send(workspace.followUp(prompt, maxTurns()));
  };
  const handleEditMessage = async (index: number, prompt: string): Promise<boolean> => {
    if (!hasModel()) return false;
    const plan = workspace.edit(index, prompt, maxTurns());
    await send(plan); return plan !== null;
  };
  const handleRegenerateCurrentTurn = async () => {
    if (hasModel()) await send(workspace.regenerate(maxTurns()));
  };
  const handleProviderChange = (id: string) => {
    const provider = config?.providers.find((p) => p.id === id && isProviderSelectable(p));
    if (provider) workspace.chooseProvider(id, resolveProviderModel(provider));
  };
  const handleModelChange = (model: string) => workspace.chooseModel(model);
  const handleThinkingModeChange = (mode: ThinkingMode) => workspace.chooseThinkingMode(mode);

  // Domain navigation revokes generation ownership synchronously; cancellation targets the old execution.
  const navigate = (intent: () => void) => {
    intent();
    detachFinished();
  };
  const handleNewChat = () => navigate(() => workspace.newTab());
  const handleSelectTab = (id: string) => navigate(() => workspace.select(id));
  const handleCloseTab = (id: string) => navigate(() => workspace.close(id));
  const handleCloseOtherTabs = (id: string) => navigate(() => workspace.closeOthers(id));
  const handleCloseLeftTabs = (id: string) => navigate(() => workspace.closeLeft(id));
  const handleCloseRightTabs = (id: string) => navigate(() => workspace.closeRight(id));
  const handleExportMarkdown = async () => {
    const active = workspace.getSnapshot().active;
    if (active) await copyText(exportMarkdown(active, resolvedLanguage));
  };
  const handleCancel = async () => {
    const owner = workspace.getSnapshot().active?.generation?.id;
    if (owner) await clientRef.current?.cancel(owner);
  };

  return { handleTriggerAction, handleTriggerActionWithoutText, handleTriggerQuoteAction,
    handleBubbleAction, handleSendFollowUp, handleEditMessage, handleRegenerateCurrentTurn,
    handleProviderChange, handleModelChange, handleThinkingModeChange, handleNewChat,
    handleSelectTab, handleCloseTab, handleCloseOtherTabs, handleCloseLeftTabs, handleCloseRightTabs,
    handleExportMarkdown, handleCancel, handleDetachStream, handleStopActiveStream };
}
