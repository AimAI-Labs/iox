import type { ActionConfig } from '@/types/config';

export type NormalizedWebUrlResult =
  | { ok: true; url: string; hostname: string }
  | { ok: false; reason: 'empty' | 'protocol' | 'invalid' };

const KNOWN_WEB_APPS: ReadonlyArray<readonly [domain: string, name: string, icon: string]> = [
  ['duck.ai', 'Duck.ai', 'DuckAI'],
  ['duckduckgo.com', 'Duck.ai', 'DuckAI'],
  ['chatgpt.com', 'ChatGPT', 'OpenAI'],
  ['openai.com', 'ChatGPT', 'OpenAI'],
  ['claude.ai', 'Claude', 'Claude'],
  ['deepseek.com', 'DeepSeek', 'DeepSeek'],
  ['gemini.google.com', 'Gemini', 'Gemini'],
  ['grok.com', 'Grok', 'Grok'],
  ['x.ai', 'Grok', 'Grok'],
  ['perplexity.ai', 'Perplexity', 'Perplexity'],
  ['kimi.com', 'Kimi', 'Kimi'],
  ['moonshot.cn', 'Kimi', 'Kimi'],
  ['kimi.ai', 'Kimi', 'Kimi'],
  ['qianwen.com', 'Qwen', 'Qwen'],
  ['tongyi.aliyun.com', 'Qwen', 'Qwen'],
  ['tongyi.cn', 'Qwen', 'Qwen'],
  ['doubao.com', 'Doubao', 'Doubao'],
  ['aistudio.xiaomimimo.com', 'MiMo', 'Xiaomi'],
  ['metaso.cn', 'Metaso', 'Metaso'],
  ['phind.com', 'Phind', 'Phind'],
  ['felo.ai', 'Felo', 'Felo'],
  ['mistral.ai', 'Mistral', 'Mistral'],
  ['chatglm.cn', 'ChatGLM', 'Zhipu'],
  ['zhipuai.cn', 'ChatGLM', 'Zhipu'],
  ['yuanbao.tencent.com', 'Hunyuan', 'Hunyuan'],
  ['yiyan.baidu.com', 'Wenxin', 'Wenxin'],
  ['deepl.com', 'DeepL', 'DeepL'],
];

const SECOND_LEVEL_SUFFIXES = new Set([
  'com.cn',
  'net.cn',
  'org.cn',
  'gov.cn',
  'co.uk',
  'com.hk',
]);

function isBareHostPort(input: string): boolean {
  let afterColon: string;
  if (input.startsWith('[')) {
    const endBracket = input.indexOf(']:');
    if (endBracket < 0) return false;
    afterColon = input.slice(endBracket + 2);
  } else {
    const colonIdx = input.indexOf(':');
    if (colonIdx <= 0) return false;
    const host = input.slice(0, colonIdx);
    if (/[/?#]/.test(host)) return false;
    afterColon = input.slice(colonIdx + 1);
  }
  const portMatch = /^\d{1,5}(?:[/?#]|$)/.exec(afterColon);
  return Boolean(portMatch);
}

function isLocalHostPrefix(input: string): boolean {
  const lower = input.toLowerCase();
  for (const prefix of ['localhost', '127.0.0.1', '[::1]']) {
    if (!lower.startsWith(prefix)) continue;
    const next = lower[prefix.length];
    if (next === undefined || next === ':' || next === '/' || next === '?' || next === '#') {
      return true;
    }
  }
  return false;
}

function isValidHost(hostname: string): boolean {
  if (!hostname) return false;
  if (hostname === 'localhost') return true;
  if (hostname.startsWith('[') && hostname.endsWith(']')) return true;
  if (/^\d{1,3}(?:\.\d{1,3}){3}$/.test(hostname)) return true;
  return hostname.includes('.');
}

function normalizeKnownWebAlias(url: string): string {
  if (url.includes('tongyi.aliyun.com/qianwen')) return 'https://www.qianwen.com/';
  if (url.includes('kimi.moonshot.cn')) return 'https://www.kimi.com/';
  return url;
}

function restoreUrlPlaceholders(url: string): string {
  return url
    .replace(/%7Btext%7D/g, '{text}')
    .replace(/%7Bquery%7D/g, '{query}')
    .replace(/%7Braw_text%7D/g, '{raw_text}');
}

function hostMatches(host: string, target: string): boolean {
  return host === target || host.endsWith(`.${target}`);
}

function capitalizeWord(word: string): string {
  if (!word) return '';
  return word[0].toUpperCase() + word.slice(1);
}

export function normalizeCustomWebUrl(raw: string): NormalizedWebUrlResult {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: false, reason: 'empty' };

  let candidate: string;
  if (trimmed.includes('://')) {
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
        return { ok: false, reason: 'protocol' };
      }
      candidate = parsed.toString();
    } catch {
      return { ok: false, reason: 'invalid' };
    }
  } else {
    if (!isBareHostPort(trimmed)) {
      try {
        const parsed = new URL(trimmed);
        if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
          return { ok: false, reason: 'protocol' };
        }
      } catch {
        // 不是完整 URI，继续按缺协议域名补全
      }
    }
    const scheme = isLocalHostPrefix(trimmed) ? 'http' : 'https';
    candidate = `${scheme}://${trimmed}`;
  }

  let parsed: URL;
  try {
    parsed = new URL(candidate);
  } catch {
    return { ok: false, reason: 'invalid' };
  }

  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    return { ok: false, reason: 'protocol' };
  }
  if (!isValidHost(parsed.hostname)) {
    return { ok: false, reason: 'invalid' };
  }

  const normalized = restoreUrlPlaceholders(normalizeKnownWebAlias(parsed.toString()));
  let hostname = parsed.hostname.toLowerCase();
  if (normalized !== parsed.toString()) {
    try {
      hostname = new URL(normalized).hostname.toLowerCase();
    } catch {
      // 保持原 hostname
    }
  }
  return { ok: true, url: normalized, hostname };
}

export function inferWebAppMeta(rawUrl: string): { name: string; icon: string } {
  const normalized = normalizeCustomWebUrl(rawUrl);
  if (!normalized.ok) {
    return { name: '', icon: 'Globe' };
  }

  let parsed: URL;
  try {
    parsed = new URL(normalized.url);
  } catch {
    return { name: '', icon: 'Globe' };
  }

  const host = parsed.hostname.toLowerCase();
  for (const [domain, name, icon] of KNOWN_WEB_APPS) {
    if (hostMatches(host, domain)) {
      return { name, icon };
    }
  }

  if (
    host === 'localhost' ||
    (host.startsWith('[') && host.endsWith(']')) ||
    /^\d{1,3}(?:\.\d{1,3}){3}$/.test(host)
  ) {
    return {
      name: parsed.port ? `${host}:${parsed.port}` : host,
      icon: 'Globe',
    };
  }

  let stripped = host;
  for (const prefix of ['www.', 'app.', 'chat.', 'web.', 'm.']) {
    if (stripped.startsWith(prefix)) {
      stripped = stripped.slice(prefix.length);
      break;
    }
  }

  const parts = stripped.split('.').filter(Boolean);
  if (parts.length === 2 && parts[1] === 'ai') {
    return { name: `${capitalizeWord(parts[0])}.ai`, icon: 'Globe' };
  }

  let label = parts[0] ?? stripped;
  if (parts.length >= 3) {
    const lastTwo = `${parts[parts.length - 2]}.${parts[parts.length - 1]}`;
    label = SECOND_LEVEL_SUFFIXES.has(lastTwo) ? parts[parts.length - 3] : parts[0];
  }

  const formatted = label
    .split(/[-_]/)
    .filter(Boolean)
    .map(capitalizeWord)
    .join(' ');
  return { name: formatted || host, icon: 'Globe' };
}

/**
 * 将外部提交的新增或重新启用动作增量合并进设置页草稿，
 * 避免用户在打开设置页期间从 Web Hub 添加动作后，保存草稿将其覆盖。
 */
export function mergeExternalActions(
  prevConfigActions: ActionConfig[],
  nextConfigActions: ActionConfig[],
  draftActions: ActionConfig[],
): ActionConfig[] {
  const prevById = new Map(prevConfigActions.map((action) => [action.id, action]));
  const draftIds = new Set(draftActions.map((action) => action.id));
  const nextById = new Map(nextConfigActions.map((action) => [action.id, action]));

  let changed = false;
  const updatedDraft = draftActions.map((draftAction) => {
    const prevAction = prevById.get(draftAction.id);
    const nextAction = nextById.get(draftAction.id);
    if (
      prevAction &&
      nextAction &&
      !prevAction.enabled &&
      !draftAction.enabled &&
      nextAction.enabled
    ) {
      changed = true;
      return { ...draftAction, enabled: true };
    }
    return draftAction;
  });

  const additions = nextConfigActions.filter(
    (action) => !prevById.has(action.id) && !draftIds.has(action.id),
  );
  if (additions.length === 0) {
    return changed ? updatedDraft : draftActions;
  }
  return [...updatedDraft, ...additions];
}
