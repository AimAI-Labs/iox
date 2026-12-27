import type { TranslationKey } from '@/locales';
import type { UpdateProgress, UpdateStatus } from '@/hooks/useUpdateCheck';

export type UpdateTone = 'idle' | 'checking' | 'current' | 'available' | 'warning';

/** 版本区域的展示投影；文案键交给 i18n，避免把本地化文本写进状态判断。 */
export interface UpdatePresentation {
  tone: UpdateTone;
  badgeKey: TranslationKey;
  detailKey: TranslationKey;
  detailParams?: Record<string, string | number>;
  showReleaseLink: boolean;
  showInstallButton: boolean;
  isRetry: boolean;
  isDownloading: boolean;
  isInstalling: boolean;
  progressPercent: number | null;
  progressText: string | null;
}

const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const KB = 1024;
const MB = 1024 * KB;

export function formatBytes(bytes: number): string {
  const safe = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (safe >= MB) {
    return `${(safe / MB).toFixed(1)} MB`;
  }
  if (safe >= KB) {
    return `${(safe / KB).toFixed(0)} KB`;
  }
  return `${Math.round(safe)} B`;
}

export function formatDownloadProgress(progress: UpdateProgress): string | null {
  if (progress.phase !== 'downloading') return null;
  const downloaded = Number.isFinite(progress.downloadedBytes) && progress.downloadedBytes > 0
    ? progress.downloadedBytes
    : 0;
  const total = progress.totalBytes !== null && Number.isFinite(progress.totalBytes) && progress.totalBytes > 0
    ? progress.totalBytes
    : null;

  if (total !== null) {
    const percent = progress.percent !== null && Number.isFinite(progress.percent)
      ? Math.max(0, Math.min(100, Math.round(progress.percent)))
      : Math.max(0, Math.min(100, Math.floor((Math.min(downloaded, total) * 100) / total)));
    return `${percent}% · ${formatBytes(downloaded)} / ${formatBytes(total)}`;
  }

  if (downloaded > 0) {
    return formatBytes(downloaded);
  }
  return null;
}

export function mapUpdateErrorKey(errorCode: string | null | undefined): TranslationKey {
  switch (errorCode) {
    case 'network':
      return 'settings.update.errorNetwork';
    case 'timeout':
      return 'settings.update.errorTimeout';
    case 'signature':
      return 'settings.update.errorSignature';
    case 'not_installable':
      return 'settings.update.errorNotInstallable';
    case 'install_failed':
      return 'settings.update.errorInstallFailed';
    default:
      return 'settings.update.errorUnknown';
  }
}

/** Rust 的 `checked_at` 以秒为单位；异常或未来时间都收敛为「刚刚检查」。 */
function checkedAgo(
  checkedAtSeconds: number,
  now: number,
  language: 'zh' | 'en',
): Pick<UpdatePresentation, 'detailKey' | 'detailParams'> {
  const checkedMs = Number.isFinite(checkedAtSeconds) && checkedAtSeconds > 0
    ? checkedAtSeconds * 1000
    : 0;
  if (checkedMs === 0) return { detailKey: 'settings.update.latest' };

  const elapsed = Math.max(0, now - checkedMs);
  if (elapsed < MINUTE_MS) return { detailKey: 'settings.update.checkedJustNow' };
  if (elapsed < HOUR_MS) {
    return { detailKey: 'settings.update.checkedMinutesAgo', detailParams: { count: Math.floor(elapsed / MINUTE_MS) } };
  }
  if (elapsed < DAY_MS) {
    return { detailKey: 'settings.update.checkedHoursAgo', detailParams: { count: Math.floor(elapsed / HOUR_MS) } };
  }
  if (elapsed < 7 * DAY_MS) {
    return { detailKey: 'settings.update.checkedDaysAgo', detailParams: { count: Math.floor(elapsed / DAY_MS) } };
  }
  const locale = language === 'zh' ? 'zh-CN' : 'en-US';
  return {
    detailKey: 'settings.update.checkedOn',
    detailParams: { date: new Date(checkedMs).toLocaleDateString(locale) },
  };
}

/**
 * 手动检查期间优先显示「检查中」，但保留上一次状态的发布页入口，
 * 避免重新检查时可用的更新链接闪烁消失。
 */
export function presentUpdateStatus(
  status: UpdateStatus | null,
  checking: boolean,
  now: number,
  language: 'zh' | 'en',
  progress?: UpdateProgress | null,
): UpdatePresentation {
  const showReleaseLink = status?.state === 'available'
    || status?.state === 'unknown'
    || status?.state === 'unavailable';

  if (progress?.phase === 'installing') {
    return {
      tone: 'checking',
      badgeKey: 'settings.update.installing',
      detailKey: 'settings.update.detailInstalling',
      showReleaseLink: false,
      showInstallButton: false,
      isRetry: false,
      isDownloading: false,
      isInstalling: true,
      progressPercent: 100,
      progressText: null,
    };
  }

  if (progress?.phase === 'downloading') {
    const progressText = formatDownloadProgress(progress);
    const progressPercent = progress.percent !== null && Number.isFinite(progress.percent)
      ? Math.max(0, Math.min(100, Math.round(progress.percent)))
      : null;
    return {
      tone: 'checking',
      badgeKey: 'settings.update.downloading',
      detailKey: progressText
        ? 'settings.update.detailDownloading'
        : 'settings.update.detailDownloadingIndeterminate',
      ...(progressText ? { detailParams: { progress: progressText } } : {}),
      showReleaseLink: false,
      showInstallButton: false,
      isRetry: false,
      isDownloading: true,
      isInstalling: false,
      progressPercent,
      progressText,
    };
  }

  if (checking) {
    return {
      tone: 'checking',
      badgeKey: 'settings.update.checking',
      detailKey: 'settings.update.detailChecking',
      showReleaseLink,
      showInstallButton: false,
      isRetry: false,
      isDownloading: false,
      isInstalling: false,
      progressPercent: null,
      progressText: null,
    };
  }

  if (!status) {
    return {
      tone: 'idle',
      badgeKey: 'settings.update.notChecked',
      detailKey: 'settings.update.detailNotChecked',
      showReleaseLink: false,
      showInstallButton: false,
      isRetry: false,
      isDownloading: false,
      isInstalling: false,
      progressPercent: null,
      progressText: null,
    };
  }

  switch (status.state) {
    case 'available': {
      const canInstall = status.installable === true;
      const isFailed = progress?.phase === 'failed';
      if (isFailed && canInstall) {
        return {
          tone: 'warning',
          badgeKey: 'settings.update.downloadFailed',
          detailKey: mapUpdateErrorKey(progress.errorCode),
          showReleaseLink: true,
          showInstallButton: true,
          isRetry: true,
          isDownloading: false,
          isInstalling: false,
          progressPercent: null,
          progressText: null,
        };
      }
      if (!status.latestVersion) {
        return {
          tone: 'available',
          badgeKey: 'settings.update.availableShort',
          detailKey: 'settings.update.detailAvailableNoVersion',
          showReleaseLink: true,
          showInstallButton: canInstall,
          isRetry: false,
          isDownloading: false,
          isInstalling: false,
          progressPercent: null,
          progressText: null,
        };
      }
      const detailKey = canInstall
        ? 'settings.update.detailAvailableInstallable'
        : status.installKind === 'portable'
          ? 'settings.update.detailAvailablePortable'
          : 'settings.update.detailAvailable';
      return {
        tone: 'available',
        badgeKey: 'settings.update.availableShort',
        detailKey,
        detailParams: { version: status.latestVersion },
        showReleaseLink: true,
        showInstallButton: canInstall,
        isRetry: false,
        isDownloading: false,
        isInstalling: false,
        progressPercent: null,
        progressText: null,
      };
    }
    case 'current':
      return {
        tone: 'current',
        badgeKey: 'settings.update.stateCurrent',
        ...checkedAgo(status.checkedAt, now, language),
        showReleaseLink: false,
        showInstallButton: false,
        isRetry: false,
        isDownloading: false,
        isInstalling: false,
        progressPercent: null,
        progressText: null,
      };
    case 'unknown':
      return {
        tone: 'warning',
        badgeKey: 'settings.update.stateUnknown',
        detailKey: 'settings.update.unknown',
        showReleaseLink: true,
        showInstallButton: false,
        isRetry: false,
        isDownloading: false,
        isInstalling: false,
        progressPercent: null,
        progressText: null,
      };
    case 'unavailable':
    default:
      return {
        tone: 'warning',
        badgeKey: 'settings.update.stateFailed',
        detailKey: 'settings.update.failed',
        showReleaseLink: true,
        showInstallButton: false,
        isRetry: false,
        isDownloading: false,
        isInstalling: false,
        progressPercent: null,
        progressText: null,
      };
  }
}
