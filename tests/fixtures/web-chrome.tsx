import { StrictMode, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { WebTitleBar } from '../../src/components/web/WebTitleBar';
import { ThemeProvider } from '../../src/themes/ThemeProvider';
import { WebviewTab } from '../../src/components/settings/WebviewTab';
import { I18nProvider } from '../../src/hooks/useTranslation';
import { appConfigSchema, DEFAULT_WEB_MENU_PINNED_ACTIONS, type WebMenuActionId } from '../../src/types/config';
import defaultConfig from './config/default-config.zh.json';
import '../../src/App.css';
import type { WebChromeLayout, WebMenuChange } from '../../src/lib/webChromeClient';

const params = new URLSearchParams(location.search);
const hub = params.has('hub');
const barMode = params.has('barMode');
const language = params.get('lang') ?? 'en-US';
const label = hub ? 'web_hub' : 'web_win_fixture';
const actions = ['Alpha', 'Beta', 'Gamma', 'Delta'].map((name) => ({
  id: name.toLowerCase(), name, icon: 'Globe', enabled: true, actionType: 'web' as const,
}));

if (params.has('settings')) {
  const initial = appConfigSchema.parse(defaultConfig);
  function SettingsFixture() {
    const [general, setGeneral] = useState(initial.general);
    Object.assign(window, { testGeneral: general });
    return <ThemeProvider style="classic"><I18nProvider languageSetting={language.startsWith('zh') ? 'zh' : 'en'}>
      <main style={{ maxWidth: 800, margin: '24px auto' }}>
        <WebviewTab general={general} actions={[]} onUpdateGeneral={(changes) => setGeneral((current) => ({ ...current, ...changes }))} />
      </main>
    </I18nProvider></ThemeProvider>;
  }
  createRoot(document.getElementById('root')!).render(<SettingsFixture />);
} else if (!params.has('bar')) {
  const page = document.createElement('iframe');
  page.id = 'site';
  page.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;border:0;background:#edf0f4';
  page.srcdoc = `<body style="margin:0;padding:48px;font:14px system-ui;color:#334155;background:#edf0f4">
    <p style="font-size:11px;letter-spacing:2px;color:#64748b">PROJECT WORKSPACE</p>
    <h1 style="font-size:30px;font-weight:550;margin:32px 0 16px">A little more room to think.</h1>
    <p style="max-width:360px;line-height:1.7;color:#64748b">The page stays interactive around the floating menu.</p>
    <input aria-label="Page input" value="Current conversation" style="width:300px;padding:12px;margin:24px 0;border:1px solid #cbd5e1;border-radius:8px" />
    <p><button onclick="parent.chromeFixture.pageClicks++" style="padding:8px 16px">Page action</button></p></body>`;
  const bar = document.createElement('iframe');
  bar.id = 'bar';
  bar.style.cssText = 'position:fixed;border:0;z-index:2;background:transparent';
  const barParams = new URLSearchParams(params);
  barParams.set('bar', '1');
  bar.src = `web-chrome.html?${barParams}`;
  document.body.append(page, bar);
  const fixture = {
    calls: [] as { command: string; args: Record<string, unknown> }[],
    pageClicks: 0,
    failNewChat: () => {},
    failNext: false,
    heldLayout: null as Promise<void> | null,
    releaseLayout: () => {},
    holdLayouts() { fixture.heldLayout = new Promise<void>((resolve) => { fixture.releaseLayout = () => { fixture.heldLayout = null; resolve(); }; }); },
    heldPresentation: null as Promise<void> | null,
    releasePresentation: () => {},
    holdPresentation() { fixture.heldPresentation = new Promise<void>((resolve) => { fixture.releasePresentation = () => { fixture.heldPresentation = null; resolve(); }; }); },
    heldPin: null as Promise<void> | null,
    rejectPin: () => {},
    holdPin() { fixture.heldPin = new Promise<void>((_, reject) => { fixture.rejectPin = () => { fixture.heldPin = null; reject(new Error('Controlled pin failure')); }; }); },
    pins: JSON.parse(localStorage.getItem('web-wheel-fixture-pins') ?? JSON.stringify(DEFAULT_WEB_MENU_PINNED_ACTIONS)) as WebMenuActionId[],
    onPins: (_pins: WebMenuActionId[]) => {},
    setPins(pins: WebMenuActionId[]) { fixture.pins = pins; fixture.onPins([...pins]); },
    holdDelay: Number(params.get('holdDelay') ?? 300),
    onDelay: (_delay: number) => {},
    setDelay(delay: number) { fixture.holdDelay = delay; fixture.onDelay(delay); },
    layout: { revision: 0, headless: true, bar: barMode, menu: { x: innerWidth - 56, y: 12, width: 44, height: 44, expanded: false, wheel: false, buttonX: 0, buttonY: 0 } } as WebChromeLayout,
    barLength: 128,
    barAnchor: { edge: 'top' as 'top' | 'bottom' | 'left' | 'right', ratio: 0.5 },
    hubState: { tabs: actions.slice(0, 3).map((action) => ({ actionId: action.id, name: action.name, icon: action.icon, url: 'https://example.test/' })), activeTabId: 'beta' },
    onChrome: (_layout: WebChromeLayout) => {},
    onHub: (_state: unknown) => {},
    place(changes: WebMenuChange = {}, reflow = false) {
      const old = fixture.layout.menu;
      if (fixture.layout.headless && fixture.layout.bar) {
        const snapEdge = (point: [number, number], current: 'top' | 'bottom' | 'left' | 'right') => {
          const w = Math.max(1, innerWidth);
          const h = Math.max(1, innerHeight);
          const px = Math.max(0, Math.min(w, point[0]));
          const py = Math.max(0, Math.min(h, point[1]));
          const dists: ['top' | 'bottom' | 'left' | 'right', number][] = [
            ['top', py], ['bottom', h - py], ['left', px], ['right', w - px],
          ];
          const [bestEdge, bestDist] = dists.reduce((a, b) => (b[1] < a[1] ? b : a));
          const currDist = dists.find(([e]) => e === current)?.[1] ?? bestDist;
          const edge = currDist - bestDist <= 0.5 ? current : bestEdge;
          const ratio = edge === 'top' || edge === 'bottom' ? px / w : py / h;
          return { edge, ratio };
        };
        const expanded = changes.expanded ?? old.expanded;
        let anchor = fixture.barAnchor;
        if (changes.position) anchor = snapEdge(changes.position, anchor.edge);
        const dock = anchor.edge;
        const horizontal = dock === 'top' || dock === 'bottom';
        const span = horizontal ? innerWidth : innerHeight;
        const inset = Math.min(16, Math.max(0, (span - 88) / 2));
        let length = Math.min(fixture.barLength, span - 2 * inset);
        let start = Math.max(inset, Math.min(span - inset - length, anchor.ratio * span - length / 2));
        const resize = changes.barChange?.resize;
        if (resize) {
          const end = start + length;
          length = Math.min(720, Math.max(88, resize.length), resize.start ? end - inset : span - inset - start);
          if (resize.start) start = end - length;
          anchor.ratio = (start + length / 2) / span;
          fixture.barLength = Math.max(88, length);
        }
        const width = horizontal ? length : 20;
        const height = horizontal ? 20 : length;
        const x = horizontal ? start : dock === 'left' ? 0 : innerWidth - width;
        const y = horizontal ? dock === 'top' ? 0 : innerHeight - height : start;
        const pw = Math.max(1, Math.min(hub ? 400 : 358, innerWidth - (horizontal ? 24 : 38)));
        const px = horizontal ? Math.max(12, Math.min(innerWidth - pw - 12, x + width / 2 - pw / 2))
          : dock === 'left' ? 26 : innerWidth - pw - 26;
        const cy = y + height / 2;
        const upward = dock === 'bottom' || (!horizontal && cy > innerHeight / 2);
        const rowY = horizontal ? dock === 'top' ? 26 : innerHeight - 80
          : Math.max(12, Math.min(innerHeight - 66, cy - 27));
        const tabs = !!(expanded && hub && (changes.barChange?.tabs ?? old.barPanel?.tabs));
        const extra = tabs ? Math.min(300, upward ? rowY - 12 : innerHeight - rowY - 66) : 0;
        const py = upward ? rowY - extra : rowY;
        const left = Math.min(x, px);
        const top = Math.min(y, py);
        const barPanel = { x: px - left, y: py - top, width: pw, height: 54 + extra, upward, tabs };
        const buttonX = x - left;
        const buttonY = y - top;
        const menu = { x, y, width, height, expanded, wheel: false, buttonX, buttonY, dock, barPanel };
        const points = dock === 'top' ? [[0,0],[width,0],[width-16,height],[16,height]]
          : dock === 'bottom' ? [[16,0],[width-16,0],[width,height],[0,height]]
          : dock === 'left' ? [[0,0],[width,16],[width,height-16],[0,height]]
          : [[0,16],[width,0],[width,height],[0,height-16]];
        const outline = points.map(([u,v]) => `${u + buttonX} ${v + buttonY}`).join(' L');
        const panel = expanded ? `M${barPanel.x} ${barPanel.y} h${pw} v${barPanel.height} h-${pw} Z` : '';
        fixture.barAnchor = anchor;
        fixture.layout = { revision: fixture.layout.revision + 1, headless: true, bar: true, menu };
        Object.assign(bar.style, { left: `${left}px`, top: `${top}px`,
          width: `${Math.max(buttonX + width, barPanel.x + pw)}px`,
          height: `${Math.max(buttonY + height, barPanel.y + barPanel.height)}px`,
          clipPath: `path("M${outline} Z ${panel}")` });
        page.style.top = '0px';
        page.style.height = '100%';
        const committed = structuredClone(fixture.layout);
        if (fixture.heldPresentation) void fixture.heldPresentation.then(() => fixture.onChrome(committed));
        else fixture.onChrome(committed);
        return structuredClone(fixture.layout);
      }
      const wheel = fixture.layout.headless && (changes.wheel ?? (changes.expanded === undefined && old.wheel));
      const expanded = fixture.layout.headless && !wheel && (changes.expanded ?? old.expanded);
      const width = Math.max(1, Math.min(280, innerWidth - 24));
      let height = Math.max(1, Math.min(expanded ? (hub ? 560 : 360) : 280, innerHeight - 24));
      const buttonPosition = !expanded && !wheel ? changes.position : undefined;
      const anchorX = buttonPosition?.[0] ?? old.x + old.buttonX;
      let anchorY = buttonPosition?.[1] ?? old.y + old.buttonY;
      let upward = expanded && old.expanded && old.buttonY > 0;
      if (expanded) {
        if (old.expanded && !reflow) height = Math.min(height, old.height);
        if (!changes.position) {
          const buttonHeight = Math.min(44, height);
          const minAnchorY = Math.min(12, Math.max(0, innerHeight - buttonHeight));
          anchorY = Math.max(minAnchorY, Math.min(anchorY, Math.max(minAnchorY, innerHeight - 12 - buttonHeight)));
          const below = Math.max(1, innerHeight - 12 - anchorY);
          const above = Math.max(1, anchorY + buttonHeight - 12);
          const available = upward ? above : below;
          const opposite = upward ? below : above;
          if (opposite > available && (available < 160 || (reflow && available < height))) upward = !upward;
          height = Math.min(height, upward ? above : below);
        }
      }
      const retained = !expanded && !old.expanded && !changes.position && width === old.width && height === old.height
        && old.x + width <= innerWidth && old.y + height <= innerHeight;
      const panelPosition = expanded || wheel ? changes.position : undefined;
      const [x, y] = retained ? [old.x, old.y] : panelPosition
        ?? [anchorX - (expanded ? width - 44 : (width - 44) / 2), anchorY - (expanded ? (upward ? Math.max(0, height - 44) : 0) : (height - 44) / 2)];
      const left = Math.max(12, Math.min(x, innerWidth - width - 12));
      const top = Math.max(12, Math.min(y, innerHeight - height - 12));
      const menu = {
        x: left, y: top, width, height, expanded, wheel,
        buttonX: !expanded ? Math.max(0, Math.min(width - 44, anchorX - left)) : width - 44,
        buttonY: !expanded ? Math.max(0, Math.min(height - 44, anchorY - top)) : (upward ? Math.max(0, height - 44) : 0),
      };
      fixture.layout = { revision: fixture.layout.revision + 1, headless: fixture.layout.headless, bar: fixture.layout.bar, menu };
      // Native keeps the toolbar canvas over the whole card and clips it to the frame that
      // hosts the titlebar and the 2px border, leaving the page area to the site webview.
      const cardFrame = `polygon(0px 0px, ${innerWidth}px 0px, ${innerWidth}px ${innerHeight}px, `
        + `${innerWidth - 2}px ${innerHeight}px, ${innerWidth - 2}px 38px, 2px 38px, `
        + `2px ${innerHeight}px, 0px ${innerHeight}px)`;
      Object.assign(bar.style, fixture.layout.headless ? {
        left: `${menu.x}px`, top: `${menu.y}px`, width: `${width}px`, height: `${height}px`,
      } : { left: '0px', top: '0px', width: `${innerWidth}px`, height: `${innerHeight}px` });
      bar.style.clipPath = fixture.layout.headless
        ? (!expanded && !wheel
          ? `inset(${menu.buttonY}px ${width - menu.buttonX - 44}px ${height - menu.buttonY - 44}px ${menu.buttonX}px)` : 'none')
        : cardFrame;
      page.style.top = fixture.layout.headless ? '0px' : '38px';
      page.style.height = fixture.layout.headless ? '100%' : 'calc(100% - 38px)';
      const committed = structuredClone(fixture.layout);
      if (fixture.heldPresentation) void fixture.heldPresentation.then(() => fixture.onChrome(committed));
      else fixture.onChrome(committed);
      return structuredClone(fixture.layout);
    },
    setHeadless(enabled: boolean) { fixture.layout.headless = enabled; fixture.place(); },
    async invoke(command: string, args: Record<string, unknown> = {}) {
      fixture.calls.push({ command, args });
      if (command === 'get_web_chrome') return structuredClone(fixture.layout);
      if (command === 'layout_web_menu') {
        if (fixture.heldLayout) await fixture.heldLayout;
        const committed = fixture.place(args as WebMenuChange);
        if (fixture.heldPresentation) await fixture.heldPresentation;
        return committed;
      }
      if (command === 'get_web_hub_state') return structuredClone(fixture.hubState);
      if (fixture.failNext) { fixture.failNext = false; throw new Error('Controlled operation failure'); }
      if (command === 'set_web_menu_action_pinned') {
        if (fixture.heldPin) await fixture.heldPin;
        const id = args.actionId as WebMenuActionId;
        fixture.setPins(args.pinned ? [...fixture.pins.filter(item => item !== id), id] : fixture.pins.filter(item => item !== id));
        localStorage.setItem('web-wheel-fixture-pins', JSON.stringify(fixture.pins));
        return [...fixture.pins];
      }
      if (command === 'switch_web_hub_tab') fixture.hubState.activeTabId = args.actionId as string;
      if (command === 'close_web_hub_tab') {
        fixture.hubState.tabs = fixture.hubState.tabs.filter((tab) => tab.actionId !== args.actionId);
        if (!fixture.hubState.tabs.some((tab) => tab.actionId === fixture.hubState.activeTabId)) {
          fixture.hubState.activeTabId = fixture.hubState.tabs[0]?.actionId ?? '';
        }
      }
      if (command === 'trigger_web_action') {
        const action = actions.find((item) => item.id === args.actionId)!;
        fixture.hubState.tabs.push({ actionId: action.id, name: action.name, icon: action.icon, url: 'https://example.test/' });
        fixture.hubState.activeTabId = action.id;
      }
      fixture.onHub(structuredClone(fixture.hubState));
      return null;
    },
  };
  Object.assign(window, { chromeFixture: fixture });
  window.addEventListener('resize', () => fixture.place({}, true));
  window.addEventListener('storage', (event) => {
    if (event.key === 'web-wheel-fixture-pins' && event.newValue) fixture.setPins(JSON.parse(event.newValue));
  });
  fixture.place();
} else {
  Object.defineProperty(navigator, 'languages', { value: [language] });
  document.documentElement.classList.toggle('dark', params.get('theme') !== 'light');
  const fixture = (parent as unknown as { chromeFixture: {
    onChrome: (layout: WebChromeLayout) => void; onHub: (state: unknown) => void;
    invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>;
    holdDelay: number; onDelay: (delay: number) => void;
    pins: WebMenuActionId[]; onPins: (pins: WebMenuActionId[]) => void;
    failNewChat: () => void;
  } }).chromeFixture;
  fixture.onChrome = (layout) => { void emit('web_chrome_layout_changed', layout); };
  fixture.onHub = (state) => { void emit('web_hub_state_changed', state); };
  fixture.failNewChat = () => { void emit('web-new-chat-failed', null); };
  mockIPC((command, args) => fixture.invoke(command, args as Record<string, unknown>), { shouldMockEvents: true });
  mockWindows(label);
  function ToolbarFixture() {
    const [delay, setDelay] = useState(fixture.holdDelay);
    const [pins, setPins] = useState(fixture.pins);
    fixture.onDelay = setDelay;
    fixture.onPins = setPins;
    return <WebTitleBar label={label} title="Web workspace" url="https://example.test/" actions={actions} dragHoldDelayMs={delay} pinnedActions={pins} />;
  }
  createRoot(document.getElementById('root')!).render(
    <StrictMode><ThemeProvider style={params.get('style') ?? 'classic'}>
      <ToolbarFixture />
    </ThemeProvider></StrictMode>,
  );
}
