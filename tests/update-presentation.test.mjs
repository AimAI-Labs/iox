import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const load = async (path) => {
  const source = readFileSync(new URL(path, import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext } });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);
};

const {
  presentUpdateStatus,
  formatBytes,
  formatDownloadProgress,
  mapUpdateErrorKey,
} = await load('../src/lib/updatePresentation.ts');
const { zh } = await load('../src/locales/zh.ts');
const { en } = await load('../src/locales/en.ts');

const NOW = Date.UTC(2026, 10, 7, 12, 0, 0);
const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const secs = (ms) => Math.floor(ms / SECOND);
const status = (overrides = {}) => ({
  state: 'current',
  currentVersion: '0.1.0',
  latestVersion: null,
  releaseUrl: null,
  publishedAt: null,
  checkedAt: secs(NOW),
  ...overrides,
});
const progress = (overrides = {}) => ({
  phase: 'idle',
  version: null,
  downloadedBytes: 0,
  totalBytes: null,
  percent: null,
  errorCode: null,
  ...overrides,
});
const present = (value, checking = false, nextProgress = undefined) =>
  presentUpdateStatus(value, checking, NOW, 'zh', nextProgress);

test('an unchecked app shows a neutral badge without a release link', () => {
  assert.deepEqual(present(null), {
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
  });
});

test('Rust checked_at is in seconds and renders as a relative check time', () => {
  assert.deepEqual(
    { key: present(status({ checkedAt: secs(NOW - 5 * MINUTE) })).detailKey,
      params: present(status({ checkedAt: secs(NOW - 5 * MINUTE) })).detailParams },
    { key: 'settings.update.checkedMinutesAgo', params: { count: 5 } },
  );
  assert.deepEqual(present(status({ checkedAt: secs(NOW - 30 * SECOND) })).detailKey, 'settings.update.checkedJustNow');
  assert.deepEqual(present(status({ checkedAt: secs(NOW - 2 * HOUR) })).detailParams, { count: 2 });
  assert.equal(present(status({ checkedAt: secs(NOW - 2 * HOUR) })).detailKey, 'settings.update.checkedHoursAgo');
  assert.deepEqual(present(status({ checkedAt: secs(NOW - 3 * DAY) })).detailParams, { count: 3 });
  assert.equal(present(status({ checkedAt: secs(NOW - 3 * DAY) })).detailKey, 'settings.update.checkedDaysAgo');
});

test('old, future and invalid check times fall back without inventing a time', () => {
  const old = present(status({ checkedAt: secs(NOW - 10 * DAY) }));
  assert.equal(old.detailKey, 'settings.update.checkedOn');
  assert.equal(typeof old.detailParams.date, 'string');
  assert.ok(old.detailParams.date.length > 0);
  assert.equal(present(status({ checkedAt: secs(NOW + DAY) })).detailKey, 'settings.update.checkedJustNow');
  assert.equal(present(status({ checkedAt: 0 })).detailKey, 'settings.update.latest');
  assert.equal(present(status({ checkedAt: Number.NaN })).detailKey, 'settings.update.latest');
});

test('an available update keeps its version, badge and release link', () => {
  const result = present(status({ state: 'available', latestVersion: '0.2.0' }));
  assert.equal(result.tone, 'available');
  assert.equal(result.badgeKey, 'settings.update.availableShort');
  assert.equal(result.detailKey, 'settings.update.detailAvailable');
  assert.deepEqual(result.detailParams, { version: '0.2.0' });
  assert.equal(result.showReleaseLink, true);
  assert.equal(result.showInstallButton, false);
  assert.equal(
    present(status({ state: 'available', latestVersion: null })).detailKey,
    'settings.update.detailAvailableNoVersion',
  );
});

test('an installable update shows the in-app install button and ready copy', () => {
  const result = present(status({
    state: 'available',
    latestVersion: '0.2.0',
    installable: true,
    installKind: 'installed',
  }));
  assert.equal(result.tone, 'available');
  assert.equal(result.detailKey, 'settings.update.detailAvailableInstallable');
  assert.deepEqual(result.detailParams, { version: '0.2.0' });
  assert.equal(result.showInstallButton, true);
  assert.equal(result.showReleaseLink, true);
  assert.equal(result.isRetry, false);
});

test('a portable build falls back to manual download on the release page', () => {
  const result = present(status({
    state: 'available',
    latestVersion: '0.2.0',
    installable: false,
    installKind: 'portable',
  }));
  assert.equal(result.tone, 'available');
  assert.equal(result.detailKey, 'settings.update.detailAvailablePortable');
  assert.deepEqual(result.detailParams, { version: '0.2.0' });
  assert.equal(result.showInstallButton, false);
  assert.equal(result.showReleaseLink, true);
});

test('downloading projects determinate and indeterminate progress states', () => {
  const determinate = present(
    status({ state: 'available', latestVersion: '0.2.0', installable: true }),
    false,
    progress({
      phase: 'downloading',
      version: '0.2.0',
      downloadedBytes: 5 * 1024 * 1024,
      totalBytes: 10 * 1024 * 1024,
      percent: 50,
    }),
  );
  assert.equal(determinate.isDownloading, true);
  assert.equal(determinate.isInstalling, false);
  assert.equal(determinate.showInstallButton, false);
  assert.equal(determinate.progressPercent, 50);
  assert.equal(determinate.detailKey, 'settings.update.detailDownloading');
  assert.equal(determinate.detailParams.progress, '50% · 5.0 MB / 10.0 MB');

  const indeterminate = present(
    status({ state: 'available', latestVersion: '0.2.0', installable: true }),
    false,
    progress({ phase: 'downloading', version: '0.2.0', downloadedBytes: 0, totalBytes: null, percent: null }),
  );
  assert.equal(indeterminate.isDownloading, true);
  assert.equal(indeterminate.progressPercent, null);
  assert.equal(indeterminate.detailKey, 'settings.update.detailDownloadingIndeterminate');
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(2048), '2 KB');
  assert.equal(
    formatDownloadProgress(progress({ phase: 'downloading', downloadedBytes: 2 * 1024 * 1024 })),
    '2.0 MB',
  );
});

test('installing hides action buttons and shows restarting copy', () => {
  const result = present(
    status({ state: 'available', latestVersion: '0.2.0', installable: true }),
    false,
    progress({ phase: 'installing', version: '0.2.0', percent: 100 }),
  );
  assert.equal(result.isInstalling, true);
  assert.equal(result.isDownloading, false);
  assert.equal(result.showInstallButton, false);
  assert.equal(result.showReleaseLink, false);
  assert.equal(result.detailKey, 'settings.update.detailInstalling');
  assert.equal(result.progressPercent, 100);
});

test('a failed installable update offers retry and maps error codes cleanly', () => {
  const result = present(
    status({ state: 'available', latestVersion: '0.2.0', installable: true }),
    false,
    progress({ phase: 'failed', version: '0.2.0', errorCode: 'timeout' }),
  );
  assert.equal(result.tone, 'warning');
  assert.equal(result.badgeKey, 'settings.update.downloadFailed');
  assert.equal(result.detailKey, 'settings.update.errorTimeout');
  assert.equal(result.showInstallButton, true);
  assert.equal(result.isRetry, true);
  assert.equal(result.showReleaseLink, true);

  assert.equal(mapUpdateErrorKey('network'), 'settings.update.errorNetwork');
  assert.equal(mapUpdateErrorKey('timeout'), 'settings.update.errorTimeout');
  assert.equal(mapUpdateErrorKey('signature'), 'settings.update.errorSignature');
  assert.equal(mapUpdateErrorKey('not_installable'), 'settings.update.errorNotInstallable');
  assert.equal(mapUpdateErrorKey('install_failed'), 'settings.update.errorInstallFailed');
  assert.equal(mapUpdateErrorKey('other'), 'settings.update.errorUnknown');
});

test('uncomparable tags and failed checks are warnings with a release page', () => {
  for (const [state, detailKey] of [
    ['unknown', 'settings.update.unknown'],
    ['unavailable', 'settings.update.failed'],
  ]) {
    const result = present(status({ state }));
    assert.equal(result.tone, 'warning');
    assert.equal(result.detailKey, detailKey);
    assert.equal(result.showReleaseLink, true);
  }
});

test('a manual re-check shows progress but keeps the previous release link', () => {
  const available = status({ state: 'available', latestVersion: '0.2.0' });
  assert.deepEqual(present(available, true), {
    tone: 'checking',
    badgeKey: 'settings.update.checking',
    detailKey: 'settings.update.detailChecking',
    showReleaseLink: true,
    showInstallButton: false,
    isRetry: false,
    isDownloading: false,
    isInstalling: false,
    progressPercent: null,
    progressText: null,
  });
  assert.equal(present(null, true).showReleaseLink, false);
});

test('both dictionaries provide the same parameterized update copy', () => {
  for (const [key, param] of [
    ['detailAvailable', '{version}'],
    ['detailAvailableInstallable', '{version}'],
    ['detailAvailablePortable', '{version}'],
    ['detailDownloading', '{progress}'],
    ['checkedMinutesAgo', '{count}'],
    ['checkedHoursAgo', '{count}'],
    ['checkedDaysAgo', '{count}'],
    ['checkedOn', '{date}'],
  ]) {
    assert.ok(zh.settings.update[key]?.includes(param), `zh.${key} is missing ${param}`);
    assert.ok(en.settings.update[key]?.includes(param), `en.${key} is missing ${param}`);
  }
  for (const key of Object.keys(zh.settings.update)) {
    assert.ok(en.settings.update[key], `en.settings.update.${key} is missing`);
  }
  for (const key of Object.keys(en.settings.update)) {
    assert.ok(zh.settings.update[key], `zh.settings.update.${key} is missing`);
  }
});
