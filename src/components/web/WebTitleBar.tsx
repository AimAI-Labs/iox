import React, { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { MacTitleBar } from '@/components/MacTitleBar';
import { RotateCw, ExternalLink, Settings, MessagesSquare } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { HubTabBar } from './HubTabBar';
import { getIconThemeColor } from '@/components/Icons';
import { actionForWebWindow } from './WebFrame';
import { WebWindowIcon } from './WebWindowIcon';
import { WebFloatingMenu } from './WebFloatingMenu';
import { useWebChrome } from '@/hooks/useWebChrome';
import { useTranslation } from '@/hooks/useTranslation';
import { DEFAULT_WEB_DRAG_HOLD_DELAY_MS, DEFAULT_WEB_MENU_PINNED_ACTIONS, type ActionConfig, type WebMenuActionId } from '@/types/config';

interface WebTitleBarProps {
  label?: string;
  title?: string;
  url?: string;
  actions?: ActionConfig[];
  dragHoldDelayMs?: number;
  pinnedActions?: WebMenuActionId[];
}

export const WebTitleBar: React.FC<WebTitleBarProps> = (props) => {
  const { layout, update, failed } = useWebChrome();
  const { t } = useTranslation();
  const [newChatFailed, setNewChatFailed] = useState(false);
  const headlessRef = React.useRef(layout?.headless);
  headlessRef.current = layout?.headless;
  const updateRef = React.useRef(update);
  updateRef.current = update;
  useEffect(() => {
    let disposed = false;
    const unlisten = listen('web-new-chat-failed', () => {
      if (disposed) return;
      setNewChatFailed(true);
      if (headlessRef.current) void updateRef.current({ expanded: true, wheel: false });
    });
    return () => {
      disposed = true;
      void unlisten.then((cleanup) => cleanup()).catch(() => {});
    };
  }, []);
  useEffect(() => {
    if (!newChatFailed) return;
    const timer = setTimeout(() => setNewChatFailed(false), 3500);
    return () => clearTimeout(timer);
  }, [newChatFailed]);
  const params = new URLSearchParams(window.location.search);
  const label = props.label || params.get('label') || 'web_win';
  if (!layout) {
    return failed ? <button type="button" className="web-menu-trigger" title={t('settings.web.menu.failed')}
      onClick={() => window.location.reload()} aria-label={t('settings.web.menu.retry')}><RotateCw size={16} /></button> : null;
  }
  if (layout.headless) {
    return <WebFloatingMenu windowLabel={label} title={props.title || params.get('title') || 'IOX Web Hub'}
      actions={props.actions ?? []} layout={layout.menu} bar={layout.bar} update={update} failed={failed}
      errorMessage={newChatFailed ? t('settings.web.newChatFailed') : undefined}
      dragHoldDelayMs={props.dragHoldDelayMs ?? DEFAULT_WEB_DRAG_HOLD_DELAY_MS}
      pinnedActions={props.pinnedActions ?? DEFAULT_WEB_MENU_PINNED_ACTIONS} />;
  }
  return <>
    {label === 'web_hub' || label === 'web_hub_bar' ? <HubTabBar /> : <SingleWebTitleBar {...props} />}
    {newChatFailed && <div role="alert" className="pointer-events-none fixed inset-x-0 top-0 z-50 flex h-[38px] items-center justify-center bg-background px-3 text-xs text-destructive">
      {t('settings.web.newChatFailed')}
    </div>}
  </>;
};

const SingleWebTitleBar: React.FC<WebTitleBarProps> = ({
  label: propLabel,
  title: propTitle,
  url: propUrl,
  actions = [],
}) => {
  const urlParams = new URLSearchParams(window.location.search);
  const windowLabel = propLabel || urlParams.get('label') || 'web_win';
  const { t } = useTranslation();
  const displayTitle = propTitle || urlParams.get('title') || t('settings.web.menu.defaultTitle');
  const targetUrl = propUrl || urlParams.get('url') || '';
  const action = actionForWebWindow(actions, windowLabel);
  const borderColor = getIconThemeColor(action?.icon);

  const [isRefreshing, setIsRefreshing] = useState(false);

  // 1. 关闭当前 Web 窗口
  const handleClose = async () => {
    try {
      await invoke('close_web_window', { label: windowLabel });
    } catch {
      try {
        const win = getCurrentWebviewWindow();
        await win.close();
      } catch (err) {
        console.warn('Failed to close web window:', err);
      }
    }
  };

  // 2. 最小化当前 Web 窗口
  const handleMinimize = async () => {
    try {
      await invoke('minimize_web_window', { label: windowLabel });
    } catch {
      try {
        const win = getCurrentWebviewWindow();
        await win.minimize();
      } catch (err) {
        console.warn('Failed to minimize web window:', err);
      }
    }
  };

  // 3. 最大化/还原当前 Web 窗口
  const handleMaximize = async () => {
    try {
      await invoke('toggle_maximize_web_window', { label: windowLabel });
    } catch {
      try {
        const win = getCurrentWebviewWindow();
        await win.toggleMaximize();
      } catch (err) {
        console.warn('Failed to toggle maximize web window:', err);
      }
    }
  };

  // 4. 刷新网页内容
  const handleReload = async () => {
    setIsRefreshing(true);
    try {
      await invoke('reload_web_webview', { contentLabel: `${windowLabel}_web` });
    } catch (err) {
      console.warn('Failed to reload webview:', err);
    } finally {
      setTimeout(() => setIsRefreshing(false), 600);
    }
  };

  // 5. 在系统默认浏览器打开
  const handleOpenExternal = async () => {
    if (!targetUrl) return;
    try {
      await openUrl(targetUrl);
    } catch {
      try {
        await invoke('open_in_browser', { url: targetUrl });
      } catch (err) {
        console.warn('Failed to open external URL:', err);
      }
    }
  };

  // 6. 打开 Web 浮窗设置页面
  const handleOpenSettings = async () => {
    try {
      await invoke('show_main_window', { targetTab: 'web' });
    } catch (err) {
      console.warn('Failed to open settings window:', err);
    }
  };

  return (
    <div className="web-titlebar-root fixed inset-0 select-none overflow-hidden rounded-[var(--ui-web-card-radius)] bg-transparent">
      <WebWindowIcon icon={action?.icon} actionId={action?.id} />
      {/* 原生画布覆盖整张卡片，但只保留标题栏与描边区域可见，其余部分交给官网页面 */}
      <div className="web-card-titlebar flex h-[38px] max-h-[38px] flex-col overflow-hidden border-b border-black/10 bg-[var(--bg-overlay-card)] text-foreground backdrop-blur-2xl dark:border-white/10">
        <MacTitleBar
          title={displayTitle}
          onClose={handleClose}
          onMinimize={handleMinimize}
          onMaximize={handleMaximize}
          tools={
            <div className="flex items-center gap-1">
              <button type="button" title={t('settings.sidebar.webSessions')}
                className="inline-flex items-center justify-center w-6 h-6 rounded-md text-muted-foreground hover:text-foreground hover:bg-black/5 dark:hover:bg-white/10"
                onMouseDown={e => e.stopPropagation()}
                onClick={() => invoke('show_main_window', { targetTab: 'web_sessions' }).catch(console.error)}>
                <MessagesSquare size={12} />
              </button>
              <button
                type="button"
                onClick={handleReload}
                onMouseDown={(e) => e.stopPropagation()}
                className="inline-flex items-center justify-center w-6 h-6 rounded-md text-muted-foreground hover:text-foreground hover:bg-black/5 dark:hover:bg-white/10 transition-colors cursor-pointer"
                title={t('settings.web.menu.reload')}
              >
                <RotateCw size={12} className={isRefreshing ? "animate-spin text-blue-500" : ""} />
              </button>

              {targetUrl && (
                <button
                  type="button"
                  onClick={handleOpenExternal}
                  onMouseDown={(e) => e.stopPropagation()}
                  className="inline-flex items-center justify-center w-6 h-6 rounded-md text-muted-foreground hover:text-foreground hover:bg-black/5 dark:hover:bg-white/10 transition-colors cursor-pointer"
                  title={t('settings.web.menu.openExternal')}
                >
                  <ExternalLink size={12} />
                </button>
              )}

              <button
                type="button"
                onClick={handleOpenSettings}
                onMouseDown={(e) => e.stopPropagation()}
                className="inline-flex items-center justify-center w-6 h-6 rounded-md text-muted-foreground hover:text-foreground hover:bg-black/5 dark:hover:bg-white/10 transition-colors cursor-pointer"
                title={t('settings.web.menu.settings')}
              >
                <Settings size={12} />
              </button>
            </div>
          }
        />
      </div>
      <div aria-hidden className="pointer-events-none absolute inset-0 rounded-[var(--ui-web-card-radius)] ring-2 ring-inset ring-black/10 dark:ring-white/10"
        style={borderColor ? { boxShadow: `inset 0 0 0 2px ${borderColor}` } : undefined} />
    </div>
  );
};
