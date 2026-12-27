import { useState, Suspense, lazy, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { useConfig } from '@/hooks/useConfig';
import { useTheme } from '@/hooks/useTheme';
import { I18nProvider, useTranslation } from '@/hooks/useTranslation';
import { ThemeProvider, useUiTheme } from '@/themes/ThemeProvider';
import { MacTitleBar } from '@/components/MacTitleBar';
import { FloatingBall } from '@/components/overlay';
import { OverlaySurface } from '@/components/overlay/OverlaySurface';
import { BubblePopup } from '@/components/overlay/BubblePopup';
import { Toaster } from 'sonner';
import './App.css';

// 懒加载非悬浮窗视图，极大加速 Overlay 首屏渲染与降低内存占用
const Settings = lazy(() => import('@/components/settings').then((m) => ({ default: m.Settings })));
const HistoryWindow = lazy(() => import('@/components/history').then((m) => ({ default: m.HistoryWindow })));
const WebTitleBar = lazy(() => import('@/components/web').then((m) => ({ default: m.WebTitleBar })));
const WebFrame = lazy(() => import('@/components/web/WebFrame').then((m) => ({ default: m.WebFrame })));

/**
 * 加载占位视图。首屏看门狗重载用尽后，给出可见的手动重载入口（等价 F5），
 * 并保留自绘标题栏以便在异常挂起时仍可拖动或关闭窗口。
 */
function BootScreen({ stuck, windowLabel }: { stuck: boolean; windowLabel: string }) {
  const { t } = useTranslation();
  const uiTheme = useUiTheme();
  const isHistory = windowLabel === 'history';
  return (
    <div className="w-screen h-screen bg-transparent flex items-center justify-center box-border overflow-hidden select-none">
      <div className="app-window-frame w-full h-full flex flex-col bg-[var(--bg-overlay-card)] text-foreground rounded-[var(--ui-window-radius)] border border-black/10 dark:border-white/10 overflow-hidden backdrop-blur-2xl">
        {uiTheme.windowChrome === 'custom' && (
          <MacTitleBar
            title={isHistory ? t('sessionViewer.title') : t('settings.title')}
            onClose={isHistory ? () => { void invoke('hide_history_window').catch(() => {}); } : undefined}
            onMinimize={isHistory ? () => { void invoke('minimize_history_window').catch(() => {}); } : undefined}
            onMaximize={isHistory ? () => { void invoke('toggle_maximize_history_window').catch(() => {}); } : undefined}
          />
        )}
        <div className="flex flex-1 flex-col items-center justify-center gap-3">
          <div className="flex items-center gap-1.5">
            <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce [animation-delay:-0.3s]" />
            <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce [animation-delay:-0.15s]" />
            <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce" />
          </div>
          {stuck && (
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <span>{t('common.configLoadFailed')}</span>
              <button
                type="button"
                onClick={() => window.location.reload()}
                className="rounded border border-border px-2 py-1 text-foreground hover:bg-muted"
              >
                {t('common.retry')}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

export function App() {
  const [windowLabel] = useState(() => {
    try { return getCurrentWebviewWindow().label; }
    catch { return 'main'; }
  });
  const canAutoReload = ['main', 'history', 'overlay', 'bubble', 'floating_ball'].includes(windowLabel);
  const { config, loading, bootStuck, updateConfig } = useConfig(canAutoReload);
  const urlParams = new URLSearchParams(window.location.search);
  const isWebTitleBar = urlParams.get('view') === 'web_titlebar' || windowLabel.endsWith('_bar');

  // 统一应用与监听主题及透明度
  useTheme(config?.general.theme, config?.general.overlayOpacity);

  // 所有视图共享同一套界面样式策略（CSS 令牌 + 组件策略）
  const withTheme = (node: ReactNode) => (
    <ThemeProvider style={config?.general.uiStyle}>{node}</ThemeProvider>
  );

  if (loading || !config) {
    if (windowLabel === 'overlay' || windowLabel === 'floating_ball' || windowLabel === 'bubble') {
      return null;
    }
    return withTheme(
      <I18nProvider languageSetting={config?.general.language}>
        <BootScreen stuck={bootStuck} windowLabel={windowLabel} />
      </I18nProvider>
    );
  }

  // 0. Web 官网浮窗标题栏视图
  if (urlParams.get('view') === 'web_frame') {
    return withTheme(<Suspense fallback={null}>
      <WebFrame label={urlParams.get('label') || ''} actions={config.actions} />
    </Suspense>);
  }

  if (isWebTitleBar) {
    return withTheme(
      <I18nProvider languageSetting={config.general.language}>
        <Suspense fallback={null}>
          <WebTitleBar actions={config.actions} dragHoldDelayMs={config.general.webDragHoldDelayMs}
            pinnedActions={config.general.webMenuPinnedActions} />
        </Suspense>
      </I18nProvider>
    );
  }

  // 1. 常驻悬浮球视图
  if (windowLabel === 'floating_ball') {
    if (config.general.enableFloatingBall === false) {
      return null;
    }
    return withTheme(
      <I18nProvider languageSetting={config.general.language}>
        <FloatingBall config={config} />
      </I18nProvider>
    );
  }

  // 2.5 独立划词弹泡窗口：钉住卡片可见时的划词弹泡，只展示胶囊条并把动作转发给 overlay
  if (windowLabel === 'bubble') {
    return withTheme(
      <I18nProvider languageSetting={config.general.language}>
        <BubblePopup config={config} />
      </I18nProvider>
    );
  }

  // 2. Overlay 悬浮窗视图：生命周期 hook 只在 overlay 窗口内建立
  if (windowLabel === 'overlay') {
    return withTheme(
      <I18nProvider languageSetting={config.general.language}>
        <OverlaySurface config={config} updateConfig={updateConfig} />
      </I18nProvider>
    );
  }

  // 3. 历史会话独立窗口：与设置窗口共用外框，只承载查看面板
  if (windowLabel === 'history') {
    return withTheme(
      <I18nProvider languageSetting={config.general.language}>
        <Suspense fallback={null}>
          <HistoryWindow config={config} />
        </Suspense>
      </I18nProvider>
    );
  }

  // 4. Settings 设置面板视图 (主窗口异步载入)
  return withTheme(
    <I18nProvider languageSetting={config.general.language}>
      <Toaster
        position="top-center"
        richColors
        closeButton
        duration={3500}
        theme={config.general.theme === 'system' ? 'system' : (config.general.theme as 'dark' | 'light')}
      />
      <Suspense
        fallback={
          <div className="flex items-center justify-center min-h-screen bg-transparent">
            <div className="flex items-center gap-1.5">
              <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce [animation-delay:-0.3s]" />
              <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce [animation-delay:-0.15s]" />
              <span className="w-2 h-2 rounded-full bg-blue-600 animate-bounce" />
            </div>
          </div>
        }
      >
        <Settings config={config} onSave={updateConfig} />
      </Suspense>
    </I18nProvider>
  );
}

export default App;
