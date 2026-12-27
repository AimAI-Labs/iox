import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getVersion } from '@tauri-apps/api/app';

export type UpdateState = 'available' | 'current' | 'unknown' | 'unavailable';
export type UpdateInstallKind = 'installed' | 'portable' | 'debug';
export type UpdatePhase = 'idle' | 'downloading' | 'installing' | 'failed' | 'canceled';
export type UpdateErrorCode =
  | 'network'
  | 'timeout'
  | 'signature'
  | 'not_installable'
  | 'no_update'
  | 'busy'
  | 'install_failed'
  | 'unknown';

export interface UpdateStatus {
  state: UpdateState;
  currentVersion: string;
  latestVersion: string | null;
  releaseUrl: string | null;
  publishedAt: string | null;
  checkedAt: number;
  installable?: boolean;
  installKind?: UpdateInstallKind;
  releaseNotes?: string | null;
}

export interface UpdateProgress {
  phase: UpdatePhase;
  version: string | null;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  errorCode: UpdateErrorCode | string | null;
}

const IDLE_PROGRESS: UpdateProgress = {
  phase: 'idle',
  version: null,
  downloadedBytes: 0,
  totalBytes: null,
  percent: null,
  errorCode: null,
};

/** 事件与缓存读取可能乱序到达，只接受检查时间更新的状态；瞬时失败不覆盖已有有效状态。 */
export function mergeStatus(previous: UpdateStatus | null, next: UpdateStatus): UpdateStatus {
  if (!previous) return next;
  if (next.state === 'unavailable' && previous.state !== 'unavailable') {
    return previous;
  }
  return next.checkedAt >= previous.checkedAt ? next : previous;
}

/**
 * 更新状态读取后端缓存；自动检查由 Rust 后台任务发起，设置页打开时不再重复请求。
 * 检查失败返回 `unavailable`，界面据此展示降级提示而不是错误弹窗。
 */
export function useUpdateCheck() {
  const [version, setVersion] = useState('');
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [progress, setProgress] = useState<UpdateProgress>(IDLE_PROGRESS);
  const [checking, setChecking] = useState(false);
  const checkingRef = useRef(false);
  const sawProgressEventRef = useRef(false);

  useEffect(() => {
    let disposed = false;
    let unlistenStatus: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;

    listen<UpdateStatus>('update_status', (event) => {
      if (!disposed) setStatus((previous) => mergeStatus(previous, event.payload));
    })
      .then((stop) => {
        if (disposed) stop();
        else unlistenStatus = stop;
      })
      .catch(() => {});

    listen<UpdateProgress>('update_progress', (event) => {
      if (!disposed) {
        sawProgressEventRef.current = true;
        setProgress(event.payload);
      }
    })
      .then((stop) => {
        if (disposed) stop();
        else unlistenProgress = stop;
      })
      .catch(() => {});

    invoke<UpdateStatus | null>('get_update_status')
      .then((cached) => {
        if (!disposed && cached) setStatus((previous) => mergeStatus(previous, cached));
      })
      .catch(() => {});

    invoke<UpdateProgress>('get_update_progress')
      .then((initialProgress) => {
        if (!disposed && !sawProgressEventRef.current && initialProgress) {
          setProgress(initialProgress);
        }
      })
      .catch(() => {});

    getVersion()
      .then((value) => {
        if (!disposed) setVersion(value);
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenStatus?.();
      unlistenProgress?.();
    };
  }, []);

  const check = useCallback(async () => {
    if (checkingRef.current) return null;
    checkingRef.current = true;
    setChecking(true);
    try {
      const result = await invoke<UpdateStatus>('check_for_updates');
      setStatus((previous) => mergeStatus(previous, result));
      return result;
    } finally {
      checkingRef.current = false;
      setChecking(false);
    }
  }, []);

  const installUpdate = useCallback(async () => {
    await invoke<void>('download_and_install_update');
  }, []);

  const cancelDownload = useCallback(async () => {
    return invoke<boolean>('cancel_update_download');
  }, []);

  return { version, status, progress, checking, check, installUpdate, cancelDownload };
}
