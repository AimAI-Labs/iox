import React, { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { AppConfig, ProviderConfig, ActionConfig, GeneralConfig, ApiCardConfig, SyncConfig, UiStyle } from "@/types/config";
import { broadcastThemeChange } from "@/hooks/useTheme";
import { useUiTheme } from "@/themes/ThemeProvider";
import { MacTitleBar } from "@/components/MacTitleBar";
import { SettingsSidebar, SettingsTab } from "@/components/settings/SettingsSidebar";
import { ProvidersTab } from "@/components/settings/ProvidersTab";
import { ActionsTab } from "@/components/settings/actions";
import { ApiCardTab } from "@/components/settings/ApiCardTab";
import { SessionsTab } from "@/components/settings/SessionsTab";
import { SyncTab } from "@/components/settings/SyncTab";
import { WebSessionsTab } from "@/components/settings/WebSessionsTab";
import { WebviewTab } from "@/components/settings/WebviewTab";
import { GeneralTab } from "@/components/settings/GeneralTab";
import { BlacklistTab } from "@/components/settings/BlacklistTab";
import { EDIT_PROMPT } from "@/lib/presetActions";
import { mergeExternalActions } from "@/lib/webApp";
import { useTranslation } from "@/hooks/useTranslation";

export interface SettingsProps {
  config: AppConfig;
  onSave: (newConfig: AppConfig) => Promise<boolean>;
}

export const Settings: React.FC<SettingsProps> = ({ config, onSave }) => {
  const { t, resolvedLanguage } = useTranslation();
  const isZh = resolvedLanguage === 'zh';
  const uiTheme = useUiTheme();
  const [activeTab, setActiveTab] = useState<SettingsTab>("providers");
  const [formData, setFormData] = useState<AppConfig>(config);
  const [saving, setSaving] = useState(false);
  const formDataRef = useRef<AppConfig>(formData);
  const prevConfigRef = useRef<AppConfig>(config);

  useEffect(() => {
    const preventContextMenu = (event: MouseEvent) => event.preventDefault();
    document.addEventListener("contextmenu", preventContextMenu, true);
    return () => document.removeEventListener("contextmenu", preventContextMenu, true);
  }, []);

  useEffect(() => {
    formDataRef.current = formData;
  }, [formData]);

  // 同步外部（如 Web Hub 或快速添加入口）新增或重新启用的动作，避免保存旧草稿时覆盖
  useEffect(() => {
    const prevActions = prevConfigRef.current.actions;
    prevConfigRef.current = config;
    setFormData((prev) => {
      const mergedActions = mergeExternalActions(prevActions, config.actions, prev.actions);
      return mergedActions === prev.actions ? prev : { ...prev, actions: mergedActions };
    });
  }, [config]);

  // 监听来自其他窗口或快捷调起的 Tab 切换指令（并消费首屏加载/重载期间挂起的目标 Tab）
  useEffect(() => {
    const validTabs = ["providers", "actions", "api_card", "sessions", "web_sessions", "web", "general", "blacklist", "sync"];
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const applyTab = (tab: string | null | undefined) => {
      if (tab && validTabs.includes(tab)) {
        setActiveTab(tab as SettingsTab);
      }
    };
    listen<string>("open_settings_tab", (event) => {
      applyTab(event.payload);
      void invoke('take_pending_settings_tab').catch(() => {});
    }).then((fn) => {
      if (disposed) { fn(); return; }
      unlisten = fn;
      void invoke<string | null>('take_pending_settings_tab')
        .then((pending) => { if (!disposed) applyTab(pending); })
        .catch(() => {});
    });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const handleSave = async () => {
    if (saving) return;
    setSaving(true);
    try {
      const ok = await onSave(formDataRef.current);
      if (ok) {
        toast.success(t('toast.saved'), {
          description: isZh ? "所有修改已即时生效" : "All modifications are now active",
        });
      } else {
        toast.error(t('toast.saveFailed'), {
          description: isZh ? "请检查填写内容或系统日志" : "Please check your inputs or system logs",
        });
      }
    } catch (err) {
      toast.error(t('toast.saveError'), {
        description: String(err),
      });
    } finally {
      setSaving(false);
    }
  };

  // 支持 Ctrl + S / Cmd + S 快捷键快速保存
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && (e.key === "s" || e.key === "S")) {
        e.preventDefault();
        handleSave();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [saving]);

  // Provider 更新 (基于 ID)
  const updateProvider = (id: string, updated: Partial<ProviderConfig>) => {
    setFormData((prev) => ({
      ...prev,
      providers: prev.providers.map((p) => (p.id === id ? { ...p, ...updated } : p)),
    }));
  };

  // 添加 Provider
  const addProvider = () => {
    const newP: ProviderConfig = {
      id: `custom_${Date.now()}`,
      name: t('settings.providers.defaultName'),
      baseUrl: "https://api.openai.com/v1",
      apiKey: "",
      models: [],
      defaultModel: "",
      enabled: true,
    };
    setFormData((prev) => ({
      ...prev,
      providers: [...prev.providers, newP],
    }));
  };

  // 删除 Provider (基于 ID)
  const removeProvider = (id: string) => {
    setFormData((prev) => ({
      ...prev,
      providers: prev.providers.filter((p) => p.id !== id),
    }));
  };

  // Action 更新 (基于 ID)
  const updateAction = (id: string, updated: Partial<ActionConfig>) => {
    setFormData((prev) => ({
      ...prev,
      actions: prev.actions.map((a) => (a.id === id ? { ...a, ...updated } : a)),
    }));
  };

  // 添加 Action（支持直接传入预设模板）
  const addAction = (preset?: Partial<ActionConfig> & { defaultIdPrefix?: string }) => {
    const defaultProviderId = formData.providers[0]?.id || "deepseek";
    const baseId = preset?.defaultIdPrefix || "act_custom";
    // 检查是否存在重复 id，若存在则追加随机时间戳
    const isIdTaken = formData.actions.some((a) => a.id === baseId);
    const finalId = isIdTaken ? `${baseId}_${Date.now()}` : (preset?.defaultIdPrefix ? baseId : `act_${Date.now()}`);

    const actionType = preset?.actionType || "api";
    const newA: ActionConfig = {
      id: finalId,
      name: preset?.name || t('settings.actions.defaultName'),
      icon: preset?.icon || "Sparkles",
      actionType,
      providerId: actionType === "api" || actionType === "edit" ? (preset?.providerId || defaultProviderId) : undefined,
      promptTemplate: preset?.promptTemplate || (actionType === "api" ? t('settings.actions.defaultPromptTemplate') : actionType === "edit" ? EDIT_PROMPT[isZh ? 'zh' : 'en'] : undefined),
      urlTemplate: preset?.urlTemplate || "",
      copyToClipboard: preset?.copyToClipboard ?? false,
      inputSelector: preset?.inputSelector,
      submitSelector: preset?.submitSelector,
      autoSubmit: preset?.autoSubmit,
      enabled: preset?.enabled ?? true,
    };
    setFormData((prev) => ({
      ...prev,
      actions: [...prev.actions, newA],
    }));
  };

  // 删除 Action (基于 ID)
  const removeAction = (id: string) => {
    setFormData((prev) => ({
      ...prev,
      actions: prev.actions.filter((a) => a.id !== id),
    }));
  };

  // 动作重新排序
  const reorderActions = (newActions: ActionConfig[]) => {
    setFormData((prev) => ({
      ...prev,
      actions: newActions,
    }));
  };

  // 更新 General 配置
  const updateGeneral = (updated: Partial<GeneralConfig>) => {
    setFormData((prev) => {
      const next = {
        ...prev,
        general: {
          ...prev.general,
          ...updated,
        },
      };
      // 当修改了 theme 或 overlayOpacity 时，即时全局广播同步所有窗口
      if (updated.theme || updated.overlayOpacity !== undefined) {
        broadcastThemeChange(next.general.theme, next.general.overlayOpacity);
      }
      return next;
    });
  };

  // 即时切换界面样式：后端单独持久化，不提交其他未保存修改
  const handleUiStyleChange = async (style: UiStyle) => {
    const previous = formDataRef.current.general.uiStyle ?? 'classic';
    updateGeneral({ uiStyle: style });
    try {
      await invoke('set_ui_style', { style });
    } catch (err) {
      updateGeneral({ uiStyle: previous });
      toast.error(isZh ? '切换界面样式失败' : 'Failed to switch interface style', {
        description: String(err),
      });
    }
  };

  // 更新远程同步配置
  const updateSync = (updated: Partial<SyncConfig>) => {
    setFormData((prev) => ({
      ...prev,
      sync: {
        ...prev.sync,
        ...updated,
      },
    }));
  };

  // 更新 ApiCard 配置
  const updateApiCard = (updated: Partial<ApiCardConfig>) => {
    setFormData((prev) => ({
      ...prev,
      apiCard: {
        ...prev.apiCard,
        ...updated,
      },
    }));
  };

  // 添加黑名单
  const addBlacklist = (processName: string) => {
    const name = processName.trim();
    if (!name) return;
    setFormData((prev) => {
      if (prev.blacklist.includes(name)) return prev;
      return {
        ...prev,
        blacklist: [...prev.blacklist, name],
      };
    });
  };

  // 移除黑名单 (基于进程名)
  const removeBlacklist = (processName: string) => {
    setFormData((prev) => ({
      ...prev,
      blacklist: prev.blacklist.filter((item) => item !== processName),
    }));
  };

  return (
    <div className="w-screen h-screen bg-transparent flex items-center justify-center box-border overflow-hidden select-none">
      <div className="app-window-frame w-full h-full flex flex-col bg-[var(--bg-overlay-card)] text-foreground rounded-[var(--ui-window-radius)] border border-black/10 dark:border-white/10 overflow-hidden backdrop-blur-2xl">
        {/* 自绘沉浸式标题栏；Windows 原生样式下由系统标题栏接管 */}
        {uiTheme.windowChrome === 'custom' && <MacTitleBar title={t('settings.title')} />}

        {/* 设置主体区 */}
        <div
          className="relative flex flex-1 overflow-hidden"
          style={{ height: 'calc(100% - var(--ui-titlebar-height))' }}
        >
          {/* 左侧侧边栏 */}
          <SettingsSidebar
            activeTab={activeTab}
            onTabChange={setActiveTab}
            onSave={handleSave}
          />

          {/* 右侧主工作区 */}
          <main className="flex-1 h-full overflow-hidden user-select-text bg-transparent flex flex-col">
            {activeTab === "providers" && (
              <div className="flex-1 overflow-y-auto p-5">
                <ProvidersTab
                  providers={formData.providers}
                  onAddProvider={addProvider}
                  onUpdateProvider={updateProvider}
                  onRemoveProvider={removeProvider}
                />
              </div>
            )}

            {activeTab === "actions" && (
              <div className="flex-1 h-full overflow-hidden p-5 flex flex-col">
                <ActionsTab
                  actions={formData.actions}
                  providers={formData.providers}
                  general={formData.general}
                  onUpdateGeneral={updateGeneral}
                  onAddAction={addAction}
                  onUpdateAction={updateAction}
                  onRemoveAction={removeAction}
                  onReorderActions={reorderActions}
                />
              </div>
            )}

            {activeTab === "api_card" && (
              <div className="flex-1 overflow-y-auto p-5">
                <ApiCardTab
                  apiCard={formData.apiCard}
                  actions={formData.actions}
                  general={formData.general}
                  onUpdateApiCard={updateApiCard}
                  onUpdateGeneral={updateGeneral}
                  onNavigateToActions={() => setActiveTab("actions")}
                />
              </div>
            )}

            {activeTab === "sessions" && (
              <div className="flex-1 h-full overflow-hidden p-5 flex flex-col">
                <SessionsTab
                  actions={config.actions}
                  onOpenViewer={(sessionId) => {
                    // 查看面板在独立窗口中打开，与设置表单状态互不影响
                    void invoke('open_history_window', { sessionId: sessionId ?? null }).catch((error) => {
                      toast.error(isZh ? '无法打开历史会话窗口' : 'Failed to open history window', {
                        description: String(error),
                      });
                    });
                  }}
                />
              </div>
            )}

            {activeTab === "sync" && (
              <div className="flex-1 overflow-y-auto p-5">
                <SyncTab sync={formData.sync} onUpdateSync={updateSync} />
              </div>
            )}

            {activeTab === "web_sessions" && (
              <div className="flex-1 min-h-0 overflow-hidden p-5">
                <WebSessionsTab actions={config.actions} />
              </div>
            )}

            {activeTab === "web" && (
              <div className="flex-1 overflow-y-auto p-5">
                <WebviewTab
                  general={formData.general}
                  actions={formData.actions}
                  onUpdateGeneral={updateGeneral}
                  onNavigateToActions={() => setActiveTab("actions")}
                />
              </div>
            )}

            {activeTab === "general" && (
              <div className="flex-1 overflow-y-auto p-5">
                <GeneralTab
                  general={formData.general}
                  onUpdateGeneral={updateGeneral}
                  onUiStyleChange={handleUiStyleChange}
                />
              </div>
            )}

            {activeTab === "blacklist" && (
              <div className="flex-1 overflow-y-auto p-5">
                <BlacklistTab
                  blacklist={formData.blacklist}
                  onAddBlacklist={addBlacklist}
                  onRemoveBlacklist={removeBlacklist}
                />
              </div>
            )}
          </main>
        </div>
      </div>
    </div>
  );
};
