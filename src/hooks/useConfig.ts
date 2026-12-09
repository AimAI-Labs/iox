import { useState, useEffect, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { AppConfig, appConfigSchema } from '@/types/config';

/**
 * 校验 IPC 边界上的配置载荷。
 *
 * 校验失败说明前后端契约漂移：记录结构化错误，并按原始载荷继续运行，
 * 避免旧配置或新字段直接白屏；写入方向则由调用方拒绝提交。
 */
function readConfig(raw: unknown): { config: AppConfig; error: string | null } {
  const parsed = appConfigSchema.safeParse(raw);
  if (parsed.success) {
    return { config: parsed.data, error: null };
  }
  console.error('[config] 配置契约校验失败', parsed.error.issues);
  return { config: raw as AppConfig, error: parsed.error.message };
}

/**
 * 首屏卡死兜底：WebView2 偶尔不建立消息通道，`get_config` 永不返回，
 * 界面停在加载占位上（手动 F5 可恢复）。超过该时长仍未拿到配置就重载一次 webview；
 * 每个窗口会话最多两次，避免重载循环。
 */
const BOOT_RELOAD_MS = 1200;
const BOOT_RELOAD_LIMIT = 2;
const BOOT_RELOAD_KEY = 'iox_config_boot_reloads';

/** sessionStorage 不可用时宁可不重载：没有计数就无法保证「最多几次」。 */
function bootReloadAttempts(): number | null {
  try { return Number(sessionStorage.getItem(BOOT_RELOAD_KEY) ?? '0'); }
  catch { return null; }
}

export function useConfig() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [bootStuck, setBootStuck] = useState<boolean>(false);
  const readVersion = useRef(0);

  const fetchConfig = useCallback(async () => {
    const version = ++readVersion.current;
    try {
      setLoading(true);
      const data = await invoke<unknown>('get_config');
      if (version !== readVersion.current) return;
      const result = readConfig(data);
      setConfig(result.config);
      setError(result.error);
    } catch (err) {
      if (version === readVersion.current) setError(String(err));
    } finally {
      if (version === readVersion.current) setLoading(false);
    }
  }, []);

  const updateConfig = async (newConfig: AppConfig): Promise<boolean> => {
    const parsed = appConfigSchema.safeParse(newConfig);
    if (!parsed.success) {
      console.error('[config] 拒绝提交不符合契约的配置', parsed.error.issues);
      setError(parsed.error.message);
      return false;
    }
    try {
      // 后端只在持久化成功后广播 config_updated；本地不预写，
      // 避免保存失败或并发即时更新时用旧快照覆盖已提交状态。
      await invoke('save_config', { newConfig: parsed.data, preserveWebMenuPins: true });
      setError(null);
      return true;
    } catch (err) {
      setError(String(err));
      return false;
    }
  };

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen<unknown>('config_updated', (event) => {
      if (disposed) return;
      readVersion.current++;
      const result = readConfig(event.payload);
      setConfig(result.config);
      setError(result.error);
      setLoading(false);
    }).then((fn) => {
      if (disposed) { fn(); return; }
      unlisten = fn;
      void fetchConfig();
    }).catch((err) => {
      console.warn('Failed to listen to config_updated:', err);
      if (!disposed) void fetchConfig();
    });

    return () => {
      disposed = true;
      readVersion.current++;
      if (unlisten) unlisten();
    };
  }, [fetchConfig]);

  // 首屏看门狗：配置迟迟读不到就重载 webview（等价于手动 F5）。
  const loadingRef = useRef(loading);
  loadingRef.current = loading;
  useEffect(() => {
    const timer = setTimeout(() => {
      if (!loadingRef.current) return;
      const attempts = bootReloadAttempts();
      if (attempts === null || attempts >= BOOT_RELOAD_LIMIT) {
        setBootStuck(true);
        return;
      }
      try { sessionStorage.setItem(BOOT_RELOAD_KEY, String(attempts + 1)); } catch {}
      try { window.location.reload(); } catch { setBootStuck(true); }
    }, BOOT_RELOAD_MS);
    return () => clearTimeout(timer);
  }, []);

  return {
    config,
    loading,
    error,
    bootStuck,
    refreshConfig: fetchConfig,
    updateConfig,
  };
}
