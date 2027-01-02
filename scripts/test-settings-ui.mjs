// Dependency-free browser regression suite for the actual WebView settings document.
// Run: node scripts/test-settings-ui.mjs --run
// It opens the page in a headless Edge, Chrome or Chromium (PECOFENCE_UI_TEST_BROWSER names another
// one), prints the failures and ends with exit code 0 or 1. --only=<text> runs the tests whose name
// contains the text. Without --run, open the printed localhost address in a browser.
// The mock bridge never writes application settings.
import http from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';

const settingsUrl = new URL('../ui/settings.html', import.meta.url);
const languageTags = ['en', 'ja', 'zh-TW', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it', 'tr', 'pl'];
const catalogs = Object.fromEntries(await Promise.all(languageTags.map(async language =>
  [language, JSON.parse(await readFile(new URL('../locales/' + language + '.json', import.meta.url), 'utf8'))])));
const headless = process.argv.includes('--run');
const port = Number(process.env.PECOFENCE_UI_TEST_PORT || (headless ? 0 : 43190));
// The ready-made themes as the host sends them: each name with the values of its file.
const readyThemes = await Promise.all(Object.entries({ solid: 'solid', frosted: 'frosted-glass', warm: 'warm', midnight: 'midnight' }).map(async ([name, file]) =>
  ({ name, theme: JSON.parse(await readFile(new URL('../ui/themes/' + file + '.json', import.meta.url), 'utf8')) })));
const fixture = {
  type: 'state',
  locale: 'zh-CN', translations: {},
  settings: {
    language: 'zh-CN', idleOpacity: 1, newFences: null,
    autostart: false, hideRealIcons: false, keepIconsHidden: false, hideInboxWhenIconsShown: false, offerNewFence: true, desktopMenuNewFence: true, keepInDesktopPeek: false, featureTips: true, undoNotices: true, showTrayIcon: true, autoCheckUpdates: true, perDesktopFences: false, quickHide: { enabled: true },
    showDesktop: 'keepVisible', theme: 'dark', menuColor: 'followMode', menuStyle: 'compact', themeStyle: 'fluent', fenceCorners: 8, labelSize: 'normal', labelColor: 'auto', titleAlign: 'left', tabBar: 'top', backdrop: 'acrylic', iconSize: 48,
    zoom: { enabled: true },
    icons: { tintRgb: null, tintStrength: 0.6, chameleon: false, shortcutArrows: true },
    rollUp: { hoverPeek: true, clickToExpand: false, hoverSpeed: 'normal', rollSpeed: 'fast', dockWaitMs: 100, dockSlideMs: 100, pushNeighbors: true, titleOnHover: false, hideInactiveScrollbar: false, switchTabOnHover: false, hideCountAndChevron: false, compactRolled: false },
    snapping: { enabled: true, gapPx: 8, onePixelGap: false, sizeToCells: false, guideLines: true, allowOverlap: false }, peek: { enabled: true, dim: true, hotkey: 'ctrlAltSpace', doubleCtrl: false, showSearch: true },
    tools: { enabled: false, clockSeconds: false, dialogJump: false, everything: false, allowSystem: false },
  },
  rules: {
    keepUpdated: true, defaultTarget: 'inbox', unmatched: 'defaultTarget',
    list: [
      { id: 'rule-a', name: 'Documents', enabled: true, target: { fence: 'fence-a' }, allOf: [{ cond: 'ext', value: ['txt'] }], priorityClass: 'type' },
      { id: 'rule-b', name: 'Images', enabled: true, target: { fence: 'fence-b' }, allOf: [{ cond: 'ext', value: ['png'] }], priorityClass: 'type' },
    ],
  },
  fences: [
    { id: 'fence-a', title: 'Documents', kind: 'virtual', host: null, hostId: 'fence-a', virtualDesktops: ['{B}'], iconSize: 48, spacing: 'normal', spacingPx: 0, labelLines: 2, layout: 'icons', iconAlign: 'left', autoHeight: false, locked: false, excludeFromQuickHide: false, opacity: 'default', tint: null, titleColor: 'theme', titleSize: 'normal', titleOnHover: 'default', openFoldersInside: false, portal: null },
    { id: 'fence-b', title: 'Images', kind: 'virtual', host: 'Documents', hostId: 'fence-a', iconSize: 96, spacing: 'loose', spacingPx: 16, labelLines: 1, layout: 'list', autoHeight: true, locked: false, excludeFromQuickHide: false, opacity: 'transparent', tint: null, tabColor: 'E74856', titleColor: 'theme', titleSize: 'normal', titleOnHover: 'default', portal: null },
    { id: 'inbox', title: 'Desktop', kind: 'inbox', host: null, hostId: 'inbox', iconSize: 48, spacing: 'normal', spacingPx: 0, labelLines: 3, layout: 'icons', autoHeight: false, locked: true, excludeFromQuickHide: true, opacity: 'solid', tint: '0078D4', tintTitleOnly: true, titleColor: 'tint', titleSize: 'large', titleOnHover: 'hover', hideWhenEmpty: true, desktopLayout: true, openFoldersInside: true, expandUpward: true, portal: null },
    { id: 'portal', title: 'Portal', kind: 'portal', host: null, hostId: 'portal', iconSize: 32, spacing: 'compact', spacingPx: -12, labelLines: 0, layout: 'icons', iconAlign: 'center', autoHeight: false, locked: false, excludeFromQuickHide: false, opacity: 'clear', tint: '123456', titleColor: 'ABCDEF', titleSize: 'small', titleOnHover: 'always', portal: { navigate: true, titleIcon: false } },
  ],
  tintPalette: [{ name: '红', hex: 'E74856' }, { name: '蓝', hex: '0078D4' }, { name: '灰', hex: '7A7574' }],
  snapshots: [{ id: 'snapshot-a', name: 'Before changes', date: '2026-09-09', fenceCount: 4 }],
  backups: [{ name: '2026-09-09', path: 'C:\\PecoFence\\backups\\2026-09-09.json' }],
  monitors: [{ id: 'one', label: 'Display 1' }, { id: 'two', label: 'Display 2' }],
  virtualDesktops: [{ id: '{A}', name: 'Work', current: true }, { id: '{B}', name: 'Games', current: false }],
  desktopIconsHidden: false,
  version: 'test', configPath: 'C:\\PecoFence\\config.json', memoryMb: 28, itemCount: 12,
  themeMode: 'dark', accent: '#60CDFF',
  customThemes: ['Frosted Glass', 'Warm'], customThemeError: null, styleInUse: 'fluent', readyThemes,
  fontFamilies: ['Arial', 'Malgun Gothic', '微软雅黑'],
  peekHotkey: {
    chosen: { mods: 3, vk: 32, keys: ['Ctrl', 'Alt', '空格'], label: 'Ctrl+Alt+空格' },
    active: { mods: 3, vk: 32, keys: ['Ctrl', 'Alt', '空格'], label: 'Ctrl+Alt+空格' },
    presets: [
      { mods: 3, vk: 32, keys: ['Ctrl', 'Alt', '空格'], label: 'Ctrl+Alt+空格' },
      { mods: 9, vk: 32, keys: ['Win', 'Alt', '空格'], label: 'Win+Alt+空格' },
      { mods: 6, vk: 32, keys: ['Ctrl', 'Shift', '空格'], label: 'Ctrl+Shift+空格' },
    ],
  },
  windowsDesktopHotkey: { chosen: null, registered: false },
  everything: { state: 'missing' },
};

// 排序方式 of each fence, as the host sends it.
fixture.fences.forEach((f, i) => Object.assign(f, { sort: i === 1 ? 'date' : 'manual', sortOrder: 'ascending', foldersFirst: i === 2, blendIcons: true }));

function bridge() {
  const state = JSON.parse(document.getElementById('fixture').textContent);
  const catalogs = JSON.parse(document.getElementById('fixture-catalogs').textContent);
  // Mirror the host: a changed 排序方式 resets 排序方向, except for 手动, which keeps it.
  const setSort = (fence, sort) => {
    if (sort !== 'manual' && sort !== fence.sort) fence.sortOrder = ['date', 'size', 'openCount'].includes(sort) ? 'descending' : 'ascending';
    fence.sort = sort;
  };
  window.testMessages = [];
  let receive;
  window.testSummary = (itemCount) => receive({ data: { type: 'workspaceSummary', fenceCount: state.fences.length, itemCount } });
  window.testRefresh = () => receive({ data: structuredClone(state) });
  window.testUpdate = (update) => receive({ data: { type: 'update', update } });
  // Any other message of the host (a notice, showPage).
  window.testHost = (data) => receive({ data });
  window.testState = state;
  // The real page is a data: URL, not a secure context: secure-only APIs are missing there.
  delete Crypto.prototype.randomUUID;
  window.chrome = {
    webview: {
      addEventListener(_type, handler) { receive = handler; },
      postMessage(message) {
        window.testMessages.push(structuredClone(message));
        if (message.type === 'patchSettings') {
          state.settings = structuredClone(message.settings);
          state.locale = state.settings.language === 'system' ? 'en' : state.settings.language;
          state.translations = catalogs[state.locale] || {};
          state.desktopIconsHidden = state.settings.hideRealIcons;
          state.themeMode = message.settings.theme === 'light' ? 'light' : 'dark';
          // The native host also switches to the corresponding system accent shade.
          state.accent = state.themeMode === 'light' ? '#005FB8' : '#60CDFF';
          // A theme's base decides the style in use: a ready-made theme's (`builtin:<name>`), or
          // a theme file's; a file not listed here does not load.
          const bases = { 'Frosted Glass': 'liquidGlass', Warm: 'fluent' }, custom = state.settings.customTheme;
          const ready = state.readyThemes.find(r => 'builtin:' + r.name === custom);
          const base = ready ? ready.theme.base : bases[custom];
          state.customThemeError = custom && !base ? 'unknown key "blurr"' : null;
          state.styleInUse = base || state.settings.themeStyle || 'fluent';
        }
        if (message.name === 'repairIcons' || message.name === 'hideDesktopIcons') {
          state.settings.hideRealIcons = message.name === 'hideDesktopIcons';
          state.desktopIconsHidden = state.settings.hideRealIcons;
        }
        if (message.type === 'setRules') {
          // Mirror the host: a list the core cannot read (idle days beyond its u32, or any list
          // while testRefuseRules is set) is not saved; the stored rules go back with an error.
          const readable = !window.testRefuseRules && message.rules.list.every(r => r.allOf.every(c => c.cond !== 'idleDays' || c.value.min <= 4294967295));
          if (readable) state.rules = structuredClone(message.rules);
          else setTimeout(() => { window.testRefresh(); receive({ data: { type: 'toast', text: '没能保存这次改动，规则已恢复原样', error: true } }); }, 0);
        }
        // The host's pictures of the asked plugins: testPictures has the PNG (base64) of a
        // SHA-256; a picture that is not there does not come.
        if (message.name === 'pluginPictures') {
          for (const id of message.ids) {
            const sha256 = (state.plugins.list.find(p => p.id === id) || {}).picture;
            if (sha256) setTimeout(() => receive({ data: { type: 'pluginPicture', id, sha256, data: (window.testPictures || {})[sha256] || null } }), 0);
          }
        }
        // The host's pinyin of the asked characters (a few, enough for the tests).
        if (message.name === 'pinyin') {
          const table = { 隐: 'yin', 藏: 'cang', 自: 'zi', 动: 'dong', 滚: 'gun', 条: 'tiao', 开: 'kai', 机: 'ji', 启: 'qi', 标: 'biao', 题: 'ti', 栏: 'lan' };
          window.testPinyinAsked = message.chars;
          const map = Object.fromEntries([...message.chars].filter(c => table[c]).map(c => [c, table[c]]));
          setTimeout(() => receive({ data: { type: 'pinyin', map } }), 0);
        }
        if (message.name === 'setPeekHotkey') {
          const names = [[8, 'Win'], [2, 'Ctrl'], [1, 'Alt'], [4, 'Shift']].filter(([bit]) => message.mods & bit).map(([, n]) => n);
          const keys = [...names, message.vk === 32 ? '空格' : String.fromCharCode(message.vk)];
          const combo = { mods: message.mods, vk: message.vk, keys, label: keys.join('+') };
          // Win+Shift+Space (and testTaken, as "mods:vk") stand for a combination Windows holds.
          const taken = (message.mods === 12 && message.vk === 32) || window.testTaken === `${message.mods}:${message.vk}`;
          const text = !(message.mods & 11) ? '快捷键需要包含 Ctrl、Alt 或 Win'
            : taken ? combo.label + ' 已被 Windows 或其他程序占用，请换一个' : null;
          if (!text) {
            state.peekHotkey.chosen = state.peekHotkey.active = combo;
            state.settings.peek.customHotkey = message.mods === 3 && message.vk === 32 ? null : combo.label;
            state.settings.peek.doubleCtrl = false;
            setTimeout(window.testRefresh, 0);
          }
          setTimeout(() => receive({ data: { type: 'peekHotkeyResult', ok: !text, text } }), 0);
        }
        if (message.name === 'setWindowsDesktopHotkey') {
          // No key = 清除. Peek's Ctrl+Alt+Space is refused, the rest is saved as given.
          const names = [[8, 'Win'], [2, 'Ctrl'], [1, 'Alt'], [4, 'Shift']].filter(([bit]) => message.mods & bit).map(([, n]) => n);
          const keys = message.vk == null ? null : [...names, message.vk === 32 ? '空格' : String.fromCharCode(message.vk)];
          const combo = keys && { mods: message.mods, vk: message.vk, keys, label: keys.join('+') };
          const text = combo && !(message.mods & 11) ? '快捷键需要包含 Ctrl、Alt 或 Win'
            : combo && message.mods === 3 && message.vk === 32 ? combo.label + ' 已经是“速览栅栏”的快捷键，请换一个' : null;
          if (!text) {
            state.windowsDesktopHotkey = { chosen: combo, registered: !!combo };
            state.settings.windowsDesktopHotkey = combo ? combo.label : null;
            setTimeout(window.testRefresh, 0);
          }
          setTimeout(() => receive({ data: { type: 'windowsDesktopHotkeyResult', ok: !text, text } }), 0);
        }
        if (message.name === 'addTemplate' && !state.rules.list.some(r => r.template === message.template)) {
          // Mirror the host: a new fence plus its rule at the top of the list.
          const id = 'tpl-' + message.template;
          state.fences.push({ id, title: message.template, kind: 'virtual', host: null, iconSize: 48, spacing: 'normal', spacingPx: 0, labelLines: 2, layout: 'icons', autoHeight: false, locked: false, excludeFromQuickHide: false, opacity: 'default', tint: null, titleColor: 'theme', titleSize: 'normal', titleOnHover: 'default', portal: null });
          const idle = message.template === 'cleanup';
          const allOf = idle ? [{ cond: 'type', value: ['installers', 'archives'] }, { cond: 'idleDays', value: { min: 30 } }] : message.template === 'downloads' ? [{ cond: 'fromWeb', value: null }] : [{ cond: 'type', value: [message.template] }];
          const at = idle ? 0 : state.rules.list.findIndex(r => !r.allOf.some(c => c.cond === 'idleDays'));
          // 游戏 is one shortcut-target rule per kind of game shortcut.
          const games = message.template === 'games' && [['Steam 游戏', 'steam://rungameid/'], ['Steam 游戏', '\\steamapps\\common\\'], ['Epic 游戏', 'com.epicgames.launcher://apps/'], ['Epic 游戏', '\\Epic Games\\'], ['Xbox 游戏', '\\XboxGames\\']];
          const rules = games ? games.map(([name, value], i) => ({ id: 'rule-' + id + '-' + i, name, enabled: true, target: { fence: id }, allOf: [{ cond: 'shortcutTarget', value: { op: 'contains', value } }], priorityClass: 'target', template: 'games' }))
            : [{ id: 'rule-' + id, name: message.template, enabled: true, target: { fence: id }, allOf, priorityClass: 'type', template: message.template }];
          state.rules.list.splice(at < 0 ? state.rules.list.length : at, 0, ...rules);
        }
        if (message.type === 'setFence') {
          // Mirror the host: a portal flag lands in `portal`, everything else on the fence.
          const fence = state.fences.find(f => f.id === message.id);
          if (message.prop === 'portalNavigate') fence.portal.navigate = message.value;
          else if (message.prop === 'portalTitleIcon') (fence.portal || fence.smart).titleIcon = message.value;
          // 在哪个虚拟桌面显示: `all` or one desktop's id, kept as the list of ids.
          else if (message.prop === 'virtualDesktops') fence.virtualDesktops = message.value === 'all' ? [] : [message.value];
          else if (message.prop === 'sort') setSort(fence, message.value);
          else if (message.prop !== 'dockTop') fence[message.prop] = message.value;
          if (message.prop === 'spacingPx') fence.spacing = message.value <= -8 ? 'compact' : message.value >= 12 ? 'loose' : 'normal';
        }
        // 应用到所有栅栏 and its 撤销: many options of many fences at once.
        if (message.type === 'setFences') {
          const ofWindow = ['opacity', 'transparentOnHover', 'tint', 'tintTitleOnly', 'titleOnHover', 'locked', 'excludeFromQuickHide', 'expandUpward'];
          for (const c of message.changes) {
            const fence = state.fences.find(f => f.id === c.id);
            if (!fence) continue;
            // Mirror the host: what belongs to the window shows on each of its tabs, and a
            // cleared tint clears the title colours that followed it.
            const tabs = ofWindow.includes(c.prop) ? state.fences.filter(f => (f.hostId || f.id) === (fence.hostId || fence.id)) : [fence];
            for (const f of tabs) {
              if (c.prop === 'sort' && !message.what.endsWith('_undo')) setSort(f, c.value);
              f[c.prop] = c.value;
              if (c.prop === 'tint' && c.value === null && f.titleColor === 'tint') f.titleColor = 'theme';
            }
          }
        }
        // 新栅栏也用这些设置: the host keeps the 外观 and 布局 of one fence, and says of every
        // fence whether it is like them.
        const keptProps = ['opacity', 'transparentOnHover', 'tint', 'tintTitleOnly', 'titleColor', 'titleSize', 'titleOnHover', 'layout', 'sort', 'sortOrder', 'foldersFirst', 'iconSize', 'spacingPx', 'labelLines', 'iconAlign'];
        const lookOf = fence => JSON.stringify(keptProps.map(p => fence[p] ?? null));
        if (message.type === 'setNewFences') {
          const fence = state.fences.find(f => f.id === message.id);
          state.settings.newFences = fence ? { from: fence.title } : null;
          window.testKept = fence && lookOf(fence);
        }
        for (const f of state.fences) f.likeNewFences = !!state.settings.newFences && lookOf(f) === window.testKept;
        window.testShowFence = (id) => receive({ data: { type: 'showFence', id } });
        window.testShowFeedback = (crash) => receive({ data: { type: 'showFeedback', crash } });
        if (message.name === 'feedbackInfo') {
          // Mirror the host: what may be sent besides the user's text.
          // The host sizes the log for the message and says for how long a one.
          setTimeout(() => receive({ data: { type: 'feedbackInfo', url: 'https://feedback.test/feedback', app: '0.1.4', language: state.locale,
            crashed: !!state.crashed, system: { app: 'PecoFence 0.1.4 (ZIP / winget)', windows: 'build 26200' },
            log: 'INFO pecofence::app: config loaded fences=4', messageBytes: message.messageBytes ?? 0 } }), 0);
        }
        // Mirror the host: the system colour dialog answers with the colour picked there.
        if (message.name === 'pickColor') {
          state.pickedColors = { ...state.pickedColors, [message.target]: '123456' };
          setTimeout(() => receive({ data: { type: 'pickedColor', target: message.target, hex: '123456' } }), 0);
        }
        // Mirror the host: a deleted snapshot is kept for the notice's 撤销, which puts it back
        // at its place.
        if (message.name === 'deleteSnapshot') {
          const at = state.snapshots.findIndex(s => s.id === message.id);
          if (at >= 0) {
            const [gone] = state.snapshots.splice(at, 1);
            window.testDeletedSnapshot = { at, gone };
            setTimeout(() => receive({ data: { type: 'toast', text: '已删除快照“' + gone.name + '”', undo: 'restoreDeletedSnapshot' } }), 0);
          }
        }
        if (message.name === 'restoreDeletedSnapshot' && window.testDeletedSnapshot) {
          state.snapshots.splice(window.testDeletedSnapshot.at, 0, window.testDeletedSnapshot.gone);
          window.testDeletedSnapshot = null;
        }
        if (['ready', 'patchSettings', 'setRules', 'setFence', 'setFences', 'setNewFences'].includes(message.type) || message.type === 'action') {
          setTimeout(window.testRefresh, 0);
        }
      },
    },
  };
}

// 智能栅栏编辑器: what the host sends the editor's page (`editor`), for a new fence, for 最近 7 天下载
// and for a search that uses every kind of row.
const editorDl = 'C:\\Users\\me\\Downloads';
const editorTemplates = [
  { key: 'downloads', title: '最近 7 天下载', spec: { template: 'downloads', folders: [editorDl], subfolders: true, allOf: [{ cond: 'filesOnly', value: null }], withinDays: 7, limit: 200 } },
  { key: 'screenshots', title: '最近一周的截图', spec: null },
  { key: 'large', title: '大于 1 GB 的文件', spec: { template: 'large', subfolders: true, allOf: [{ cond: 'filesOnly', value: null }, { cond: 'sizeMb', value: { min: 1024, max: null } }], limit: 200 } },
  { key: 'psd', title: '所有 .psd 文件', spec: { template: 'psd', subfolders: true, allOf: [{ cond: 'filesOnly', value: null }, { cond: 'ext', value: ['.psd'] }], limit: 200 } },
  { key: 'recent', title: '最近打开的文件', spec: { template: 'recent', folders: ['C:\\Users\\me\\Recent'], subfolders: false, allOf: [{ cond: 'filesOnly', value: null }, { cond: 'ext', value: ['.lnk'] }], limit: 40 } },
];
const editorFixtures = {
  // Saved by an older build or the CLI: plain files, a dotted extension, an origin condition.
  odd: { type: 'editor', fence: 'smart-odd', isNew: false, title: 'Odd', templates: editorTemplates, everything: { state: 'running' },
    spec: { folders: ['D:\\Odd'], subfolders: true, allOf: [{ cond: 'filesOnly', value: null, plain: true }, { cond: 'ext', value: ['.psd'] }, { cond: 'origin', value: 'publicDesktop' }], limit: 200 } },
  new: { type: 'editor', fence: null, isNew: true, title: '', spec: { subfolders: true, limit: 200 }, templates: editorTemplates, everything: { state: 'running' } },
  dl: { type: 'editor', fence: 'smart-dl', isNew: false, title: '最近 7 天下载', spec: editorTemplates[0].spec, templates: editorTemplates, everything: { state: 'running' } },
  every: { type: 'editor', fence: 'smart-all', isNew: false, title: 'Every row', templates: editorTemplates, everything: { state: 'running' },
    spec: { folders: ['D:\\Work', 'E:\\Archive'], subfolders: false, withinDays: 30, name: 'bg', everything: 'invoice|receipt', limit: 500,
      allOf: [
        { cond: 'type', value: ['images', 'music'] }, { cond: 'ext', value: ['pdf', 'tar.gz'] }, { cond: 'name', value: { op: 'startsWith', value: 'IMG_' } },
        { cond: 'sizeMb', value: { min: 1024, max: null } }, { cond: 'sizeMb', value: { min: 1.5, max: 20 } }, { cond: 'createdTime', value: { from_min: 1320, to_min: 360 } },
        { cond: 'createdWeekday', value: [5, 6] }, { cond: 'shortcutTarget', value: { op: 'contains', value: 'steam' } }, { cond: 'idleDays', value: { min: 45 } },
        { cond: 'glob', value: '*.bak' },
      ] } },
};

function editorBridge() {
  const state = JSON.parse(document.getElementById('fixture').textContent);
  window.testEditor = JSON.parse(document.getElementById('fixture-editor').textContent);
  window.testMessages = [];
  let receive;
  window.testReceive = data => receive({ data: structuredClone(data) });
  window.testState = state;
  delete Crypto.prototype.randomUUID;
  window.chrome = {
    webview: {
      addEventListener(_type, handler) { receive = handler; },
      postMessage(message) {
        window.testMessages.push(structuredClone(message));
        // Mirror the host: the page's language and theme first, then the fence.
        if (message.type === 'ready') setTimeout(() => { receive({ data: structuredClone(state) }); receive({ data: structuredClone(window.testEditor) }); }, 0);
        // The count: testCount(spec) gives the answer ({source, n, approx}); testHoldCount keeps
        // the answers back for the test to send (out of order, say).
        if (message.type === 'editorCount') {
          const answer = { type: 'editorCount', seq: message.seq, everything: { state: 'running' }, ...(window.testCount ? window.testCount(message.spec) : { source: 'everything', n: 37, approx: false }) };
          if (window.testHoldCount) window.testHeld = [...(window.testHeld || []), answer];
          else setTimeout(() => receive({ data: answer }), 0);
        }
        // The folder picker answers with testPickPath (null: cancelled).
        if (message.type === 'editorPickFolder') setTimeout(() => receive({ data: { type: 'editorFolder', row: message.row, path: window.testPickPath === undefined ? 'D:\\Picked' : window.testPickPath } }), 0);
      },
    },
  };
}

async function runTests() {
  const frame = document.querySelector('iframe');
  const results = document.getElementById('results');
  let passed = 0, failed = 0;
  const settle = () => new Promise(resolve => setTimeout(resolve, 40));
  const reset = async () => {
    await new Promise(resolve => { frame.onload = resolve; frame.src = '/settings'; });
    await settle();
    return frame.contentDocument;
  };
  const assert = (condition, message) => { if (!condition) throw new Error(message); };
  // /?only=<text> runs the tests whose name contains the text (those that start with a reset).
  const only = new URLSearchParams(location.search).get('only');
  const test = async (name, run) => {
    if (only && !name.includes(only)) return;
    const li = document.createElement('li');
    try { await run(); li.textContent = 'PASS — ' + name; li.className = 'pass'; passed++; }
    catch (error) { li.textContent = 'FAIL — ' + name + ': ' + error.message; li.className = 'fail'; failed++; }
    results.append(li);
  };
  const change = (doc, id, value) => {
    const el = doc.getElementById(id);
    el.value = value;
    el.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
  };
  // 栅栏: the rows of the list beside the settings, and a pick the way a user makes it: a click
  // on the fence's row, or the drop-down where the frame is too narrow for the list.
  const fenceRow = (doc, id) => doc.querySelector('#fenceList .fence-row[data-id="' + id + '"]');
  const listShown = (doc) => frame.contentWindow.getComputedStyle(doc.getElementById('fenceList')).display !== 'none';
  const pickFence = (doc, id) => { if (listShown(doc)) fenceRow(doc, id).click(); else change(doc, 'fenceSel', id); };
  const pickedFences = (doc) => [...doc.querySelectorAll('#fenceList .fence-row[aria-selected=true]')].map(r => r.dataset.id);
  // The new-rule form is a collapsed disclosure while rules exist; form tests open it first.
  const rulesPage = doc => { doc.querySelector('[data-page=rules]').click(); doc.getElementById('nrPanel').open = true; };
  const styleRadio = (doc, value) => doc.querySelector(`input[name=themeStyle][value="${value}"]`);
  const visible = el => frame.contentWindow.getComputedStyle(el).visibility === 'visible';
  const rgbHex = rgb => rgb ? rgb.map(x => x.toString(16).padStart(2, '0')).join('').toUpperCase() : '';
  const ruleCount = doc => doc.querySelectorAll('#ruleList [data-row-id]').length;
  const add = async doc => { doc.getElementById('nrAdd').click(); await settle(); };
  const errorShown = doc => doc.getElementById('toast').classList.contains('error');
  const current = () => frame.contentWindow.testState;
  let doc = await reset();

  await test('All settings switches and selects have accessible names', async () => {
    for (const el of doc.querySelectorAll('[data-bind], [data-fence], #iconTint, #iconTintStrength, #fenceSel')) {
      const label = el.getAttribute('aria-label') || doc.getElementById(el.getAttribute('aria-labelledby'))?.textContent;
      assert(label?.trim(), 'Unnamed control: ' + (el.id || el.dataset.bind));
    }
  });
  await test('Idle opacity preserves presets, f32 rounding and custom values', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    const select = () => doc.querySelector('[data-bind=idleOpacity]');
    assert(select().value === '1', 'Idle fading must default to off');
    assert(select().selectedOptions[0].textContent === '不淡化', 'The off entry must say 不淡化: ' + select().selectedOptions[0].textContent);
    win.testState.settings.idleOpacity = 0.44999998807907104;
    win.testRefresh(); await settle();
    assert(select().value === '0.45', 'Rounded f32 must select the 45% preset');
    win.testState.settings.idleOpacity = 0.37;
    win.testRefresh(); await settle();
    win.testRefresh(); await settle();
    assert(select().value === '0.37', 'Custom CLI opacity must stay selected');
    assert(select().querySelectorAll('[data-custom]').length === 1, 'Refresh duplicated the custom option');
    select().value = '0.25';
    select().dispatchEvent(new win.Event('change', { bubbles: true }));
    await settle();
    const message = win.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    assert(message?.settings.idleOpacity === 0.25, 'Dropdown must post a number, not a string');
    // 查找设置 finds the card by its title, by another name and by one of its choices.
    const box = doc.getElementById('settingsSearch');
    const hits = text => {
      box.value = text; box.dispatchEvent(new win.Event('input', { bubbles: true }));
      return [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    };
    for (const text of ['不透明度', '淡出', '45%', '不淡化']) assert(hits(text).includes('闲置时的不透明度'), `查找设置 "${text}": ` + hits(text).join(' | '));
    const icons = [...doc.querySelectorAll('#page-general .card .ic')].map(i => i.textContent);
    assert(icons.filter(i => i === select().closest('.card').querySelector('.ic').textContent).length === 1, 'The card shares its icon with another card of the page');
    doc = await reset();
  });
  await test('Fence gap shows custom values and posts small presets as numbers', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    const select = doc.querySelector('[data-bind="snapping.gapPx"]');
    assert(select.value === '8', 'The default gap must be 8');
    for (const gap of [5, 5, 64]) {
      current().settings.snapping.gapPx = gap;
      win.testRefresh(); await settle();
      assert(select.value === String(gap), `Host gap ${gap} must stay selected, got "${select.value}"`);
      assert(select.selectedOptions[0].textContent === `${gap} px`, 'Custom gap is missing its unit');
      assert(select.querySelectorAll('[data-custom]').length === 1, 'Stale or duplicate custom gap');
      const sizes = [...select.options].filter(o => o.value !== 'custom').map(o => Number(o.value));
      assert(sizes.every((v, i) => !i || sizes[i - 1] < v), `Gap ${gap} is out of order in the list: ${sizes}`);
      assert(select.options[select.options.length - 1].value === 'custom', `Gap ${gap} stands after the custom entry`);
    }
    for (const gap of [1, 2, 0]) {
      select.value = String(gap);
      assert(select.value === String(gap), `The ${gap} px preset is missing`);
      select.dispatchEvent(new win.Event('change', { bubbles: true }));
      await settle();
      const patch = win.testMessages.filter(m => m.type === 'patchSettings').at(-1);
      assert(patch?.settings.snapping.gapPx === gap, `The ${gap} px preset must post a number`);
      win.testRefresh(); await settle();
      assert(select.value === String(gap) && !select.querySelector('[data-custom]'), 'The preset must replace the custom gap');
    }
    doc = await reset();
  });
  // 栅栏间距 › 「自定义…」 (GitHub #310): the list gives way to a number box; Enter and leaving the
  // box post the number (a whole one, 0 to 64), Esc and an empty box post nothing.
  // 允许栅栏重叠 (GitHub #310): a switch after 栅栏间距, off by default; it posts its value, and
  // 展开时把下面的栅栏推开 stays as it is beside it (a rolled fence that a hover opens still pushes).
  await test('Allow overlap is a switch after the fence gap and leaves the push card alone', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    const toggle = doc.querySelector('[data-bind="snapping.allowOverlap"]');
    const gap = doc.querySelector('[data-bind="snapping.gapPx"]').closest('.card');
    const push = doc.querySelector('[data-bind="rollUp.pushNeighbors"]');
    assert(toggle && toggle.closest('.card').previousElementSibling === gap, 'The switch must follow the fence gap card');
    assert(toggle.closest('.card').querySelector('.t').textContent === '允许栅栏重叠', 'The switch has another title');
    assert(toggle.getAttribute('aria-checked') === 'false' && !toggle.classList.contains('on'), 'The switch must start off');
    toggle.click(); await settle();
    const patch = win.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    assert(patch?.settings.snapping.allowOverlap === true, 'The switch must post allowOverlap true');
    assert(toggle.getAttribute('aria-checked') === 'true', 'The switch does not show on');
    assert(!push.closest('.card').classList.contains('disabled') && push.getAttribute('aria-checked') === 'true', 'The push card changed with the switch');
    win.testRefresh(); await settle();
    assert(toggle.classList.contains('on'), 'A refresh lost the switch');
    doc = await reset();
  });
  await test('Fence gap 0.5 px is one screen pixel: a gap of 1 with its own switch, which every other gap ends', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    const select = doc.querySelector('[data-bind="snapping.gapPx"]'), box = doc.getElementById('gapCustom'), help = select.closest('.card').querySelector('.s');
    const last = () => win.testMessages.filter(m => m.type === 'patchSettings').at(-1)?.settings.snapping;
    const pick = async v => { select.value = v; select.dispatchEvent(new win.Event('change', { bubbles: true })); await settle(); };
    const usual = help.textContent;
    await pick('0.5');
    assert(last().gapPx === 1 && last().onePixelGap === true, 'Posted ' + JSON.stringify(last()));
    win.testRefresh(); await settle();
    assert(select.value === '0.5' && select.selectedOptions[0].textContent === '0.5 px' && !select.querySelector('[data-custom]'), 'The list shows ' + select.value);
    assert(help.textContent.includes('一个屏幕像素') && help.textContent.includes('150%'), 'The row does not say what 0.5 px is: ' + help.textContent);
    await pick('1');
    assert(last().gapPx === 1 && last().onePixelGap === false && help.textContent === usual, 'Back at 1 px: ' + JSON.stringify(last()));
    await pick('custom');
    box.value = '0.5'; box.dispatchEvent(new win.KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await settle();
    assert(last().onePixelGap === true && select.value === '0.5' && box.hidden, 'A typed 0.5: ' + JSON.stringify(last()));
    await pick('custom');
    box.value = '20'; box.dispatchEvent(new win.KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await settle();
    assert(last().gapPx === 20 && last().onePixelGap === false && select.value === '20', 'A typed 20: ' + JSON.stringify(last()));
    doc = await reset();
  });
  await test('Fence gap takes a typed number through the custom entry', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    const select = doc.querySelector('[data-bind="snapping.gapPx"]'), box = doc.getElementById('gapCustom');
    const patches = () => win.testMessages.filter(m => m.type === 'patchSettings');
    const open = async () => { select.value = 'custom'; select.dispatchEvent(new win.Event('change', { bubbles: true })); await settle(); };
    const key = k => box.dispatchEvent(new win.KeyboardEvent('keydown', { key: k, bubbles: true }));
    assert(select.options[select.options.length - 1].value === 'custom' && box.hidden, 'The list must end with the custom entry and the box start hidden');
    assert(box.getAttribute('aria-label')?.trim(), 'The number box has no name');
    const start = patches().length;
    await open();
    assert(select.hidden && !box.hidden && box.value === '8', `Choosing the custom entry must show the box with the gap in it, got "${box.value}"`);
    assert(patches().length === start, 'Choosing the custom entry posted something');
    key('Escape'); await settle();
    assert(!select.hidden && box.hidden && select.value === '8' && patches().length === start, 'Esc must bring the list back and post nothing');
    for (const [typed, gap, preset] of [['20', 20, false], ['99', 64, false], ['5.6', 6, false], ['-3', 0, true], ['16', 16, true]]) {
      await open();
      box.value = typed; key('Enter'); await settle();
      const patch = patches().at(-1);
      assert(patch?.settings.snapping.gapPx === gap, `Typing ${typed} must post ${gap}, got ${patch?.settings.snapping.gapPx}`);
      assert(!select.hidden && box.hidden && select.value === String(gap), `After ${typed} the list must show ${gap}, got "${select.value}"`);
      assert(select.selectedOptions[0].textContent === `${gap} px`, 'The typed gap is missing its unit');
      assert(select.querySelectorAll('[data-custom]').length === (preset ? 0 : 1), `Wrong entries of their own after ${typed}`);
      const sizes = [...select.options].filter(o => o.value !== 'custom').map(o => Number(o.value));
      assert(sizes.every((v, i) => !i || sizes[i - 1] < v) && select.options[select.options.length - 1].value === 'custom', `The list is out of order after ${typed}: ${sizes}`);
      win.testRefresh(); await settle();
      assert(select.value === String(gap) && box.hidden, `A refresh after ${typed} lost the gap`);
    }
    await open();
    box.value = '12'; box.dispatchEvent(new win.Event('blur')); await settle();
    assert(patches().at(-1)?.settings.snapping.gapPx === 12 && select.value === '12' && box.hidden, 'Leaving the box must set the gap');
    const count = patches().length;
    await open();
    box.value = ''; box.dispatchEvent(new win.Event('blur')); await settle();
    assert(patches().length === count && select.value === '12' && box.hidden, 'An empty box must post nothing');
    await open();
    box.value = '12'; key('Enter'); await settle();
    assert(patches().length === count && select.value === '12', 'The same gap typed again must post nothing');
    // Esc, then the blur that follows it: nothing is posted, and zero is not taken for blank.
    await open();
    box.value = '40'; key('Escape'); box.dispatchEvent(new win.Event('blur')); await settle();
    assert(patches().length === count && select.value === '12' && box.hidden, 'Esc followed by a blur posted the typed gap');
    await open();
    box.value = '0'; key('Enter'); box.dispatchEvent(new win.Event('blur')); await settle();
    assert(patches().length === count + 1 && patches().at(-1).settings.snapping.gapPx === 0, 'A typed 0 must post 0, once');
    // A state the host sends while the box is open leaves the box and what is typed in it.
    await open();
    box.value = '3';
    win.testRefresh(); await settle();
    assert(!box.hidden && select.hidden && box.value === '3', 'A refresh closed the box or lost the typed number');
    key('Enter'); await settle();
    assert(patches().at(-1).settings.snapping.gapPx === 3 && select.value === '3' && box.hidden && !select.hidden, 'The number typed across a refresh was not set');
    doc = await reset();
  });
  await test('Notification icons render glyphs rather than escaped code text', async () => {
    const toast = doc.getElementById('toast');
    const icon = toast.querySelector('.ic');
    for (const [error, glyph] of [[false, 0xe73e], [true, 0xe783]]) {
      toast.classList.toggle('error', error);
      const content = frame.contentWindow.getComputedStyle(icon, '::before').content;
      assert(content.includes(String.fromCodePoint(glyph)) && !content.includes('\\\\'), 'Notification displays escape text instead of its icon');
    }
    toast.classList.remove('error');
  });
  await test('Single-monitor layout does not leave an empty multi-monitor section', async () => {
    const monitors = current().monitors;
    current().monitors = monitors.slice(0, 1);
    frame.contentWindow.testRefresh();
    assert(doc.getElementById('swapHeading').style.display === 'none' && doc.getElementById('swapCard').style.display === 'none', 'Empty display heading remains visible');
    current().monitors = monitors;
    frame.contentWindow.testRefresh();
    assert(doc.getElementById('swapHeading').style.display !== 'none' && doc.getElementById('swapCard').style.display !== 'none', 'Multi-monitor controls did not return');
  });
  await test('Every page fits the minimum settings window width', async () => {
    frame.style.width = '704px';
    for (const page of ['general', 'fences', 'rules', 'tools', 'layout', 'about']) {
      doc.querySelector(`[data-page=${page}]`).click();
      await settle();
      const main = doc.querySelector('main');
      assert(main.scrollWidth <= main.clientWidth + 1, page + ' overflows horizontally');
      for (const title of doc.querySelectorAll('.page.on .card .t')) {
        assert(title.getBoundingClientRect().height <= 60, page + ' crushes a card title into vertical text');
      }
    }
  });
  await test('Tools page: the 小工具 switch, the own script, the plugin list and the Windows functions switch', async () => {
    doc = await reset();
    doc.querySelector('[data-page=tools]').click();
    const page = doc.getElementById('page-tools');
    const binds = [...page.querySelectorAll('.toggle')].map(t => t.dataset.bind).join(' ');
    assert(binds === 'tools.enabled tools.allowSystem', 'The tools page switches: ' + binds);
    for (const gone of ['tools.notes', 'tools.clock', 'tools.scripts', 'tools.clockSeconds']) {
      assert(!doc.querySelector(`[data-bind="${gone}"]`), gone + ' still has a switch');
    }
    for (const gone of ['newNote', 'newClock', 'addWeather', 'addGitHub', 'addStatus', 'noteCount', 'newScriptExample']) {
      assert(!doc.getElementById(gone), gone + ' is still there');
    }
    const titles = [...page.querySelectorAll('.card:not(.child) .t')].map(t => t.textContent).join(' / ');
    assert(titles === '小工具 / 允许插件使用 Windows 底层功能 / 本地插件 / 用自己的脚本', 'Rows: ' + titles);
    // 自己写的 stands under the store's plugins: a plugin of one's own first, then the script row,
    // which says that script fences get nothing new (a grey tag, a sentence in sight, no warning).
    const own = doc.getElementById('ownMade'), style = (el) => frame.contentWindow.getComputedStyle(el);
    assert(own.previousElementSibling.textContent === '自己写的' && (doc.getElementById('pluginList').compareDocumentPosition(own) & 4) &&
      [...own.querySelectorAll('button')].map(b => b.id).join() === 'pluginGuide,plFolder,scriptGuide,newScript', 'The group of what one writes oneself: ' + own.textContent);
    const tag = own.querySelector('.tag'), why = doc.getElementById('scriptDeprecated');
    assert(own.querySelectorAll('.tag').length === 1 && tag.previousElementSibling.textContent === '用自己的脚本' && tag.textContent === '已弃用', 'The tag of the script row');
    assert(Math.abs(tag.getBoundingClientRect().top + tag.offsetHeight / 2 - tag.previousElementSibling.getBoundingClientRect().top - tag.previousElementSibling.getBoundingClientRect().height / 2) < 3 &&
      style(tag).color === style(why).color, 'The tag stands on the title\'s line, in the colour of a second text');
    assert(why.offsetHeight > 0 && !why.matches('.caution, .more') && why.textContent.includes('加载本地插件…') && doc.getElementById('newScript').getAttribute('aria-describedby') === why.id, 'The sentence of the script row');
    const sent = (from) => frame.contentWindow.testMessages.slice(from).find(m => m.type === 'patchSettings');
    let before = frame.contentWindow.testMessages.length;
    doc.querySelector('[data-bind="tools.enabled"]').click();
    assert(sent(before)?.settings.tools.enabled === true, 'The 小工具 switch not posted');
    before = frame.contentWindow.testMessages.length;
    doc.querySelector('[data-bind="tools.allowSystem"]').click();
    assert(sent(before)?.settings.tools.allowSystem === true, 'The Windows functions switch not posted');
    const last = () => frame.contentWindow.testMessages.at(-1);
    doc.getElementById('newScript').click();
    assert(last().name === 'newScript', 'Own script not asked for');
    doc.getElementById('scriptGuide').click();
    assert(last().name === 'scriptGuide', 'Guide not asked for');
    doc.getElementById('pluginGuide').click();
    assert(last().name === 'pluginGuide', 'The guide to plugins not asked for');
    // A note is no rule target.
    current().fences.push({ ...current().fences[0], id: 'note-a', title: 'Note A', tool: { kind: 'note' } });
    frame.contentWindow.testRefresh();
    await settle();
    rulesPage(doc);
    assert(![...doc.querySelectorAll('#nrTarget option')].some(o => o.value === 'note-a'), 'A note is offered as a rule target');
    current().fences.splice(-1);
    doc = await reset();
  });
  await test('Plugin list: tags, details with a form per fence, the install warning', async () => {
    doc = await reset();
    // Every field the host sends (plugins_json), so the page meets what the app gives it.
    const perms = { network: [], links: [], system: [], clipboard: 'none', background: false, folders: false, notify: false,
      launch: false, drop: [], commands: [], media: 'none', apps: [], local: { loopback: [], lan: [] } };
    const settings = [
      { key: 'city', type: 'text', label: '城市', options: [] },
      { key: 'unit', type: 'choice', label: '单位', options: [{ value: 'c', label: '摄氏' }, { value: 'f', label: '华氏' }] },
      { key: 'tomorrow', type: 'switch', label: '显示明天', options: [] },
    ];
    const values = (city) => ({ city, unit: 'c', tomorrow: false });
    const fence = (id, title, city) => ({ id, title, values: values(city), items: [], keys: [] });
    current().plugins = { status: 'ready', held: false, open: null, list: [
      { ...perms, id: 'weather', name: '天气', description: '今天和明天的天气', author: 'DayuanJiang', version: '1.0.0', installed: true, layer: 'light',
        network: ['wttr.in'], state: 'installed', reason: null, page: true,
        settings: [...settings, {type:'action', key:'importData', label:'导入数据'}],
        fences: [fence('f-1', '东京', 'Tokyo'), fence('f-2', '大阪', 'Osaka')] },
      { ...perms, id: 'runner', name: 'Runner', description: 'Runs ipconfig', author: 'tester', version: '2.0.0', installed: false, layer: 'light',
        clipboard: 'write', system: ['ipconfig.exe'], state: 'install', reason: null, page: true, settings: [], fences: [], shown: '2.0.0 light runner' },
      { ...perms, id: 'webdemo', name: 'Web demo', description: 'A page', author: 'tester', version: '1.0.0', installed: false, layer: 'web',
        state: 'install', reason: null, page: true, settings: [], fences: [] },
    ] };
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    const rows = () => [...doc.querySelectorAll('#pluginList .pl-row')];
    const tags = (i) => [...rows()[i].querySelectorAll('.pl-tags span')].map(s => s.textContent).join(' ');
    assert(rows().length === 3, 'Rows: ' + rows().length);
    assert(tags(0) === '联网' && tags(1) === '剪贴板 启动程序' && tags(2) === '占用内存较多', 'Tags: ' + [0, 1, 2].map(tags).join(' | '));
    // Grey tags; only 启动程序 is yellow.
    const colour = (s) => frame.contentWindow.getComputedStyle(s).backgroundColor;
    const spans = rows().flatMap(r => [...r.querySelectorAll('.pl-tags span')]);
    const yellow = spans.filter(s => s.textContent === '启动程序'), grey = spans.filter(s => s.textContent !== '启动程序');
    assert(yellow.length === 1 && grey.every(s => colour(s) === colour(grey[0]) && colour(s) !== colour(yellow[0])),
      'Tag colours: ' + spans.map(s => s.textContent + ' ' + colour(s)).join(' | '));
    rows()[0].click();
    await settle();
    const forms = [...doc.querySelectorAll('#pluginList .pl-form')];
    assert(forms.length === 2 && forms[1].textContent.includes('栅栏“大阪”的设置'), 'Forms: ' + forms.map(f => f.textContent).join(' | '));
    const detail = doc.querySelector('#pluginList .pl-detail').textContent;
    assert(detail.includes('联网：wttr.in') && detail.includes('卸载') && detail.includes('在 GitHub 上看介绍'), 'Details: ' + detail);
    const last = () => frame.contentWindow.testMessages.at(-1);
    const city = forms[1].querySelector('input[type=text]');
    const action = forms[1].querySelector('.pl-action');
    assert(action.textContent === '导入数据' && forms[0].querySelector('.pl-action'), 'Action for each fence');
    action.click();
    assert(last().name === 'pluginAction' && last().id === 'weather' && last().fence === 'f-2' && last().key === 'importData', 'Its press names the fence and the key: ' + JSON.stringify(last()));
    assert(city.value === 'Osaka' && forms[0].querySelector('input[type=text]').value === 'Tokyo', 'City boxes: ' + city.value);
    city.focus();
    city.value = 'Kyoto';
    // A state that comes while the box is typed in keeps the box.
    frame.contentWindow.testRefresh();
    await settle();
    assert(doc.activeElement === city, 'The box being typed in was drawn again');
    city.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
    const m = last();
    assert(m.name === 'pluginSetting' && m.id === 'weather' && m.fence === 'f-2' && m.key === 'city' && m.value === 'Kyoto', 'Text setting sent: ' + JSON.stringify(m));
    city.blur();
    await settle();
    const form1 = doc.querySelectorAll('#pluginList .pl-form')[0];
    const unit = form1.querySelector('select');
    unit.value = 'f';
    unit.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
    assert(last().fence === 'f-1' && last().key === 'unit' && last().value === 'f', 'Choice sent: ' + JSON.stringify(last()));
    form1.querySelector('.toggle').click();
    assert(last().fence === 'f-1' && last().key === 'tomorrow' && last().value === true, 'Switch sent: ' + JSON.stringify(last()));
    // The install warning: what it does, the promise, and for programs the stricter paragraph.
    rows()[1].querySelector('button').click();
    const back = doc.getElementById('plBack'), sys = doc.getElementById('plSystem');
    const text = back.textContent;
    assert(!back.hidden && text.includes('它会做：') && text.includes('写入剪贴板') && text.includes('启动这些程序：ipconfig.exe') && text.includes('插件只能做这里列出的事，每个版本都经过自动检查和审查。'), 'Warning: ' + text);
    assert(!sys.hidden && sys.textContent.includes('ipconfig.exe') && sys.textContent.includes('这些程序能做你的账号能做的任何事') && !doc.getElementById('plSystemOff').hidden, 'Programs paragraph: ' + sys.textContent);
    const box = frame.contentWindow.getComputedStyle(back.querySelector('.pl-warn')).backgroundColor;
    assert(box === 'rgb(67, 53, 25)', 'The warning box is not the caution colour: ' + box);
    const strict = frame.contentWindow.getComputedStyle(sys).backgroundColor;
    assert(strict !== box, 'The programs paragraph has the first box\'s tint: ' + strict);
    assert(doc.getElementById('plChanged').hidden, 'The changed note shows on a first warning');
    doc.getElementById('plOk').click();
    assert(back.hidden && last().name === 'pluginInstall' && last().id === 'runner' && last().shown === '2.0.0 light runner', 'Install not asked for with what was shown: ' + JSON.stringify(last()));
    // The host refused it (the entry changed meanwhile): the warning shows again, saying so.
    current().plugins.ask = 'runner';
    frame.contentWindow.testRefresh();
    await settle();
    assert(!back.hidden && !doc.getElementById('plChanged').hidden && doc.getElementById('plChanged').offsetHeight > 0, 'The warning did not show again');
    // The host asks once: every state after that one has no `ask` (on_plugin_action clears it
    // after the push). 取消 sends pluginDeclined, an action this bridge answers with the state.
    current().plugins.ask = null;
    doc.getElementById('plCancel').click();
    assert(last().name === 'pluginDeclined' && last().id === 'runner', '取消 not told to the host: ' + JSON.stringify(last()));
    // Cancelled: closing and opening a row draws the list again, without the warning. A row
    // closes with the cards' motion (at most 400 ms).
    const closing = () => new Promise(resolve => setTimeout(resolve, 420));
    rows()[0].click();
    await closing();
    rows()[0].click();
    await settle();
    assert(back.hidden, 'The warning came back after its cancel');
    // A plugin's card has the same room left and right of its picture and text.
    const pads = frame.contentWindow.getComputedStyle(rows()[1]);
    assert(pads.paddingLeft === '8px' && pads.paddingRight === '8px', 'Plugin card padding: ' + pads.paddingLeft + ' ' + pads.paddingRight);
    // With the switch on, the paragraph does not ask for it; a plugin without programs has none.
    current().settings.tools.allowSystem = true;
    frame.contentWindow.testRefresh();
    await settle();
    rows()[1].querySelector('button').click();
    assert(doc.getElementById('plSystemOff').hidden, 'The switch is asked for while on');
    doc.getElementById('plCancel').click();
    rows()[2].querySelector('button').click();
    assert(sys.hidden && back.textContent.includes('用网页显示内容，占用内存较多'), 'Web plugin warning: ' + back.textContent);
    doc.getElementById('plCancel').click();
    assert(last().name !== 'pluginInstall' || last().id === 'runner', 'Cancel installed');
    const local = doc.getElementById('plFolder');
    assert(local.textContent === '加载本地插件…' && local.closest('#pluginsPart') && (doc.getElementById('pluginList').compareDocumentPosition(local) & 4), 'The one button for local plugins stands under the store cards');
    assert(!doc.getElementById('ownScripts') && !doc.getElementById('plDefaultPath') && !doc.getElementById('plArchive'), 'No list of own scripts, no default path, no archives');
    for (const accept of [false, true]) {
      local.click();
      assert(last().name === 'pluginLocalFolder', 'Wrong local picker');
      frame.contentWindow.testHost({ type: 'localPluginPreview', plugin: {
        ...current().plugins.list[2], token: 'preview', sourcePath: 'team-todos', network: ['todo.example']
      }});
      assert(!back.hidden && doc.getElementById('plBy').textContent.includes('team-todos') && doc.getElementById('plBy').textContent.includes('未经官方审查') &&
        doc.getElementById('plStoreReview').hidden && doc.getElementById('plDoes').textContent.includes('todo.example'), 'Local permissions or source missing');
      doc.getElementById(accept ? 'plOk' : 'plCancel').click();
      assert(last().name === (accept ? 'pluginLocalInstall' : 'pluginLocalCancel') && last().token === 'preview', 'Wrong local confirmation');
    }
    // A plugin that asks for much: the question is as high as the page lets it be, its title and
    // buttons stay inside and its list scrolls; the question after it, which fits, is laid out as always.
    const much = { ...current().plugins.list[2], token: 'preview', sourcePath: 'asks-for-much', network: ['a.example', 'b.example'], system: ['calc.exe'],
      folders: 'any', clipboard: 'read', background: true, notify: true, screen: true, pointer: true, focus: true, camera: true, microphone: true, location: true, webrtc: true };
    frame.contentWindow.testHost({ type: 'localPluginPreview', plugin: much });
    const inPage = (id) => { const r = doc.getElementById(id).getBoundingClientRect(); return r.top >= 0 && r.bottom <= frame.contentWindow.innerHeight; };
    const scrolls = (el) => el.scrollHeight > el.clientHeight;
    assert(!back.hidden && doc.getElementById('plDoes').children.length === 14, 'Rows of the plugin that asks for much: ' + doc.getElementById('plDoes').children.length);
    assert(inPage('plTitle') && inPage('plCancel') && inPage('plOk'), 'The question of a plugin that asks for much leaves the page');
    assert(scrolls(doc.getElementById('plDoes')) || scrolls(doc.querySelector('.pl-body')), 'Nothing scrolls in a question higher than the page');
    doc.getElementById('plCancel').click();
    frame.contentWindow.testHost({ type: 'localPluginPreview', plugin: { ...current().plugins.list[2], token: 'preview', sourcePath: 'team-todos' } });
    assert(!back.hidden && !doc.querySelector('.pl-dialog').classList.contains('pl-tall'), 'A question that fits kept the layout of a high one');
    doc.getElementById('plCancel').click();
    const catalog = current().plugins.list;
    current().plugins.list = [...catalog, ...['team-todos', 'office-clock'].map(id => ({
      ...catalog[2], id, name: id, installed: true, state: 'add', page: false, localSource: true,
      removalPrompt: '从 PecoFence 移除“' + id + '”？它的栅栏和保存的数据会被删除，源文件夹会保留。',
    }))];
    frame.contentWindow.testRefresh();
    await settle();
    const localGrid = doc.getElementById('plLocalList'), storeGrid = doc.getElementById('pluginList');
    assert((storeGrid.compareDocumentPosition(localGrid) & 4) &&
      [...localGrid.querySelectorAll('.pl-row')].map(e => e.dataset.plugin).join() === 'office-clock,team-todos' &&
      storeGrid.querySelectorAll('.pl-row').length === catalog.length, 'The local cards stand in a grid of their own under the store cards');
    localGrid.querySelector('[data-plugin="team-todos"]').click();
    assert(localGrid.querySelector('.pl-detail[data-plugin="team-todos"]') && !storeGrid.querySelector('[data-plugin="team-todos"]'), 'Local details escaped their section');
    const localRemove = localGrid.querySelector('.pl-detail .actions button');
    assert(localRemove.textContent === '移除', 'A local plugin uses Remove');
    localRemove.click();
    assert(doc.getElementById('plTitle').textContent === '移除' && doc.getElementById('plOk').textContent === '移除' &&
      doc.getElementById('plBy').textContent.includes('源文件夹会保留'), 'Local plugin removal confirmation');
    doc.getElementById('plCancel').click();
    current().plugins.list = catalog;
    const missing = {id:'old-clock', localSource:true, localPath:'D:/Moved/clock', notes:2, removalPrompt:'Remove old-clock and its two notes?'};
    current().plugins.missingLocal = [missing];
    frame.contentWindow.testRefresh();
    await settle();
    assert(localGrid.textContent.includes(missing.localPath) && localGrid.querySelector('button').textContent === '移除', 'Missing source must remain removable');
    localGrid.querySelector('button').click();
    assert(doc.getElementById('plBy').textContent === missing.removalPrompt, 'Count notes from every layout');
    doc.getElementById('plOk').click();
    assert(last().name === 'pluginUninstall' && last().id === missing.id && last().localPath === missing.localPath && last().notes === 2, 'Remove only the selected missing registration');
    delete current().plugins.missingLocal;
    frame.contentWindow.testRefresh();
    await settle();
    // An update by another author names the one before.
    const runner = current().plugins.list[1];
    current().plugins.list[1] = { ...runner, state: 'confirm', installed: true, authorBefore: 'first-author' };
    frame.contentWindow.testRefresh();
    await settle();
    rows()[1].querySelector('button').click();
    const by = doc.getElementById('plBy').textContent;
    assert(by === '作者换了，原来是 first-author，现在是 tester。审查过的版本是 2.0.0。', 'Author change: ' + by);
    doc.getElementById('plCancel').click();
    current().plugins.list[1] = runner;
    frame.contentWindow.testRefresh();
    await settle();
    // 插件设置 in a fence's menu: the details open at that fence's settings.
    rows()[0].click();
    await closing();
    assert(!doc.querySelector('#pluginList .pl-detail'), 'Details did not close');
    current().plugins.open = [1, 'weather', 'f-2'];
    frame.contentWindow.testRefresh();
    await settle();
    const opened = doc.querySelectorAll('#pluginList .pl-form');
    assert(opened.length === 2 && opened[1].classList.contains('pl-flash') && !opened[0].classList.contains('pl-flash'), 'Not opened at the fence');
    delete current().plugins;
    current().settings.tools.allowSystem = false;
    doc = await reset();
  });
  await test('Plugin warning of interface 3: each new permission, folders any and a command\'s own key', async () => {
    doc = await reset();
    const perms = { network: [], links: [], system: [], clipboard: 'none', background: false, folders: 'any', notify: false,
      launch: false, drop: [], commands: ['显示放大镜'], media: 'none', apps: [], local: { loopback: [], lan: [] },
      screen: true, pointer: true, focus: true, camera: true, microphone: true, location: true, webrtc: true, streams: true, mediakeys: true,
      commandKeys: [['Ctrl+Shift+M', '显示放大镜']] };
    current().plugins = { status: 'ready', held: false, open: null, list: [
      { ...perms, id: 'magnifier', name: '放大镜', description: '放大鼠标附近', author: 'tester', version: '1.0.0', installed: false,
        layer: 'web', state: 'install', reason: null, page: true, settings: [], fences: [], shown: '1.0.0 web magnifier' },
    ] };
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    doc.querySelector('#pluginList .pl-row button').click();
    const text = doc.getElementById('plBack').textContent;
    for (const line of ['读写你选的文件夹，任何类型的文件都能写', '能看到你的屏幕：每次开始时，由你选择共享哪个屏幕或窗口',
      '知道鼠标在屏幕上的位置', '知道键盘焦点和输入光标在哪里', '能使用摄像头', '能使用麦克风', '能知道这台电脑的位置',
      '能通过公网和其他电脑直接连接', '能播放任意网址上的声音和视频（如网络电台）', '播放时接管键盘的媒体键（播放/暂停、下一首、上一首、停止）', '自带快捷键 Ctrl+Shift+M：显示放大镜']) {
      assert(text.includes(line), 'The warning lacks ' + line + ': ' + text);
    }
    assert(!text.includes('只读不写') && !text.includes('读写你选的文件夹（装好后由你来选）'), 'Another folders line: ' + text);
    doc.getElementById('plCancel')?.click();
    doc = await reset();
  });
  await test('Plugin list without an index: no answer, or one that did not pass its check', async () => {
    doc = await reset();
    const shows = async (status) => {
      current().plugins = { status, held: false, open: null, list: [] };
      frame.contentWindow.testRefresh();
      await settle();
      doc.querySelector('[data-page=tools]').click();
      const list = doc.getElementById('pluginList');
      return [list.textContent, !![...list.querySelectorAll('button')].find(b => b.textContent === '重试')];
    };
    const [offline, retry1] = await shows('offline');
    assert(offline.includes('连不上插件商店') && offline.includes('请检查网络，然后点“重试”') && retry1, 'Offline: ' + offline);
    const [unverified, retry2] = await shows('unverified');
    assert(unverified.includes('插件目录没有通过校验') && !unverified.includes('连不上') && retry2, 'Unverified: ' + unverified);
    const lede = doc.querySelector('#page-tools .page-lede');
    assert(lede && lede.textContent.includes('插件商店') && lede.textContent.includes('照常能用'), 'Lede: ' + (lede && lede.textContent));
    delete current().plugins;
    doc = await reset();
  });
  // The plugin cards (设置 › 小工具): seven plugins, in the list's order (by name) a to g. a, c, g
  // have a 640 x 400 picture, b a 260 x 150 one, e a tall one; d has none; f's does not come.
  const plPerms = { network: [], links: [], system: [], clipboard: 'none', background: false, folders: false, notify: false,
    launch: false, drop: [], commands: [], media: 'none', apps: [], local: { loopback: [], lan: [] } };
  const plPng = (w, h, colour) => {
    const c = document.createElement('canvas');
    c.width = w; c.height = h;
    const x = c.getContext('2d');
    x.fillStyle = colour; x.fillRect(0, 0, w, h);
    return c.toDataURL('image/png').split(',')[1];
  };
  const plCards = () => {
    const sizes = { a: [640, 400], b: [260, 150], c: [640, 400], e: [200, 400], g: [640, 400] };
    const plugin = (id, more) => ({ ...plPerms, id, name: 'Plugin ' + id, description: ('What plugin ' + id + ' shows in its fence. ').repeat(id === 'b' ? 6 : 1).trim(),
      author: 'author-' + id, version: '1.0.' + id.charCodeAt(0), installed: false, layer: 'light', state: 'install', reason: null, page: true,
      settings: [], fences: [], shown: id, picture: id === 'd' ? null : 'sha-' + id, ...more });
    frame.contentWindow.testPictures = Object.fromEntries(Object.entries(sizes).map(([id, [w, h]]) => ['sha-' + id, plPng(w, h, '#3a7')]));
    current().plugins = { status: 'ready', held: false, open: null, list: 'gfedcba'.split('').map(id => plugin(id, id === 'c' ? {
      installed: true, state: 'installed', network: ['wttr.in'], settings: [{ key: 'city', type: 'text', label: '城市', options: [] }],
      fences: [{ id: 'f-1', title: '东京', values: { city: 'Tokyo' }, items: [], keys: [] }] } : {})) };
  };
  const plRows = () => [...doc.querySelectorAll('#pluginList .pl-row')];
  const plAsks = (from = 0) => frame.contentWindow.testMessages.slice(from).filter(m => m.name === 'pluginPictures');
  const plKey = (el, key) => el.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  await test('Plugin cards: three in a row at most, fewer in a narrow window, the whole picture in a 16:10 area, a glyph where there is none', async () => {
    doc = await reset();
    plCards();
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    const pic = (i) => plRows()[i].querySelector('.pl-pic');
    // Before the host answers: a picture on its way leaves its area empty, a plugin without one has the glyph.
    assert(plRows().length === 7 && plRows().map(r => r.dataset.plugin).join('') === 'abcdefg', 'Cards: ' + plRows().map(r => r.dataset.plugin).join(''));
    assert(!pic(0).childElementCount && pic(3).querySelector('.ic[aria-hidden=true]') && !pic(3).querySelector('img'), 'Before the pictures come: ' + pic(0).innerHTML + ' | ' + pic(3).innerHTML);
    // A card's text starts with its plugin's name, with a picture, a glyph (drawn by CSS) or neither: the desktop tests find a card by it.
    const starts = () => plRows().every(r => r.textContent.startsWith('Plugin ' + r.dataset.plugin));
    assert(starts(), 'A card\'s text does not start with the name: ' + plRows().map(r => r.textContent.slice(0, 12)).join(' | '));
    await settle(); await settle();
    const columns = () => new Set(plRows().map(r => r.offsetLeft)).size;
    try {
      for (const [width, want] of [[960, 3], [1920, 3], [736, 2], [704, 2], [420, 1]]) {
        frame.style.width = width + 'px'; await settle();
        assert(columns() === want, width + ' px wide: ' + columns() + ' columns, not ' + want);
        for (const r of plRows()) {
          const box = r.querySelector('.pl-pic').getBoundingClientRect(), card = r.getBoundingClientRect();
          assert(Math.abs(box.width / box.height - 1.6) < 0.02, width + ' px: the picture area of ' + r.dataset.plugin + ' is ' + box.width + ' x ' + box.height);
          assert(box.width <= 330 && box.left >= card.left && box.right <= card.right, width + ' px: picture area ' + box.width + ' wide in a card of ' + card.width);
          assert(r.scrollWidth <= r.clientWidth + 1, width + ' px: card ' + r.dataset.plugin + ' is wider than itself');
        }
      }
    } finally { frame.style.width = ''; await settle(); }
    // The whole picture, whatever its shape: the image fills the area and is fitted inside it.
    for (const [i, w, h] of [[0, 640, 400], [1, 260, 150], [4, 200, 400]]) {
      const img = pic(i).querySelector('img'), box = pic(i).getBoundingClientRect(), at = img && img.getBoundingClientRect();
      assert(img && img.complete && img.naturalWidth === w && img.naturalHeight === h, 'Picture of card ' + i + ': ' + (img && img.naturalWidth));
      assert(frame.contentWindow.getComputedStyle(img).objectFit === 'contain' && Math.abs(at.width - (box.width - 2)) < 1 && Math.abs(at.height - (box.height - 2)) < 1, 'Picture of card ' + i + ' is not fitted into its area');
      assert(img.alt === '', 'A card\'s picture has a name: ' + img.alt);
    }
    assert(starts(), 'With the pictures there, a card\'s text does not start with the name');
    // None in the index (d), not come (f): the glyph. A file that does not decode: the glyph too.
    for (const i of [3, 5]) assert(pic(i).querySelector('.ic') && !pic(i).querySelector('img'), 'No glyph on card ' + i + ': ' + pic(i).innerHTML);
    frame.contentWindow.testHost({ type: 'pluginPicture', id: 'g', sha256: 'sha-g', data: btoa('\x89PNG\r\n\x1a\nnot a picture') });
    await settle(); await settle();
    assert(pic(6).querySelector('.ic') && !pic(6).querySelector('img'), 'A picture that does not decode shows no glyph: ' + pic(6).innerHTML);
    // A card: the name alone as its title, author and version under it, at most two lines of the description, the button across it.
    const b = plRows()[1], desc = b.querySelector('.pl-desc'), line = parseFloat(frame.contentWindow.getComputedStyle(desc).lineHeight);
    assert(b.querySelector('.t').textContent === 'Plugin b' && b.querySelector('.pl-meta').textContent === 'author-b · 1.0.98', 'Title and author: ' + b.querySelector('.l').textContent);
    assert(desc.clientHeight <= 2 * line + 1 && desc.scrollHeight > desc.clientHeight, 'The description is not cut after two lines: ' + desc.clientHeight);
    const button = b.querySelector('button').getBoundingClientRect(), card = b.getBoundingClientRect();
    assert(button.width >= card.width - 20 && Math.abs(button.bottom - (card.bottom - 11)) < 2, 'The button is not across the bottom of its card');
    assert(new Set(plRows().slice(0, 3).map(r => r.getBoundingClientRect().height)).size === 1, 'The cards of a row differ in height');
    delete current().plugins;
    doc = await reset();
  });
  await test('Plugin pictures: asked for once, while 小工具 is shown, in the list\'s order; a redraw keeps them; one that did not come is asked for again', async () => {
    doc = await reset();
    plCards();
    frame.contentWindow.testRefresh();
    await settle();
    assert(!plAsks().length, 'Pictures asked for on another page: ' + JSON.stringify(plAsks()));
    doc.querySelector('[data-page=tools]').click();
    await settle();
    assert(plAsks().length === 1 && plAsks()[0].ids.join('') === 'abcefg', 'The first ask: ' + JSON.stringify(plAsks()));
    await settle();
    // A state that comes later: nothing is asked again, and no picture is gone for a frame.
    let from = frame.contentWindow.testMessages.length;
    frame.contentWindow.testRefresh();
    const shown = plRows().map(r => { const img = r.querySelector('.pl-pic img'); return img && img.complete && img.naturalWidth > 0 ? r.dataset.plugin : ''; }).join('');
    assert(shown === 'abceg', 'Right after a redraw these cards have their picture: ' + shown);
    await settle();
    assert(!plAsks(from).length, 'Asked again after a redraw: ' + JSON.stringify(plAsks(from)));
    // Another hash for a plugin (the index was read again): that picture alone is asked for.
    frame.contentWindow.testPictures['sha-a2'] = plPng(320, 200, '#a37');
    current().plugins.list.find(p => p.id === 'a').picture = 'sha-a2';
    frame.contentWindow.testRefresh();
    assert(!plRows()[0].querySelector('.pl-pic').childElementCount, 'The old picture stays for a new hash');
    await settle(); await settle();
    assert(plAsks(from).length === 1 && plAsks(from)[0].ids.join() === 'a' && plRows()[0].querySelector('img').naturalWidth === 320, 'A changed picture: ' + JSON.stringify(plAsks(from)));
    // The first hash again (the interface language was switched and switched back: the host names the plugin's other picture): the page still has it, so it shows at once and nothing is asked.
    from = frame.contentWindow.testMessages.length;
    current().plugins.list.find(p => p.id === 'a').picture = 'sha-a';
    frame.contentWindow.testRefresh();
    const back = plRows()[0].querySelector('.pl-pic img');
    assert(back && back.complete && back.naturalWidth === 640, 'The picture the page had before is not shown at once');
    await settle();
    assert(!plAsks(from).length, 'A picture the page has was asked for again: ' + JSON.stringify(plAsks(from)));
    // The page is shown again: only the picture that did not come is asked for; so after 重试.
    from = frame.contentWindow.testMessages.length;
    doc.querySelector('[data-page=general]').click();
    doc.querySelector('[data-page=tools]').click();
    await settle();
    assert(plAsks(from).length === 1 && plAsks(from)[0].ids.join() === 'f', 'Shown again: ' + JSON.stringify(plAsks(from)));
    current().plugins.status = 'offline';
    frame.contentWindow.testRefresh();
    await settle();
    from = frame.contentWindow.testMessages.length;
    [...doc.querySelectorAll('#pluginList button')].find(x => x.textContent === '重试').click();
    await settle();
    const names = frame.contentWindow.testMessages.slice(from).map(m => m.name).join();
    assert(plAsks(from).length === 1 && plAsks(from)[0].ids.join() === 'f' && names.includes('pluginsRefresh'), '重试: ' + names);
    // A picture that comes while a setting is typed: the box keeps the keyboard and its text.
    current().plugins.status = 'ready';
    frame.contentWindow.testRefresh();
    await settle();
    plRows()[2].click();
    await settle();
    const city = doc.querySelector('#pluginList .pl-form input[type=text]');
    city.focus(); city.value = 'Kyo';
    frame.contentWindow.testHost({ type: 'pluginPicture', id: 'f', sha256: 'sha-f', data: plPng(640, 400, '#37a') });
    await settle();
    assert(doc.activeElement === city && city.value === 'Kyo' && plRows()[5].querySelector('img'), 'A picture that came redrew the list');
    city.blur();
    delete current().plugins;
    doc = await reset();
  });
  await test('Plugin details: a click, Enter or Space opens them under the row of the card with all a row showed; the keyboard stays where it was', async () => {
    doc = await reset();
    plCards();
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    await settle(); await settle();
    const list = doc.getElementById('pluginList'), stops = 'button, [tabindex="0"], input, select';
    const name = (id) => list.querySelector(`.pl-row[data-plugin="${id}"] .t`), panel = (id) => list.querySelector(`.pl-detail[data-plugin="${id}"]`);
    const closing = () => new Promise(resolve => setTimeout(resolve, 420));
    // The name is the card's button: one Tab stop that says whether the details are open.
    for (const r of plRows()) {
      const n = r.querySelector('.t');
      assert(n.getAttribute('role') === 'button' && n.tabIndex === 0 && n.getAttribute('aria-expanded') === 'false' && !r.hasAttribute('aria-expanded'), 'The name of ' + r.dataset.plugin + ' is no button');
    }
    // Every way of opening, on a fresh list each: the card in the middle of the second row.
    const ways = { click: () => name('e').closest('.pl-row').click(), Enter: () => plKey(name('e'), 'Enter'), Space: () => plKey(name('e'), ' ') };
    for (const [way, open] of Object.entries(ways)) {
      name('e').focus();
      open();
      await settle();
      const d = panel('e'), card = name('e').closest('.pl-row');
      assert(d && name('e').getAttribute('aria-expanded') === 'true' && card.classList.contains('open'), way + ': the details did not open');
      assert(doc.activeElement === name('e'), way + ': the keyboard left the card, it is on ' + (doc.activeElement.className || doc.activeElement.tagName));
      // Under the row of its card, across the list; the cards of that row stay in it.
      const row = ['d', 'e', 'f'].map(id => name(id).closest('.pl-row').getBoundingClientRect()), at = d.getBoundingClientRect(), all = list.getBoundingClientRect();
      assert(row.every(r => r.top === row[0].top) && at.top >= Math.max(...row.map(r => r.bottom)) && at.top < name('g').closest('.pl-row').getBoundingClientRect().top, way + ': the details are not under the row of their card');
      assert(Math.abs(at.width - all.width) < 1, way + ': the details are ' + at.width + ' wide in a list of ' + all.width);
      // Tab goes from the card's name to its button, then through its details, then to the next card.
      const order = [...list.querySelectorAll(stops)], i = order.indexOf(name('e'));
      assert(order[i + 1] === card.querySelector('button') && d.contains(order[i + 2]) && order.indexOf(name('f')) > order.indexOf([...d.querySelectorAll(stops)].at(-1)), way + ': Tab order');
      // What they hold: the picture named after its plugin and at most 320 px wide, name, author and version, the whole description, the button, what it does, the page link.
      const img = d.querySelector('.pl-head .pl-pic img'), text = d.textContent;
      assert(img && img.alt === 'Plugin e' && img.complete && d.querySelector('.pl-head .pl-pic').getBoundingClientRect().width <= 322, way + ': the large picture');
      assert(d.querySelector('.pl-title').textContent === 'Plugin e' && !d.querySelector('.pl-head .t') && text.includes('author-e · 1.0.101') && text.includes('What plugin e shows in its fence.'), way + ': ' + text);
      assert(d.querySelector('.pl-head button').textContent === '安装' && text.includes('它会做的事') && text.includes('只显示内容，不联网，也不读剪贴板') && text.includes('在 GitHub 上看介绍'), way + ': ' + text);
      // Every action in them: the button asks as the card's does, the link goes to the host, a state that comes leaves the keyboard on the button it was on.
      d.querySelector('.pl-head button').click();
      assert(!doc.getElementById('plBack').hidden && doc.getElementById('plTitle').textContent.includes('Plugin e'), way + ': the button of the details did not ask');
      doc.getElementById('plCancel').click();
      const link = [...panel('e').querySelectorAll('button')].find(x => x.textContent === '在 GitHub 上看介绍');
      link.click();
      assert(frame.contentWindow.testMessages.at(-1).name === 'pluginPage' && frame.contentWindow.testMessages.at(-1).id === 'e', way + ': the page link');
      link.focus();
      frame.contentWindow.testRefresh();
      await settle();
      assert(doc.activeElement.textContent === '在 GitHub 上看介绍' && panel('e').contains(doc.activeElement), way + ': a new state took the keyboard off the button');
      // Closing by the same way; the keyboard is on the name again.
      name('e').focus();
      open();
      await closing();
      assert(!panel('e') && doc.activeElement === name('e') && name('e').getAttribute('aria-expanded') === 'false', way + ': the details did not close with the keyboard on the name');
    }
    // The card's own button opens no details.
    name('a').closest('.pl-row').querySelector('button').click();
    assert(!panel('a') && !doc.getElementById('plBack').hidden, 'The card\'s button');
    doc.getElementById('plCancel').click();
    // An installed plugin: its long description whole, its fence's settings and 卸载 as before; two details open at once.
    name('b').click(); await settle();
    name('c').click(); await settle();
    const desc = panel('b').querySelector('.pl-head .s:not(.pl-meta)');
    assert(panel('b') && panel('c') && desc.scrollHeight <= desc.clientHeight + 1 && desc.textContent.length > 150, 'Two details, the whole description');
    const c = panel('c').textContent;
    assert(c.includes('联网：wttr.in') && c.includes('栅栏“东京”的设置') && c.includes('卸载') && panel('c').querySelector('.pl-head button').textContent === '已在桌面上' && panel('c').querySelector('.pl-form[data-fence="f-1"]'), 'Details of an installed plugin: ' + c);
    // A button that is off after a new state (安装 became 正在下载…): the keyboard goes to the card's name.
    name('a').closest('.pl-row').querySelector('button').focus();
    current().plugins.list.find(p => p.id === 'a').state = 'busy';
    frame.contentWindow.testRefresh();
    await settle();
    assert(doc.activeElement === name('a'), 'The keyboard was on a button that is off now and is on ' + (doc.activeElement.className || doc.activeElement.tagName));
    // 插件详情 in a fence's menu and 新建便签 without 便签 installed: the details of that plugin, with 安装 on top.
    current().plugins.open = [7, 'g', null];
    frame.contentWindow.testRefresh();
    await settle();
    assert(panel('g') && panel('g').querySelector('.pl-head button').textContent === '安装', 'Opened by the host');
    delete current().plugins;
    doc = await reset();
  });
  await test('查找设置 lists a plugin by its name alone; a pick puts the keyboard on the card\'s name; open details are no hit', async () => {
    doc = await reset();
    plCards();
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    await settle();
    plRows()[4].click();
    await settle();
    const box = doc.getElementById('settingsSearch'), hits = () => [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(x => x.textContent);
    const find = async (text) => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle(); return hits(); };
    // Every word of the search is in every card here; the name's own match comes first, and a title is the name alone.
    assert((await find('Plugin e'))[0] === 'Plugin e' && hits().every(x => /^Plugin [a-g]$/.test(x)), 'By name: ' + hits().join('|'));
    plKey(box, 'Enter');
    await settle();
    const on = doc.activeElement;
    assert(on.matches('.pl-row[data-plugin="e"] .t') && doc.getElementById('plBack').hidden, 'The pick put the keyboard on ' + on.outerHTML.slice(0, 160));
    assert((await find('author-b')).join('|') === 'Plugin b', 'By author: ' + hits().join('|'));
    assert(!(await find('它会做的事')).length, 'Open details are a hit: ' + hits().join('|'));
    plKey(box, 'Escape');
    delete current().plugins;
    doc = await reset();
  });
  await test('小工具 with info marks and plugin cards: the three rows have their marks, a card and its details have none and keep their lines; the search and the keyboard treat each as its own', async () => {
    doc = await reset();
    plCards();
    current().plugins.status = 'offline';
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=tools]').click();
    await settle(); await settle();
    const page = doc.getElementById('page-tools'), list = doc.getElementById('pluginList'), tip = doc.getElementById('infoTip');
    const errors = () => frame.contentWindow.testMessages.filter(m => m.name === 'pageError');
    // The page's own rows: a mark each, the line behind it.
    const marks = [...page.querySelectorAll('.card .info')].filter(m => m.offsetWidth > 0);
    assert(marks.map(m => m.previousElementSibling.textContent).join('|') === '小工具|允许插件使用 Windows 底层功能|本地插件', 'Marks on the page: ' + marks.map(m => m.previousElementSibling.textContent).join('|'));
    assert(marks.every(m => m.nextElementSibling.matches('.s.more') && m.nextElementSibling.offsetHeight === 0), 'A line of a marked row shows in its row');
    // The list: no mark, no hidden line; the card of the store out of reach, a card and the details show their lines.
    plRows()[2].click();
    await settle();
    assert(!list.querySelector('.info, .s.more'), 'A mark or a hidden line in the plugin list');
    const shown = (el) => el && el.offsetHeight > 0 && el.textContent.trim().length > 0;
    const offline = list.firstElementChild, card = plRows()[2], panel = list.querySelector('.pl-detail[data-plugin="c"]');
    assert(shown(offline.querySelector('.t')) && shown(offline.querySelector('.s')), 'The card of the store out of reach lost its line');
    assert(shown(card.querySelector('.pl-meta')) && shown(card.querySelector('.pl-desc')) && shown(panel.querySelector('.pl-head .pl-meta')) && shown(panel.querySelector('ul.s')) && shown(panel.querySelector('.pl-form .t')), 'A card or its details lost a line');
    // The keyboard on a card's name or in its details: no tip (they have no mark); on a row's switch: its tip.
    const key = (el) => { plKey(doc.body, 'Tab'); el.focus(); };
    key(card.querySelector('.t'));
    assert(!tip.classList.contains('on'), 'A tip for a plugin card');
    key(panel.querySelector('button'));
    assert(!tip.classList.contains('on'), 'A tip for the details');
    key(page.querySelector('[data-bind="tools.enabled"]'));
    assert(tip.classList.contains('on') && tip.textContent.includes('脚本也全部停下'), 'No tip for the 小工具 switch: ' + tip.textContent);
    // 查找设置: a row by a word of its hidden line (the pick shows the line), a plugin by its name (the keyboard on the card's name, no tip).
    const box = doc.getElementById('settingsSearch'), hits = () => [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(x => x.textContent);
    const find = async (text) => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle(); return hits(); };
    assert((await find('脚本也全部停下'))[0] === '小工具', 'By a row\'s line: ' + hits().join('|'));
    plKey(box, 'Enter');
    await settle();
    assert(tip.classList.contains('on') && tip.textContent.includes('脚本也全部停下'), 'The pick of a row did not show its line');
    assert((await find('author-c'))[0] === 'Plugin c', 'By a plugin\'s author: ' + hits().join('|'));
    plKey(box, 'Enter');
    await settle();
    assert(doc.activeElement.matches('.pl-row[data-plugin="c"] .t') && !tip.classList.contains('on'), 'The pick of a plugin: ' + doc.activeElement.outerHTML.slice(0, 80) + ' tip=' + tip.classList.contains('on'));
    assert(!errors().length, 'Page errors: ' + JSON.stringify(errors()));
    delete current().plugins;
    doc = await reset();
  });
  await test('Plugin cards in every language: no text is cut or wider than its card, a long name wraps', async () => {
    doc = await reset();
    plCards();
    const states = ['install', 'add', 'installed', 'confirm', 'busy', 'newer', 'disabled'];
    current().plugins.list.forEach((p, i) => Object.assign(p, { state: states[i], installed: i > 0 && i < 4 || i === 6, reason: 'Sends data it does not declare', network: ['a.example'], clipboard: 'read', background: true, system: ['a.exe'], layer: 'web' }));
    current().plugins.list[0].name = 'Bildschirmfarbtemperaturregler für mehrere Monitore und Arbeitsbereiche';
    const catalogs = JSON.parse(doc.getElementById('fixture-catalogs').textContent);
    doc.querySelector('[data-page=tools]').click();
    try {
      for (const width of [960, 736]) {
        frame.style.width = width + 'px';
        for (const language of ['zh-CN', ...Object.keys(catalogs)]) {
          Object.assign(current(), { locale: language, translations: catalogs[language] || {} });
          frame.contentWindow.testRefresh();
          await settle();
          for (const r of plRows()) {
            const card = r.getBoundingClientRect(), where = language + ' at ' + width + ' px, card ' + r.dataset.plugin + ': ';
            for (const el of r.querySelectorAll('.t, .s, .pl-tags span, button')) {
              const at = el.getBoundingClientRect();
              assert(at.left >= card.left && at.right <= card.right + 0.5 && at.bottom <= card.bottom + 0.5, where + '"' + el.textContent + '" leaves its card');
              assert(el.scrollWidth <= el.clientWidth + 1 || el.matches('.pl-tags span'), where + '"' + el.textContent + '" is cut');
            }
            const b = r.querySelector('button');
            assert(b.scrollHeight <= b.clientHeight + 1, where + 'the text of "' + b.textContent + '" is taller than its button');
          }
          assert(doc.querySelector('#page-tools #pluginsPart .page-lede').textContent.trim().length > 20, language + ': the sentence over the list');
        }
      }
    } finally { frame.style.width = ''; }
    delete current().plugins;
    Object.assign(current(), { locale: 'zh-CN', translations: {} });
    doc = await reset();
  });
  await test('文字大小 for notes and script fences, not for a clock or an ordinary fence', async () => {
    doc = await reset();
    current().fences.push({ ...current().fences[0], id: 'clock-a', title: 'Clock', tool: { kind: 'clock' }, textSize: 'normal' });
    current().fences.push({ ...current().fences[0], id: 'note-a', title: 'Note A', tool: { kind: 'note' }, textSize: 'large' });
    current().fences.push({ ...current().fences[0], id: 'script-a', title: 'Weather', tool: { kind: 'script' }, textSize: 'normal' });
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=fences]').click();
    const card = doc.getElementById('fenceTextSize');
    pickFence(doc, 'fence-a');
    assert(card.style.display === 'none', 'Text size offered for an ordinary fence');
    pickFence(doc, 'clock-a');
    assert(card.style.display === 'none', 'Text size offered for a clock');
    pickFence(doc, 'note-a');
    assert(card.style.display === '' && doc.getElementById('fenceTextSizeSel').value === 'large', 'Note text size not shown');
    const choices = [...doc.querySelectorAll('#fenceTextSizeSel option')].map(o => o.value + o.textContent).join();
    assert(choices === 'small小,normal标准,large大,extraLarge特大', 'Text size choices wrong: ' + choices);
    const before = frame.contentWindow.testMessages.length;
    change(doc, 'fenceTextSizeSel', 'extraLarge');
    const sent = frame.contentWindow.testMessages.slice(before).filter(m => m.type === 'setFence');
    assert(sent.length === 1 && sent[0].id === 'note-a' && sent[0].prop === 'textSize' && sent[0].value === 'extraLarge', 'Text size not posted: ' + JSON.stringify(sent));
    pickFence(doc, 'script-a');
    assert(card.style.display === '' && doc.getElementById('fenceTextSizeSel').value === 'normal', 'Script text size not shown');
    current().fences.splice(-3);
    doc = await reset();
  });
  await test('Plugin of a file manager: no fence, its question turns 对话框跳转 on, 速览与搜索 leads to it', async () => {
    doc = await reset();
    const perms = { network: [], links: [], system: [], clipboard: 'none', background: false, folders: 'none', notify: false,
      launch: false, drop: [], commands: [], media: 'none', apps: [], local: { loopback: [], lan: [] } };
    const manager = (id, name, state, programs) => ({ ...perms, id, name, description: '对话框跳到它打开的文件夹', author: 'tester', version: '1.0.0',
      installed: state !== 'install', layer: 'light', state, reason: null, page: true, settings: [], fences: [], fileManager: programs, shown: '1.0.0 light ' + id });
    const card = doc.getElementById('djManagers');
    assert(card.hidden, 'The row 其他文件管理器 shows without such a plugin');
    current().settings.tools.dialogJump = false;
    current().plugins = { status: 'ready', held: false, open: null, list: [
      manager('arke', 'Arke', 'install', ['arke.exe']), manager('total-commander', 'Total Commander', 'noFence', ['TOTALCMD64.EXE', 'TOTALCMD.EXE']),
      { ...perms, id: 'clock', name: 'Clock', description: '', author: 'tester', version: '1.0.0', installed: false, layer: 'light', state: 'install', reason: null, page: true, settings: [], fences: [], fileManager: null, shown: 'c' },
    ] };
    frame.contentWindow.testRefresh();
    await settle();
    doc.querySelector('[data-page=peek]').click();
    assert(!card.hidden && doc.getElementById('djManagersHelp').textContent.includes('Arke、Total Commander'), 'The row does not name them: ' + card.textContent);
    doc.getElementById('djManagersShow').click();
    await settle();
    assert(doc.getElementById('page-tools').classList.contains('on') && doc.querySelector('.pl-detail[data-plugin="arke"]') && !doc.querySelector('.pl-detail[data-plugin="clock"]'), 'The row does not open them');
    const row = (id) => doc.querySelector(`.pl-row[data-plugin="${id}"]`);
    assert(row('arke').querySelector('.pl-tags').textContent === '对话框跳转', 'Tag: ' + row('arke').textContent);
    const there = row('total-commander').querySelector('button');
    assert(there.textContent === '已安装' && there.disabled, 'An installed one has no fence to add: ' + there.textContent);
    // The question: what it asks whom, no word of 小工具, and the box that turns 对话框跳转 on.
    current().settings.tools.enabled = false;
    frame.contentWindow.testRefresh();
    await settle();
    const ask = (id) => { row(id).querySelector('button').click(); };
    const shown = (id) => doc.getElementById(id).getClientRects().length > 0, sentSince = (n, type) => frame.contentWindow.testMessages.slice(n).filter(m => m.type === type);
    ask('arke');
    assert(doc.getElementById('plDoes').textContent.includes('询问 arke.exe 现在打开的是哪个文件夹') && doc.getElementById('plOk').textContent === '安装', 'The question: ' + doc.getElementById('plBack').textContent);
    assert(!shown('plToolsOn') && shown('plJump') && doc.getElementById('plJumpOn').checked, 'The box for 对话框跳转 is not offered, or 小工具 is');
    let n = frame.contentWindow.testMessages.length;
    doc.getElementById('plJumpOn').click();
    doc.getElementById('plOk').click();
    assert(!sentSince(n, 'patchSettings').length && sentSince(n, 'action').some(m => m.name === 'pluginInstall' && m.id === 'arke'), 'Without the box only the install is asked for');
    ask('arke');
    n = frame.contentWindow.testMessages.length;
    doc.getElementById('plOk').click();
    assert(sentSince(n, 'patchSettings').some(m => m.settings.tools.dialogJump === true), 'The box did not turn 对话框跳转 on');
    await settle();
    ask('arke');
    assert(!shown('plJump'), 'The box is offered although 对话框跳转 is on');
    doc.getElementById('plCancel').click();
    ask('clock');
    assert(!shown('plJump') && shown('plToolsOn') && doc.getElementById('plOk').textContent === '安装并添加', 'Another plugin\'s question changed');
    doc.getElementById('plCancel').click();
    delete current().plugins;
  });
  await test('「速览与搜索」 holds Peek, Everything and dialog jump, and their switches post', async () => {
    doc = await reset();
    const nav = [...doc.querySelectorAll('nav a[data-page]')].map(a => a.dataset.page).join(' ');
    assert(nav.startsWith('general peek '), 'The page is not right below 常规: ' + nav);
    const peek = doc.getElementById('page-peek');
    const heads = [...peek.querySelectorAll('h3')].map(h => h.textContent).join(' / ');
    assert(heads === '速览 / 搜索 / 文件对话框', 'Headings: ' + heads);
    for (const bind of ['peek.enabled', 'peek.dim', 'tools.everything', 'tools.dialogJump']) {
      assert(peek.querySelector(`[data-bind="${bind}"]`), bind + ' is not on 速览与搜索');
    }
    assert(peek.contains(doc.getElementById('dialogJumpDemo')) && peek.contains(doc.getElementById('peekHotkeyChoice')), 'The demo or the shortcut list is elsewhere');
    assert(!doc.querySelector('#page-general [data-bind="peek.enabled"]') && !doc.querySelector('#page-tools [data-bind="tools.dialogJump"]'), 'A switch is still on its old page');
    assert(!doc.querySelector('[data-bind="peek.doubleCtrl"]'), 'Double Ctrl still has its own switch');
    doc.querySelector('[data-page=peek]').click();
    for (const [path, read] of [['tools.dialogJump', s => s.tools.dialogJump], ['tools.everything', s => s.tools.everything]]) {
      const before = frame.contentWindow.testMessages.length;
      doc.querySelector(`[data-bind="${path}"]`).click();
      const patch = frame.contentWindow.testMessages.slice(before).find(m => m.type === 'patchSettings');
      assert(patch && read(patch.settings) === true, path + ' not posted');
      await settle();
      assert(doc.querySelector(`[data-bind="${path}"]`).classList.contains('on'), path + ' not shown on after the refresh');
    }
    doc = await reset();
  });
  await test('Everything card shows each state with its button and sends its action', async () => {
    doc = await reset();
    doc.querySelector('[data-page=peek]').click();
    current().settings.tools.everything = true;
    const card = doc.getElementById('everythingCard'), button = doc.getElementById('everythingAction');
    const cases = [
      [{ state: 'running', version: '1.5', pinyin: true }, 'Everything 1.5 正在运行', '拼音', null],
      [{ state: 'running', version: '1.4', pinyin: false }, 'Everything 1.4 正在运行', '1.5', ['升级到 1.5', 'installEverything']],
      [{ state: 'running', version: '1.4', pinyin: false, has15: true }, 'Everything 1.5 已经装好，现在运行的是 1.4', '登录 Windows', ['改用 1.5', 'useEverything15']],
      [{ state: 'installed' }, 'Everything 已经装好，还没有运行', '启动后', ['启动 Everything', 'startEverything']],
      [{ state: 'missing' }, '这台电脑还没有 Everything', 'winget', ['安装 Everything', 'installEverything']],
      [{ state: 'installing' }, '正在安装 Everything…', '自动启动', null],
    ];
    for (const [everything, status, help, action] of cases) {
      current().everything = everything;
      frame.contentWindow.testRefresh();
      await settle();
      const label = JSON.stringify(everything);
      assert(!card.hidden && !card.classList.contains('disabled'), 'Card hidden or disabled: ' + label);
      assert(doc.getElementById('everythingStatus').textContent === status, 'Wrong status for ' + label + ': ' + doc.getElementById('everythingStatus').textContent);
      assert(doc.getElementById('everythingHelp').textContent.includes(help), 'Wrong help for ' + label + ': ' + doc.getElementById('everythingHelp').textContent);
      assert(button.hidden === !action, 'Button shown wrongly for ' + label);
      if (!action) continue;
      assert(button.textContent === action[0] && !button.disabled, 'Wrong button for ' + label + ': ' + button.textContent);
      const before = frame.contentWindow.testMessages.length;
      button.click();
      const sent = frame.contentWindow.testMessages.slice(before);
      assert(sent.length === 1 && sent[0].type === 'action' && sent[0].name === action[1], 'Wrong action for ' + label + ': ' + JSON.stringify(sent));
      await settle();
    }
    // No state from the host (an older one): no card.
    delete current().everything;
    frame.contentWindow.testRefresh();
    assert(card.hidden, 'Card shown without a state');
    doc = await reset();
  });
  await test('Everything card is disabled while its switch is off', async () => {
    doc = await reset();
    doc.querySelector('[data-page=general]').click();
    const card = doc.getElementById('everythingCard'), button = doc.getElementById('everythingAction');
    assert(card.classList.contains('disabled') && button.disabled, 'Card usable while the switch is off');
    const before = frame.contentWindow.testMessages.length;
    button.click();
    assert(!frame.contentWindow.testMessages.slice(before).some(m => m.type === 'action'), 'A disabled button sent an action');
    doc.querySelector('[data-bind="tools.everything"]').click();
    assert(!card.classList.contains('disabled') && !button.disabled, 'Card still disabled right after the switch went on');
    await settle();
    assert(!card.classList.contains('disabled') && !button.disabled, 'Card disabled again after the refresh');
    doc.querySelector('[data-bind="tools.everything"]').click();
    await settle();
    assert(card.classList.contains('disabled') && button.disabled, 'Card usable after the switch went off');
    doc = await reset();
  });

  await test('Navigation resets content scroll and announces the current page', async () => {
    doc.querySelector('[data-page=general]').click();
    doc.querySelector('main').scrollTop = 900;
    doc.querySelector('[data-page=layout]').click();
    assert(doc.querySelector('main').scrollTop === 0, 'New page retained old scroll');
    assert(doc.querySelector('[aria-current=page]')?.dataset.page === 'layout', 'Wrong active page');
  });
  await test('Fence page lists every fence and reflects the selected fence', async () => {
    doc.querySelector('[data-page=fences]').click();
    const sel = doc.getElementById('fenceSel');
    assert(sel.options.length === 4, 'Fence list incomplete');
    assert([...sel.options].map(o => o.textContent).join('|') === 'Documents（只在“Games”上显示）|Images（Documents 的标签页）|Desktop（桌面）|Portal（文件夹栅栏）', 'Fence labels wrong: ' + [...sel.options].map(o => o.textContent).join('|'));
    assert(doc.getElementById('fencePortalGroup').style.display === 'none', 'Portal options shown for an ordinary fence');
    assert(doc.getElementById('fenceHideEmpty').style.display === '', 'Hide-when-empty not offered for an ordinary fence');
    assert(doc.getElementById('fenceDesktopLayout').style.display === 'none', 'Desktop layout offered for an ordinary fence');
    assert(doc.getElementById('fenceFreePlacement').hidden, 'Free placement offered for an ordinary fence');
    const fenceHideNote = doc.querySelector('#fenceHideEmpty .s').textContent;
    assert(doc.getElementById('fenceOpenFolders').style.display === '' && !doc.querySelector('[data-fence=openFoldersInside]').classList.contains('on'), 'Open-folders-inside missing or on for an ordinary fence');
    assert(doc.getElementById('fenceTintTitleOnly').hidden, 'Title-only tint offered without a tint');
    assert(doc.getElementById('fenceTabColor').style.display === 'none', 'Tab colour offered for a fence without tabs');
    assert(doc.querySelector('[data-fence=titleColor] [value=tint]').disabled, 'Follow-tint offered without a tint');
    const tintHint = doc.getElementById('fenceTitleColor').closest('.card').querySelector('.s');
    assert(!tintHint.hidden, 'Choose-a-tint hint missing without a tint');
    pickFence(doc, 'inbox');
    assert(tintHint.hidden, 'Choose-a-tint hint shown although the fence has a tint');
    assert(doc.querySelector('[data-fence=locked]').classList.contains('on'), 'Lock state not shown');
    assert(doc.querySelector('[data-fence=expandUpward]').classList.contains('on'), 'Expand upward not shown');
    assert(doc.getElementById('fenceHideEmpty').style.display === '' && doc.querySelector('[data-fence=hideWhenEmpty]').classList.contains('on'), 'Inbox hide-when-empty not shown');
    assert(doc.getElementById('fenceDesktopLayout').style.display === '' && doc.querySelector('[data-fence=desktopLayout]').classList.contains('on'), 'Inbox desktop layout not shown');
    assert(!doc.getElementById('fenceFreePlacement').hidden && !doc.querySelector('[data-fence=freePlacement]').classList.contains('on'), 'Inbox free placement not shown, or on');
    assert(doc.querySelector('#fenceHideEmpty .s').textContent !== fenceHideNote, 'Inbox hide-when-empty note is the one of other fences');
    assert(doc.querySelector('[data-fence=openFoldersInside]').classList.contains('on'), 'Open-folders-inside state not shown');
    assert(!doc.getElementById('fenceTintTitleOnly').hidden && doc.querySelector('[data-fence=tintTitleOnly]').classList.contains('on'), 'Title-only tint not shown');
    assert(doc.querySelector('[data-fence=tint]').value === '0078D4', 'Palette tint not selected');
    assert(doc.querySelector('[data-fence=titleColor]').value === 'tint' && !doc.querySelector('[data-fence=titleColor] [value=tint]').disabled, 'Follow-tint title not shown');
    assert(doc.querySelector('[data-fence=titleSize]').value === 'large', 'Title size not shown');
    assert(doc.querySelector('[data-fence=titleSize] [value=extraLarge]'), 'Extra large title size missing');
    assert(doc.querySelector('[data-fence=titleOnHover]').value === 'hover', 'Title on hover not shown');
    pickFence(doc, 'fence-b');
    assert(doc.getElementById('fenceTabColor').style.display === '', 'Tab colour hidden for a tab');
    assert(doc.getElementById('fenceNameLines').style.display === '' && doc.getElementById('fenceNameLines').classList.contains('disabled'), 'Icon labels not greyed for a list fence');
    assert(doc.querySelector('#fenceTabColorSwatches [data-value=E74856]').getAttribute('aria-checked') === 'true', 'Tab colour swatch not selected');
    pickFence(doc, 'portal');
    assert(doc.getElementById('fencePortalGroup').style.display === '', 'Portal options hidden for a portal');
    assert(doc.getElementById('fenceOpenFolders').style.display === 'none', 'Open-folders-inside offered for a portal');
    assert(doc.querySelector('[data-fence=portalNavigate]').classList.contains('on') && !doc.querySelector('[data-fence=portalTitleIcon]').classList.contains('on'), 'Portal flags wrong');
    assert(doc.querySelector('[data-fence=tint]').value === '123456' && doc.querySelector('[data-fence=titleColor]').value === 'ABCDEF', 'Imported custom colours not represented');
    assert(doc.querySelector('[data-fence=iconSize]').value === '32' && doc.querySelector('[data-fence=spacingPx]').value === '-12' && doc.querySelector('[data-fence=opacity]').value === 'clear', 'Layout values not shown');
    assert(doc.querySelector('[data-fence=iconAlign]').value === 'center', 'Icon alignment not shown');
    assert(!doc.getElementById('fenceNameLines').classList.contains('disabled') && doc.querySelector('[data-fence=labelLines]').value === '0', 'No-labels choice not shown');
    assert([...doc.querySelectorAll('#fenceLabelLines option')].map(o => o.value + o.textContent).join() === '0不显示,1一行,2两行,3三行', 'Icon label choices wrong');
  });
  await test('Hover raise is an opt-in switch of every fence, below docking, and posts to the selected fence', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const toggle = doc.querySelector('[data-fence=raiseOnHover]');
    // The row is there for every fence: any rolled-up fence that a hover opens can use it.
    const offered = () => { const c = doc.getElementById('fenceRaiseOnHover'); return !c.hidden && c.style.display !== 'none'; };
    assert(offered(), 'Hover raise not offered for a fence');
    pickFence(doc, 'portal');
    assert(offered(), 'Hover raise not offered for a folder fence');
    pickFence(doc, 'fence-a');
    assert(toggle.getAttribute('aria-checked') === 'false', 'An older fence starts with hover raise enabled');
    assert(toggle.closest('.card').previousElementSibling.querySelector('#fenceDockSideSel'), 'The switch is separated from docking');
    toggle.click();
    await settle();
    const message = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(message.id === 'fence-a' && message.prop === 'raiseOnHover' && message.value === true, 'Hover raise was not sent for the selected fence');
    assert(toggle.getAttribute('aria-checked') === 'true', 'The host refresh lost the enabled switch');
    toggle.click();
    await settle();
  });
  await test('Keeping a rolled fence above windows is opt-in and goes to the selected fence', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const toggle = doc.querySelector('[data-fence=keepRolledAboveWindows]');
    assert(toggle.getAttribute('aria-checked') === 'false', 'An older fence starts pinned');
    toggle.click();
    await settle();
    const message = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(message.id === 'fence-a' && message.prop === 'keepRolledAboveWindows' && message.value === true, 'The pin change was not sent to the selected fence');
    assert(toggle.getAttribute('aria-checked') === 'true', 'The pin did not survive the host refresh');
    toggle.click();
    await settle();
  });
  await test('Docking at the left or right edge is a list below docking at the top; not for the desktop-like 「桌面」', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const list = doc.getElementById('fenceDockSideSel'), card = doc.getElementById('fenceDockSide');
    assert(card.previousElementSibling.querySelector('#fenceDock') && !card.hidden, 'The list is not below docking at the top');
    assert([...list.options].map(o => o.value + o.textContent).join() === 'none不停靠,left左侧,right右侧', 'Dock choices wrong');
    change(doc, 'fenceDockSideSel', 'right'); await settle();
    const message = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(message.id === 'fence-a' && message.prop === 'dock' && message.value === 'right', 'The edge was not sent for the selected fence');
    assert(list.value === 'right', 'The host refresh lost the edge');
    pickFence(doc, 'inbox');
    assert(card.hidden, 'Offered for the desktop-like 「桌面」');
    pickFence(doc, 'fence-a');
    change(doc, 'fenceDockSideSel', 'none'); await settle();
  });
  await test('停靠在屏幕两侧的栅栏 on 常规: shown while a fence is docked, 调整快慢 jumps to it, both times are saved, the search finds them', async () => {
    const win = frame.contentWindow, group = doc.getElementById('dockTimes'), link = doc.getElementById('dockTimesLink'), wait = doc.querySelector('[data-bind="rollUp.dockWaitMs"]'), slide = doc.querySelector('[data-bind="rollUp.dockSlideMs"]');
    const choices = s => [...s.options].map(o => o.value + '=' + o.textContent).join(), roll = () => current().settings.rollUp;
    pickFence(doc, 'fence-a');
    assert(group.hidden && link.hidden, 'Shown with no docked fence');
    change(doc, 'fenceDockSideSel', 'left'); await settle();
    assert(!group.hidden && !link.hidden, 'Hidden with a docked fence');
    pickFence(doc, 'portal');
    assert(link.hidden && !group.hidden, 'The link belongs to the docked fence, the card to all');
    pickFence(doc, 'fence-a'); link.click();
    assert(doc.querySelector('nav a.sel').dataset.page === 'general' && group.querySelector('.card').classList.contains('found') && wait.offsetHeight > 0, 'The link did not jump to the card');
    assert(choices(wait) === '100=0.1 秒,200=0.2 秒,400=0.4 秒,1000=1 秒' && wait.value === '100', 'Waits: ' + choices(wait) + ', shown ' + wait.value);
    assert(choices(slide) === '100=0.1 秒,200=0.2 秒,300=0.3 秒' && slide.value === '100', 'Slides: ' + choices(slide) + ', shown ' + slide.value);
    for (const [s, v] of [[wait, '200'], [slide, '300']]) { s.value = v; s.dispatchEvent(new win.Event('change', { bubbles: true })); await settle(); }
    assert(roll().dockWaitMs === 200 && roll().dockSlideMs === 300 && roll().hoverSpeed === 'normal' && roll().rollSpeed === 'fast', 'Posted: ' + JSON.stringify(roll()));
    Object.assign(roll(), { dockWaitMs: 250, dockSlideMs: 1000 }); win.testRefresh(); await settle();
    assert(choices(wait) === '100=0.1 秒,200=0.2 秒,250=0.25 秒,400=0.4 秒,1000=1 秒' && wait.value === '250' && slide.selectedOptions[0].textContent === '1 秒', 'A value of the command line: ' + choices(wait) + ' / ' + choices(slide));
    Object.assign(roll(), { dockWaitMs: 100, dockSlideMs: 100 }); win.testRefresh(); await settle();
    assert(choices(wait).split(',').length === 4, 'The value that is no choice stayed: ' + choices(wait));
    const box = doc.getElementById('settingsSearch');
    for (const word of ['停靠', '侧边', '滑出', '速度', '快慢', '延迟']) {
      box.value = word; box.dispatchEvent(new win.Event('input', { bubbles: true })); await settle();
      const found = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
      assert(found.includes('鼠标停多久滑出') && found.includes('滑出用多久'), 'Found by ' + word + ': ' + found.join());
    }
    box.value = ''; box.dispatchEvent(new win.Event('input', { bubbles: true })); await settle();
    change(doc, 'rollExpand', 'click'); await settle();
    assert(doc.getElementById('dockWaitCard').hidden && slide.offsetHeight > 0, 'The wait of a hover shows with 单击标题时');
    change(doc, 'rollExpand', 'hover'); await settle();
    doc.querySelector('[data-page=fences]').click(); pickFence(doc, 'fence-a');
    change(doc, 'fenceDockSideSel', 'none'); await settle();
    assert(group.hidden && link.hidden, 'Still shown with no docked fence');
  });
  await test('Fence controls post setFence and keep the selection across a host refresh', async () => {
    const messages = () => frame.contentWindow.testMessages.filter(m => m.type === 'setFence');
    pickFence(doc, 'fence-a');
    const before = messages().length;
    doc.querySelector('[data-fence=locked]').click(); await settle();
    change(doc, 'fenceIconSize', '96');
    change(doc, 'fenceTint', 'E74856');
    change(doc, 'fenceTitle', '  Renamed  ');
    change(doc, 'fenceTitleOnHover', 'always');
    change(doc, 'fenceLabelLines', '0');
    await settle();
    const sent = messages().slice(before);
    assert(sent.length === 6, 'Expected six setFence messages, got ' + sent.length);
    assert(sent.every(m => m.id === 'fence-a'), 'Message addressed to the wrong fence');
    assert(sent[0].prop === 'locked' && sent[0].value === true, 'Lock toggle not posted');
    assert(sent[1].prop === 'iconSize' && sent[1].value === 96, 'Icon size not posted as a number');
    assert(sent[2].prop === 'tint' && sent[2].value === 'E74856', 'Tint not posted');
    assert(sent[3].prop === 'title' && sent[3].value === 'Renamed', 'Title not trimmed');
    assert(sent[4].prop === 'titleOnHover' && sent[4].value === 'always', 'Title on hover not posted');
    assert(sent[5].prop === 'labelLines' && sent[5].value === 0, 'Icon labels not posted as a number');
    assert(doc.getElementById('fenceSel').value === 'fence-a', 'Selection lost on refresh');
    assert(doc.querySelector('[data-fence=locked]').classList.contains('on') && doc.querySelector('[data-fence=tint]').value === 'E74856' && doc.querySelector('[data-fence=titleOnHover]').value === 'always' && doc.querySelector('[data-fence=labelLines]').value === '0', 'Refreshed state not reflected');
    assert(!doc.querySelector('[data-fence=titleColor] [value=tint]').disabled, 'Follow-tint stays disabled after choosing a tint');
    change(doc, 'fenceTint', ''); await settle();
    assert(messages().at(-1).value === null, 'Clearing the tint did not post null');
    pickFence(doc, 'fence-b');
    doc.querySelector('#fenceTabColorSwatches [data-value="0078D4"]').click(); await settle();
    assert(messages().at(-1).id === 'fence-b' && messages().at(-1).prop === 'tabColor' && messages().at(-1).value === '0078D4', 'Tab colour not posted');
    doc.querySelector('#fenceTabColorSwatches [data-value=""]').click(); await settle();
    assert(messages().at(-1).prop === 'tabColor' && messages().at(-1).value === null, 'Following the tint did not post null');
    assert(!doc.getElementById('fenceTransparentOnHover').hidden && !doc.querySelector('[data-fence=transparentOnHover]').classList.contains('on'), 'Stay-transparent switch not offered for a fully transparent fence, or on');
    doc.querySelector('[data-fence=transparentOnHover]').click(); await settle();
    assert(messages().at(-1).id === 'fence-b' && messages().at(-1).prop === 'transparentOnHover' && messages().at(-1).value === true, 'Stay transparent not posted');
    assert([...doc.getElementById('fenceTitleOnHover').options].map(o => o.value).join() === 'default,always,hover,never', 'Title row choices: ' + [...doc.getElementById('fenceTitleOnHover').options].map(o => o.value).join());
    change(doc, 'fenceTitleOnHover', 'never'); await settle();
    assert(messages().at(-1).id === 'fence-b' && messages().at(-1).prop === 'titleOnHover' && messages().at(-1).value === 'never', 'No title row (不显示) not posted');
    pickFence(doc, 'fence-a');
    assert(doc.querySelector('[data-fence=iconAlign]').value === 'left', 'Left icon alignment not shown');
    assert(doc.querySelector('[data-fence=iconAlign] [value=right]'), 'Right icon alignment missing');
    assert(doc.getElementById('fenceTransparentOnHover').hidden, 'Stay-transparent switch offered for a fence that is not fully transparent');
    change(doc, 'fenceIconAlign', 'center'); await settle();
    assert(messages().at(-1).id === 'fence-a' && messages().at(-1).prop === 'iconAlign' && messages().at(-1).value === 'center', 'Icon alignment not posted');
  });
  await test('应用到所有栅栏 gives one group of options to the other fences, leaves the desktop-like 「桌面」 alone, and 撤销 sets them back', async () => {
    doc = await reset();
    doc.querySelector('[data-page=fences]').click();
    const batches = () => frame.contentWindow.testMessages.filter(m => m.type === 'setFences');
    const fence = id => current().fences.find(f => f.id === id);
    pickFence(doc, 'portal'); await settle();
    assert(!doc.getElementById('fenceLooksAll').hidden && !doc.getElementById('fenceLayoutAll').hidden, 'Apply-to-all cards hidden with other fences there');
    doc.getElementById('fenceLayoutAllBtn').click(); await settle();
    const layout = batches().at(-1);
    assert(layout && layout.what === 'apply_to_all', 'No batch posted: ' + JSON.stringify(layout));
    assert(!layout.changes.some(c => c.id === 'inbox'), 'The desktop-like 「桌面」 took the layout');
    assert(!layout.changes.some(c => !['layout', 'sort', 'sortOrder', 'foldersFirst', 'iconSize', 'spacingPx', 'labelLines', 'iconAlign'].includes(c.prop)), 'A prop outside 布局 was sent: ' + layout.changes.map(c => c.prop).join());
    // fence-b was sorted by date. Its new 排序方式 comes with a 排序方向, although both fences have 升序.
    assert(layout.changes.filter(c => c.id === 'fence-b').map(c => c.prop).join().includes('sort,sortOrder') && fence('fence-b').sort === 'manual' && fence('fence-b').sortOrder === 'ascending', 'The direction was not sent with the order: ' + JSON.stringify(layout.changes));
    for (const id of ['fence-a', 'fence-b']) assert(fence(id).iconAlign === 'center' && fence(id).iconSize === 32 && fence(id).spacingPx === -12 && fence(id).labelLines === 0, id + ' did not take the layout: ' + JSON.stringify(fence(id)));
    assert(fence('fence-a').opacity === 'default' && fence('fence-a').tint === null, 'The layout button changed the looks');
    assert(doc.getElementById('toastText').textContent === '已用到其他 2 个栅栏' && !doc.getElementById('toastUndo').hidden, 'Notice: ' + doc.getElementById('toastText').textContent);
    doc.getElementById('toastUndo').click(); await settle();
    assert(batches().at(-1).what === 'apply_to_all_undo', 'Undo not posted');
    assert(fence('fence-a').iconAlign === 'left' && fence('fence-a').iconSize === 48 && fence('fence-b').iconSize === 96 && fence('fence-b').layout === 'list' && fence('fence-b').sort === 'date' && fence('fence-b').sortOrder === 'ascending', 'Undo did not set each fence back: ' + JSON.stringify([fence('fence-a'), fence('fence-b')]));
    // 外观: the tint goes before the title colour that follows it.
    doc.getElementById('fenceLooksAllBtn').click(); await settle();
    const looks = batches().at(-1);
    const props = looks.changes.filter(c => c.id === 'fence-a').map(c => c.prop);
    assert(props.indexOf('tint') < props.indexOf('titleColor') && props.includes('opacity'), 'Looks: ' + props.join());
    assert(fence('fence-a').tint === '123456' && fence('fence-a').titleColor === 'ABCDEF' && fence('fence-a').opacity === 'clear', 'fence-a did not take the looks');
    assert(fence('inbox').opacity === 'solid', 'The desktop-like 「桌面」 took the looks');
    doc.getElementById('fenceLooksAllBtn').click(); await settle();
    assert(doc.getElementById('toastText').textContent === '其他栅栏已经和它一样' && doc.getElementById('toastUndo').hidden, 'Nothing left to change, notice: ' + doc.getElementById('toastText').textContent);
    pickFence(doc, 'inbox'); await settle();
    assert(doc.getElementById('fenceLooksAll').hidden && doc.getElementById('fenceLayoutAll').hidden, 'Offered for 「桌面」 arranged like the desktop');
  });
  await test('新栅栏也用这些设置 keeps one fence\'s look and layout for new fences, says which, and 恢复默认 takes it back', async () => {
    doc = await reset();
    doc.querySelector('[data-page=fences]').click();
    const row = doc.getElementById('fenceNew'), use = doc.getElementById('fenceNewUse'), clear = doc.getElementById('fenceNewClear');
    const says = () => row.querySelector('.s').textContent;
    const sent = () => frame.contentWindow.testMessages.filter(m => m.type === 'setNewFences' || m.type === 'setFences');
    pickFence(doc, 'fence-a'); await settle();
    const name = current().fences.find(f => f.id === 'fence-a').title;
    assert(!row.hidden && !use.hidden && use.textContent === '用于新栅栏' && clear.hidden && says().includes('已有的栅栏不变'), 'Nothing kept yet: ' + row.textContent);
    use.click(); await settle();
    assert(sent().length === 1 && sent()[0].id === 'fence-a', 'Posted: ' + JSON.stringify(sent()));
    assert(use.hidden && !clear.hidden && says() === '以后新建的栅栏和这个栅栏的外观、布局一样', 'Kept from this fence: ' + row.textContent);
    // Another fence says whose settings they are and can take their place.
    pickFence(doc, 'portal'); await settle();
    assert(!use.hidden && use.textContent === '改用这些设置' && !clear.hidden && says() === `以后新建的栅栏用的是从“${name}”保存的外观和布局`, 'On another fence: ' + row.textContent);
    // The fence they came from, changed since: what is kept does not follow it.
    pickFence(doc, 'fence-a'); await settle();
    change(doc, 'fenceOpacity', 'clear'); await settle();
    assert(!use.hidden && says().includes(name), 'Changed since: ' + row.textContent);
    clear.click(); await settle();
    assert(sent().length === 2 && sent()[1].id === null && clear.hidden && use.textContent === '用于新栅栏', '恢复默认: ' + JSON.stringify(sent()) + row.textContent);
    pickFence(doc, 'inbox'); await settle();
    assert(row.hidden, 'Offered for 「桌面」 arranged like the desktop');
  });
  await test('菜单颜色 offers 跟随颜色模式, 浅色 and 深色 and posts the choice', async () => {
    doc = await reset();
    const sel = doc.querySelector('[data-bind=menuColor]');
    assert([...sel.options].map(o => o.value).join() === 'followMode,light,dark', 'Options: ' + [...sel.options].map(o => o.value).join());
    assert(sel.value === 'followMode', 'Default not shown: ' + sel.value);
    sel.value = 'light'; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle();
    const patch = frame.contentWindow.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    assert(patch && patch.settings.menuColor === 'light', 'Not posted: ' + JSON.stringify(patch && patch.settings.menuColor));
  });
  await test('菜单样式 offers 紧凑 (the default) and Windows 11, says behind its info mark what they are, posts the choice, and is off with the reason where the menus are compact anyway', async () => {
    doc = await reset();
    const sel = doc.querySelector('[data-bind=menuStyle]'), card = doc.getElementById('menuStyleCard'), note = card.querySelector('.s'), mark = card.querySelector('.info');
    const info = '右键菜单和托盘菜单的样式。“紧凑”是 Windows 的经典样子；“Windows 11”的行更高，高亮带圆角，图标菜单里的剪切、复制、重命名和删除是一排按钮';
    assert([...sel.options].map(o => o.value + '=' + o.textContent).join() === 'compact=紧凑,windows11=Windows 11', 'Options: ' + [...sel.options].map(o => o.value + '=' + o.textContent).join());
    assert(sel.value === 'compact' && !sel.disabled && !card.classList.contains('disabled'), 'Default not shown, or off: ' + sel.value);
    assert(card.previousElementSibling.querySelector('[data-bind=menuColor]'), 'Not right under 菜单颜色');
    assert(mark && mark.offsetWidth && !note.offsetHeight && note.textContent === info, 'The explanation is not behind an info mark: ' + note.textContent);
    const plain = doc.querySelector('[data-bind=theme]').closest('.card');
    assert(card.offsetHeight === plain.offsetHeight, 'Not as tall as a row without a line (颜色模式): ' + card.offsetHeight + ' / ' + plain.offsetHeight);
    sel.value = 'windows11'; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle();
    const patch = frame.contentWindow.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    assert(patch && patch.settings.menuStyle === 'windows11', 'Not posted: ' + JSON.stringify(patch && patch.settings.menuStyle));
    for (const [why, says] of [['windows10', 'Windows 10 的菜单都是紧凑样式'], ['highContrast', '高对比度主题下，菜单都是紧凑样式'], ['env', '设置了环境变量 PECOFENCE_CLASSIC_MENUS，菜单都是紧凑样式']]) {
      current().menuStyleForced = why; frame.contentWindow.testRefresh(); await settle();
      assert(sel.disabled && card.classList.contains('disabled') && note.offsetHeight && !mark.offsetWidth && note.textContent === says, why + ': disabled ' + sel.disabled + ', line: ' + note.textContent);
    }
    current().menuStyleForced = null; frame.contentWindow.testRefresh(); await settle();
    assert(!sel.disabled && !card.classList.contains('disabled') && !note.offsetHeight && mark.offsetWidth && note.textContent === info, 'Not on again: ' + note.textContent);
  });
  await test('图标名称字号 has the four steps of 标题字号 right under 字体, posts the choice, and 字号 finds it (feedback #239, #391)', async () => {
    doc = await reset();
    const sel = doc.querySelector('[data-bind=labelSize]'), card = sel.closest('.card');
    assert([...sel.options].map(o => o.value + '=' + o.textContent).join() === 'small=小,normal=标准,large=大,extraLarge=特大', 'Options: ' + [...sel.options].map(o => o.value + '=' + o.textContent).join());
    assert(sel.value === 'normal' && card.previousElementSibling.querySelector('#fontFamily'), 'Default not shown, or not right under 字体: ' + sel.value);
    sel.value = 'large'; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle();
    const patch = frame.contentWindow.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    assert(patch && patch.settings.labelSize === 'large', 'Not posted: ' + JSON.stringify(patch && patch.settings.labelSize));
    const box = doc.getElementById('settingsSearch');
    box.value = '字体大小'; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
    assert(doc.getElementById('settingsSearchList').textContent.includes('图标名称字号'), 'Not found by 字体大小: ' + doc.getElementById('settingsSearchList').textContent);
  });
  await test('字体 lists 默认 and the installed families, each in its face, and posts the choice (feedback #208)', async () => {
    doc = await reset();
    const sel = doc.getElementById('fontFamily');
    assert([...sel.options].map(o => o.value).join() === ',Arial,Malgun Gothic,微软雅黑', 'Options: ' + [...sel.options].map(o => o.value).join());
    assert(sel.value === '' && sel.options[0].text === '默认', 'Default not shown: ' + sel.value);
    assert(sel.options[2].style.fontFamily.includes('Malgun Gothic'), 'A family is not shown in its own face');
    // The language changes while the page is open: 默认 follows it (the release test of 0.5.1).
    change(doc, 'language', 'en'); await settle();
    assert(sel.options[0].text === 'Default', '默认 kept its old language: ' + sel.options[0].text);
    change(doc, 'language', 'zh-CN'); await settle();
    assert(sel.options[0].text === '默认', '默认 did not come back: ' + sel.options[0].text);
    const pick = async value => {
      sel.value = value; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle();
      return frame.contentWindow.testMessages.filter(m => m.type === 'patchSettings').at(-1);
    };
    let patch = await pick('Malgun Gothic');
    assert(patch && patch.settings.font === 'Malgun Gothic', 'Not posted: ' + JSON.stringify(patch && patch.settings.font));
    patch = await pick('');
    assert(patch && patch.settings.font === null, '默认 did not post null: ' + JSON.stringify(patch && patch.settings.font));
  });
  await test('在哪个虚拟桌面显示 lists the desktops, shows the choice and posts it; none for the inbox or one desktop', async () => {
    doc.querySelector('[data-page=fences]').click();
    const messages = () => frame.contentWindow.testMessages.filter(m => m.type === 'setFence' && m.prop === 'virtualDesktops');
    pickFence(doc, 'fence-a');
    const card = doc.getElementById('fenceVdCard'), sel = doc.getElementById('fenceVd');
    assert(card.style.display !== 'none', 'Card hidden with two desktops');
    const names = [...sel.options].map(o => o.textContent).join('|');
    assert(names === '所有虚拟桌面|Work（当前）|Games', 'Options: ' + names);
    assert(sel.value === '{B}', 'The desktop the fence is on is not chosen: ' + sel.value);
    change(doc, 'fenceVd', ''); await settle();
    assert(messages().at(-1).id === 'fence-a' && messages().at(-1).value === 'all', '所有虚拟桌面 not posted as all');
    assert(doc.getElementById('fenceVd').value === '', 'Every desktop not shown after the refresh');
    change(doc, 'fenceVd', '{A}'); await settle();
    assert(messages().at(-1).value === '{A}' && doc.getElementById('fenceVd').value === '{A}', 'A desktop not posted or not shown');
    pickFence(doc, 'inbox');
    assert(doc.getElementById('fenceVdCard').style.display === 'none', 'The inbox offers a choice');
    const tabbed = current().fences.find(f => f.id === 'fence-b');
    tabbed.inboxWindow = true;
    pickFence(doc, 'fence-b');
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.getElementById('fenceVdCard').style.display === 'none', 'A tab in a window with the inbox offers a choice');
    delete tabbed.inboxWindow;
    const desktops = current().virtualDesktops;
    current().virtualDesktops = [];
    pickFence(doc, 'fence-b');
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.getElementById('fenceVdCard').style.display === 'none', 'Card shown with one desktop');
    current().virtualDesktops = desktops;
    pickFence(doc, 'fence-a');
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.getElementById('fenceVdCard').style.display !== 'none', 'A bound fence lost its card');
  });
  await test('每个虚拟桌面各用一套栅栏 is posted from the General page', async () => {
    doc.querySelector('[data-page=general]').click();
    const toggle = doc.querySelector('[data-bind=perDesktopFences]');
    assert(toggle && !toggle.classList.contains('on'), 'Switch missing or on by default');
    toggle.click(); await settle();
    assert(current().settings.perDesktopFences === true, 'Turning it on was not posted');
    toggle.click(); await settle();
    assert(current().settings.perDesktopFences === false, 'Turning it off was not posted');
  });
  await test('Icon labels grey out with a reason where no icons show, and stay live on a desktop-arranged inbox', async () => {
    doc.querySelector('[data-page=fences]').click();
    const card = doc.getElementById('fenceNameLines'), select = doc.getElementById('fenceLabelLines');
    const note = () => card.querySelector('.s').textContent, greyed = () => card.classList.contains('disabled') && select.disabled;
    const inbox = current().fences.find(f => f.id === 'inbox');
    pickFence(doc, 'fence-b');
    assert(card.style.display === '' && greyed() && note() === '只用于图标视图', 'List fence: labels card not greyed with its reason: ' + note());
    pickFence(doc, 'inbox');
    assert(!greyed() && !card.classList.contains('disabled') && note() === '不显示时只显示图标，鼠标悬停在图标上可以看到名称', 'Icons fence: labels card greyed');
    // Arranged like the desktop, the inbox shows icons whatever its own view.
    inbox.layout = 'details'; frame.contentWindow.testRefresh();
    assert(!card.classList.contains('disabled') && !select.disabled, 'Desktop-arranged inbox: labels card greyed');
    inbox.freePlacement = true; frame.contentWindow.testRefresh();
    assert(doc.querySelector('[data-fence=freePlacement]').classList.contains('on'), 'Free placement state not shown');
    inbox.desktopLayout = false; frame.contentWindow.testRefresh();
    assert(greyed() && note() === '只用于图标视图', 'Details inbox: labels card not greyed');
    // 自由摆放 is part of 像桌面一样排列: no card while that is off.
    assert(doc.getElementById('fenceFreePlacement').hidden, 'Free placement offered while the inbox is not arranged');
    // A 「桌面」 with tabs stays a fence and shows its own view.
    inbox.desktopLayout = true; inbox.tabbed = true; frame.contentWindow.testRefresh();
    assert(greyed(), 'Tabbed inbox in details: labels card not greyed');
    assert(doc.getElementById('fenceFreePlacement').hidden, 'Free placement offered for a tabbed inbox');
    delete inbox.tabbed; delete inbox.freePlacement; inbox.layout = 'icons'; frame.contentWindow.testRefresh();
    assert(!greyed(), 'Labels card stays greyed after the inbox shows icons again');
    pickFence(doc, 'fence-a');
  });
  // A pointer drag on a slider: pointerdown, then one input event per position. `move`
  // alone continues a drag already under way.
  const move = (id, ...values) => {
    const input = doc.getElementById(id);
    for (const value of values) {
      input.value = value;
      input.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true }));
    }
    return input;
  };
  const slide = (id, ...values) => {
    doc.getElementById(id).dispatchEvent(new frame.contentWindow.PointerEvent('pointerdown', { bubbles: true }));
    return move(id, ...values);
  };
  // Chromium sends change after the release only when the value moved; `change: false`
  // leaves it out.
  const release = (id, { change = true } = {}) => {
    const input = doc.getElementById(id), win = frame.contentWindow;
    input.dispatchEvent(new win.PointerEvent('pointerup', { bubbles: true }));
    if (change) input.dispatchEvent(new win.Event('change', { bubbles: true }));
  };
  const keyOn = (id, type, key) => doc.getElementById(id).dispatchEvent(new frame.contentWindow.KeyboardEvent(type, { key, bubbles: true, cancelable: true }));
  const tap = (id, key) => { keyOn(id, 'keydown', key); keyOn(id, 'keyup', key); };
  const track = id => doc.getElementById(id).closest('.slider-track');
  const bubble = id => track(id).querySelector('.slider-bubble');
  const ticks = id => [...track(id).querySelectorAll('.slider-ticks > span')];
  const tickAt = id => ticks(id).map(s => parseFloat(s.style.left).toFixed(1)).join();
  const onTick = id => ticks(id).filter(s => s.classList.contains('on')).map(s => s.textContent).join();
  await test('栅栏圆角 has four sizes and 自定义 with a slider right under 主题风格, 中 (8 px) chosen, and the pictures of the styles follow it (GitHub #310)', async () => {
    doc = await reset();
    const win = frame.contentWindow, sel = doc.querySelector('[data-bind=fenceCorners]'), card = sel.closest('.card');
    const list = () => [...sel.options].map(o => o.value + '=' + o.textContent).join();
    const radii = () => [...new Set([...doc.querySelectorAll('.tile .mini-fence')].map(f => win.getComputedStyle(f).borderTopLeftRadius))].join();
    const posted = () => win.testMessages.filter(m => m.type === 'patchSettings').at(-1)?.settings.fenceCorners;
    const pick = async v => { sel.value = v; sel.dispatchEvent(new win.Event('change', { bubbles: true })); await settle(); };
    const store = async v => { current().settings.fenceCorners = v; win.testRefresh(); await settle(); };
    const own = doc.getElementById('cornerSizeCard'), now = () => doc.getElementById('cornerSizeNow').textContent;
    assert(list() === 'followTheme=跟随主题,0=直角,4=小,8=中,16=大,custom=自定义', 'Options: ' + list());
    assert(own.hidden, 'The slider shows without 自定义');
    assert(sel.value === '8' && radii() === '8px', 'By default: ' + sel.value + ', pictures ' + radii());
    assert(card.querySelector('.t').textContent === '栅栏圆角' && card.parentElement.previousElementSibling.querySelector('#themeStyleTitle'), 'Not right under 主题风格');
    await pick('16');
    assert(posted() === 16 && radii() === '16px', 'Picked 16: posted ' + posted() + ', pictures ' + radii());
    await pick('0');
    assert(posted() === 0 && radii() === '0px', 'Picked 0: posted ' + posted() + ', pictures ' + radii());
    await pick('followTheme');
    assert(posted() === 'followTheme' && radii() === '8px,16px,6px,22px,12px,14px', 'Back at the themes: posted ' + posted() + ', pictures ' + radii());
    // 自定义 starts at the corner of the chosen style (Fluent), and its slider sends while it is dragged.
    await pick('custom');
    assert(!own.hidden && posted() === 8 && now() === '8 px' && sel.value === 'custom', '自定义 out of 跟随主题: posted ' + posted() + ', ' + now() + ', list ' + sel.value);
    assert(ticks('cornerSize').map(s => s.textContent).join() === '0,4,8,16,28' && bubble('cornerSize').textContent === '8 px中', 'Ticks ' + ticks('cornerSize').map(s => s.textContent) + ', bubble ' + bubble('cornerSize').textContent);
    slide('cornerSize', '21.4'); await settle();
    assert(posted() === 22 && now() === '22 px' && radii() === '22px', 'While dragged to 21.4: posted ' + posted() + ', ' + now() + ', pictures ' + radii());
    move('cornerSize', '16.3'); release('cornerSize'); await settle();
    assert(posted() === 16 && sel.value === 'custom' && !own.hidden, 'Let go at 16: posted ' + posted() + ', list ' + sel.value);
    // The host answers with its state: 自定义 stays although 16 is 大 in the list.
    await store(16);
    assert(sel.value === 'custom' && !own.hidden, 'After the answer the list says ' + sel.value);
    tap('cornerSize', 'ArrowRight'); await settle();
    assert(posted() === 18 && now() === '18 px', 'One key further: posted ' + posted());
    await pick('4');
    assert(posted() === 4 && own.hidden, '小 after 自定义: posted ' + posted());
    await store('square');
    assert(sel.value === '0' && radii() === '0px', 'The word square shows as ' + sel.value + ', pictures ' + radii());
    // A number from the command line that has no name shows as 自定义.
    await store(5);
    assert(sel.value === 'custom' && !own.hidden && now() === '5 px' && radii() === '5px', '5 shows as ' + sel.value + ', ' + now());
    await store(8);
    assert(sel.value === '8' && own.hidden, '8 shows as ' + sel.value);
    // The page opened with a size of one's own: its slider stays too while it is dragged over 16.
    await store(12);
    slide('cornerSize', '16'); await settle(); await store(16);
    assert(posted() === 16 && sel.value === 'custom' && !own.hidden, 'Dragged from 12 to 16: posted ' + posted() + ', list ' + sel.value);
    release('cornerSize');
    doc = await reset();
  });
  await test('Icon sizes can be read and typed beside the sliders', async () => {
    doc = await reset();
    const win = frame.contentWindow, box = doc.getElementById('iconSizeValue');
    const type = (el, v) => { el.focus(); el.value = v; el.dispatchEvent(new win.Event('input')); };
    const saves = () => win.testMessages.filter(m => m.type === 'patchSettings').length;
    const before = saves();
    assert(box.value === '48' && box.getAttribute('aria-labelledby') === doc.getElementById('iconSize').getAttribute('aria-labelledby'), 'Missing value or label');
    type(box, '2'); win.testRefresh();
    assert(box.value === '2' && saves() === before, 'Refresh replaced a partial entry');
    type(box, '42'); keyOn('iconSizeValue', 'keydown', 'Enter'); await settle();
    assert(box.value === '42' && current().settings.iconSize === 42 && saves() === before + 1, 'The size is not the one typed, or it was saved twice');
    assert(doc.activeElement === box && doc.getElementById('iconSize').value === '42', 'Enter took the keyboard out of the box, or the slider stands elsewhere');
    box.blur();
    assert(saves() === before + 1, 'Leaving the box saved it again');
    type(box, '96'); keyOn('iconSizeValue', 'keydown', 'Escape');
    assert(box.value === '42' && doc.activeElement === box, 'Esc did not bring the size back');
    type(box, ''); box.blur();
    assert(box.value === '42' && saves() === before + 1, 'Cancelled or empty entry was saved');
    // One pixel with the keys of the box, and the slider goes on from there to its own steps.
    box.focus(); box.stepUp(); box.dispatchEvent(new win.Event('input')); keyOn('iconSizeValue', 'keydown', 'Enter'); await settle();
    assert(box.value === '43' && current().settings.iconSize === 43, 'The box does not count by one');
    tap('iconSize', 'ArrowRight');
    assert(box.value === '44', 'The slider goes from 43 to ' + box.value);
    type(box, '42'); box.blur(); tap('iconSize', 'ArrowLeft');
    assert(box.value === '40', 'The slider goes from 42 to ' + box.value);
    type(box, '80');
    slide('iconSize', '120'); box.blur(); release('iconSize'); await settle();
    assert(box.value === '120' && current().settings.iconSize === 120, 'Pending entry overrode a track click');
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const size = doc.getElementById('fenceIconSizeValue');
    type(size, '160'); size.blur(); await settle();
    const sent = win.testMessages.filter(m => m.type === 'setFence' && m.prop === 'iconSize');
    assert(sent.length === 1 && sent[0].id === 'fence-a' && sent[0].value === 128 && size.value === '128', 'Fence size was not clamped and saved once');
    doc = await reset();
  });
  await test('Icon size sliders cover 24 to 128 px, snap to the menu sizes and label them', async () => {
    doc.querySelector('[data-page=general]').click();
    const input = doc.getElementById('iconSize'), preview = doc.getElementById('desktopPreview');
    assert(input.type === 'range' && input.min === '24' && input.max === '128', 'Default icon size is not a 24-128 slider');
    assert(tickAt('iconSize') === [32, 48, 64, 96].map(v => ((v - 24) / 104 * 100).toFixed(1)).join(), 'Ticks not at the menu sizes: ' + tickAt('iconSize'));
    assert(ticks('iconSize').map(s => s.textContent).join() === '小,中,较大,大', 'Ticks not labelled: ' + ticks('iconSize').map(s => s.textContent));
    assert(input.value === '48' && onTick('iconSize') === '中', 'Current tick not marked: ' + onTick('iconSize'));
    assert(input.getAttribute('aria-valuetext') === '中等图标 · 48 px', 'Preset name not announced: ' + input.getAttribute('aria-valuetext'));
    const patches = () => frame.contentWindow.testMessages.filter(m => m.type === 'patchSettings').length;
    const before = patches();
    // Closer than 4 px to a tick lands on it; elsewhere the thumb takes the nearest step of 4.
    for (const [raw, value] of [['30', 32], ['35.5', 32], ['28.5', 32], ['27.5', 28], ['37', 36], ['41', 40], ['44.5', 48], ['99', 96], ['100', 100], ['126.9', 128]]) {
      slide('iconSize', raw);
      assert(Number(input.value) === value, `${raw} should land on ${value}, got ${input.value}`);
    }
    assert(bubble('iconSize').textContent === '128 px' && input.getAttribute('aria-valuetext') === '128 px' && onTick('iconSize') === '', 'Bubble not updated while dragging: ' + bubble('iconSize').textContent);
    assert(preview.style.getPropertyValue('--preview-icon-size') === '40px', 'Preview did not follow the drag');
    assert(patches() === before, 'The default size was saved while dragging');
    slide('iconSize', '37');
    release('iconSize');
    await settle();
    assert(patches() === before + 1 && current().settings.iconSize === 36, 'The released value was not saved once');
    assert(input.value === '36' && bubble('iconSize').textContent === '36 px', 'Value lost on the host refresh');
    assert(preview.style.getPropertyValue('--preview-icon-size') === '22px', 'Preview not scaled between the menu sizes');
    // Keys move by one step, skip the snap and save on key-up.
    keyOn('iconSize', 'keydown', 'ArrowLeft');
    assert(input.value === '32' && patches() === before + 1, 'A held key saved before its release');
    keyOn('iconSize', 'keyup', 'ArrowLeft');
    assert(current().settings.iconSize === 32 && patches() === before + 2, 'Key-up did not save the size');
    tap('iconSize', 'ArrowRight');
    assert(current().settings.iconSize === 36 && input.value === '36', 'Arrow key snapped back to the tick');
    tap('iconSize', 'End');
    assert(current().settings.iconSize === 128, 'End did not reach the largest size');
    // 48 was on the drag's way: the host's value shows once its echoes can no longer arrive.
    current().settings.iconSize = 48;
    frame.contentWindow.testRefresh();
    assert(input.value === '128', 'An echo of a passed value moved the thumb');
    await new Promise(resolve => setTimeout(resolve, 600));
    frame.contentWindow.testRefresh();
    assert(input.value === '48', 'Host value not shown');
  });
  await test('A dragged slider shows its value in a bubble over the thumb', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const input = doc.getElementById('fenceIconSize'), tip = bubble('fenceIconSize');
    assert(!track('fenceIconSize').classList.contains('live') && tip.getAttribute('aria-hidden') === 'true', 'Bubble shown at rest');
    slide('fenceIconSize', '52');
    assert(track('fenceIconSize').classList.contains('live'), 'Bubble not shown during the drag');
    assert(tip.textContent === '52 px' && !tip.querySelector('small'), 'Bubble text off a preset: ' + tip.textContent);
    move('fenceIconSize', '47');
    assert(tip.querySelector('b').textContent === '48 px' && tip.querySelector('small').textContent === '中等图标', 'Bubble text on a preset: ' + tip.textContent);
    const thumbX = 10 + (input.getBoundingClientRect().width - 20) * (48 - 24) / 104;
    const tipX = tip.getBoundingClientRect().left + tip.getBoundingClientRect().width / 2 - input.getBoundingClientRect().left;
    assert(Math.abs(tipX - thumbX) < 1 && tip.getBoundingClientRect().bottom <= input.getBoundingClientRect().top + 8, `Bubble not over the thumb: ${tipX} vs ${thumbX}`);
    release('fenceIconSize');
    await settle();
    assert(!track('fenceIconSize').classList.contains('live'), 'Bubble stays after the release');
    pickFence(doc, 'fence-b');
    slide('fenceSpacing', '1');
    assert(bubble('fenceSpacing').querySelector('b').textContent === '0 px' && bubble('fenceSpacing').querySelector('small').textContent === '标准', 'Spacing bubble: ' + bubble('fenceSpacing').textContent);
    release('fenceSpacing');
    await settle();
    // The bubble and the thumb follow the theme.
    const styleOf = el => frame.contentWindow.getComputedStyle(el);
    const dark = [styleOf(tip).backgroundColor, styleOf(input).getPropertyValue('--thumb').trim()];
    doc.documentElement.classList.add('light');
    const light = [styleOf(tip).backgroundColor, styleOf(input).getPropertyValue('--thumb').trim()];
    doc.documentElement.classList.remove('light');
    assert(dark.join() === 'rgb(44, 44, 44),#454545' && light.join() === 'rgb(249, 249, 249),#ffffff', `Bubble or thumb ignores the theme: ${dark} | ${light}`);
    await new Promise(resolve => setTimeout(resolve, 600));
    current().fences.find(f => f.id === 'fence-b').spacingPx = 16;
    pickFence(doc, 'fence-a');
    current().fences.find(f => f.id === 'fence-a').iconSize = 48;
    frame.contentWindow.testRefresh();
  });
  await test('Fence sliders send live ticks at most ten times a second, then the release without the flag', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const fence = id => current().fences.find(f => f.id === id);
    fence('fence-a').iconSize = 48;
    frame.contentWindow.testRefresh();
    const sent = () => frame.contentWindow.testMessages.filter(m => m.type === 'setFence' && m.prop === 'iconSize');
    let before = sent().length;
    const input = slide('fenceIconSize', '52', '56', '61');
    assert(sent().length === before, 'Every input event posted at once');
    await settle();
    assert(sent().length === before + 1 && sent().at(-1).value === 64 && sent().at(-1).id === 'fence-a' && sent().at(-1).live === true, 'The latest position was not posted once as a live tick: ' + JSON.stringify(sent().slice(before)));
    slide('fenceIconSize', '69');
    // A host state from the earlier position must not move a held thumb.
    frame.contentWindow.testRefresh();
    assert(input.value === '68' && bubble('fenceIconSize').textContent === '68 px', 'Host refresh moved the thumb during a drag');
    release('fenceIconSize');
    assert(sent().length === before + 2 && sent().at(-1).value === 68 && !('live' in sent().at(-1)), 'The release was not posted at once without the live flag: ' + JSON.stringify(sent().slice(before)));
    await settle();
    assert(sent().length === before + 2, 'A throttled post fired after the release');
    fence('fence-a').iconSize = 64;
    frame.contentWindow.testRefresh();
    assert(input.value === '68', 'A late host echo of a value passed on the way moved the thumb');
    fence('fence-a').iconSize = 68;
    frame.contentWindow.testRefresh();
    // A held arrow key repeats: one post for the whole run, at its release.
    before = sent().length;
    for (let i = 0; i < 3; i++) keyOn('fenceIconSize', 'keydown', 'ArrowRight');
    assert(input.value === '80' && sent().length === before, 'Key repeats posted past the throttle');
    keyOn('fenceIconSize', 'keyup', 'ArrowRight');
    assert(sent().length === before + 1 && sent().at(-1).value === 80 && !sent().at(-1).live, 'Key-up did not post the size: ' + JSON.stringify(sent().slice(before)));
    await settle();
    // A drag back to its start gets no change event: the release still sends the start value,
    // so the host snaps the live ticks away.
    await new Promise(resolve => setTimeout(resolve, 600));
    before = sent().length;
    slide('fenceIconSize', '100', '120');
    await settle();
    assert(sent().at(-1).value === 120 && sent().at(-1).live, 'Drag not posted');
    slide('fenceIconSize', '81');
    release('fenceIconSize', { change: false });
    assert(sent().length === before + 2 && sent().at(-1).value === 80 && !sent().at(-1).live, 'Releasing on the start value did not post it: ' + JSON.stringify(sent().slice(before)));
    await settle();
    fence('fence-a').iconSize = 120;
    frame.contentWindow.testRefresh();
    assert(input.value === '80', 'A late echo moved the thumb after a drag back to its start');
    fence('fence-a').iconSize = 80;
    frame.contentWindow.testRefresh();
    // A drag that never left its start sends nothing.
    before = sent().length;
    slide('fenceIconSize', '81');
    release('fenceIconSize', { change: false });
    await settle();
    assert(sent().length === before, 'A drag that did not move posted');
    // Another fence shows its own size at once.
    pickFence(doc, 'portal');
    assert(input.value === '32' && onTick('fenceIconSize') === '小', 'Portal size not shown: ' + input.value);
    pickFence(doc, 'fence-a');
    assert(input.value === '80', 'Fence size not shown after switching back: ' + input.value);
    // A fence switch in the middle of a drag drops the drag instead of resizing the new fence.
    before = sent().length;
    slide('fenceIconSize', '100');
    pickFence(doc, 'portal');
    move('fenceIconSize', '110');
    release('fenceIconSize');
    await settle();
    assert(input.value === '32' && sent().length === before, 'The rest of the drag resized another fence: ' + JSON.stringify(sent().slice(before)));
    pickFence(doc, 'fence-a');
    // One whose live ticks already resized the old fence sends that fence its release first.
    await new Promise(resolve => setTimeout(resolve, 600));
    before = sent().length;
    slide('fenceIconSize', '100');
    await settle();
    pickFence(doc, 'portal');
    move('fenceIconSize', '110');
    release('fenceIconSize');
    await settle();
    const tail = sent().slice(before).map(m => [m.id, m.value, !!m.live].join());
    assert(tail.join(' | ') === 'fence-a,100,true | fence-a,100,false' && input.value === '32', 'The old fence did not get its release: ' + tail.join(' | '));
    pickFence(doc, 'fence-a');
    fence('fence-a').iconSize = 48;
    frame.contentWindow.testRefresh();
  });
  await test('The icon spacing slider covers -12 to +32 px in steps of 4 and labels the presets', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-b');
    const input = doc.getElementById('fenceSpacing');
    const spacingSent = () => frame.contentWindow.testMessages.filter(m => m.type === 'setFence' && m.prop === 'spacingPx');
    const start = spacingSent().length;
    assert(input.type === 'range' && input.min === '-12' && input.max === '32', 'Icon spacing is not a -12 to 32 slider');
    assert(tickAt('fenceSpacing') === [-12, 0, 16].map(v => ((v + 12) / 44 * 100).toFixed(1)).join(), 'Ticks not at the presets: ' + tickAt('fenceSpacing'));
    assert(ticks('fenceSpacing').map(s => s.textContent).join() === '紧凑,标准,宽松', 'Presets not labelled');
    assert(input.closest('.card').querySelector('.s').textContent === '图标之间的距离，以“标准”为基准', 'Spacing help line missing');
    assert(input.value === '16' && onTick('fenceSpacing') === '宽松', 'Loose not shown: ' + onTick('fenceSpacing'));
    assert(input.getAttribute('aria-valuetext') === '宽松 · +16 px', 'Preset name not announced: ' + input.getAttribute('aria-valuetext'));
    // The thumb takes the nearest step of 4, so every preset is a stop of its own.
    for (const [raw, value] of [['-10.5', -12], ['1.9', 0], ['-1.9', 0], ['14.1', 16], ['13.9', 12], ['2.1', 4], ['9.9', 8], ['31', 32]]) {
      slide('fenceSpacing', raw);
      assert(Number(input.value) === value, `${raw} should land on ${value}, got ${input.value}`);
    }
    assert(bubble('fenceSpacing').textContent === '+32 px' && input.getAttribute('aria-valuetext') === '+32 px', 'Bubble not updated while dragging: ' + bubble('fenceSpacing').textContent);
    await settle();
    slide('fenceSpacing', '-11');
    assert(input.getAttribute('aria-valuetext') === '紧凑 · −12 px' && onTick('fenceSpacing') === '紧凑', 'Compact not shown');
    release('fenceSpacing');
    await settle();
    const sent = spacingSent().slice(start);
    assert(sent.at(-1).id === 'fence-b' && sent.at(-1).value === -12 && !sent.at(-1).live, 'Released value not posted: ' + JSON.stringify(sent.at(-1)));
    assert(sent.length > 1 && sent.slice(0, -1).every(m => m.live === true), 'A tick before the release was not live: ' + JSON.stringify(sent));
    assert(current().fences.find(f => f.id === 'fence-b').spacing === 'compact' && input.value === '-12', 'Value lost on the host refresh');
    tap('fenceSpacing', 'ArrowRight');
    tap('fenceSpacing', 'ArrowRight');
    tap('fenceSpacing', 'ArrowRight');
    assert(spacingSent().at(-1).value === 0 && input.value === '0', 'Arrow keys did not step by 4');
    await new Promise(resolve => setTimeout(resolve, 600));
    current().fences.find(f => f.id === 'fence-b').spacingPx = 16;
    pickFence(doc, 'fence-a');
  });
  await test('A dragged slider keeps its row still and its tick labels apart in every window width and language', async () => {
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    for (const language of ['en', 'ja', 'zh-TW', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it', 'tr', 'pl']) {
      change(doc, 'language', language); await settle();
      for (const [id, values] of [['fenceIconSize', ['52', '128', '24', '48']], ['fenceSpacing', ['4', '-12', '32', '0']]]) {
        const input = doc.getElementById(id), card = input.closest('.card');
        for (const width of [704, 960]) {
          frame.style.width = width + 'px';
          await settle();
          const at = [];
          for (const value of values) {
            slide(id, value);
            at.push([card.getBoundingClientRect().height, input.getBoundingClientRect().left, input.getBoundingClientRect().width].join());
          }
          release(id);
          await settle();
          assert(new Set(at).size === 1, `${id} row moved during a drag at ${width}px: ${at.join(' | ')}`);
          // Tick labels keep 4 px apart, also beside the bold current one, and none leaves its
          // card. Each sits centred under its tick unless the card's edge pushed it in.
          const boxes = ticks(id).map(s => s.querySelector('b').getBoundingClientRect()), rail = track(id).getBoundingClientRect();
          const box = card.getBoundingClientRect();
          const spans = boxes.map(b => `${Math.round(b.left - rail.left)}..${Math.round(b.right - rail.left)}`).join(' ');
          assert(boxes.every((b, i) => i === 0 || boxes[i - 1].right + 4 <= b.left), `${id} tick labels overlap in ${language} at ${width}px: ${spans}`);
          assert(boxes.every(b => b.left >= box.left + 11.5 && b.right <= box.right - 11.5), `${id} tick label outside its card in ${language} at ${width}px: ${spans}`);
          const centred = ticks(id).map((s, i) => {
            const mark = s.getBoundingClientRect(), b = boxes[i];
            const edge = Math.abs(b.left - (box.left + 12)) < 1 || Math.abs(b.right - (box.right - 12)) < 1;
            return edge || Math.abs((b.left + b.right) / 2 - (mark.left + mark.right) / 2) < 1;
          });
          assert(centred.every(Boolean), `${id} tick label not centred under its tick in ${language} at ${width}px: ${spans}`);
          // The spacing bubble names the current preset with the word under its tick.
          const on = ticks(id).find(s => s.classList.contains('on'));
          assert(id !== 'fenceSpacing' || (on && bubble(id).querySelector('small').textContent === on.textContent), `Spacing bubble and tick disagree in ${language}`);
        }
      }
    }
    frame.style.width = '704px';
    change(doc, 'language', 'zh-CN'); await settle();
    const fence = current().fences.find(f => f.id === 'fence-a');
    fence.iconSize = 48; fence.spacingPx = 0; fence.spacing = 'normal';
    frame.contentWindow.testRefresh();
  });
  await test('A smart fence shows its search in one line, with 编辑条件…, 立即刷新 and Everything', async () => {
    const win = frame.contentWindow;
    try {
    const spec = { template: 'downloads', folders: ['C:\\Users\\me\\Downloads'], subfolders: true, allOf: [{ cond: 'filesOnly', value: null }], withinDays: 7, limit: 200 };
    const base = current().fences.find(f => f.id === 'fence-a');
    win.testState.fences.push({ ...structuredClone(base), id: 'smart', title: 'Recent downloads', smart: { spec, match: 'all', folders: spec.folders, source: 'everything', total: 6, shown: 6, query: 'q', titleIcon: true } });
    win.testRefresh(); await settle();
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    assert(doc.getElementById('fenceSmartGroup').style.display === 'none', 'Search conditions shown for an ordinary fence');
    pickFence(doc, 'smart');
    assert(doc.getElementById('fenceSmartGroup').style.display === '', 'Search conditions hidden for a smart fence');
    assert(doc.getElementById('fenceOpenFolders').style.display === 'none', 'Open-folders-inside offered for a smart fence');
    const summary = () => doc.getElementById('smartSummary').textContent;
    assert(summary() === 'Downloads 文件夹（含子文件夹） · 最近 7 天 · 仅文件', 'Summary: ' + summary());
    assert(doc.getElementById('smartStatus').textContent.startsWith('现在显示 6 个文件 · 由 Everything 搜索') && doc.getElementById('smartEverythingBtn').hidden, 'Status wrong: ' + doc.getElementById('smartStatus').textContent);
    for (const gone of ['smartScope', 'smartDays', 'smartConds', 'smartLimit', 'smartName', 'smartEverything']) assert(!doc.getElementById(gone), gone + ' is still on the page');
    const before = win.testMessages.length;
    doc.getElementById('smartEdit').click();
    doc.getElementById('smartRefresh').click();
    doc.querySelector('#fenceSmartGroup [data-fence=portalTitleIcon]').click(); await settle();
    const got = win.testMessages.slice(before).filter(m => m.type === 'setFence' || m.type === 'action').map(m => m.type === 'setFence' ? `${m.prop}=${JSON.stringify(m.value)}` : `${m.name}:${m.id}`).join(' | ');
    assert(got === 'editSmart:smart | refreshSmart:smart | portalTitleIcon=false', 'Posted: ' + got);
    // A save in the editor comes back as new state: the line follows.
    const smart = win.testState.fences.find(f => f.id === 'smart');
    smart.smart.spec = { folders: ['D:\\Work', 'E:\\Archive\\'], subfolders: false, match: 'any', allOf: [{ cond: 'ext', value: ['pdf', 'docx'] }, { cond: 'name', value: { op: 'contains', value: '发票' } }], name: 'bg', limit: 200 };
    win.testRefresh(); await settle();
    assert(summary() === 'Work、Archive 文件夹 · 任一条件：扩展名：pdf、docx · 名称包含“发票” · 名称匹配“bg”', 'Summary after a save: ' + summary());
    smart.smart.spec = { allOf: [{ cond: 'ext', value: ['.psd'] }], everything: 'x', limit: 200 };
    win.testRefresh(); await settle();
    assert(summary() === '整台电脑 · 扩展名：.psd · Everything 搜索“x”', 'Whole computer: ' + summary());
    // Every drive without Everything: the card offers to start or install it.
    smart.smart.source = 'needsEverything'; smart.smart.shown = 0;
    win.testState.everything = { state: 'installed' };
    win.testRefresh(); await settle();
    const evBtn = doc.getElementById('smartEverythingBtn');
    assert(!evBtn.hidden && evBtn.textContent === '启动 Everything', 'Start button missing: ' + evBtn.textContent);
    evBtn.click();
    win.testState.everything = { state: 'missing' }; win.testRefresh(); await settle();
    assert(evBtn.textContent === '安装 Everything', 'Install button missing');
    evBtn.click(); await settle();
    const actions = win.testMessages.filter(m => m.type === 'action').slice(-2).map(m => m.name).join();
    assert(actions === 'startEverything,installEverything', 'Everything actions: ' + actions);
    } finally {
      win.testState.fences = win.testState.fences.filter(f => f.id !== 'smart');
      win.testState.everything = { state: 'missing' };
      win.testRefresh(); await settle();
      pickFence(doc, 'fence-a');
    }
  });
  await test('showFence opens the fence page with that fence selected', async () => {
    // Wide enough for the list of fences; the cases around this one run in the narrow window.
    const was = frame.style.width;
    frame.style.width = '960px'; await settle();
    doc.querySelector('[data-page=general]').click();
    frame.contentWindow.testShowFence('portal');
    await settle();
    assert(doc.querySelector('[aria-current=page]').dataset.page === 'fences', 'Fence page not shown');
    assert(doc.getElementById('fenceSel').value === 'portal' && pickedFences(doc).join() === 'portal', 'Requested fence not selected: ' + pickedFences(doc).join());
    assert(doc.activeElement === fenceRow(doc, 'portal'), 'The row of the fence is not focused');
    // Fences that were edited together: the fence asked for is edited alone.
    fenceRow(doc, 'inbox').querySelector('.box').click(); await settle();
    assert(pickedFences(doc).join() === 'inbox,portal', 'Two fences not picked: ' + pickedFences(doc).join());
    doc.querySelector('[data-page=general]').click();
    frame.contentWindow.testShowFence('fence-a'); await settle();
    assert(pickedFences(doc).join() === 'fence-a' && doc.getElementById('fenceScopeBar').hidden, '栅栏选项… did not end the pick of several: ' + pickedFences(doc).join());
    // A window too narrow for the list: the drop-down takes the focus.
    frame.style.width = '800px';
    try {
      doc.querySelector('[data-page=general]').click();
      frame.contentWindow.testShowFence('portal'); await settle();
      assert(doc.getElementById('fenceSel').value === 'portal' && doc.activeElement.id === 'fenceSel', 'Narrow: the drop-down is not focused');
    } finally { frame.style.width = was; }
  });
  await test('Live item totals update without replacing a name being edited', async () => {
    doc.querySelector('[data-page=fences]').click();
    const title = doc.getElementById('fenceTitle');
    title.focus();
    title.value = '尚未提交的标题';
    const selected = doc.getElementById('fenceSel').value;
    frame.contentWindow.testSummary(53);
    assert(doc.getElementById('workspaceSummary').textContent === '4 个栅栏 · 53 个项目', 'Portal count not reflected in sidebar');
    assert(doc.getElementById('memDetail').textContent.includes('53 个项目'), 'About page count is stale');
    assert(title.value === '尚未提交的标题' && doc.activeElement === title, 'Live update replaced the input or focus');
    assert(doc.getElementById('fenceSel').value === selected, 'Live update changed selected fence');
    title.value = frame.contentWindow.testState.fences.find(f => f.id === selected).title;
    title.blur();
  });
  await test('Time and size fields retain normal dimensions', async () => {
    rulesPage(doc);
    change(doc, 'nrKind', 'size');
    const sizeHeight = doc.getElementById('nrMin').getBoundingClientRect().height;
    assert(sizeHeight >= 32 && sizeHeight === doc.getElementById('nrName').getBoundingClientRect().height, 'Size field does not match a full-size text field');
    change(doc, 'nrKind', 'time');
    assert(doc.getElementById('nrFrom').getBoundingClientRect().width >= 128, 'Time field uses checkbox width');
  });
  for (const [name, min, max] of [
    ['reversed size range', '10', '1'],
    ['negative size', '-1', '20'],
    ['partial numeric input', '10oops', '20'],
    ['infinite size', 'Infinity', '20'],
    ['empty size range', '', ''],
  ]) {
    await test('Rejects ' + name, async () => {
      change(doc, 'nrKind', 'size'); change(doc, 'nrMin', min); change(doc, 'nrMax', max);
      const count = ruleCount(doc);
      await add(doc);
      assert(ruleCount(doc) === count && errorShown(doc), 'Invalid rule was accepted');
      assert(['nrMin', 'nrMax'].includes(doc.activeElement.id), 'Invalid field was not focused');
    });
  }
  await test('Valid one-sided zero size range is accepted', async () => {
    change(doc, 'nrMin', ''); change(doc, 'nrMax', '0');
    const count = ruleCount(doc);
    await add(doc);
    assert(ruleCount(doc) === count + 1, 'Valid range was rejected');
    const value = current().rules.list[0].allOf[0].value;
    assert(value.min === null && value.max === 0, 'Blank or zero bound changed meaning');
    assert(current().rules.list[0].name === '大小 ≤ 0 MB', 'Unnamed rule not named after its condition');
  });
  await test('A new rule goes to the top of the list', async () => {
    const before = current().rules.list.map(r => r.id);
    change(doc, 'nrKind', 'ext'); change(doc, 'nrValue', 'pdf');
    await add(doc);
    const list = current().rules.list;
    assert(list[0].allOf[0].cond === 'ext' && list[0].allOf[0].value[0] === 'pdf', 'New rule is not first');
    assert(list.slice(1).map(r => r.id).join() === before.join(), 'Existing rules changed order');
    assert(doc.querySelector('#ruleList [data-row-id]').dataset.rowId === list[0].id, 'New rule not rendered first');
  });
  await test('A plain-files rule goes to the end of the list and is named after its condition', async () => {
    const before = current().rules.list.map(r => r.id);
    change(doc, 'nrKind', 'plain');
    assert(doc.getElementById('nrValueWrap').style.display === 'none', 'Plain files asks for a value');
    await add(doc);
    const list = current().rules.list, last = list[list.length - 1];
    assert(last.allOf.length === 1 && last.allOf[0].cond === 'plainFiles' && last.name === '普通文件', 'Plain-files rule not appended: ' + JSON.stringify(last));
    assert(list.slice(0, -1).map(r => r.id).join() === before.join(), 'Existing rules changed order');
    const rows = doc.querySelectorAll('#ruleList [data-row-id]');
    assert(rows[rows.length - 1].querySelector('.conds').textContent.startsWith('普通文件 → '), 'Plain-files rule described wrongly');
  });
  await test('Unmatched items can stay in their fence', async () => {
    const pick = async value => {
      const sel = doc.querySelector('[data-bind="rules.unmatched"]');
      sel.value = value; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle();
    };
    assert(doc.querySelector('[data-bind="rules.unmatched"]').value === 'defaultTarget', 'Default is not back to the desktop fence');
    await pick('stay');
    const sent = frame.contentWindow.testMessages.filter(m => m.type === 'setRules').pop();
    assert(sent && sent.rules.unmatched === 'stay', 'setRules did not carry unmatched');
    assert(doc.querySelector('[data-bind="rules.unmatched"]').value === 'stay', 'Choice lost after refresh');
    await pick('defaultTarget');
  });
  for (const kind of ['ext', 'exact']) {
    await test('Rejects separator-only ' + kind + ' values', async () => {
      change(doc, 'nrKind', kind); change(doc, 'nrValue', ',，,');
      const count = ruleCount(doc);
      await add(doc);
      assert(ruleCount(doc) === count && errorShown(doc), 'Empty condition was accepted');
    });
  }
  await test('Missing time is rejected and overnight time is preserved', async () => {
    change(doc, 'nrKind', 'time'); change(doc, 'nrFrom', '');
    let count = ruleCount(doc);
    await add(doc);
    assert(ruleCount(doc) === count && errorShown(doc), 'Missing time became midnight');
    change(doc, 'nrFrom', '18:00'); change(doc, 'nrTo', '06:00');
    await add(doc);
    assert(ruleCount(doc) === count + 1, 'Overnight rule rejected');
    const value = current().rules.list[0].allOf[0].value;
    // The core reads `from_min` / `to_min`; any other spelling makes the host drop all rules.
    assert(value.from_min === 1080 && value.to_min === 360, 'Overnight bounds changed');
    assert(doc.querySelector('#ruleList .conds').textContent.includes('18:00 到 06:00'), 'Overnight rule described wrongly');
  });
  await test('Rule target and unfinished name survive a host refresh', async () => {
    change(doc, 'nrTarget', 'fence-b'); change(doc, 'nrName', 'Unfinished draft');
    frame.contentWindow.testRefresh();
    assert(doc.getElementById('nrTarget').value === 'fence-b', 'Target reset');
    assert(doc.getElementById('nrName').value === 'Unfinished draft', 'Draft lost');
    assert(![...doc.getElementById('nrTarget').options].some(o => o.value === 'portal'), 'Portal offered as a routing target');
  });
  await test('Reordering and toggling rules preserve keyboard focus', async () => {
    const down = doc.querySelector('[data-row-id="rule-a"] [data-act=down]');
    down.focus(); down.click(); await settle();
    assert(doc.activeElement.closest('[data-row-id]')?.dataset.rowId === 'rule-a', 'Reorder lost focus');
    const toggle = doc.querySelector('[data-row-id="rule-a"] [data-act=toggle]');
    toggle.focus();
    toggle.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: ' ', bubbles: true }));
    await settle();
    assert(doc.activeElement.dataset.act === 'toggle', 'Toggle lost focus');
    assert(doc.activeElement.getAttribute('aria-checked') === 'false', 'Space did not toggle');
    assert(doc.getElementById('nrTarget').value === 'fence-b', 'Reorder reset draft target');
  });
  await test('Quick-add templates post addTemplate once and render the new rule', async () => {
    doc = await reset();
    rulesPage(doc);
    const before = ruleCount(doc);
    doc.querySelector('#templates [data-template=cleanup]').click(); await settle();
    const sent = frame.contentWindow.testMessages.filter(m => m.name === 'addTemplate');
    assert(sent.length === 1 && sent[0].template === 'cleanup', 'addTemplate not posted');
    assert(ruleCount(doc) === before + 1, 'Template rule not rendered');
    const conds = doc.querySelector('#ruleList [data-row-id] .conds').textContent;
    assert(conds.includes('30') && conds.includes('安装包'), 'Template conditions not labelled: ' + conds);
    doc.querySelector('#templates [data-template=cleanup]').click(); await settle();
    assert(ruleCount(doc) === before + 1, 'Second click duplicated the template rule');
    change(doc, 'nrKind', 'idle');
    assert(doc.getElementById('nrIdle').style.display === '', 'Idle-days input hidden');
    doc.getElementById('nrIdleDays').value = '0';
    await add(doc);
    assert(errorShown(doc), 'Zero idle days accepted');
    doc = await reset(); rulesPage(doc); // the template fence must not leak into later fixture-count checks
  });
  await test('The downloads template adds the rule for downloaded files', async () => {
    const chip = doc.querySelector('#templates [data-template=downloads]');
    assert(chip && chip.textContent.includes('下载'), 'Downloads chip missing');
    chip.click(); await settle();
    assert(frame.contentWindow.testMessages.some(m => m.name === 'addTemplate' && m.template === 'downloads'), 'addTemplate downloads not posted');
    assert(doc.querySelector('#ruleList [data-row-id] .conds').textContent.startsWith('从网上下载的文件 → '), 'Condition not labelled');
    doc = await reset(); rulesPage(doc);
  });
  await test('The games template adds a shortcut-target rule per kind of game shortcut (feedback #83)', async () => {
    const chip = doc.querySelector('#templates [data-template=games]');
    assert(chip && chip.textContent.includes('游戏'), 'Games chip missing');
    const before = ruleCount(doc);
    chip.click(); await settle();
    assert(frame.contentWindow.testMessages.some(m => m.name === 'addTemplate' && m.template === 'games'), 'addTemplate games not posted');
    assert(ruleCount(doc) === before + 5, 'Games rules not rendered');
    const rows = [...doc.querySelectorAll('#ruleList [data-row-id]')].slice(0, 5);
    const conds = rows.map(r => r.querySelector('.conds').textContent);
    assert(conds[0].startsWith('快捷方式目标包含“steam://rungameid/”') && conds[4].startsWith('快捷方式目标包含“\\XboxGames\\”'), 'Games conditions not labelled: ' + conds.join(' | '));
    assert(rows[2].querySelector('.t').textContent === 'Epic 游戏', 'Games rule names not shown');
    // Each rule toggles and goes on its own, like any rule.
    rows[0].querySelector('[data-act=toggle]').click(); await settle();
    assert(current().rules.list[0].enabled === false && current().rules.list[1].enabled === true, 'Toggle did not act on one games rule');
    doc.querySelector('#ruleList [data-row-id] [data-act=del]').click(); await settle();
    assert(ruleCount(doc) === before + 4 && current().rules.list[0].allOf[0].value.value === '\\steamapps\\common\\', 'Delete did not remove one games rule');
    doc = await reset(); rulesPage(doc);
  });
  await test('Reaching a reorder boundary never focuses the opposite action', async () => {
    const up = doc.querySelector('[data-row-id="rule-a"] [data-act=up]');
    up.focus(); up.click(); await settle();
    assert(doc.querySelector('#ruleList').firstElementChild.dataset.rowId === 'rule-a', 'Rule did not move to the top');
    assert(!doc.activeElement.dataset.act, 'Focus switched to a different action');
    doc.activeElement.click(); await settle();
    assert(doc.querySelector('#ruleList').firstElementChild.dataset.rowId === 'rule-a', 'Repeated activation reversed the move');
  });
  await test('Removing the last rule focuses the new-rule field', async () => {
    while (doc.querySelector('#ruleList [data-act=del]')) {
      const button = doc.querySelector('#ruleList [data-act=del]');
      button.focus(); button.click(); await settle();
    }
    assert(doc.activeElement.id === 'nrName', 'Focus fell back to the document');
  });
  await test('Custom imported tint is represented and strength is disabled without tint', async () => {
    doc.querySelector('[data-page=general]').click();
    assert(doc.getElementById('iconTintStrength').disabled, 'Strength active without tint');
    current().settings.icons.tintRgb = [18, 52, 86];
    frame.contentWindow.testRefresh();
    assert(doc.getElementById('iconTint').value === '123456', 'Imported tint displayed as none');
    assert(!doc.getElementById('iconTintStrength').disabled, 'Tint strength disabled for custom tint');
  });
  await test('Long configuration paths wrap and can be selected', async () => {
    current().configPath = 'C:\\' + 'long-directory\\'.repeat(30) + 'config.json';
    frame.contentWindow.testRefresh();
    doc.querySelector('[data-page=about]').click();
    const main = doc.querySelector('main');
    assert(main.scrollWidth <= main.clientWidth + 1, 'Path forces horizontal scrolling');
    assert(frame.contentWindow.getComputedStyle(doc.getElementById('cfgPath')).userSelect === 'text', 'Path cannot be copied');
  });
  await test('Snapshot and backup restore controls retain focus on refresh', async () => {
    doc.querySelector('[data-page=layout]').click();
    for (const id of ['snapList', 'backupList']) {
      doc.querySelector('#' + id + ' [data-act=restore]').focus();
      frame.contentWindow.testRefresh();
      assert(doc.activeElement.closest('#' + id), id + ' lost focus');
    }
  });
  await test('Light theme updates without losing selected values', async () => {
    doc.querySelector('[data-page=general]').click();
    const theme = doc.querySelector('[data-bind=theme]');
    theme.value = 'light'; theme.dispatchEvent(new frame.contentWindow.Event('change'));
    await settle();
    assert(doc.documentElement.classList.contains('light'), 'Light theme not applied');
    assert(theme.value === 'light', 'Theme selection reset');
  });
  await test('Appearance preview reflects icon size, custom tint, Chameleon and host refreshes', async () => {
    const preview = doc.getElementById('desktopPreview');
    current().settings.iconSize = 96;
    current().settings.icons.tintRgb = [18, 52, 86];
    current().settings.icons.tintStrength = 0.9;
    current().settings.icons.chameleon = true;
    frame.contentWindow.testRefresh();
    assert(preview.style.getPropertyValue('--preview-icon-size') === '36px', 'Icon scale did not update');
    assert(preview.style.getPropertyValue('--preview-tint') === '#123456', 'Custom tint did not update');
    assert(preview.style.getPropertyValue('--preview-tint-strength') === '0.9', 'Tint strength did not update');
    assert(preview.classList.contains('chameleon'), 'Chameleon preview did not update');
    assert(doc.getElementById('workspaceSummary').textContent === '4 个栅栏 · 12 个项目', 'Workspace summary does not reflect host state');
  });
  await test('Liquid Glass persists independently of the colour mode and can switch back', async () => {
    const theme = doc.querySelector('[data-bind=theme]');
    const glass = styleRadio(doc, 'liquidGlass'), fluent = styleRadio(doc, 'fluent');
    for (const mode of ['dark', 'light', 'followWindowsMode', 'followAppMode']) {
      theme.value = mode; theme.dispatchEvent(new frame.contentWindow.Event('change'));
      glass.focus(); glass.click(); await settle();
      assert(current().settings.themeStyle === 'liquidGlass', 'Host did not receive the material');
      assert(current().settings.theme === mode && theme.value === mode, 'Style overwrote the colour preference');
      assert(doc.documentElement.classList.contains('liquid-glass'), 'Material not applied after host refresh');
      assert(glass.checked && !fluent.checked, 'Selected tile not shown after host refresh');
      assert(doc.activeElement === glass, 'Material change lost keyboard focus');
      assert(frame.contentWindow.getComputedStyle(doc.querySelector('.tile-glass .preview-title')).filter === 'none', 'Preview distorts foreground labels');
      fluent.click(); await settle();
      assert(!doc.documentElement.classList.contains('liquid-glass'), 'Material remained after switching back');
    }
    assert(doc.querySelector('.tile-glass .preview-glass') && !doc.querySelector('.tile-fluent .preview-glass'), 'Optical layer belongs to the Liquid Glass tile only');
  });
  await test('Older settings without a material field retain Fluent', async () => {
    delete current().settings.themeStyle;
    frame.contentWindow.testRefresh();
    assert(styleRadio(doc, 'fluent').checked, 'Missing material has no valid selection');
    assert(!doc.documentElement.classList.contains('liquid-glass'), 'Old settings changed the appearance');
  });
  await test('The ready-made themes are cards beside Fluent and Liquid Glass: one click applies one, a built-in card goes back', async () => {
    const tiles = [...doc.querySelectorAll('#desktopPreview .tile')], values = tiles.map(tile => tile.querySelector('input').value);
    assert(values.join() === 'fluent,liquidGlass,builtin:solid,builtin:frosted,builtin:warm,builtin:midnight', 'The cards are not the two styles and the four themes: ' + values.join());
    assert(tiles.slice(2).map(tile => tile.querySelector('.cap').textContent).join() === '纯色,磨砂玻璃,暖色,夜蓝', 'The theme cards are not named: ' + tiles.map(tile => tile.querySelector('.cap').textContent).join());
    assert(!styleRadio(doc, 'custom') && styleRadio(doc, 'fluent').checked && !doc.getElementById('ownTheme').open, 'A 自定义 card is left, or the page does not start on Fluent with the file list closed');
    // Rows of three, every card as wide and as high as the Fluent one.
    const boxes = tiles.map(tile => tile.getBoundingClientRect());
    assert(boxes[1].top === boxes[0].top && boxes[2].top === boxes[0].top && boxes[3].top > boxes[0].bottom && boxes[5].top === boxes[3].top, 'The cards are not in two rows of three: ' + boxes.map(b => Math.round(b.top)).join());
    assert(boxes.every(b => Math.abs(b.width - boxes[0].width) < 1 && Math.abs(b.height - boxes[0].height) < 1), 'A theme card is not the size of the Fluent card: ' + boxes.map(b => Math.round(b.width) + 'x' + Math.round(b.height)).join());
    const before = frame.contentWindow.testMessages.length;
    styleRadio(doc, 'builtin:frosted').click(); await settle();
    assert(current().settings.customTheme === 'builtin:frosted' && styleRadio(doc, 'builtin:frosted').checked && !styleRadio(doc, 'fluent').checked, 'One click did not apply the theme: ' + current().settings.customTheme);
    assert(frame.contentWindow.testMessages.slice(before).filter(m => m.type === 'patchSettings').length === 1, 'The click did not send one change');
    assert(current().settings.themeStyle === 'fluent' && doc.documentElement.classList.contains('liquid-glass'), 'The built-in style changed, or the page does not follow the theme base style');
    assert(!doc.getElementById('ownTheme').open && doc.getElementById('customThemeError').hidden, 'A ready-made theme opened the list of theme files or shows an error');
    styleRadio(doc, 'builtin:solid').click(); await settle();
    assert(current().settings.customTheme === 'builtin:solid' && !doc.documentElement.classList.contains('liquid-glass'), 'Another theme card not applied');
    styleRadio(doc, 'liquidGlass').click(); await settle();
    assert(current().settings.customTheme === null && current().settings.themeStyle === 'liquidGlass', 'A built-in card did not go back to the built-in style');
    assert(styleRadio(doc, 'liquidGlass').checked && !styleRadio(doc, 'builtin:solid').checked, 'The page did not show the built-in style again');
    styleRadio(doc, 'fluent').click(); await settle();
    assert(!doc.documentElement.classList.contains('liquid-glass'), 'Fluent did not come back');
  });
  await test('Each theme card is drawn from its own values, in the light and in the dark mode', async () => {
    const style = frame.contentWindow.getComputedStyle.bind(frame.contentWindow);
    const fence = name => doc.querySelector(`.tile:has(input[value="builtin:${name}"]) .mini-fence`);
    const title = name => style(fence(name).querySelector('.preview-title')).color;
    // 栅栏圆角 at 跟随主题: each card has its theme's own corners.
    current().settings.fenceCorners = 'followTheme'; frame.contentWindow.testRefresh(); await settle();
    // Dark mode (the fixture): the plate of 纯色 is #202020 with nothing behind it showing.
    assert(style(fence('solid')).backgroundImage.startsWith('linear-gradient(rgb(32, 32, 32), rgb(32, 32, 32))') && style(fence('solid')).borderRadius === '6px', 'The dark 纯色 card: ' + style(fence('solid')).backgroundImage + ' ' + style(fence('solid')).borderRadius);
    assert(style(fence('frosted')).borderRadius === '22px' && style(fence('frosted')).backdropFilter === 'blur(9px)' && fence('frosted').closest('.tile').classList.contains('tile-glass'), 'The 磨砂玻璃 card has no frosting, corner or rim: ' + style(fence('frosted')).backdropFilter);
    assert(!fence('frosted').querySelector('.preview-glass'), 'The lens of the Liquid Glass card is in a theme card');
    assert(style(fence('warm')).backgroundImage.includes('rgba(51, 32, 15, 0.7)') && title('warm') === 'rgb(255, 243, 230)', 'The dark 暖色 card: ' + style(fence('warm')).backgroundImage + ' ' + title('warm'));
    const theme = doc.querySelector('[data-bind=theme]');
    theme.value = 'light'; theme.dispatchEvent(new frame.contentWindow.Event('change')); await settle();
    assert(style(fence('solid')).backgroundImage.startsWith('linear-gradient(rgb(243, 243, 243), rgb(243, 243, 243))'), 'The light 纯色 card: ' + style(fence('solid')).backgroundImage);
    assert(style(fence('warm')).backgroundImage.includes('rgba(255, 235, 210, 0.7)') && title('warm') === 'rgb(59, 36, 18)', 'The light 暖色 card: ' + style(fence('warm')).backgroundImage + ' ' + title('warm'));
    // 夜蓝 is dark in both modes: its title stays white on the light page.
    assert(style(fence('midnight')).backgroundImage.includes('rgba(14, 26, 51, 0.9)') && title('midnight') === 'rgb(255, 255, 255)' && style(fence('midnight')).borderRadius === '14px', 'The light 夜蓝 card: ' + style(fence('midnight')).backgroundImage + ' ' + title('midnight'));
    theme.value = 'dark'; theme.dispatchEvent(new frame.contentWindow.Event('change')); await settle();
    // Another language names the cards again.
    change(doc, 'language', 'en'); await settle();
    assert(doc.querySelector('.tile:has(input[value="builtin:solid"]) .cap').textContent === 'Solid' && doc.querySelectorAll('#desktopPreview .tile').length === 6, 'The cards did not follow the language: ' + doc.querySelector('.tile:has(input[value="builtin:solid"]) .cap').textContent);
    change(doc, 'language', 'zh-CN'); await settle();
  });
  await test('「用主题文件自己做一个」 opens the list of theme files; a file chosen there is applied and no card is chosen', async () => {
    const own = doc.getElementById('ownTheme'), select = doc.getElementById('customTheme');
    const before = frame.contentWindow.testMessages.length;
    own.querySelector('summary').click(); await settle();
    assert(own.open && frame.contentWindow.testMessages.length === before && current().settings.customTheme === null, 'Opening the line changed a setting or sent a message');
    assert([...select.options].map(o => o.value).join('|') === '|Frosted Glass|Warm' && !select.disabled && select.value === '' && select.options[0].hidden, 'Theme files not listed under a first row that says to pick one: ' + [...select.options].map(o => o.text).join('|'));
    assert(doc.getElementById('customThemeError').hidden && doc.getElementById('customThemeHelp').textContent.includes('themes'), 'Help line or error wrong');
    change(doc, 'customTheme', 'Frosted Glass'); await settle();
    assert(current().settings.customTheme === 'Frosted Glass' && select.value === 'Frosted Glass' && doc.documentElement.classList.contains('liquid-glass'), 'The theme file was not applied');
    assert(!doc.querySelector('input[name=themeStyle]:checked') && own.open && current().settings.themeStyle === 'fluent', 'A card is chosen while a theme file is in use, or the built-in style changed');
    // The page opened again: the file is selected as before, its list open.
    doc = await reset();
    current().settings.customTheme = 'Warm';
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.getElementById('ownTheme').open && doc.getElementById('customTheme').value === 'Warm' && !doc.querySelector('input[name=themeStyle]:checked'), 'A theme file in use is not shown selected when the page opens');
    styleRadio(doc, 'builtin:warm').click(); await settle();
    assert(current().settings.customTheme === 'builtin:warm' && doc.getElementById('customTheme').value === '' && styleRadio(doc, 'builtin:warm').checked, 'A card did not take the place of the theme file');
    styleRadio(doc, 'fluent').click(); await settle();
    assert(current().settings.customTheme === null, 'Fluent did not come back');
  });
  await test('With no theme files, the list says how to add one and changes no setting', async () => {
    const files = current().customThemes;
    current().customThemes = [];
    frame.contentWindow.testRefresh(); await settle();
    const before = frame.contentWindow.testMessages.length;
    doc.getElementById('ownTheme').open = true; await settle();
    const select = doc.getElementById('customTheme'), help = doc.getElementById('customThemeHelp');
    assert(select.disabled && select.options.length === 1 && help.textContent.includes('打开主题文件夹'), 'No hint without theme files: ' + help.textContent);
    assert(frame.contentWindow.testMessages.length === before, 'A message went out without a theme file');
    // 打开主题文件夹 asks the host for the folder (which puts a first file there); the file
    // that appears is listed, and nothing is chosen on its own.
    doc.getElementById('openThemes').click();
    assert(frame.contentWindow.testMessages.slice(before).map(m => m.name + (m.quiet ? ' quiet' : '')).join() === 'openThemesFolder', 'The button did not ask for the folder');
    current().customThemes = files;
    frame.contentWindow.testRefresh(); await settle();
    assert(!select.disabled && select.value === '' && current().settings.customTheme === null && styleRadio(doc, 'fluent').checked, 'Theme files chose a theme on their own');
    doc.getElementById('ownTheme').open = false;
  });
  await test('A chosen theme file that does not load stays listed and says why', async () => {
    current().settings.customTheme = 'Gone';
    current().customThemeError = 'The system cannot find the file specified. (os error 2)';
    frame.contentWindow.testRefresh(); await settle();
    const select = doc.getElementById('customTheme'), error = doc.getElementById('customThemeError');
    assert(select.value === 'Gone' && doc.getElementById('ownTheme').open, 'A chosen file that is gone is not listed');
    assert(!error.hidden && error.textContent.includes('os error 2'), 'The load error is not shown');
    assert(!doc.querySelector('input[name=themeStyle]:checked'), 'A card is checked for a missing theme file');
    styleRadio(doc, 'fluent').click(); await settle();
    assert(current().settings.customTheme === null && error.hidden, 'A built-in card did not clear the theme and its error');
    assert(styleRadio(doc, 'fluent').checked, 'The built-in style is not checked again');
  });
  await test('The Liquid Glass wallpaper hint can turn on real-time rendering once', async () => {
    doc = await reset();
    const win = frame.contentWindow, enable = doc.getElementById('enableLiveRealtime');
    const host = async live => { current().liveWallpaper = live; win.testRefresh(); await settle(); };
    current().settings.liveWallpaper = { realtime: false, fps: 30 };
    const offer = { readable: false, offerRealtime: true };
    await host(offer);
    assert(enable.hidden, 'Fluent offered real-time rendering');
    styleRadio(doc, 'liquidGlass').click(); await settle();
    await host({ readable: false });
    assert(enable.hidden, 'Offered without host support');
    await host(offer);
    assert(enable.getClientRects().length && !current().settings.liveWallpaper.realtime, 'Expected an explicit choice');
    change(doc, 'language', 'en'); await settle();
    assert(enable.textContent === 'Turn on “Real-time live wallpaper”', 'The action did not change language');
    const before = win.testMessages.length;
    enable.click(); enable.click(); await settle();
    const patches = win.testMessages.slice(before).filter(m => m.type === 'patchSettings');
    assert(patches.length === 1 && patches[0].settings.liveWallpaper.realtime, 'Expected one enable request');
    assert(enable.hidden && !doc.getElementById('liveFpsCard').hidden, 'The old offer survived the click');
    assert(!doc.getElementById('liveWallpaperNote').textContent.includes('Turn on'), 'The hint still asks to turn it on');
    assert(doc.querySelector('#liveRealtimeCard .toggle').getAttribute('aria-checked') === 'true', 'Switch out of sync');
  });

  await test('Liquid Glass over a live wallpaper: one line under 主题风格 says how the fences look and why', async () => {
    doc = await reset();
    const note = () => doc.getElementById('liveWallpaperNote');
    const host = async live => { current().liveWallpaper = live; frame.contentWindow.testRefresh(); await settle(); };
    assert(note().hidden && !note().textContent, 'The line shows without a live wallpaper');
    // Fluent has its plate either way: no line.
    await host({ readable: false, player: 'Wallpaper Engine' });
    assert(note().hidden, 'Fluent shows the line');
    styleRadio(doc, 'liquidGlass').click(); await settle();
    frame.contentWindow.testRefresh(); await settle();
    // A player whose picture cannot be read, with a name and without one.
    assert(!note().hidden && note().textContent.startsWith('Wallpaper Engine 的壁纸画面读不到，Liquid Glass 栅栏现在是半透明玻璃'), 'No line for an unreadable live wallpaper: ' + note().textContent);
    assert(note().getBoundingClientRect().left === doc.getElementById('desktopPreview').getBoundingClientRect().left, 'The line does not start under the tiles');
    await host({ readable: false, player: null });
    assert(note().textContent.startsWith('这种动态壁纸的画面读不到'), 'A player without a name: ' + note().textContent);
    // One that can be read: frosted, and 更透明 lets the wallpaper through.
    await host({ readable: true, player: 'Lively Wallpaper' });
    assert(note().textContent.includes('磨砂玻璃') && note().textContent.endsWith('把不透明度改成“更透明”'), 'The readable case: ' + note().textContent);
    // In the page's language.
    await host({ readable: false, player: 'Wallpaper Engine' });
    change(doc, 'language', 'en'); await settle();
    assert(note().textContent.startsWith('The picture of the Wallpaper Engine wallpaper cannot be read'), 'Not translated: ' + note().textContent);
    change(doc, 'language', 'zh-CN'); await settle();
    // The player ends, or the style goes to Fluent: the line goes.
    await host(null);
    assert(note().hidden && !note().textContent, 'The line stays after the live wallpaper ended');
    await host({ readable: false, player: 'Wallpaper Engine' });
    assert(!note().hidden, 'The line does not come back with the player');
    styleRadio(doc, 'fluent').click(); await settle();
    frame.contentWindow.testRefresh(); await settle();
    assert(note().hidden, 'The line stays in Fluent');
  });
  await test('The theme buttons ask the host for the folder and the guide', async () => {
    doc.getElementById('openThemes').click(); doc.getElementById('themeGuide').click(); await settle();
    const names = frame.contentWindow.testMessages.filter(m => m.type === 'action').map(m => m.name);
    assert(names.includes('openThemesFolder') && names.includes('openThemeGuide'), 'Buttons sent ' + names.join(', '));
  });
  await test('Switches show an On/Off caption that follows their state', async () => {
    doc.querySelector('[data-page=general]').click();
    const toggle = doc.querySelector('[data-bind=autostart]');
    const label = toggle.parentElement.querySelector('.switch-label');
    const shown = () => [...label.children].filter(visible).map(s => s.textContent);
    assert(shown().join() === (toggle.classList.contains('on') ? '开' : '关'), 'Caption does not match the switch: ' + shown());
    label.click(); await settle();
    assert(toggle.classList.contains('on') && shown().join() === '开', 'Clicking the caption did not toggle the switch');
    toggle.click(); await settle();
    assert(!current().settings.autostart && shown().join() === '关', 'Caption did not follow the switch');
  });
  await test('Hiding the title bar count and chevron is posted', async () => {
    doc.querySelector('[data-page=general]').click();
    const toggle = doc.querySelector('[data-bind="rollUp.hideCountAndChevron"]');
    assert(toggle && !toggle.classList.contains('on'), 'Switch missing or on by default');
    toggle.click(); await settle();
    assert(current().settings.rollUp.hideCountAndChevron === true, 'Turning it on was not posted');
    toggle.click(); await settle();
    assert(current().settings.rollUp.hideCountAndChevron === false, 'Turning it off was not posted');
  });
  await test('Dependent rows are disabled while their master switch is off', async () => {
    const guides = doc.querySelector('[data-bind="snapping.guideLines"]'), hotkey = doc.getElementById('peekHotkey');
    // Guide lines show without snapping too (an edge the hand puts level gets its line, GitHub #269 item 3): the row stays usable.
    doc.querySelector('[data-bind="snapping.enabled"]').click(); await settle();
    assert(!current().settings.snapping.enabled && !guides.closest('.card').classList.contains('disabled') && guides.tabIndex === 0 && guides.getAttribute('aria-disabled') !== 'true', 'Guide lines are greyed out without snapping');
    const before = current().settings.snapping.guideLines;
    guides.click(); await settle();
    assert(current().settings.snapping.guideLines === !before, 'The guide lines switch took no click while snapping is off');
    guides.click(); await settle();
    assert(!doc.querySelector('[data-bind="snapping.gapPx"]').disabled && !doc.querySelector('[data-bind="snapping.sizeToCells"]').closest('.card').classList.contains('disabled'), 'Independent snapping options were disabled');
    doc.querySelector('[data-bind="snapping.enabled"]').click(); await settle();
    assert(current().settings.snapping.enabled && current().settings.snapping.guideLines === before, 'Snapping or the guide lines did not come back as they were');
    doc.querySelector('[data-bind="peek.enabled"]').click(); await settle();
    assert(hotkey.disabled && doc.getElementById('peekHotkeyWin').disabled && doc.getElementById('peekHotkeyChoice').disabled
      && !doc.querySelector('[data-bind="peek.dim"]').closest('.card').classList.contains('disabled'), 'Peek hotkey/dim dependency wrong');
    doc.querySelector('[data-bind="peek.enabled"]').click(); await settle();
    assert(!hotkey.disabled && !doc.getElementById('peekHotkeyChoice').disabled && !doc.getElementById('peekHotkeyCard').classList.contains('disabled'), 'Hotkey stayed disabled');
  });
  await test('Windows 桌面图标 is one list of three; 保持隐藏 shows only for 隐藏', async () => {
    const list = doc.getElementById('desktopIcons'), help = doc.getElementById('desktopIconsPicHelp'), keepCard = doc.getElementById('keepIconsCard');
    // The small picture under the list: how often a file shows, and one dashed line per file that shows twice.
    const picTitle = () => doc.getElementById('desktopIconsPicTitle').textContent, twins = () => doc.querySelectorAll('#desktopIconsPic svg line').length;
    assert(!doc.querySelector('[data-bind=hideRealIcons]') && !doc.querySelector('[data-bind=hideInboxWhenIconsShown]'), 'The old switches are still there');
    // The mock's 「桌面」 is arranged like the desktop: it never shows beside the Windows icons.
    assert(list.value === 'showNoInbox' && list.querySelector('option[value=showWithInbox]').disabled && help.textContent.includes('像桌面一样排列'), 'An arranged 桌面 fence not explained: ' + list.value + ' ' + help.textContent);
    const inbox = current().fences.find(f => f.kind === 'inbox');
    inbox.desktopLayout = false;
    frame.contentWindow.testRefresh(); await settle();
    assert(!list.querySelector('option[value=showWithInbox]').disabled, 'Showing the 桌面 fence still greyed');
    assert(list.value === 'showWithInbox' && keepCard.hidden && help.textContent.includes('再显示一次'), 'Shown icons with the Desktop fence not shown: ' + list.value);
    assert(picTitle() === '栅栏里的文件会显示两次' && twins() === 4, 'Shown with the 桌面 fence: the picture is "' + picTitle() + '" with ' + twins() + ' pairs');
    change(doc, 'desktopIcons', 'showNoInbox'); await settle();
    assert(!current().settings.hideRealIcons && current().settings.hideInboxWhenIconsShown && list.value === 'showNoInbox' && help.textContent.includes('不显示“桌面”栅栏'), 'showNoInbox not posted');
    assert(picTitle() === '栅栏里的文件会显示两次' && twins() === 3, 'Shown without the 桌面 fence: the picture is "' + picTitle() + '" with ' + twins() + ' pairs');
    change(doc, 'desktopIcons', 'hide'); await settle();
    assert(current().settings.hideRealIcons && list.value === 'hide' && !keepCard.hidden, 'hide not posted or 保持隐藏 missing');
    assert(picTitle() === '每个文件只显示一次' && twins() === 0 && help.textContent.includes('“桌面”栅栏里') && list.selectedOptions[0].textContent === '隐藏（推荐）',
      'Hidden: the picture is "' + picTitle() + '" with ' + twins() + ' pairs under 「' + list.selectedOptions[0].textContent + '」');
    const keep = doc.querySelector('[data-bind=keepIconsHidden]');
    keep.click(); await settle();
    assert(current().settings.keepIconsHidden && keep.getAttribute('aria-checked') === 'true', 'Keep switch did not post its setting');
    keep.click(); await settle();
    // Back to shown: the choice made before for the Desktop fence is not kept by accident.
    change(doc, 'desktopIcons', 'showWithInbox'); await settle();
    assert(!current().settings.hideRealIcons && !current().settings.hideInboxWhenIconsShown && keepCard.hidden, 'showWithInbox not posted');
    inbox.desktopLayout = true;
    frame.contentWindow.testRefresh(); await settle();
    const offer = doc.querySelector('[data-bind=offerNewFence]');
    assert(offer.getAttribute('aria-checked') === 'true', 'New fence offer not shown on');
    offer.click(); await settle();
    assert(current().settings.offerNewFence === false, 'New fence offer switch did not post');
    offer.click(); await settle();
    const menu = doc.querySelector('[data-bind=desktopMenuNewFence]');
    assert(menu.getAttribute('aria-checked') === 'true' && !doc.getElementById('desktopMenuCard').hidden, 'The desktop menu switch is not there, on');
    menu.click(); await settle();
    assert(current().settings.desktopMenuNewFence === false, 'The desktop menu switch did not post');
    menu.click(); await settle();
    const tips = doc.querySelector('[data-bind=featureTips]');
    assert(tips.getAttribute('aria-checked') === 'true', 'Feature tips not shown on');
    tips.click(); await settle();
    assert(current().settings.featureTips === false, 'Feature tips switch did not post');
    tips.click(); await settle();
    const undo = doc.querySelector('[data-bind=undoNotices]');
    assert(undo.getAttribute('aria-checked') === 'true', 'Undo notices not shown on');
    undo.click(); await settle();
    assert(current().settings.undoNotices === false, 'Undo notices switch did not post');
    undo.click(); await settle();
  });
  await test('显示托盘图标: the switch, the 退出 card while it is off, and the search', async () => {
    doc = await reset();
    const tray = doc.querySelector('[data-bind=showTrayIcon]'), quit = doc.getElementById('quitCard');
    const heading = (() => { let h = tray.closest('.group'); while (h && h.tagName !== 'H3') h = h.previousElementSibling; return h && h.textContent; })();
    assert(heading === '桌面与启动', 'The switch is not under 桌面与启动: ' + heading);
    assert(tray.getAttribute('aria-checked') === 'true' && quit.hidden, 'On by default, without the 退出 card: ' + tray.getAttribute('aria-checked') + ' ' + quit.hidden);
    // The 栅栏 page without fences and 临时显示 Windows 桌面 name the tray menu only while the icon is there.
    const trayTexts = () => [doc.getElementById('fenceEmptyText').textContent, doc.getElementById('wdHotkeyHelp').textContent];
    assert(trayTexts().every(s => s.includes('托盘菜单')), 'With the icon shown the two texts name the tray menu: ' + trayTexts().join(' | '));
    tray.click(); await settle();
    assert(current().settings.showTrayIcon === false, 'The switch did not post');
    assert(!quit.hidden && quit.querySelector('.t').textContent === '退出 PecoFence', 'No 退出 card while the icon is hidden');
    assert(trayTexts().every(s => !s.includes('托盘')) && trayTexts()[0] === '桌面上还没有栅栏。可以在桌面空白处拖出一个矩形来新建。' && trayTexts()[1] === '按快捷键隐藏所有栅栏、显示 Windows 桌面图标，再按一次恢复', 'While the icon is hidden a text sends the user to the tray menu: ' + trayTexts().join(' | '));
    doc.getElementById('quitApp').click();
    const last = frame.contentWindow.testMessages.at(-1);
    assert(last.type === 'action' && last.name === 'quit', '退出 did not ask the host to quit: ' + JSON.stringify(last));
    tray.click(); await settle();
    assert(current().settings.showTrayIcon === true && quit.hidden, 'Switched on again, the 退出 card stays');
    assert(trayTexts().every(s => s.includes('托盘菜单')), 'Switched on again, the two texts do not name the tray menu: ' + trayTexts().join(' | '));
    const box = doc.getElementById('settingsSearch');
    const esc = () => box.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: 'Escape', keyCode: 27, bubbles: true, cancelable: true }));
    const find = word => {
      box.value = word; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true }));
      return [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    };
    for (const word of ['托盘', 'tray', '通知区域', '任务栏图标']) assert(find(word).includes('显示托盘图标'), word + ' does not find the switch: ' + find(word).join(' | '));
    esc();
    change(doc, 'language', 'en'); await settle();
    for (const word of ['tray', 'notification area', 'systray']) assert(find(word).includes('Show tray icon'), word + ' does not find the switch: ' + find(word).join(' | '));
    esc();
    change(doc, 'language', 'zh-CN'); await settle();
  });
  await test('收起的栅栏怎么展开 is one list for hover, click and double-click', async () => {
    const list = doc.getElementById('rollExpand');
    assert(!doc.querySelector('[data-bind="rollUp.hoverPeek"]') && !doc.querySelector('[data-bind="rollUp.clickToExpand"]'), 'The old switches are still there');
    assert(list.value === 'hover', 'Hover not shown: ' + list.value);
    // 单击标题时 keeps hoverPeek: a file dragged onto a rolled title still opens it.
    for (const [value, hover, click] of [['click', true, true], ['double', false, false], ['hover', true, false]]) {
      change(doc, 'rollExpand', value); await settle();
      const r = current().settings.rollUp;
      assert(r.hoverPeek === hover && r.clickToExpand === click && list.value === value, `${value} posted as hover ${r.hoverPeek}, click ${r.clickToExpand}`);
    }
    // A file with both on (an older page allowed it) shows what works: a click.
    current().settings.rollUp.clickToExpand = true;
    frame.contentWindow.testRefresh(); await settle();
    assert(list.value === 'click', 'Both on not shown as click');
    change(doc, 'rollExpand', 'hover'); await settle();
  });
  await test('打开速览时显示搜索框 is the first row of 搜索, on by default, posts the switch, and 输入框 finds it (linux.do 3135080)', async () => {
    doc.querySelector('[data-page=peek]').click(); await settle();
    const toggle = doc.querySelector('[data-bind="peek.showSearch"]'), card = toggle.closest('.card');
    assert(card.previousElementSibling.tagName === 'H3' && card.previousElementSibling.textContent === '搜索', 'Not the first row of 搜索');
    assert(toggle.getAttribute('aria-checked') === 'true', 'Not on by default');
    toggle.click(); await settle();
    assert(current().settings.peek.showSearch === false, 'Not posted');
    toggle.click(); await settle();
    assert(current().settings.peek.showSearch === true, 'Not switched on again');
    const box = doc.getElementById('settingsSearch');
    box.value = '输入框'; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
    const found = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    assert(found.includes('打开速览时显示搜索框'), 'Found by 输入框: ' + found.join());
    box.value = ''; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
    doc.querySelector('[data-page=general]').click(); await settle();
  });
  await test('展开动画快慢 stands under 悬停等待时间 (展开快慢 up to 0.5.6), shows with every way of opening, posts the choice, and the old name finds the wait (feedback #280)', async () => {
    const sel = doc.querySelector('[data-bind="rollUp.rollSpeed"]'), card = sel.closest('.card');
    const wait = doc.getElementById('hoverSpeedCard'), options = s => [...s.options].map(o => o.value + '=' + o.textContent).join();
    assert(options(sel) === 'instant=瞬间,fast=快,normal=普通' && sel.value === 'fast', 'Options: ' + options(sel) + ', shown ' + sel.value);
    assert(wait.querySelector('.t').textContent === '悬停等待时间' && options(wait.querySelector('select')) === 'fast=短,normal=默认,slow=长', 'The wait: ' + wait.querySelector('.t').textContent + ' ' + options(wait.querySelector('select')));
    assert(wait.closest('.group').nextElementSibling === card, 'Not right under the wait');
    change(doc, 'rollExpand', 'double'); await settle();
    assert(card.offsetHeight > 0 && !sel.disabled, 'Hidden or off with 只在双击标题或点箭头时');
    change(doc, 'rollExpand', 'hover'); await settle();
    const pick = async v => { sel.value = v; sel.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); await settle(); };
    for (const v of ['instant', 'normal', 'fast']) {
      await pick(v);
      assert(current().settings.rollUp.rollSpeed === v && current().settings.rollUp.hoverSpeed === 'normal', 'Posted: ' + JSON.stringify(current().settings.rollUp));
    }
    const box = doc.getElementById('settingsSearch');
    box.value = '展开快慢'; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
    const found = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    assert(found.includes('悬停等待时间'), 'Found by the old name: ' + found.join());
    box.value = ''; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
  });
  await test('预览桌面时保持栅栏可见 stands under 显示桌面 (Win+D) 时, is off, posts, says what it costs and is found by Aero Peek (GitHub #275)', async () => {
    const box = doc.querySelector('[data-bind=keepInDesktopPeek]'), card = box.closest('.card');
    assert(card.previousElementSibling === doc.querySelector('[data-bind=showDesktop]').closest('.card'), 'Not under 显示桌面 (Win+D) 时');
    assert(box.getAttribute('aria-checked') === 'false', 'On by default');
    assert(card.querySelector('.s').textContent.includes('切换虚拟桌面的动画里看不到栅栏'), 'The cost is not said');
    box.click(); await settle();
    assert(current().settings.keepInDesktopPeek === true && box.getAttribute('aria-checked') === 'true', 'The switch did not post');
    box.click(); await settle();
    const search = doc.getElementById('settingsSearch');
    search.value = 'aero peek'; search.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
    const found = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    assert(found.includes('预览桌面 (Win+逗号) 时保持栅栏可见'), 'Found by Aero Peek: ' + found.join());
    search.value = ''; search.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); await settle();
  });
  await test('悬停等待时间 shows while a rolled fence expands on hover or tabs switch on hover', async () => {
    const card = doc.getElementById('hoverSpeedCard'), tabs = doc.querySelector('[data-bind="rollUp.switchTabOnHover"]');
    assert(!card.hidden, 'Hidden with hover expand');
    change(doc, 'rollExpand', 'click'); await settle();
    assert(card.hidden, 'Shown with click expand and no tab hover');
    tabs.click(); await settle();
    assert(current().settings.rollUp.switchTabOnHover === true && !card.hidden, 'Hidden with the tab hover switch on');
    change(doc, 'rollExpand', 'double'); await settle();
    assert(!card.hidden, 'Hidden with double-click expand and the tab hover switch on');
    tabs.click(); await settle();
    assert(card.hidden, 'Still shown after the tab hover switch went off');
    change(doc, 'rollExpand', 'hover'); await settle();
    assert(!card.hidden, 'Hidden after hover expand came back');
  });
  await test('常规 has the new headings in order, one card for the Windows desktop shortcut', async () => {
    doc.querySelector('[data-page=general]').click();
    const heads = [...doc.querySelectorAll('#page-general h3')].map(h => h.textContent).join(' / ');
    assert(heads === '语言 / 外观 / 图标 / 桌面与启动 / 隐藏栅栏 / 收起与展开 / 标题栏与标签页 / 吸附与对齐', 'Headings: ' + heads);
    const wd = doc.getElementById('wdHotkeyCard');
    assert(wd.contains(doc.getElementById('wdHotkey')) && !wd.classList.contains('child') && wd.querySelector('.t').textContent === '临时显示 Windows 桌面', 'The shortcut box is not in the 临时显示 Windows 桌面 card');
    assert(doc.getElementById('wdHotkeyHelp').textContent.includes('隐藏所有栅栏'), 'The card does not say what it does: ' + doc.getElementById('wdHotkeyHelp').textContent);
    const textColor = doc.querySelector('[data-bind=labelColor]').closest('.card');
    assert(textColor.querySelector('.t').textContent === '文字颜色' && textColor.querySelector('.s').textContent.includes('栅栏标题'), 'Text colour card not renamed');
    const firstCard = doc.querySelector('#page-general .card');
    assert(firstCard.querySelector('[data-bind=language]'), 'The language is not the first card');
  });
  const key = (target, k, keyCode) => target.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: k, keyCode, bubbles: true, cancelable: true }));
  await test('查找设置 lists matching cards of every page and opens the one picked', async () => {
    doc = await reset();
    const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
    const type = text => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); };
    const rows = () => [...list.querySelectorAll('[role=option]')];
    const titles = () => rows().map(r => r.querySelector('b').textContent);
    type('隐藏');
    assert(!list.hidden && box.getAttribute('aria-expanded') === 'true', 'List not shown');
    assert(titles().includes('为空时自动隐藏') && titles().includes('隐藏标题栏右侧的项目数和折叠箭头'), 'Cards of other pages missing: ' + titles().join(' | '));
    // Title hits come before help-line hits: 临时显示 Windows 桌面 says 隐藏 only in its help line.
    assert(titles().indexOf('自动隐藏滚动条') < titles().indexOf('临时显示 Windows 桌面'), 'Order: ' + titles().join(' | '));
    const wd = rows()[titles().indexOf('临时显示 Windows 桌面')];
    assert(wd.querySelector('small').textContent.startsWith('常规 › 隐藏栅栏 · ') && wd.querySelector('small mark'), 'Path or snippet missing: ' + wd.textContent);
    // A card its page hides now (the keep switch while the Windows icons show) stays out.
    assert(!titles().includes('退出 PecoFence 时保持 Windows 桌面图标隐藏'), 'A hidden card was listed');
    // ↓ and Enter open the pick on its page, tinted, with the focus on its control.
    const target = titles().indexOf('为空时自动隐藏');
    for (let i = 0; i < target; i++) key(box, 'ArrowDown', 40);
    assert(rows()[target].getAttribute('aria-selected') === 'true' && box.getAttribute('aria-activedescendant') === 'searchHit' + target, 'Arrow keys did not move');
    key(box, 'Enter', 13); await settle();
    const card = doc.querySelector('[data-fence="hideWhenEmpty"]').closest('.card');
    assert(doc.getElementById('page-fences').classList.contains('on') && card.classList.contains('found') && list.hidden, 'The pick did not open its page');
    assert(card.contains(doc.activeElement), 'Focus not on the picked card');
    // A list choice is found too, and a click opens its card.
    type('也显示“桌面”栅栏');
    assert(rows().length === 1 && titles()[0] === 'Windows 桌面图标', 'A list choice was not found: ' + titles().join(' | '));
    rows()[0].dispatchEvent(new frame.contentWindow.MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    rows()[0].click(); await settle();
    assert(doc.getElementById('page-general').classList.contains('on') && doc.getElementById('desktopIcons').closest('.card').classList.contains('found'), 'A click did not open the card');
    assert(doc.querySelectorAll('.card.found').length === 1, 'An earlier pick still carries its tint');
    await new Promise(resolve => setTimeout(resolve, 2600));
    assert(!doc.querySelector('.card.found, .card.fading'), 'The tint did not go');
    // Every word must occur; nothing found says so; Esc closes and clears.
    type('图标 快捷方式');
    assert(titles().includes('显示快捷方式箭头') && !titles().includes('图标着色'), 'Two words: ' + titles().join(' | '));
    type('zzzz');
    assert(!rows().length && !list.hidden && list.textContent.includes('zzzz'), 'No-match message missing');
    key(box, 'Escape', 27);
    assert(list.hidden && box.value === '', 'Esc did not clear');
  });
  await test('查找设置 matches pinyin, characters in order and other names', async () => {
    doc = await reset();
    const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
    const type = text => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); };
    const titles = () => [...list.querySelectorAll('[role=option] b')].map(b => b.textContent);
    const row = title => [...list.querySelectorAll('[role=option]')].find(r => r.querySelector('b').textContent === title);
    box.focus(); await settle();
    assert(frame.contentWindow.testPinyinAsked && frame.contentWindow.testPinyinAsked.includes('隐'), 'The page did not ask for pinyin');
    type('yc');
    assert(titles().includes('自动隐藏滚动条') && row('自动隐藏滚动条').querySelector('b mark').textContent === '隐藏', 'Pinyin initials: ' + titles().join(' | '));
    type('zdyc');
    assert(titles()[0] === '自动隐藏滚动条', 'Mixed pinyin: ' + titles().join(' | '));
    type('隐滚');
    assert(titles()[0] === '自动隐藏滚动条' && row('自动隐藏滚动条').querySelectorAll('b mark').length === 2, 'Characters in order: ' + titles().join(' | '));
    type('开机');
    assert(titles()[0] === '随 Windows 启动' && row('随 Windows 启动').querySelector('small mark').textContent === '开机', 'Other name: ' + titles().join(' | '));
    type('kaiji');
    assert(titles()[0] === '随 Windows 启动', 'Pinyin of another name: ' + titles().join(' | '));
    type('热键');
    assert(titles().includes('快捷键') && titles().includes('临时显示 Windows 桌面'), 'Hotkey names: ' + titles().join(' | '));
    // Exact and prefix hits rank above looser ones.
    type('快捷键');
    assert(titles()[0] === '快捷键', 'An exact title is not first: ' + titles().join(' | '));
    // A long help line is matched only as it is, not by scattered characters.
    type('桌图');
    assert(!titles().includes('自动隐藏滚动条'), 'Scattered characters matched a help line: ' + titles().join(' | '));
    key(box, 'Escape', 27);
  });
  await test('In English the search matches in-order letters and other names, without pinyin', async () => {
    doc = await reset();
    change(doc, 'language', 'en'); await settle();
    const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
    const type = text => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); };
    const titles = () => [...list.querySelectorAll('[role=option] b')].map(b => b.textContent);
    frame.contentWindow.testPinyinAsked = '';
    box.focus(); await settle();
    assert(!frame.contentWindow.testPinyinAsked, 'Pinyin asked in English');
    type('hdsb');
    assert(titles().includes('Automatically hide scrollbars'), 'In-order letters: ' + titles().join(' | '));
    type('hotkey');
    assert(titles().includes('Keyboard shortcut'), 'Other name in English: ' + titles().join(' | '));
    type('startup');
    assert(titles()[0] === 'Start with Windows', 'Start with Windows not first: ' + titles().join(' | '));
    // Another name that matches cleanly ranks above letters scattered over a title.
    type('dark mode');
    assert(titles()[0] === 'Color mode', 'Color mode not first: ' + titles().join(' | '));
    key(box, 'Escape', 27);
    change(doc, 'language', 'zh-CN'); await settle();
    doc.querySelector('[data-page=general]').click();
  });
  await test('Ctrl+F goes to 查找设置, and the search follows the language', async () => {
    doc = await reset();
    const box = doc.getElementById('settingsSearch');
    doc.querySelector('[data-page=rules]').click();
    doc.body.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: 'f', keyCode: 70, ctrlKey: true, bubbles: true, cancelable: true }));
    assert(doc.activeElement === box, 'Ctrl+F did not focus the box');
    change(doc, 'language', 'en'); await settle();
    assert(box.placeholder === 'Find a setting', 'Placeholder not translated: ' + box.placeholder);
    box.value = 'scrollbar'; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true }));
    const titles = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    assert(titles.includes('Automatically hide scrollbars'), 'English search failed: ' + titles.join(' | '));
    key(box, 'Escape', 27);
    change(doc, 'language', 'zh-CN'); await settle();
    doc.querySelector('[data-page=general]').click();
  });
  await test('Colour swatches drive the hidden selects and keep keyboard focus', async () => {
    const swatches = doc.getElementById('iconTintSwatches');
    const red = swatches.querySelector('[data-value=E74856]');
    red.focus(); red.click(); await settle();
    assert(rgbHex(current().settings.icons.tintRgb) === 'E74856', 'Swatch did not post the tint');
    assert(doc.getElementById('iconTint').value === 'E74856' && red.getAttribute('aria-checked') === 'true', 'Swatch state not reflected');
    assert(doc.activeElement === red && red.tabIndex === 0, 'Swatch lost focus after the host refresh');
    assert(!doc.getElementById('iconTintStrength').disabled, 'Strength unavailable with a tint');
    red.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); await settle();
    assert(doc.activeElement.dataset.value === '8764B8' && doc.getElementById('iconTint').value === '8764B8', 'Arrow key did not move the selection');
    swatches.querySelector('[data-value=""]').click(); await settle();
    assert(current().settings.icons.tintRgb === null && doc.getElementById('iconTintStrength').disabled, 'No-tint swatch did not clear the tint');
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    const blue = doc.querySelector('#fenceTintSwatches [data-value="0078D4"]');
    blue.click(); await settle();
    const sent = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(sent.prop === 'tint' && sent.value === '0078D4', 'Fence tint swatch did not post setFence');
    assert(doc.querySelector('#fenceTintSwatches [data-value="0078D4"]').getAttribute('aria-checked') === 'true', 'Fence tint swatch not selected after refresh');
    doc.querySelector('#fenceTintSwatches [data-value=""]').click(); await settle();
  });
  await test('The custom colour swatch opens the colour dialog and stands for a colour off the palette', async () => {
    doc.querySelector('[data-page=general]').click();
    const swatches = doc.getElementById('iconTintSwatches');
    const custom = swatches.children[1];
    assert(custom.classList.contains('custom') && custom.getAttribute('aria-checked') === 'false', 'Custom swatch not right after no tint');
    const none = swatches.children[0];
    none.focus();
    none.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); await settle();
    assert(doc.activeElement === custom && !frame.contentWindow.testMessages.some(m => m.name === 'pickColor'), 'Arrow key did not just focus the custom swatch');
    custom.click(); await settle(); await settle();
    const asked = frame.contentWindow.testMessages.filter(m => m.name === 'pickColor').at(-1);
    assert(asked && asked.target === 'iconTint', 'Colour dialog not requested');
    assert(rgbHex(current().settings.icons.tintRgb) === '123456', 'Picked colour not posted');
    assert(custom.classList.contains('set') && custom.getAttribute('aria-checked') === 'true' && custom.dataset.value === '123456', 'Custom swatch does not show the picked colour');
    assert(swatches.children.length === doc.getElementById('iconTint').options.length, 'Picked colour added a second swatch');
    const keepsColour = (b) => b.classList.contains('set') && b.getAttribute('aria-checked') === 'false' && b.style.getPropertyValue('--swatch') === '#123456';
    swatches.querySelector('[data-value="60CDFF"]').click(); await settle();
    assert(keepsColour(custom), 'Custom swatch lost its colour when a palette colour was chosen');
    custom.click(); await settle();
    assert(frame.contentWindow.testMessages.filter(m => m.name === 'pickColor').at(-1).color === '123456', 'Colour dialog not opened on the kept colour');
    await settle();
    swatches.querySelector('[data-value=""]').click(); await settle();
    assert(keepsColour(custom), 'Custom swatch lost its colour when the tint was cleared');
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-a');
    doc.querySelector('#fenceTintSwatches .custom').click(); await settle(); await settle();
    const sent = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(sent.prop === 'tint' && sent.value === '123456', 'Fence custom tint did not post setFence');
    assert(doc.querySelector('#fenceTintSwatches .custom').getAttribute('aria-checked') === 'true', 'Fence custom swatch not selected after refresh');
    doc.querySelector('#fenceTintSwatches [data-value=""]').click(); await settle();
    assert(keepsColour(doc.querySelector('#fenceTintSwatches .custom')), 'Fence custom swatch lost its colour');
  });
  await test('Title alignment is posted and previewed; fully transparent fences show their preset', async () => {
    doc.querySelector('[data-page=general]').click();
    const align = doc.querySelector('[data-bind=titleAlign]');
    assert(align.value === 'left', 'Saved alignment not shown');
    for (const value of ['center', 'right']) {
      align.value = value;
      align.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
      await settle();
      assert(current().settings.titleAlign === value, 'Alignment not posted: ' + value);
      const title = doc.querySelector('.tile-fluent .preview-title');
      assert(frame.contentWindow.getComputedStyle(title).textAlign === value, 'Preview title not aligned ' + value);
    }
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-b');
    assert(doc.querySelector('[data-fence=opacity]').value === 'transparent', 'Fully transparent preset not shown');
    pickFence(doc, 'fence-a');
    change(doc, 'fenceOpacity', 'transparent'); await settle();
    const sent = frame.contentWindow.testMessages.filter(m => m.type === 'setFence').at(-1);
    assert(sent.id === 'fence-a' && sent.prop === 'opacity' && sent.value === 'transparent', 'Fully transparent not posted');
    assert(doc.querySelector('[data-fence=opacity]').value === 'transparent', 'Refreshed opacity not reflected');
  });
  await test('Tab bar position is shown and posted', async () => {
    doc.querySelector('[data-page=general]').click();
    const bar = doc.querySelector('[data-bind=tabBar]');
    assert(bar.value === 'top', 'Saved tab bar position not shown');
    for (const value of ['left', 'top']) {
      bar.value = value;
      bar.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
      await settle();
      assert(current().settings.tabBar === value, 'Tab bar position not posted: ' + value);
    }
  });
  await test('Icon name colour is shown and posted', async () => {
    doc.querySelector('[data-page=general]').click();
    const color = doc.querySelector('[data-bind=labelColor]');
    assert(color.value === 'auto', 'Saved icon name colour not shown');
    for (const value of ['white', 'black', 'auto']) {
      color.value = value;
      color.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true }));
      await settle();
      assert(current().settings.labelColor === value, 'Icon name colour not posted: ' + value);
    }
  });
  await test('Rule rows are compact and the new-rule form opens when needed', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    const panel = doc.getElementById('nrPanel');
    assert(!panel.open, 'New-rule form open although rules exist');
    for (const row of doc.querySelectorAll('#ruleList .rule')) {
      assert(row.getBoundingClientRect().height <= 64, 'Rule row keeps dead space: ' + row.getBoundingClientRect().height);
    }
    change(doc, 'nrKind', 'ext'); change(doc, 'nrValue', ' ');
    await add(doc);
    assert(panel.open && doc.activeElement.id === 'nrValue', 'Validation error did not reveal the field');
  });
  // Rule editing (feedback #104): the row of a listed rule opens into the rule form in place.
  const edit = async (doc, id) => { doc.querySelector(`[data-row-id="${id}"] [data-act=edit]`).click(); await settle(); return doc.querySelector(`[data-row-id="${id}"] .redit`); };
  const setValue = (el, value) => { el.value = value; el.dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); };
  await test('A rule is edited in place: name, target and condition change; id, switch and place stay', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    current().rules.list[1].enabled = false;
    frame.contentWindow.testRefresh(); await settle();
    const form = await edit(doc, 'rule-b');
    assert(form && doc.activeElement === form.querySelector('.r-name'), 'Editor did not open with the name focused');
    assert(form.querySelector('.r-name').value === 'Images' && form.querySelector('.r-target').value === 'fence-b', 'Editor not filled');
    assert(![...form.querySelector('.r-target').options].some(o => o.value === 'portal'), 'Portal offered as a routing target');
    const blocks = form.querySelectorAll('.cond');
    assert(blocks.length === 1 && blocks[0].querySelector('.c-kind').value === 'ext' && blocks[0].querySelector('.c-text').value === 'png', 'Condition not filled');
    assert(blocks[0].querySelector('.c-del').hidden, 'The only condition can be removed');
    const main = doc.querySelector('main');
    assert(main.scrollWidth <= main.clientWidth + 1, 'Open editor overflows the narrow window');
    form.querySelector('.r-name').value = 'Pictures';
    setValue(form.querySelector('.r-target'), 'inbox');
    blocks[0].querySelector('.c-text').value = 'png, .jpg';
    form.querySelector('[data-act=save]').click(); await settle();
    const list = current().rules.list, r = list[1];
    assert(list.map(x => x.id).join() === 'rule-a,rule-b', 'Edited rule moved');
    assert(r.name === 'Pictures' && r.target === 'inbox' && r.enabled === false && r.priorityClass === 'type'
      && JSON.stringify(r.allOf) === '[{"cond":"ext","value":["png","jpg"]}]', 'Edit not saved: ' + JSON.stringify(r));
    assert(!doc.querySelector('#ruleList .redit'), 'Editor still open after saving');
    assert(doc.activeElement.dataset.act === 'edit' && doc.activeElement.closest('[data-row-id]').dataset.rowId === 'rule-b', 'Focus not back on the edit button');
    assert(doc.querySelector('[data-row-id="rule-b"] .conds').textContent.includes('png、jpg'), 'Row summary not updated');
  });
  await test('A host refresh keeps an open editor, its draft and focus; Cancel changes nothing', async () => {
    const form = await edit(doc, 'rule-a');
    form.querySelector('.r-name').value = 'Draft name';
    form.querySelector('.r-name').focus();
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.querySelector('[data-row-id="rule-a"] .redit') === form && form.querySelector('.r-name').value === 'Draft name', 'Host refresh dropped the editor or its draft');
    assert(doc.activeElement === form.querySelector('.r-name'), 'Host refresh moved focus out of the editor');
    const before = JSON.stringify(current().rules);
    form.querySelector('[data-act=cancel]').click(); await settle();
    assert(JSON.stringify(current().rules) === before && current().rules.list[0].name === 'Documents', 'Cancel changed the rule');
    assert(!doc.querySelector('#ruleList .redit') && doc.activeElement.dataset.act === 'edit', 'Cancel did not close the editor onto the edit button');
  });
  await test('Every condition of a rule is shown and kept, one only the CLI writes as text', async () => {
    current().rules.list[0] = { id: 'rule-c', name: '待清理', enabled: true, target: { fence: 'fence-a' }, template: 'cleanup', priorityClass: 'type',
      allOf: [{ cond: 'type', value: ['installers', 'archives'] }, { cond: 'idleDays', value: { min: 30 } }, { cond: 'name', value: { op: 'is', value: 'a.zip' } }] };
    frame.contentWindow.testRefresh(); await settle();
    let form = await edit(doc, 'rule-c');
    const blocks = form.querySelectorAll('.cond');
    assert(blocks.length === 3, 'Not every condition shown');
    assert([...blocks[0].querySelectorAll('.c-cats input:checked')].map(i => i.value).join() === 'archives,installers', 'Type boxes not ticked');
    assert(blocks[1].querySelector('.c-kind').value === 'idle' && blocks[1].querySelector('.c-days').value === '30', 'Idle days not filled');
    assert(!blocks[2].querySelector('.c-kind') && blocks[2].textContent.includes('a.zip'), 'CLI-only condition not shown as its summary');
    assert([...blocks].every(b => !b.querySelector('.c-del').hidden), 'Conditions cannot be removed');
    form.querySelector('[data-act=save]').click(); await settle();
    let r = current().rules.list[0];
    assert(JSON.stringify(r.allOf) === '[{"cond":"type","value":["archives","installers"]},{"cond":"idleDays","value":{"min":30}},{"cond":"name","value":{"op":"is","value":"a.zip"}}]', 'Saving unchanged conditions changed them: ' + JSON.stringify(r.allOf));
    assert(r.id === 'rule-c' && r.template === 'cleanup' && r.priorityClass === 'type', 'Id, template tag or class lost');
    form = await edit(doc, 'rule-c');
    form.querySelectorAll('.cond')[2].querySelector('.c-del').click();
    form.querySelectorAll('.cond')[1].querySelector('.c-del').click();
    assert(form.querySelectorAll('.cond').length === 1 && form.querySelector('.cond .c-del').hidden && doc.activeElement === form.querySelector('.c-add'), 'Removing conditions misbehaved');
    form.querySelector('[data-act=save]').click(); await settle();
    r = current().rules.list[0];
    assert(r.allOf.length === 1 && r.allOf[0].cond === 'type' && r.name === '待清理', 'Removed conditions were saved');
  });
  await test('A rule for downloaded files needs no value, says what counts and keeps its other conditions', async () => {
    doc = await reset(); rulesPage(doc);
    change(doc, 'nrKind', 'web');
    const shown = cls => doc.querySelector('#nrCond .' + cls).style.display !== 'none';
    assert(!shown('c-value') && !shown('c-none') && shown('c-web'), 'The value part of the downloaded-files condition is wrong');
    assert(doc.querySelector('#nrCond .c-web').textContent.includes('解压'), 'What does not count is not said');
    await add(doc);
    const rule = current().rules.list[0];
    assert(JSON.stringify(rule.allOf) === '[{"cond":"fromWeb","value":null}]' && rule.name === '从网上下载的文件' && rule.priorityClass === 'custom', 'Downloaded-files rule wrong: ' + JSON.stringify(rule));
    const form = await edit(doc, rule.id);
    assert(form.querySelector('.c-kind').value === 'web', 'The editor does not show the condition');
    form.querySelector('[data-act=save]').click(); await settle();
    assert(JSON.stringify(current().rules.list[0].allOf) === '[{"cond":"fromWeb","value":null}]', 'Saving unchanged changed it');
    change(doc, 'nrKind', 'type');
  });
  await test('The new-rule form combines several conditions', async () => {
    rulesPage(doc);
    change(doc, 'nrKind', 'ext'); change(doc, 'nrValue', 'png');
    doc.getElementById('nrAddCond').click();
    const extra = doc.querySelector('#nrConds .cond:not(#nrCond)');
    assert(extra && !extra.querySelector('[id]:not(.c-hint)'), 'Added condition missing or reuses ids');
    assert(extra.querySelector('.c-text').getAttribute('aria-describedby') === extra.querySelector('.c-hint').id, 'Hint of the added condition not tied to its field');
    setValue(extra.querySelector('.c-kind'), 'startsWith');
    assert(extra.querySelector('.c-text').placeholder === 'IMG_' && extra.querySelector('.c-value').style.display === '', 'Added condition did not follow its kind');
    extra.querySelector('.c-text').value = 'IMG_';
    doc.getElementById('nrName').value = '';
    await add(doc);
    const r = current().rules.list[0];
    assert(JSON.stringify(r.allOf) === '[{"cond":"ext","value":["png"]},{"cond":"name","value":{"op":"startsWith","value":"IMG_"}}]' && r.priorityClass === 'type', 'Combined rule wrong: ' + JSON.stringify(r));
    assert(r.name === '扩展名：png，且 名称开头是“IMG_”', 'Unnamed rule not named after both conditions: ' + r.name);
    assert(!doc.querySelector('#nrConds .cond:not(#nrCond)'), 'Added condition left in the form');
  });
  await test('An editor error points at its own field and leaves the new-rule form closed', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    const form = await edit(doc, 'rule-a');
    form.querySelector('.c-text').value = ' ';
    form.querySelector('[data-act=save]').click(); await settle();
    assert(errorShown(doc) && doc.activeElement === form.querySelector('.c-text'), 'Error did not focus the editor field');
    assert(!doc.getElementById('nrPanel').open, 'Error opened the new-rule form');
    assert(current().rules.list[0].allOf[0].value[0] === 'txt', 'Invalid edit saved');
  });
  await test('A language switch keeps an open editor and its draft and translates it', async () => {
    const form = doc.querySelector('[data-row-id="rule-a"] .redit');
    form.querySelector('.c-text').value = 'md';
    form.querySelector('.c-add').click();
    doc.querySelector('[data-page=general]').click();
    change(doc, 'language', 'en'); await settle();
    doc.querySelector('[data-page=rules]').click();
    const now = doc.querySelector('[data-row-id="rule-a"] .redit'), text = frame.contentWindow.PecoFenceI18n.text;
    assert(now && now.querySelectorAll('.cond').length === 2 && now.querySelector('.c-text').value === 'md', 'Editor or draft lost');
    assert(doc.querySelector('[data-row-id="rule-a"] .re-head .t').textContent === text('编辑规则') && now.querySelector('[data-act=save]').textContent === text('保存'), 'Editor frame not translated');
    const added = now.querySelectorAll('.cond')[1];
    assert(added.querySelector('.c-kind option[value=ext]').textContent === text('扩展名（逗号分隔）') && added.querySelector('.c-cats label').textContent === text('程序'), 'Added condition not translated');
    assert(added.querySelector('.c-max').placeholder === text('不限') && added.querySelector('.c-text').getAttribute('aria-label') === text('条件值')
      && added.querySelector('.c-del').title === text('删除条件'), 'Placeholder or field name of the added condition not translated');
    change(doc, 'language', 'zh-CN'); await settle();
  });
  await test('Every page fits compact windows in both materials and colour modes', async () => {
    for (const width of [704, 480]) {
      frame.style.width = width + 'px';
      for (const material of ['fluent', 'liquidGlass']) {
      current().settings.themeStyle = material;
      for (const mode of ['dark', 'light']) {
        current().themeMode = mode;
        frame.contentWindow.testRefresh();
        for (const page of ['general', 'fences', 'rules', 'tools', 'layout', 'about']) {
          doc.querySelector(`[data-page=${page}]`).click();
          await settle();
          const main = doc.querySelector('main');
          assert(main.scrollWidth <= main.clientWidth + 1, `${page} overflows at ${width}px in ${material}/${mode}`);
          assert(doc.documentElement.scrollWidth <= width, `App overflows at ${width}px`);
        }
      }
      }
    }
    current().settings.themeStyle = 'fluent';
    frame.contentWindow.testRefresh();
    frame.style.width = '704px';
  });
  await test('Decorative icons are hidden from assistive technology after refresh', async () => {
    frame.contentWindow.testRefresh();
    for (const el of doc.querySelectorAll('.ic, .glyph')) {
      assert(el.getAttribute('aria-hidden') === 'true', 'Decorative glyph is announced');
    }
    assert(doc.getElementById('toast').getAttribute('role') === 'status', 'Status announcement missing');
  });
  // Rules the CLI wrote: `rule add --name-contains " (1)"` keeps the spaces, `--json` any value.
  const cliRule = allOf => { current().rules.list[0] = { id: 'rule-cli', name: 'From the CLI', enabled: true, target: { fence: 'fence-a' }, allOf, priorityClass: 'name' }; frame.contentWindow.testRefresh(); };
  await test('Values with spaces or quotes at either end are shown in quotes and saved unchanged', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    const allOf = [{ cond: 'name', value: { op: 'contains', value: ' (1)' } }, { cond: 'name', value: { op: 'endsWith', value: ' - 副本' } },
      { cond: 'name', value: { op: 'startsWith', value: '"draft"' } }, { cond: 'name', value: { op: 'notContains', value: 'backup' } },
      { cond: 'glob', value: ' *.tmp' }, { cond: 'shortcutTarget', value: { op: 'contains', value: ' steam ' } }];
    cliRule(allOf); await settle();
    const form = await edit(doc, 'rule-cli');
    const shown = [...form.querySelectorAll('.cond .c-text')].map(i => i.value);
    assert(JSON.stringify(shown) === JSON.stringify(['" (1)"', '" - 副本"', '\'"draft"\'', 'backup', '" *.tmp"', '" steam "']), 'Values not shown so they read back: ' + JSON.stringify(shown));
    form.querySelector('.r-name').value = 'Renamed';
    form.querySelector('[data-act=save]').click(); await settle();
    const r = current().rules.list[0];
    assert(r.name === 'Renamed' && JSON.stringify(r.allOf) === JSON.stringify(allOf), 'Saving changed the values: ' + JSON.stringify(r.allOf));
  });
  await test('Values the form would split or refuse stay as text and are kept, so the rule still saves', async () => {
    const odd = [{ cond: 'exactName', value: ['a,b.txt', 'c.txt'] }, { cond: 'idleDays', value: { min: 0 } },
      { cond: 'sizeMb', value: { min: null, max: null } }, { cond: 'createdTime', value: { from_min: 1500, to_min: 60 } }];
    const plain = [{ cond: 'exactName', value: ['todo.txt', 'notes.md'] }, { cond: 'idleDays', value: { min: 7 } }];
    cliRule([...odd, ...plain]); await settle();
    const form = await edit(doc, 'rule-cli'), blocks = [...form.querySelectorAll('.cond')];
    assert(blocks.slice(0, 4).every(b => !b.querySelector('.c-kind') && b.querySelector('.c-fixed')), 'A value the form cannot keep is editable');
    assert(blocks[0].textContent.includes('a,b.txt') && blocks[4].querySelector('.c-text').value === 'todo.txt, notes.md' && blocks[5].querySelector('.c-days').value === '7', 'Conditions not shown');
    form.querySelector('.r-name').value = 'Renamed again';
    form.querySelector('[data-act=save]').click(); await settle();
    const r = current().rules.list[0];
    assert(!doc.querySelector('#ruleList .redit') && !errorShown(doc), 'Save refused');
    assert(r.name === 'Renamed again' && JSON.stringify(r.allOf) === JSON.stringify([...odd, ...plain]), 'Saving changed the conditions: ' + JSON.stringify(r.allOf));
  });
  await test('Esc in an editor cancels like Cancel, except while an IME composes', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    const form = await edit(doc, 'rule-a'), name = form.querySelector('.r-name'), before = JSON.stringify(current().rules);
    name.value = 'Draft';
    const esc = isComposing => name.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true, isComposing }));
    esc(true); await settle();
    assert(doc.querySelector('[data-row-id="rule-a"] .redit') === form && name.value === 'Draft', 'Esc ending an IME composition closed the editor');
    esc(false); await settle();
    assert(!doc.querySelector('#ruleList .redit') && JSON.stringify(current().rules) === before, 'Esc did not cancel the edit');
    assert(doc.activeElement.dataset.act === 'edit' && doc.activeElement.closest('[data-row-id]').dataset.rowId === 'rule-a', 'Esc did not return focus to the edit button');
  });
  await test('One editor at a time: other edit buttons are off until it closes', async () => {
    const form = await edit(doc, 'rule-a');
    form.querySelector('.r-name').value = 'Draft';
    frame.contentWindow.testRefresh(); await settle();
    const other = doc.querySelector('[data-row-id="rule-b"] [data-act=edit]');
    assert(other.disabled, 'Another rule can be opened while one is being edited');
    other.click(); await settle();
    assert(doc.querySelector('[data-row-id="rule-a"] .redit') === form && form.querySelector('.r-name').value === 'Draft' && !doc.querySelector('[data-row-id="rule-b"] .redit'), 'The first draft was dropped');
    form.querySelector('[data-act=cancel]').click(); await settle();
    assert(!doc.querySelector('[data-row-id="rule-b"] [data-act=edit]').disabled, 'Edit buttons stay off after the editor closed');
  });
  await test('An editor whose fence is deleted shows the desktop fence, the same as when opened again', async () => {
    const form = await edit(doc, 'rule-b');
    current().fences = current().fences.filter(f => f.id !== 'fence-b');
    frame.contentWindow.testRefresh(); await settle();
    assert(form.querySelector('.r-target').value === 'inbox', 'Refresh picked another fence: ' + form.querySelector('.r-target').value);
    form.querySelector('[data-act=cancel]').click(); await settle();
    const again = await edit(doc, 'rule-b');
    assert(again.querySelector('.r-target').value === 'inbox', 'Reopened editor picked another fence: ' + again.querySelector('.r-target').value);
  });
  await test('A condition box with its cross lays out like the first one without it', async () => {
    doc = await reset();
    rulesPage(doc);
    change(doc, 'nrKind', 'ext');
    doc.getElementById('nrAddCond').click();
    const [first, added] = doc.querySelectorAll('#nrConds .cond');
    setValue(added.querySelector('.c-kind'), 'ext');
    assert(first.querySelector('.c-del').hidden && !added.querySelector('.c-del').hidden, 'Cross shown on the wrong box');
    const at = block => { const box = block.querySelector('.c-box').getBoundingClientRect(), value = block.querySelector('.c-text').getBoundingClientRect(); return [value.left - box.left, value.top - box.top, value.width].map(Math.round).join(); };
    const was = frame.style.width;
    for (const width of [704, 960]) {
      frame.style.width = width + 'px'; await settle();
      assert(at(first) === at(added), `Boxes differ at ${width}px: ${at(first)} vs ${at(added)}`);
    }
    const box = first.querySelector('.c-box').getBoundingClientRect(), value = first.querySelector('.c-text').getBoundingClientRect();
    assert(value.left > box.left + box.width / 3, 'Type and value no longer side by side in a wide window');
    frame.style.width = was;
  });
  await test('Idle days outside 1 to 36500 are refused with the range, in the editor and the new-rule form', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    const form = await edit(doc, 'rule-a'), before = JSON.stringify(current().rules);
    const block = form.querySelector('.cond');
    setValue(block.querySelector('.c-kind'), 'idle');
    const range = frame.contentWindow.PecoFenceI18n.format('闲置天数必须在 1 到 {0} 之间', 36500);
    for (const days of ['99999999999', '36501', '0']) {
      block.querySelector('.c-days').value = days;
      form.querySelector('[data-act=save]').click(); await settle();
      assert(errorShown(doc) && doc.getElementById('toastText').textContent === range && doc.activeElement === block.querySelector('.c-days'), days + ' idle days not refused with the range');
      assert(JSON.stringify(current().rules) === before && doc.querySelector('[data-row-id="rule-a"] .redit') === form, days + ' idle days saved or the editor closed');
    }
    block.querySelector('.c-days').value = '36500';
    form.querySelector('[data-act=save]').click(); await settle();
    assert(JSON.stringify(current().rules.list[0].allOf) === '[{"cond":"idleDays","value":{"min":36500}}]', '36500 idle days not saved');
    rulesPage(doc);
    change(doc, 'nrKind', 'idle'); change(doc, 'nrIdleDays', '99999999999');
    const count = ruleCount(doc);
    await add(doc);
    assert(ruleCount(doc) === count && errorShown(doc) && doc.activeElement.id === 'nrIdleDays', 'New-rule form accepted 99999999999 idle days');
  });
  await test('A rule list the host refuses comes back as stored, with an error instead of the saved toast', async () => {
    doc = await reset();
    doc.querySelector('[data-page=rules]').click();
    frame.contentWindow.testRefuseRules = true;
    doc.querySelector('[data-row-id="rule-a"] [data-act=toggle]').click(); await settle();
    const text = doc.getElementById('toastText').textContent;
    assert(errorShown(doc) && text === '没能保存这次改动，规则已恢复原样', 'No error after a refused list: ' + text);
    assert(doc.querySelector('[data-row-id="rule-a"] [data-act=toggle]').classList.contains('on'), 'The refused switch change stayed on the page');
    const form = await edit(doc, 'rule-a');
    form.querySelector('.r-name').value = 'Refused name';
    form.querySelector('[data-act=save]').click(); await settle();
    assert(errorShown(doc) && doc.querySelector('[data-row-id="rule-a"] .t').textContent === 'Documents', 'The refused rename stayed on the page');
    frame.contentWindow.testRefuseRules = false;
  });

  doc = await reset();
  rulesPage(doc);
  await test('Type and weekday rules validate empty groups and accept multiple selections', async () => {
    for (const [kind, group, values, label] of [
      ['type', 'nrCats', ['documents', 'images'], '类型：文档、图片'],
      ['weekday', 'nrWeek', ['0', '6'], '创建于周一、周日'],
    ]) {
      change(doc, 'nrKind', kind);
      const count = ruleCount(doc);
      await add(doc);
      assert(ruleCount(doc) === count && errorShown(doc), kind + ' accepted an empty group');
      for (const value of values) doc.querySelector(`#${group} input[value="${value}"]`).click();
      change(doc, 'nrName', '工作 <draft> & QA');
      await add(doc);
      assert(ruleCount(doc) === count + 1, kind + ' rejected selected values');
      assert(doc.querySelector('#ruleList .rule:first-child .t').textContent === '工作 <draft> & QA', 'Rule name lost punctuation');
      assert(doc.querySelector('#ruleList .rule:first-child .conds').textContent.includes(label), kind + ' displayed the wrong condition');
    }
  });
  await test('Name conditions reject empty values and describe accepted values', async () => {
    for (const [kind, value, label] of [
      ['contains', '截图', '名称包含“截图”'],
      ['notContains', '备份', '名称不包含“备份”'],
      ['startsWith', 'IMG_', '名称开头是“IMG_”'],
      ['endsWith', '_final', '名称结尾是“_final”'],
      ['exact', 'todo.txt， notes.md', '名称为：todo.txt、notes.md'],
      ['glob', '*.png', '匹配 *.png'],
    ]) {
      change(doc, 'nrKind', kind); change(doc, 'nrValue', ' ');
      const count = ruleCount(doc);
      await add(doc);
      assert(ruleCount(doc) === count && errorShown(doc), kind + ' accepted an empty condition');
      change(doc, 'nrValue', value);
      await add(doc);
      assert(ruleCount(doc) === count + 1, kind + ' rejected a valid condition');
      assert(doc.querySelector('#ruleList .rule:first-child .conds').textContent.includes(label), kind + ' displayed the wrong condition');
    }
  });
  await test('A value typed in quotes is saved without them (feedback #89)', async () => {
    assert(doc.getElementById('nrValueHint').textContent.includes('不用加引号'), 'The hint does not say quotes are not needed');
    assert(doc.getElementById('nrValue').getAttribute('aria-describedby') === 'nrValueHint', 'The hint is not tied to the input');
    for (const [kind, value, saved] of [
      ['contains', '"my report"', { cond: 'name', value: { op: 'contains', value: 'my report' } }],
      ['startsWith', "'my report'", { cond: 'name', value: { op: 'startsWith', value: 'my report' } }],
      ['endsWith', ' “my report” ', { cond: 'name', value: { op: 'endsWith', value: 'my report' } }],
      ['notContains', '‘old copy’', { cond: 'name', value: { op: 'notContains', value: 'old copy' } }],
      ['exact', `"my report.docx", 'notes 2.md'`, { cond: 'exactName', value: ['my report.docx', 'notes 2.md'] }],
      ['exact', '"a b.txt, c d.txt"', { cond: 'exactName', value: ['a b.txt', 'c d.txt'] }],
      ['glob', '"*my report*"', { cond: 'glob', value: '*my report*' }],
      ['target', '"Program Files"', { cond: 'shortcutTarget', value: { op: 'contains', value: 'Program Files' } }],
      ['ext', '"tar.gz"', { cond: 'ext', value: ['tar.gz'] }],
      // Quotes that are not one pair around the whole value stay.
      ['contains', `it's "draft`, { cond: 'name', value: { op: 'contains', value: `it's "draft` } }],
      ['contains', `"a" and "b"`, { cond: 'name', value: { op: 'contains', value: `"a" and "b"` } }],
    ]) {
      change(doc, 'nrKind', kind); change(doc, 'nrValue', value);
      await add(doc);
      const got = JSON.stringify(current().rules.list[0].allOf[0]);
      assert(got === JSON.stringify(saved), kind + ' ' + value + ' saved as ' + got);
    }
    change(doc, 'nrKind', 'contains'); change(doc, 'nrValue', '""');
    const count = ruleCount(doc);
    await add(doc);
    assert(ruleCount(doc) === count && errorShown(doc), 'A pair of quotes alone was accepted');
  });
  await test('Shortcut rules and file/folder filters can route to the desktop inbox', async () => {
    change(doc, 'nrTarget', 'inbox');
    for (const [kind, value, label] of [
      ['target', 'Program Files\\Steam', '快捷方式目标包含“Program Files\\Steam”'],
      ['files', '', '仅文件'],
      ['folders', '', '仅文件夹'],
    ]) {
      change(doc, 'nrKind', kind); change(doc, 'nrValue', value);
      const count = ruleCount(doc);
      await add(doc);
      assert(ruleCount(doc) === count + 1, kind + ' was not added');
      assert(doc.querySelector('#ruleList .rule:first-child .conds').textContent === label + ' → 放入“Desktop”', 'Wrong condition or destination');
      assert(current().rules.list[0].target === 'inbox', 'Inbox target serialized as a virtual fence');
    }
  });
  await test('Deleting the final snapshot preserves a useful keyboard focus target', async () => {
    doc.querySelector('[data-page=layout]').click();
    const button = doc.querySelector('#snapList [data-act=del]');
    button.focus(); button.click(); await settle();
    assert(doc.activeElement.id === 'snapName', 'Snapshot deletion lost focus');
    assert(doc.getElementById('snapList').textContent.includes('尚无快照'), 'Missing empty-state message');
  });
  await test('A same-display swap is rejected and distinct selections survive refresh', async () => {
    change(doc, 'swapB', 'one');
    const messages = () => frame.contentWindow.testMessages.filter(m => m.name === 'swapMonitors');
    doc.getElementById('swapDo').click(); await settle();
    assert(messages().length === 0 && errorShown(doc), 'Same-display swap was submitted');
    change(doc, 'swapA', 'two'); change(doc, 'swapB', 'one');
    frame.contentWindow.testRefresh();
    doc.getElementById('swapDo').click(); await settle();
    assert(messages().length === 1 && messages()[0].a === 'two' && messages()[0].b === 'one', 'Display selections reset or swapped incorrectly');
  });

  await test('The startup switch explains the Store states only Windows Settings or a policy can change', async () => {
    doc.querySelector('[data-page=general]').click();
    const note = doc.querySelector('[data-bind=autostart]').closest('.card').querySelector('.s');
    for (const [stateName, words] of [['DisabledByUser', '任务管理器'], ['DisabledByPolicy', '组策略关闭'], ['EnabledByPolicy', '组策略打开']]) {
      current().startupState = stateName;
      frame.contentWindow.testRefresh(); await settle();
      assert(!note.hidden && note.offsetHeight > 0 && note.textContent.includes(words), 'No note for ' + stateName);
    }
    for (const stateName of ['Enabled', 'Disabled', null]) {
      current().startupState = stateName;
      frame.contentWindow.testRefresh(); await settle();
      assert(note.hidden && !note.textContent, 'Note shown for ' + stateName);
    }
  });
  await test('The Store rating button appears only in the Store edition; the manual and support buttons post', async () => {
    doc.querySelector('[data-page=about]').click();
    // The button has a card of its own (给 PecoFence 评分), which is what is hidden.
    const rate = doc.getElementById('rateStore'), rateCard = doc.getElementById('rateCard'), star = doc.getElementById('starRepo'), manual = doc.getElementById('openManual');
    current().storeEdition = false;
    frame.contentWindow.testRefresh(); await settle();
    const menuHelp = doc.querySelector('#desktopMenuCard .s');
    assert(!menuHelp.hidden && menuHelp.textContent.includes('显示更多选项'), 'The desktop menu switch does not say where Windows 11 has the entry');
    assert(rateCard.hidden && rate.offsetWidth === 0 && !star.hidden, 'Rating offered outside the Store edition');
    current().storeEdition = true;
    frame.contentWindow.testRefresh(); await settle();
    assert(!rate.hidden && rate.offsetWidth > 0, 'Rating button missing in the Store edition');
    assert(!doc.getElementById('desktopMenuCard').hidden && menuHelp.hidden, 'The desktop menu switch is not there in the Store edition, or sends its reader to 显示更多选项');
    current().desktopMenu = false;
    frame.contentWindow.testRefresh(); await settle();
    assert(doc.getElementById('desktopMenuCard').hidden, 'The desktop menu switch shows where Windows has no such entry for the Store edition');
    current().desktopMenu = true;
    frame.contentWindow.testRefresh(); await settle();
    const actions = () => frame.contentWindow.testMessages.filter(m => m.type === 'action').map(m => m.name);
    manual.click(); rate.click(); star.click(); await settle();
    assert(actions().slice(-3).join() === 'openManual,rateInStore,openRepository', 'About buttons did not post their actions');
    current().storeEdition = false;
    frame.contentWindow.testRefresh();
  });
  await test('Desktop icons can be restored, hidden again, and restored repeatedly', async () => {
    doc.querySelector('[data-page=about]').click();
    const restore = doc.getElementById('repairIcons'), hide = doc.getElementById('hideIconsAgain');
    for (let i = 0; i < 3; i++) {
      hide.click(); await settle();
      assert(current().settings.hideRealIcons && hide.disabled, 'Hide did not synchronize state');
      assert(doc.getElementById('desktopIcons').value === 'hide', 'General list out of sync');
      restore.click(); await settle();
      assert(!current().settings.hideRealIcons && !hide.disabled, 'Restore has no reverse entry');
      assert(doc.getElementById('desktopIconsStatus').textContent.includes('已显示'), 'Wrong visible state');
    }
  });
  await test('Desktop icon status follows Explorer even when the saved preference differs', async () => {
    current().settings.hideRealIcons = true;
    current().desktopIconsHidden = false;
    frame.contentWindow.testRefresh(); await settle();
    assert(!doc.getElementById('hideIconsAgain').disabled, 'Repair hidden state must remain available');
    assert(doc.getElementById('desktopIconsStatus').textContent.includes('已显示'), 'Preference presented as actual state');
    doc.getElementById('hideIconsAgain').click(); await settle();
    assert(current().desktopIconsHidden, 'Idempotent hide request was ignored');
  });

  // The page posts with fetch; the stub records each request and answers with `status`
  // (a thrown error stands for no connection).
  const stubFetch = (status) => {
    const requests = [];
    frame.contentWindow.fetch = async (url, init) => {
      requests.push({ url, init, body: JSON.parse(init.body) });
      if (status instanceof Error) throw status;
      return new frame.contentWindow.Response(null, { status });
    };
    return requests;
  };
  const feedbackPage = async doc => { doc.querySelector('[data-page=about]').click(); await settle(); };
  const feedbackOutcomes = () => frame.contentWindow.testMessages.filter(m => m.name === 'feedbackResult').map(m => m.status);

  await test('About page shows the update card for each edition and state', async () => {
    doc = await reset();
    doc.querySelector('[data-page=about]').click(); await settle();
    const card = doc.getElementById('updateCard'), button = doc.getElementById('updateAction');
    const status = doc.getElementById('updateStatus');
    const lastAction = () => frame.contentWindow.testMessages.filter(m => m.type === 'action').at(-1)?.name;
    const autoCard = doc.getElementById('updateAutoCard'), autoSwitch = doc.querySelector('[data-bind=autoCheckUpdates]');
    assert(card.hidden, 'Update card shown without update info (Store edition)');
    assert(autoCard.hidden, 'The automatic check switch shown in the Store edition');
    const show = async update => { current().update = update; frame.contentWindow.testUpdate(update); await settle(); };
    const installer = { edition: 'installer', version: '0.1.4', installs: true };
    await show({ ...installer, state: 'idle', version: null });
    assert(!card.hidden && button.textContent === '检查更新' && !button.disabled && !button.classList.contains('accent') && status.textContent === '', 'Idle card wrong');
    assert(!autoCard.hidden && autoSwitch.getAttribute('aria-checked') === 'true', 'The automatic check switch not shown on');
    autoSwitch.click(); await settle();
    assert(current().settings.autoCheckUpdates === false, 'The automatic check switch did not post');
    autoSwitch.click(); await settle();
    assert(current().settings.autoCheckUpdates === true, 'The automatic check switch did not turn back on');
    button.click(); assert(lastAction() === 'checkUpdate', 'Check not requested');
    await show({ ...installer, state: 'checking', version: null });
    assert(button.disabled && status.textContent === '正在检查更新…', 'Checking state wrong');
    // The line that waits has a ring that turns, one that stands still without animations.
    const ring = () => doc.getAnimations().filter(a => a.animationName === 'ring-turn' && a.effect.target === status && a.effect.pseudoElement === '::before');
    assert(status.classList.contains('busy') && ring().length === 1 && ring()[0].effect.getComputedTiming().iterations === Infinity, '正在检查更新…: no ring turns beside the line');
    assert(frame.contentWindow.getComputedStyle(status, '::before').width === '12px', 'The ring is not 12 px');
    await show({ ...installer, state: 'available' });
    assert(!status.classList.contains('busy') && ring().length === 0, 'The ring stays after the check has ended');
    assert(status.textContent.startsWith('有新版本 0.1.4。') && button.textContent === '下载并安装' && button.classList.contains('accent'), 'Available (installer) wrong: ' + status.textContent);
    button.click(); assert(lastAction() === 'installUpdate', 'Install not requested');
    await show({ ...installer, state: 'downloading' });
    assert(button.disabled && button.textContent === '下载并安装' && status.textContent === '正在下载新版本…', 'Downloading state wrong');
    await show({ ...installer, state: 'available', installs: false });
    assert(button.textContent === '打开下载页', 'A release without setup offered an install');
    // The ZIP edition replaces its own files with the release's zip; a winget copy, or a
    // release without the zip, opens the release page.
    await show({ ...installer, edition: 'zip', state: 'available' });
    assert(status.textContent.startsWith('有新版本 0.1.4。') && button.textContent === '下载并安装', 'ZIP card wrong: ' + status.textContent);
    button.click(); assert(lastAction() === 'installUpdate', 'The ZIP edition did not ask for the update');
    await show({ ...installer, edition: 'zip', state: 'available', installs: false });
    assert(status.textContent === '有新版本 0.1.4' && button.textContent === '打开下载页', 'ZIP card without a zip wrong: ' + status.textContent);
    button.click(); assert(lastAction() === 'openReleasePage', 'Release page not requested');
    await show({ ...installer, state: 'downloadFailed', version: null });
    assert(status.textContent === '请稍后再试，或到 pecofence.jiang.jp 下载最新版本：没能下载新版本。' && button.textContent === '检查更新', 'Download failure wrong');
    await show({ ...installer, state: 'checkFailed', version: null });
    assert(status.textContent === '请稍后再试，或到 pecofence.jiang.jp 下载最新版本：没能连上 GitHub 和 PecoFence 网站，检查不了更新。' && button.textContent === '检查更新', 'Check failure wrong');
    frame.contentWindow.testRefresh(); await settle();
    assert(status.textContent === '请稍后再试，或到 pecofence.jiang.jp 下载最新版本：没能连上 GitHub 和 PecoFence 网站，检查不了更新。', 'State refresh lost the update card');
    change(doc, 'language', 'en'); await settle();
    assert(status.textContent === "Try again later, or get the latest version from pecofence.jiang.jp: couldn't reach GitHub or the PecoFence website to check for updates." && button.textContent === 'Check for updates', 'English card wrong: ' + status.textContent);
  });

  await test('Feedback page shows what will be sent and posts the report', async () => {
    doc = await reset();
    await feedbackPage(doc);
    assert(doc.getElementById('page-about').classList.contains('on'), 'About page (with the feedback form) not shown');
    assert(frame.contentWindow.testMessages.some(m => m.name === 'feedbackInfo'), 'Diagnostics were not requested');
    const preview = doc.getElementById('fbPreview').textContent;
    assert(preview.includes('windows: build 26200') && preview.includes('config loaded fences=4'), 'Preview misses the diagnostics: ' + preview);
    assert(doc.getElementById('fbCrashNote').hidden, 'Crash note shown without a crash');
    const requests = stubFetch(201);
    doc.getElementById('fbSend').click(); await settle();
    assert(errorShown(doc) && !requests.length, 'An empty message was sent');
    doc.getElementById('fbMessage').value = '  Fences vanish after sleep  ';
    doc.getElementById('fbEmail').value = 'not-an-email';
    doc.getElementById('fbSend').click(); await settle();
    assert(errorShown(doc) && !requests.length, 'An invalid email was accepted');
    doc.getElementById('fbEmail').value = 'jane@example.com';
    doc.querySelector('input[name=fbKind][value=idea]').checked = true;
    doc.getElementById('fbSend').click(); await settle();
    assert(requests.length === 1, 'Report not posted');
    const { url, init, body } = requests[0];
    assert(url === 'https://feedback.test/feedback' && init.method === 'POST' && init.headers['Content-Type'] === 'application/json', 'Wrong request');
    assert(body.kind === 'idea' && body.message === 'Fences vanish after sleep' && body.email === 'jane@example.com', 'Wrong report: ' + init.body);
    assert(body.app === '0.1.4' && body.language === 'zh-CN' && body.crash === false, 'Wrong facts: ' + init.body);
    assert(body.system.windows === 'build 26200' && body.log.includes('config loaded'), 'Diagnostics missing');
    assert(feedbackOutcomes().at(-1) === 201, 'Outcome not reported to the host');
    assert(!errorShown(doc) && doc.getElementById('fbMessage').value === '', 'Sent message was not cleared');
  });
  await test('The log is sized again for the message before a report goes out', async () => {
    doc = await reset();
    await feedbackPage(doc);
    const asked = () => frame.contentWindow.testMessages.filter(m => m.name === 'feedbackInfo');
    assert(asked().at(-1).messageBytes === 0, 'First request does not say the message is empty');
    const requests = stubFetch(201);
    doc.getElementById('fbMessage').value = '栅栏在外接显示器后错位';
    const before = asked().length;
    doc.getElementById('fbSend').click(); await settle();
    assert(asked().length === before + 1 && asked().at(-1).messageBytes === 33, 'Not asked again with the UTF-8 length: ' + JSON.stringify(asked().at(-1)));
    assert(requests.length === 1 && requests[0].body.log.includes('config loaded'), 'Report not sent after the new log arrived');
  });
  await test('Turning the diagnostic log off sends only the message and version', async () => {
    doc = await reset();
    await feedbackPage(doc);
    doc.getElementById('fbAttach').click(); await settle();
    assert(doc.getElementById('fbAttach').getAttribute('aria-checked') === 'false', 'Switch state not announced');
    assert(doc.getElementById('fbPreviewBox').hidden, 'Preview still offered with the log off');
    const requests = stubFetch(201);
    doc.getElementById('fbMessage').value = 'Just an idea';
    doc.getElementById('fbSend').click(); await settle();
    const body = requests[0].body;
    assert(body.system === null && body.log === null && body.language === null && body.email === null, 'Diagnostics sent with the log off: ' + requests[0].init.body);
    assert(body.app === '0.1.4', 'Version missing');
  });
  await test('Failed sends keep the message and say why', async () => {
    doc = await reset();
    await feedbackPage(doc);
    doc.getElementById('fbMessage').value = 'Keep me';
    for (const [status, text] of [[429, '频繁'], [502, '502'], [new Error('offline'), '网络']]) {
      stubFetch(status);
      doc.getElementById('fbSend').click(); await settle();
      assert(errorShown(doc) && doc.getElementById('toastText').textContent.includes(text), 'Unexpected message for ' + status + ': ' + doc.getElementById('toastText').textContent);
      assert(doc.getElementById('fbMessage').value === 'Keep me', 'Message lost after ' + status);
      assert(!doc.getElementById('fbSend').disabled, 'Send stays disabled after ' + status);
    }
    assert(feedbackOutcomes().join() === '429,502,0', 'Outcomes not reported: ' + feedbackOutcomes().join());
  });
  await test('A crash report opens the feedback page with Problem selected and the crash note', async () => {
    doc = await reset();
    current().crashed = true;
    frame.contentWindow.testShowFeedback(true); await settle();
    assert(doc.getElementById('page-about').classList.contains('on'), 'About page (with the feedback form) not shown');
    assert(doc.querySelector('input[name=fbKind][value=bug]').checked, 'Problem not selected');
    assert(!doc.getElementById('fbCrashNote').hidden, 'Crash note hidden');
    assert(doc.activeElement === doc.getElementById('fbMessage'), 'Message field not focused');
    const heading = doc.getElementById('feedbackHeading').getBoundingClientRect(), view = doc.querySelector('main').getBoundingClientRect();
    assert(heading.top >= view.top - 1 && heading.top < view.top + view.height / 2, 'Feedback section not scrolled into view');
    const requests = stubFetch(201);
    doc.getElementById('fbMessage').value = 'It crashed while dragging';
    doc.getElementById('fbSend').click(); await settle();
    assert(requests[0].body.crash === true, 'Crash flag not sent');
    assert(doc.getElementById('fbCrashNote').hidden, 'Crash note stays after the report went out');
    current().crashed = false;
  });
  await test('Script errors reach the host as their type and position, without the message', async () => {
    doc = await reset();
    const failing = doc.createElement('script');
    failing.textContent = "throw new TypeError('C:/Users/jane.doe/taxes.pdf')";
    doc.body.append(failing);
    await settle();
    const sent = frame.contentWindow.testMessages.filter(m => m.name === 'pageError');
    assert(sent.length === 1 && sent[0].kind === 'TypeError' && sent[0].line > 0, 'Script error not reported: ' + JSON.stringify(sent));
    assert(!JSON.stringify(sent).includes('jane'), 'The error message reached the host: ' + JSON.stringify(sent));
  });

  const hotkeyText = () => [...doc.querySelectorAll('#peekHotkeyKeys kbd')].map(k => k.textContent).join('+');
  const press = (target, key, keyCode, mods = {}) => target.dispatchEvent(new frame.contentWindow.KeyboardEvent('keydown', { key, keyCode, bubbles: true, cancelable: true, ...mods }));
  const sent = name => win().testMessages.filter(m => m.name === name);
  const win = () => frame.contentWindow;
  const choice = () => doc.getElementById('peekHotkeyChoice');
  const choiceText = () => choice().selectedOptions[0]?.textContent;
  // Picks an entry of the shortcut list the way a user does (the list sends `change`).
  const choose = value => { choice().focus(); choice().value = value; choice().dispatchEvent(new frame.contentWindow.Event('change', { bubbles: true })); };
  await test('The Peek shortcut list records a combination through 自定义… and shows what the host saved', async () => {
    doc = await reset();
    doc.querySelector('[data-page=peek]').click();
    const box = doc.getElementById('peekHotkey'), edit = doc.getElementById('peekHotkeyEdit'), help = doc.getElementById('peekHotkeyHelp');
    assert([...choice().options].map(o => o.textContent).join('|') === 'Ctrl + Alt + 空格|Win + Alt + 空格|Ctrl + Shift + 空格|双击 Ctrl|自定义…', 'Choices wrong: ' + [...choice().options].map(o => o.textContent).join('|'));
    assert(choiceText() === 'Ctrl + Alt + 空格' && edit.hidden && !doc.getElementById('peekHotkeyWin').checked, 'Active shortcut not shown: ' + choiceText());
    assert(help.textContent.includes('双击 Ctrl') && help.textContent.includes('自定义…'), 'Help does not mention the other choices: ' + help.textContent);
    choose('custom'); await settle();
    assert(!edit.hidden && box.classList.contains('recording') && doc.activeElement === box && sent('peekHotkeyRecording').at(-1)?.on === true, 'Recording did not start');
    assert(choice().value === 'custom' && help.textContent.includes('Esc'), 'Recording not explained: ' + help.textContent);
    press(box, 'Control', 17, { ctrlKey: true });
    assert(hotkeyText() === 'Ctrl', 'Held modifiers are not shown: ' + hotkeyText());
    press(box, 'k', 75, { ctrlKey: true, altKey: true }); await settle();
    const set = sent('setPeekHotkey').at(-1);
    assert(set && set.mods === 3 && set.vk === 75, 'Wrong combination sent: ' + JSON.stringify(set));
    assert(!box.classList.contains('recording') && edit.hidden && choice().value === '3:75' && choiceText() === 'Ctrl + Alt + K', 'Saved shortcut not shown: ' + choiceText());
    assert(current().settings.peek.customHotkey === 'Ctrl+Alt+K', 'Shortcut not saved');
    assert(choice().options.length === 6, 'The recorded combination is not in the list');
  });
  await test('自定义… picked with the mouse in the list the page draws still records (feedback #189, #190)', async () => {
    doc = await reset();
    doc.querySelector('[data-page=peek]').click();
    const box = doc.getElementById('peekHotkey'), edit = doc.getElementById('peekHotkeyEdit');
    // The styled list (appearance: base-select) closes after its change event and gives the
    // focus back to itself: the recording must survive that.
    choose('custom'); choice().focus(); await settle();
    assert(!edit.hidden && box.classList.contains('recording') && doc.activeElement === box && choice().value === 'custom', 'Recording ended when the list took the focus back');
    press(box, 'k', 75, { ctrlKey: true, shiftKey: true }); await settle();
    assert(current().settings.peek.customHotkey === 'Ctrl+Shift+K', 'Shortcut not saved: ' + current().settings.peek.customHotkey);
  });
  await test('A refused shortcut keeps recording with the reason; Esc cancels', async () => {
    doc = await reset();
    doc.querySelector('[data-page=peek]').click();
    const box = doc.getElementById('peekHotkey'), help = doc.getElementById('peekHotkeyHelp'), winBox = doc.getElementById('peekHotkeyWin');
    choose('custom'); await settle();
    press(box, 'k', 75); await settle();
    assert(help.classList.contains('error') && help.textContent.includes('Ctrl、Alt 或 Win') && box.classList.contains('recording'), 'No-modifier refusal not shown: ' + help.textContent);
    // Win comes from the checkbox: Windows keeps Win+Space before the page sees it.
    winBox.click(); await settle();
    assert(winBox.checked && box.classList.contains('recording') && doc.activeElement === box && hotkeyText() === 'Win', 'Win checkbox did not start a Win recording');
    press(box, ' ', 32, { shiftKey: true }); await settle();
    assert(sent('setPeekHotkey').at(-1).mods === 12, 'Win was not added');
    assert(help.textContent.includes('已被 Windows 或其他程序占用') && box.classList.contains('recording') && choice().value === 'custom', 'Taken combination not reported: ' + help.textContent);
    press(box, 'Escape', 27); await settle();
    assert(!box.classList.contains('recording') && sent('peekHotkeyRecording').at(-1).on === false, 'Esc did not end the recording');
    assert(!winBox.checked && doc.getElementById('peekHotkeyEdit').hidden && choice().value === '3:32' && !help.classList.contains('error'), 'Cancel did not restore the shortcut');
    assert(current().settings.peek.customHotkey == null, 'A refused shortcut was saved');
  });
  await test('Keys that stop arriving during a recording suggest the combination is taken', async () => {
    doc = await reset();
    const box = doc.getElementById('peekHotkey'), help = doc.getElementById('peekHotkeyHelp');
    const quiet = () => new Promise(resolve => setTimeout(resolve, 3200));
    choose('custom'); await quiet();
    assert(!help.classList.contains('caution') && help.textContent.includes('Esc'), 'Hint shown before any key: ' + help.textContent);
    // Another program's hotkey keeps the key itself: only the modifiers arrive.
    press(box, 'Control', 17, { ctrlKey: true }); await quiet();
    assert(help.classList.contains('caution') && help.textContent.includes('其他程序占用') && box.classList.contains('recording'), 'Silence not explained: ' + help.textContent);
    press(box, 'Alt', 18, { ctrlKey: true, altKey: true });
    assert(!help.classList.contains('caution') && help.textContent.includes('Esc'), 'Hint stayed after a key: ' + help.textContent);
    await quiet();
    assert(help.classList.contains('caution'), 'Hint did not come back');
    press(box, 'Escape', 27); await settle();
    assert(!box.classList.contains('recording') && !help.classList.contains('caution'), 'Esc left the hint: ' + help.textContent);
    // A refusal of the previous key does not hide the hint for the next, taken combination.
    choose('custom'); await settle();
    press(box, 'k', 75); await settle();
    assert(help.classList.contains('error'), 'No-modifier refusal not shown: ' + help.textContent);
    press(box, 'Control', 17, { ctrlKey: true }); await quiet();
    assert(help.classList.contains('caution') && help.textContent.includes('其他程序占用'), 'Old refusal hid the hint: ' + help.textContent);
    press(box, 'Escape', 27); await settle();
  });
  await test('Combinations from the list set the shortcut; a fallback says which one is in use', async () => {
    doc = await reset();
    doc.querySelector('[data-page=peek]').click();
    choose('9:32'); await settle();
    assert(sent('setPeekHotkey').at(-1).mods === 9 && choice().value === '9:32' && hotkeyText() === 'Win+Alt+空格', 'Choice not applied: ' + choiceText());
    assert(doc.activeElement === choice() && doc.getElementById('peekHotkeyEdit').hidden, 'The list lost the focus or the recording box showed');
    // A taken combination from the list: the list stays on the shortcut in use and says why.
    win().testTaken = '6:32';
    choose('6:32'); await settle();
    win().testTaken = null;
    const help = doc.getElementById('peekHotkeyHelp');
    assert(sent('setPeekHotkey').at(-1).mods === 6 && choice().value === '9:32' && help.classList.contains('error') && help.textContent.includes('已被 Windows 或其他程序占用'), 'Refused choice not reported: ' + help.textContent);
    // A shortcut with Win does not tick the box for the next recording.
    const box = doc.getElementById('peekHotkey'), winBox = doc.getElementById('peekHotkeyWin');
    choose('custom'); await settle();
    assert(!winBox.checked && !help.classList.contains('error'), 'Win checkbox ticked or old error left at a new recording');
    winBox.click(); await settle();
    assert(winBox.checked && hotkeyText() === 'Win', 'Ticking Win during a recording failed');
    winBox.click(); await settle();
    assert(!winBox.checked && box.classList.contains('recording') && doc.activeElement === box, 'Clearing Win ended the recording');
    press(box, 'k', 75, { ctrlKey: true, altKey: true }); await settle();
    assert(sent('setPeekHotkey').at(-1).mods === 3 && choiceText() === 'Ctrl + Alt + K', 'Win stayed in the next recording');
    // A 0.2.0 file with Win+Space: Windows holds it, Ctrl+Alt+Space works instead.
    current().peekHotkey.chosen = { mods: 8, vk: 32, keys: ['Win', '空格'], label: 'Win+空格' };
    current().peekHotkey.active = current().peekHotkey.presets[0];
    win().testRefresh(); await settle();
    assert(choiceText() === 'Win + 空格' && help.classList.contains('caution') && help.textContent.includes('Win+空格') && help.textContent.includes('Ctrl+Alt+空格'), 'Fallback not explained: ' + help.textContent);
    current().peekHotkey.active = null;
    win().testRefresh(); await settle();
    assert(help.classList.contains('error') && choiceText() === 'Win + 空格', 'All-taken state not shown: ' + help.textContent);
  });
  await test('双击 Ctrl is one of the shortcut choices; a combination replaces it', async () => {
    doc = await reset();
    const box = doc.getElementById('peekHotkey'), edit = doc.getElementById('peekHotkeyEdit'), help = doc.getElementById('peekHotkeyHelp');
    const before = win().testMessages.length;
    choose('double');
    const patch = win().testMessages.slice(before).find(m => m.type === 'patchSettings');
    assert(patch && patch.settings.peek.doubleCtrl === true && !win().testMessages.slice(before).some(m => m.name === 'setPeekHotkey'), 'Double Ctrl not posted as peek.doubleCtrl');
    await settle();
    assert(choice().value === 'double' && edit.hidden && help.textContent.includes('按两下') && !help.className.includes('error'), 'Double Ctrl not shown: ' + choice().value + ' ' + help.textContent);
    // The combination is not registered meanwhile: that is no error.
    current().peekHotkey.active = null;
    win().testRefresh(); await settle();
    assert(choice().value === 'double' && !help.classList.contains('error'), 'An unregistered combination reported as taken: ' + help.textContent);
    // 自定义… and Esc go back to 双击 Ctrl.
    choose('custom'); await settle();
    assert(!edit.hidden && box.classList.contains('recording'), 'Recording did not start from 双击 Ctrl');
    press(box, 'Escape', 27); await settle();
    assert(choice().value === 'double' && edit.hidden && current().settings.peek.doubleCtrl === true, 'Esc did not go back to 双击 Ctrl');
    // Peek off: the list is off too.
    doc.querySelector('[data-bind="peek.enabled"]').click(); await settle();
    assert(choice().disabled && choice().value === 'double', 'List usable while Peek is off');
    doc.querySelector('[data-bind="peek.enabled"]').click(); await settle();
    // A combination from the list replaces it.
    choose('6:32'); await settle();
    assert(sent('setPeekHotkey').at(-1).mods === 6 && current().settings.peek.doubleCtrl === false && choice().value === '6:32', 'A combination did not replace 双击 Ctrl');
    assert(!help.textContent.includes('按两下'), 'Help still describes 双击 Ctrl: ' + help.textContent);
  });
  await test('The Windows desktop shortcut starts unset, records a combination and clears', async () => {
    doc = await reset();
    const box = doc.getElementById('wdHotkey'), clear = doc.getElementById('wdHotkeyClear'), help = doc.getElementById('wdHotkeyHelp');
    const wdText = () => [...doc.querySelectorAll('#wdHotkeyKeys kbd')].map(k => k.textContent).join('+');
    assert(wdText() === '' && doc.getElementById('wdHotkeyKeys').textContent.includes('未设置') && clear.hidden, 'An unset shortcut is not shown as unset');
    box.focus(); box.click(); await settle();
    assert(box.classList.contains('recording') && sent('windowsDesktopHotkeyRecording').at(-1)?.on === true, 'Recording did not start');
    // Peek's shortcut is refused and the recording goes on.
    press(box, ' ', 32, { ctrlKey: true, altKey: true }); await settle();
    assert(help.classList.contains('error') && help.textContent.includes('速览栅栏') && box.classList.contains('recording'), 'Peek shortcut not refused: ' + help.textContent);
    press(box, 'd', 68, { ctrlKey: true, altKey: true }); await settle();
    const set = sent('setWindowsDesktopHotkey').at(-1);
    assert(set && set.mods === 3 && set.vk === 68, 'Wrong combination sent: ' + JSON.stringify(set));
    assert(!box.classList.contains('recording') && wdText() === 'Ctrl+Alt+D' && !clear.hidden && !help.classList.contains('error'), 'Saved shortcut not shown: ' + wdText());
    assert(current().settings.windowsDesktopHotkey === 'Ctrl+Alt+D', 'Shortcut not saved');
    // Taken by another program after a restart: said under the box.
    current().windowsDesktopHotkey.registered = false;
    win().testRefresh(); await settle();
    assert(help.classList.contains('error') && help.textContent.includes('Ctrl+Alt+D'), 'Taken shortcut not explained: ' + help.textContent);
    clear.click(); await settle();
    assert(sent('setWindowsDesktopHotkey').at(-1).vk === undefined && clear.hidden && wdText() === '', 'Clear did not remove the shortcut');
    assert(current().settings.windowsDesktopHotkey === null, 'Clear not saved');
  });
  await test('The AI card copies a prompt that names this edition\'s CLI and opens the guide', async () => {
    doc = await reset();
    current().cliCommand = 'C:\\PecoFence\\pecofence-cli.exe';
    win().testRefresh(); await settle();
    let copied = '';
    doc.execCommand = cmd => { copied = cmd === 'copy' ? doc.querySelector('textarea[readonly]')?.value || '' : ''; return true; };
    doc.getElementById('copyAiPrompt').click(); await settle();
    assert(copied.includes('`C:\\PecoFence\\pecofence-cli.exe skill`') && copied.includes('PecoFence'), 'Prompt does not name the CLI: ' + copied);
    assert(!doc.querySelector('textarea[readonly]') && doc.getElementById('toast').classList.contains('on'), 'Copy left its field or showed no toast');
    doc.getElementById('openCliDocs').click(); await settle();
    assert(sent('openCliDocs').length === 1, 'CLI guide not opened');
  });
  await test('All eleven languages switch live without changing user names or draft inputs', async () => {
    doc = await reset();
    const win = frame.contentWindow;
    current().fences[0].title = '名称';
    current().rules.list[0].name = '保存快照';
    current().snapshots[0].name = '桌面 {1}';
    win.testRefresh();
    doc.getElementById('nrName').value = 'My rule 中文 {0}';
    change(doc, 'nrKind', 'type');
    doc.querySelector('#nrCats input').checked = true;
    for (const language of ['en', 'ja', 'zh-TW', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it', 'tr', 'pl', 'zh-CN', 'system']) {
      change(doc, 'language', language);
      await settle();
      const locale = language === 'system' ? 'en' : language;
      assert(doc.documentElement.lang === locale, 'Wrong document language: ' + language);
      assert(doc.querySelector('[data-page=general]').textContent.includes(win.PecoFenceI18n.text('常规')), 'Navigation was not translated: ' + language);
      const sizeTicks = [...doc.querySelectorAll('#page-fences .slider-ticks b')].slice(0, 4).map(b => b.textContent);
      assert(sizeTicks.join() === ['小', '中', '较大', '大'].map(k => win.PecoFenceI18n.text('图标大小\x04' + k)).join() && !sizeTicks.join().includes('\x04'), 'Icon size ticks not translated: ' + language);
      assert(doc.getElementById('nrName').value === 'My rule 中文 {0}' && doc.querySelector('#nrCats input').checked, 'Draft rule input lost: ' + language);
      assert(current().fences[0].title === '名称' && current().rules.list[0].name === '保存快照' && current().snapshots[0].name === '桌面 {1}', 'User data changed: ' + language);
      assert(doc.querySelector('#ruleList .t').textContent === '保存快照', 'User rule name translated: ' + language);
      assert(win.PecoFenceI18n.format('{0} 个栅栏', 'title {1}').includes('title {1}'), 'User placeholder was reinterpreted');
      for (const page of ['general', 'fences', 'rules', 'tools', 'layout', 'about']) {
        doc.querySelector(`[data-page=${page}]`).click();
        const main = doc.querySelector('main');
        assert(main.scrollWidth <= main.clientWidth + 1, language + '/' + page + ' overflows');
        for (const control of doc.querySelectorAll('.page.on select,.page.on button')) {
          const box = control.getBoundingClientRect();
          assert(box.right <= main.getBoundingClientRect().right + 1, language + '/' + page + ' control outside content');
        }
      }
    }
  });

  // ---- 智能栅栏编辑器 (the page in the editor's own window, with a mock host) ----
  const openEditor = async (query) => {
    await new Promise(resolve => { frame.onload = resolve; frame.src = '/editor?' + query; });
    await settle(); await settle();
    return frame.contentDocument;
  };
  const ew = () => frame.contentWindow;
  const posted = (type, since = 0) => ew().testMessages.slice(since).filter(m => m.type === type);
  const rowsOf = d => [...d.querySelectorAll('#seWindow .se-row')];
  const kindsOf = d => rowsOf(d).map(r => r.dataset.kind).join(',');
  const seKey = (d, k, opts = {}) => d.activeElement.dispatchEvent(new (ew().KeyboardEvent)('keydown', { key: k, bubbles: true, cancelable: true, ...opts }));
  const sePick = (el, value) => { el.value = value; el.dispatchEvent(new (ew().Event)('change', { bubbles: true })); };
  const seType = (el, text) => { el.focus(); el.value = text; el.dispatchEvent(new (ew().Event)('input', { bubbles: true })); };
  const saved = (since = 0) => posted('editorSave', since).at(-1);
  await test('Smart fence editor: a new fence starts blank and Enter creates it only when every row is filled in', async () => {
    doc = await openEditor('fence=new');
    const w = doc.getElementById('seWindow');
    assert(doc.body.classList.contains('se-only') && ew().getComputedStyle(doc.querySelector('.app')).display === 'none', 'The settings show behind the editor');
    assert(w.querySelector('h2').textContent === '新建智能栅栏' && w.querySelector('.se-ok').textContent === '创建', 'Not the new-fence editor');
    assert(doc.activeElement === w.querySelector('.se-name') && w.querySelector('.se-name').value === '', 'The name box does not have the cursor');
    assert(kindsOf(doc) === 'where,name' && w.querySelector('.se-where').value === 'all', 'Rows of a new fence: ' + kindsOf(doc));
    assert(w.querySelectorAll('[data-preset]').length === 5 && w.querySelector('[data-preset=screenshots]').disabled, 'Templates wrong (a template without its folder must be off)');
    assert(!posted('editorDirty').length, 'Unsaved before any change');
    seKey(doc, 'Enter'); await settle();
    assert(!saved() && w.querySelector('.se-msg').textContent === '请输入关键字' && rowsOf(doc)[1].classList.contains('bad'), 'An empty row was saved: ' + w.querySelector('.se-msg').textContent);
    assert(doc.activeElement === rowsOf(doc)[1].querySelector('.se-text'), 'The cursor is not in the empty box');
    seType(rowsOf(doc)[1].querySelector('.se-text'), ' 发票 ');
    assert(posted('editorDirty').length === 1 && posted('editorDirty')[0].dirty === true, 'editorDirty not posted once');
    assert(!w.querySelector('.se-msg').textContent && !rowsOf(doc)[1].classList.contains('bad'), 'The error stays after typing');
    seKey(doc, 'Enter'); await settle();
    const s = saved();
    assert(s && s.title === '' && JSON.stringify(s.spec) === JSON.stringify({ template: null, folders: [], subfolders: true, match: 'all', allOf: [{ cond: 'name', value: { op: 'contains', value: '发票' } }], withinDays: null, name: null, everything: null, limit: 200 }), 'Saved: ' + JSON.stringify(s));
  });
  await test('Smart fence editor: a template fills the rows and the name, and keeps a name the user typed', async () => {
    doc = await openEditor('fence=new');
    const w = doc.getElementById('seWindow'), name = w.querySelector('.se-name');
    w.querySelector('[data-preset=downloads]').click(); await settle();
    assert(name.value === '最近 7 天下载' && kindsOf(doc) === 'where,sub,time,type', 'Downloads template: ' + name.value + ' ' + kindsOf(doc));
    assert(rowsOf(doc)[0].querySelector('.se-path').textContent === 'C:\\Users\\me\\Downloads' && rowsOf(doc)[2].querySelector('.se-days').value === '7', 'Folder or days wrong');
    w.querySelector('.se-ok').click(); await settle();
    assert(JSON.stringify(saved().spec) === JSON.stringify({ template: 'downloads', folders: ['C:\\Users\\me\\Downloads'], subfolders: true, match: 'all', allOf: [{ cond: 'filesOnly', value: null }], withinDays: 7, name: null, everything: null, limit: 200 }), 'Saved: ' + JSON.stringify(saved().spec));
    w.querySelector('[data-preset=recent]').click(); await settle();
    assert(name.value === '最近打开的文件' && w.querySelector('.se-limit select').value === '40' && rowsOf(doc)[1].querySelector('.se-sub').value === 'off', 'The second template did not take the name, limit or subfolders');
    seType(name, 'My big files');
    w.querySelector('[data-preset=large]').click(); await settle();
    assert(name.value === 'My big files' && kindsOf(doc) === 'where,type,size', 'A typed name was replaced or rows wrong: ' + kindsOf(doc));
    const size = rowsOf(doc)[2];
    assert(size.querySelector('.se-n1').value === '1' && size.querySelector('.se-unit').value === 'gb', '1024 MB not shown as 1 GB');
    w.querySelector('.se-ok').click(); await settle();
    assert(saved().title === 'My big files' && JSON.stringify(saved().spec.allOf) === '[{"cond":"filesOnly","value":null},{"cond":"sizeMb","value":{"min":1024,"max":null}}]' && saved().spec.folders.length === 0, 'Saved: ' + JSON.stringify(saved()));
  });
  await test('Smart fence editor: every kind of row reads and saves back unchanged', async () => {
    doc = await openEditor('fence=every');
    const w = doc.getElementById('seWindow');
    assert(w.querySelector('h2').textContent === '编辑智能栅栏' && w.querySelector('.se-ok').textContent === '好' && !w.querySelector('.se-presets'), 'Not the edit editor');
    assert(kindsOf(doc) === 'where,where,sub,time,type,ext,name,size,size,created,weekday,target,idle,keep,name,everything', 'Rows: ' + kindsOf(doc));
    assert(w.querySelector('.se-all').value === 'all' && w.querySelector('.se-always').hidden, '全部 not shown, or the note of 任一 shown');
    assert(rowsOf(doc)[13].querySelector('.se-kind').disabled && rowsOf(doc)[13].textContent.includes('*.bak'), 'A condition the editor has no row for is not kept as it is');
    w.querySelector('.se-ok').click(); await settle();
    const want = { template: null, folders: ['D:\\Work', 'E:\\Archive'], subfolders: false, match: 'all', allOf: ew().testEditor.spec.allOf, withinDays: 30, name: 'bg', everything: 'invoice|receipt', limit: 500 };
    assert(JSON.stringify(saved().spec) === JSON.stringify(want), 'Changed on the way: ' + JSON.stringify(saved().spec));
    assert(saved().title === 'Every row' && !posted('editorDirty').length, 'Title or dirty wrong');
  });
  await test('Smart fence editor: kind menus, + and -, the once-only kinds, 文件 alone and 介于', async () => {
    doc = await openEditor('fence=dl');
    const w = doc.getElementById('seWindow');
    const time = rowsOf(doc)[2];
    assert(rowsOf(doc)[3].querySelector('.se-kind option[value=time]').disabled && !time.querySelector('.se-kind option[value=time]').disabled, '时间 offered twice');
    rowsOf(doc)[3].querySelector('.se-plus').click(); await settle();
    assert(kindsOf(doc) === 'where,sub,time,type,name' && doc.activeElement === rowsOf(doc)[4].querySelector('.se-text'), '+ did not add a name row with the cursor');
    sePick(rowsOf(doc)[4].querySelector('.se-kind'), 'ext'); await settle();
    assert(kindsOf(doc) === 'where,sub,time,type,ext', 'Kind change: ' + kindsOf(doc));
    seType(rowsOf(doc)[4].querySelector('.se-text'), '.PNG, jpg  tar.gz');
    sePick(rowsOf(doc)[3].querySelector('.se-kind'), 'size'); await settle();
    sePick(rowsOf(doc)[3].querySelector('.se-op'), 'between'); await settle();
    const size = rowsOf(doc)[3];
    assert(size.querySelectorAll('input[type=number]').length === 2, '介于 has no second number');
    size.querySelector('.se-n1').value = '5'; size.querySelector('.se-n2').value = '2';
    w.querySelector('.se-ok').click(); await settle();
    assert(w.querySelector('.se-msg').textContent === '最大大小不能小于最小大小' && !saved(), 'A wrong size range was saved');
    size.querySelector('.se-n2').value = '2'; size.querySelectorAll('.se-unit')[1].value = 'gb';
    sePick(rowsOf(doc)[0].querySelector('.se-where'), 'all'); await settle();
    assert(kindsOf(doc) === 'where,time,size,ext', '整台电脑 left other 位置 or 子文件夹 rows: ' + kindsOf(doc));
    w.querySelector('.se-ok').click(); await settle();
    const s = saved().spec;
    assert(s.folders.length === 0 && JSON.stringify(s.allOf) === '[{"cond":"sizeMb","value":{"min":5,"max":2048}},{"cond":"ext","value":["PNG","jpg","tar.gz"]}]' && s.template === 'downloads', 'Saved: ' + JSON.stringify(s));
    // - removes a row, never the last one (the 位置 row stays).
    while (rowsOf(doc).length > 1) { rowsOf(doc).at(-1).querySelector('.se-minus').click(); await settle(); }
    rowsOf(doc)[0].querySelector('.se-minus').click(); await settle();
    assert(rowsOf(doc).length === 1 && rowsOf(doc)[0].dataset.kind === 'where', 'The last row went');
    // 文件 goes alone among the types.
    rowsOf(doc)[0].querySelector('.se-plus').click(); await settle();
    sePick(rowsOf(doc)[1].querySelector('.se-kind'), 'type'); await settle();
    const chip = v => rowsOf(doc)[1].querySelector(`.se-cats input[value=${v}]`);
    const tick = v => { chip(v).checked = true; chip(v).dispatchEvent(new (ew().Event)('change', { bubbles: true })); };
    tick('images'); tick('music'); tick('files');
    assert(chip('files').checked && !chip('images').checked && !chip('music').checked && chip('files').parentElement.classList.contains('on'), '文件 kept other types');
    tick('video');
    assert(!chip('files').checked && chip('video').checked, 'Another type kept 文件');
  });
  await test('Smart fence editor: 位置 asks the host for a folder; several folders are searched together', async () => {
    doc = await openEditor('fence=new');
    const w = doc.getElementById('seWindow');
    const mark = ew().testMessages.length;
    sePick(rowsOf(doc)[0].querySelector('.se-where'), 'folder'); await settle(); await settle();
    assert(posted('editorPickFolder', mark).length === 1, 'No folder picker asked for');
    assert(rowsOf(doc)[0].querySelector('.se-path').textContent === 'D:\\Picked', 'The picked folder is not shown');
    rowsOf(doc)[0].querySelector('.se-plus').click(); await settle();
    ew().testPickPath = null;
    sePick(rowsOf(doc)[1].querySelector('.se-kind'), 'where'); await settle();
    rowsOf(doc)[1].querySelector('.se-pick').click(); await settle(); await settle();
    assert(rowsOf(doc)[1].querySelector('.se-path').classList.contains('none'), 'A cancelled pick filled the row');
    w.querySelector('.se-ok').click(); await settle();
    assert(w.querySelector('.se-msg').textContent === '请选择文件夹' && doc.activeElement === rowsOf(doc)[1].querySelector('.se-pick'), 'A row without its folder was not pointed at');
    ew().testPickPath = 'E:\\Two';
    rowsOf(doc)[1].querySelector('.se-pick').click(); await settle(); await settle();
    seType(rowsOf(doc)[2].querySelector('.se-text'), 'x');
    sePick(w.querySelector('.se-all'), 'any'); await settle();
    w.querySelector('.se-ok').click(); await settle();
    const s = saved().spec;
    assert(JSON.stringify(s.folders) === '["D:\\\\Picked","E:\\\\Two"]' && s.match === 'any' && s.subfolders === true, 'Saved: ' + JSON.stringify(s));
  });
  await test('Smart fence editor: Esc cancels, Enter on a button is that button, a host error shows', async () => {
    doc = await openEditor('fence=dl');
    const w = doc.getElementById('seWindow');
    w.querySelector('.se-cancel').focus();
    seKey(doc, 'Enter'); await settle();
    assert(!saved(), 'Enter on 取消 saved');
    rowsOf(doc)[0].querySelector('.se-kind').focus();
    seKey(doc, 'Enter'); await settle();
    assert(saved(), 'Enter on a menu did not save');
    seKey(doc, 'Escape'); await settle();
    assert(posted('editorCancel').length === 1, 'Esc did not cancel');
    w.querySelector('.se-cancel').click(); await settle();
    assert(posted('editorCancel').length === 2, '取消 did not cancel');
    ew().testReceive({ type: 'editorError', text: '找不到文件夹 D:\\Gone' }); await settle();
    assert(w.querySelector('.se-msg').textContent === '找不到文件夹 D:\\Gone', 'Host error not shown');
    const errors = ew().testMessages.filter(m => m.name === 'pageError');
    assert(!errors.length, 'Page error: ' + JSON.stringify(errors));
  });
  await test('Smart fence editor: 任一 with Everything syntax refuses a row only PecoFence tests, and says which', async () => {
    doc = await openEditor('fence=new');
    const w = doc.getElementById('seWindow');
    sePick(rowsOf(doc)[1].querySelector('.se-kind'), 'everything'); await settle();
    seType(rowsOf(doc)[1].querySelector('.se-text'), 'invoice');
    rowsOf(doc)[1].querySelector('.se-plus').click(); await settle();
    sePick(rowsOf(doc)[2].querySelector('.se-kind'), 'idle'); await settle();
    sePick(w.querySelector('.se-all'), 'any'); await settle();
    await new Promise(r => setTimeout(r, 420));
    const asked = posted('editorCount').length;
    assert(w.querySelector('.se-count').textContent.includes('Everything 语法不能和这一行一起用'), 'The count does not say why: ' + w.querySelector('.se-count').textContent);
    w.querySelector('.se-ok').click(); await settle();
    assert(!saved() && w.querySelector('.se-msg').textContent === '选“任一”时，Everything 语法不能和这一行一起用' && rowsOf(doc)[2].classList.contains('bad'), 'Saved or the row not marked: ' + w.querySelector('.se-msg').textContent);
    for (const [kind, ok] of [['target', false], ['ext', true]]) {
      sePick(rowsOf(doc)[2].querySelector('.se-kind'), kind); await settle();
      if (kind === 'target' || kind === 'ext') seType(rowsOf(doc)[2].querySelector('.se-text'), 'x');
      w.querySelector('.se-ok').click(); await settle();
      assert(!!saved() === ok, kind + ': saved=' + !!saved());
    }
    // 全部 with the same rows is fine.
    const n = posted('editorSave').length;
    sePick(rowsOf(doc)[2].querySelector('.se-kind'), 'idle'); await settle();
    sePick(w.querySelector('.se-all'), 'all'); await settle();
    w.querySelector('.se-ok').click(); await settle();
    assert(posted('editorSave').length === n + 1 && saved().spec.match === 'all', '全部 was refused');
    assert(asked >= 0 && !ew().testMessages.some(m => m.name === 'pageError'), 'page error');
  });
  await test('Smart fence editor: the live count follows the search, a moment after the last change', async () => {
    doc = await openEditor('fence=dl');
    const w = doc.getElementById('seWindow'), line = () => w.querySelector('.se-count').textContent;
    await new Promise(r => setTimeout(r, 50));
    assert(posted('editorCount').length === 1 && line().includes('现在找到 37 个文件') && line().includes('由 Everything 搜索'), 'First count: ' + line());
    assert(JSON.stringify(posted('editorCount')[0].spec.folders) === '["C:\\\\Users\\\\me\\\\Downloads"]', 'Counted another search');
    // Three quick changes are one request.
    rowsOf(doc)[3].querySelector('.se-plus').click();
    for (const text of ['r', 're', 'rep']) seType(rowsOf(doc)[4].querySelector('.se-text'), text);
    await new Promise(r => setTimeout(r, 120));
    assert(posted('editorCount').length === 1 && w.querySelector('.se-count').classList.contains('busy') === false, 'Asked before the typing paused');
    await new Promise(r => setTimeout(r, 400));
    assert(posted('editorCount').length === 2 && posted('editorCount')[1].spec.allOf.at(-1).value.value === 'rep', 'Not one request after typing: ' + posted('editorCount').length);
    // Only the newest answer shows.
    ew().testHoldCount = true;
    seType(rowsOf(doc)[4].querySelector('.se-text'), 'repo'); await new Promise(r => setTimeout(r, 420));
    seType(rowsOf(doc)[4].querySelector('.se-text'), 'report'); await new Promise(r => setTimeout(r, 420));
    const [older, newer] = ew().testHeld;
    ew().testReceive({ ...newer, n: 4 }); await settle();
    ew().testReceive({ ...older, n: 99 }); await settle();
    assert(line().includes('现在找到 4 个文件') && !line().includes('99'), 'An older answer replaced the newer one: ' + line());
    ew().testHoldCount = false;
    // Only the newest files checked, the folder read and where it stopped, more than the
    // limit, Everything needed (for the whole computer, or for the syntax of a folder search).
    ew().testCount = () => ({ source: 'everything', n: 1234, checkedNewest: 5000 });
    seType(rowsOf(doc)[4].querySelector('.se-text'), 'x'); await new Promise(r => setTimeout(r, 420));
    assert(line().includes('现在找到 1234 个文件') && line().includes('只检查了最新的 5000 个') && line().includes('栅栏里显示最新的 200 个') && !line().includes('约'), 'Newest checked: ' + line());
    ew().testCount = () => ({ source: 'folder', n: 6, readOnly: 20000 });
    seType(rowsOf(doc)[4].querySelector('.se-text'), 'y'); await new Promise(r => setTimeout(r, 420));
    assert(line().includes('现在找到 6 个文件') && line().includes('Everything 没有运行') && line().includes('只读了其中的 20000 个'), 'Folder read: ' + line());
    ew().testCount = () => ({ source: 'needsEverything', n: 0 });
    rowsOf(doc)[4].querySelector('.se-plus').click(); await settle();
    sePick(rowsOf(doc)[5].querySelector('.se-kind'), 'everything'); await settle();
    seType(rowsOf(doc)[5].querySelector('.se-text'), 'invoice'); await new Promise(r => setTimeout(r, 420));
    assert(line().includes('用了 Everything 语法，需要先打开 Everything'), 'Folder with Everything syntax: ' + line());
    rowsOf(doc)[5].querySelector('.se-minus').click(); await settle();
    sePick(rowsOf(doc)[0].querySelector('.se-where'), 'all'); await new Promise(r => setTimeout(r, 420));
    assert(line().includes('要搜索整台电脑，需要先打开 Everything'), 'Everything needed: ' + line());
    // An unfinished row is not counted.
    const asked = posted('editorCount').length;
    seType(rowsOf(doc).at(-1).querySelector('.se-text'), ''); await new Promise(r => setTimeout(r, 420));
    assert(posted('editorCount').length === asked && line().includes('填好条件后'), 'An unfinished search was counted: ' + line());
    ew().testCount = null;
  });
  await test('Smart fence editor: unchanged rows keep their conditions as saved; an origin row is named; a location stays', async () => {
    doc = await openEditor('fence=odd');
    const w = doc.getElementById('seWindow');
    await new Promise(r => setTimeout(r, 420));
    assert(w.querySelector('.se-count').textContent.includes('“来源”不能作为智能栅栏的条件'), 'The count does not name the origin row: ' + w.querySelector('.se-count').textContent);
    w.querySelector('.se-ok').click(); await settle();
    const origin = rowsOf(doc).find(r => r.dataset.kind === 'keep' && r.textContent.includes('来源'));
    assert(!saved() && origin.classList.contains('bad') && w.querySelector('.se-msg').textContent.includes('请删掉这一行'), 'The origin row was not named');
    origin.querySelector('.se-minus').click(); await settle();
    w.querySelector('.se-ok').click(); await settle();
    assert(JSON.stringify(saved().spec.allOf) === '[{"cond":"filesOnly","value":null,"plain":true},{"cond":"ext","value":[".psd"]}]', 'Unchanged rows changed: ' + JSON.stringify(saved().spec.allOf));
    // A changed row is read again.
    seType(rowsOf(doc).find(r => r.dataset.kind === 'ext').querySelector('.se-text'), 'psd, ai');
    w.querySelector('.se-ok').click(); await settle();
    assert(JSON.stringify(saved().spec.allOf[1]) === '{"cond":"ext","value":["psd","ai"]}', 'A changed row was not read: ' + JSON.stringify(saved().spec.allOf));
    // The only 位置 row cannot be removed; turned into another kind, 整台电脑 comes back on top.
    const where = rowsOf(doc)[0];
    assert(where.dataset.kind === 'where' && where.querySelector('.se-minus').disabled, 'The only location row can be removed');
    sePick(where.querySelector('.se-kind'), 'name'); await settle();
    assert(rowsOf(doc)[0].dataset.kind === 'where' && rowsOf(doc)[0].querySelector('.se-where').value === 'all', 'No location row after a kind change: ' + kindsOf(doc));
  });
  await test('Smart fence editor: a change made elsewhere stays said until 好 or 取消; plain files count as a rough row', async () => {
    doc = await openEditor('fence=dl');
    const w = doc.getElementById('seWindow');
    ew().testReceive({ type: 'editorNotice', text: '这个栅栏的条件刚在别处改过，按“好”会换成这里的条件' }); await settle();
    seType(w.querySelector('.se-name'), 'typed after');
    await new Promise(r => setTimeout(r, 420));
    assert(w.querySelector('.se-msg').textContent.includes('刚在别处改过'), 'The notice went with the next edit: ' + w.querySelector('.se-msg').textContent);
    // A smart spec writes plain files as plainFiles: with 任一 and Everything syntax it is refused.
    ew().testReceive({ type: 'editor', fence: 'p', isNew: false, title: 'P', templates: [], everything: { state: 'running' },
      spec: { folders: ['D:\\P'], subfolders: true, match: 'any', allOf: [{ cond: 'plainFiles', value: null }], everything: 'invoice', limit: 200 } }); await settle();
    await new Promise(r => setTimeout(r, 420));
    assert(w.querySelector('.se-count').textContent.includes('Everything 语法不能和这一行一起用') && !w.querySelector('.se-msg').textContent, 'plainFiles not refused, or an old notice kept: ' + w.querySelector('.se-count').textContent);
    w.querySelector('.se-ok').click(); await settle();
    assert(rowsOf(doc).find(r => r.dataset.kind === 'type').classList.contains('bad'), 'The plain files row is not marked');
  });
  await test('Smart fence editor: a late count of the fence shown before does not show on the next one', async () => {
    doc = await openEditor('fence=dl');
    const w = doc.getElementById('seWindow');
    await new Promise(r => setTimeout(r, 100));
    ew().testHoldCount = true; ew().testHeld = [];
    seType(w.querySelector('.se-name'), 'x'); await new Promise(r => setTimeout(r, 420));
    const late = ew().testHeld.at(-1);
    ew().testReceive({ type: 'editor', fence: 'other', isNew: false, title: 'Other', spec: { folders: ['D:\\Other'], subfolders: true, limit: 200 }, templates: [], everything: { state: 'running' } }); await settle();
    ew().testReceive({ ...late, n: 99 }); await settle();
    assert(w.querySelector('.se-name').value === 'Other' && !w.querySelector('.se-count').textContent.includes('99'), 'The old fence\'s count shows on the new one: ' + w.querySelector('.se-count').textContent);
    const mine = ew().testHeld.at(-1);
    ew().testReceive({ ...mine, n: 5 }); await settle();
    assert(w.querySelector('.se-count').textContent.includes('现在找到 5 个文件'), 'The new fence\'s count does not show');
    ew().testHoldCount = false;
  });
  await test('Smart fence editor: fits its window in every language and keeps the rows when the language changes', async () => {
    doc = await openEditor('fence=every');
    frame.style.width = '680px'; frame.style.height = '560px';
    try {
      const w = doc.getElementById('seWindow');
      seType(w.querySelector('.se-name'), 'Kept name');
      rowsOf(doc)[6].querySelector('.se-text').value = 'kept text';
      for (const language of ['en', 'ja', 'zh-TW', 'ko', 'de', 'fr', 'es', 'pt-BR', 'ru', 'it', 'tr', 'pl', 'zh-CN']) {
        const catalogs = JSON.parse(doc.getElementById('fixture-catalogs').textContent);
        ew().testReceive({ ...ew().testState, locale: language, translations: catalogs[language] || {} }); await settle();
        const w2 = doc.getElementById('seWindow');
        assert(w2.scrollWidth <= w2.clientWidth + 1, language + ': the editor overflows sideways');
        for (const el of w2.querySelectorAll('.se-row select, .se-row button, .se-foot button, .se-foot select')) {
          const box = el.getBoundingClientRect();
          assert(box.right <= w2.getBoundingClientRect().right + 1, language + ': a control is outside the window');
        }
        assert(w2.querySelector('.se-foot .se-ok').getBoundingClientRect().bottom <= 560, language + ': 好 is below the window');
        assert(w2.querySelector('.se-name').value === 'Kept name' && rowsOf(doc)[6].querySelector('.se-text').value === 'kept text' && rowsOf(doc).length === 16, language + ': the rows were not kept');
        assert(w2.querySelector('h2').textContent === ew().PecoFenceI18n.text('编辑智能栅栏'), language + ': title not translated');
      }
    } finally { frame.style.width = ''; frame.style.height = ''; }
    doc = await reset();
  });
  await test('Smart fence editor: every list has room for its longest option, the kind menus are one column, a choice keeps the width', async () => {
    // A list the page draws itself is only as wide as its chosen option unless the editor
    // gives it room: languages with long words show it (the window's own 864 x 621 page).
    frame.style.width = '864px'; frame.style.height = '621px';
    try {
      for (const language of ['it', 'ru', 'de']) {
        doc = await openEditor('fence=every&language=' + language);
        const w = doc.getElementById('seWindow'), cv = doc.createElement('canvas').getContext('2d');
        for (const s of w.querySelectorAll('select')) {
          const cs = ew().getComputedStyle(s);
          cv.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
          const longest = [...s.options].map(o => [cv.measureText(o.text).width, o.text]).sort((x, y) => y[0] - x[0])[0];
          const room = s.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
          assert(longest[0] <= room + 0.5, `${language}: the ${s.className || 'limit'} list is ${s.offsetWidth} px wide, "${longest[1]}" needs ${Math.ceil(longest[0] - room)} px more`);
        }
        const kinds = new Set([...w.querySelectorAll('.se-kind')].map(s => s.offsetWidth));
        assert(kinds.size === 1, language + ': the kind menus differ in width: ' + [...kinds].join(', '));
        const all = w.querySelector('.se-all'), was = all.offsetWidth;
        sePick(all, 'any'); await settle();
        assert(all.offsetWidth === was, `${language}: 全部 / 任一 is ${was} px wide with one choice and ${all.offsetWidth} with the other`);
      }
    } finally { frame.style.width = ''; frame.style.height = ''; }
    doc = await reset();
  });

  // The settings window review of 2026-11-12.
  await test('Drop-down lists: the open list is styled by the page, a closed list keeps the system keys, scrollbars are thin', async () => {
    doc = await reset();
    if (!win().CSS.supports('appearance', 'base-select')) return;
    const align = doc.querySelector('[data-bind=titleAlign]'), css = el => win().getComputedStyle(el);
    assert(css(align).appearance === 'base-select', 'The list is not styled by the page');
    assert(css(align.options[0]).minHeight === '36px', 'Rows of an open list are not 36 px: ' + css(align.options[0]).minHeight);
    assert(css(doc.getElementById('iconTint')).display === 'none', 'A hidden list shows');
    assert(align.getBoundingClientRect().height === 32 && align.getBoundingClientRect().width === 160, 'The closed box changed size');
    align.focus();
    press(align, 'ArrowDown'); assert(align.value === 'center', 'Arrow down on a closed list: ' + align.value);
    press(align, 'End'); assert(align.value === 'right', 'End on a closed list: ' + align.value);
    press(align, 'ArrowDown'); assert(align.value === 'right', 'Arrow down past the last choice: ' + align.value);
    press(align, 'ArrowUp'); press(align, 'Home'); assert(align.value === 'left', 'Home on a closed list: ' + align.value);
    assert(win().testMessages.at(-1).settings.titleAlign === 'left' && win().testMessages.filter(m => m.type === 'patchSettings').length === 4, 'Each key that changed the choice saves once');
    press(align, 'ArrowDown', 40, { altKey: true }); assert(align.value === 'left', 'Alt+Down belongs to the list (it opens it)');
    for (const sel of ['nav', '.search-list', 'textarea', '.fb-preview']) {
      assert(win().getComputedStyle(doc.querySelector(sel), '::-webkit-scrollbar').width === '12px', sel + ' has the default scrollbar');
    }
  });

  await test('查找设置: the selected row is tinted in both modes, data rows are not listed, common words find their setting', async () => {
    const rgb = text => text.match(/[\d.]+/g).slice(0, 3).map(v => text.startsWith('color(') ? v * 255 : Number(v));
    const lum = c => { const [r, g, b] = rgb(c).map(v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
    const ratio = (a, b) => (Math.max(lum(a), lum(b)) + .05) / (Math.min(lum(a), lum(b)) + .05);
    for (const mode of ['dark', 'light']) {
      doc = await reset();
      change(doc, 'language', 'zh-CN');
      doc.querySelector('[data-bind=theme]').value = mode; doc.querySelector('[data-bind=theme]').dispatchEvent(new (win().Event)('change', { bubbles: true })); await settle();
      const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
      const type = text => { box.focus(); box.value = text; box.dispatchEvent(new (win().Event)('input', { bubbles: true })); };
      const titles = () => [...list.querySelectorAll('[role=option] b')].map(b => b.textContent);
      type('图标');
      const rows = list.querySelectorAll('[role=option]'), bg = el => win().getComputedStyle(el).backgroundColor;
      // The list's own fill shows through an unselected row.
      const contrast = ratio(bg(rows[0]), win().getComputedStyle(list).backgroundColor);
      assert(contrast >= 1.2, mode + ': the selected row is ' + contrast.toFixed(2) + ' : 1 against the list');
      assert(bg(rows[1]) === 'rgba(0, 0, 0, 0)', mode + ': an unselected row has a fill');
      if (mode === 'light') continue;
      type('快照');
      assert(titles().includes('把当前布局存为快照') && !titles().includes('Before changes'), 'A snapshot is listed: ' + titles().join(' | '));
      type('2026');
      assert(!titles().length, 'A daily backup is listed: ' + titles().join(' | '));
      type('Documents');
      assert(!titles().includes('Documents'), 'A rule is listed: ' + titles().join(' | '));
      for (const [word, title] of [['帮助', '使用手册'], ['教程', '使用手册'], ['关于', '使用手册'], ['版本号', '使用手册'], ['命令行', '让 AI 助手整理桌面'], ['CLI', '让 AI 助手整理桌面'],
        ['终端', '让 AI 助手整理桌面'], ['撤销', '把当前布局存为快照'], ['dark', '颜色模式'], ['light', '颜色模式'], ['导出', '导出 / 导入配置文件'], ['写法说明', '用自己的脚本'], ['PowerShell', '用自己的脚本'], ['自定义', '本地插件']]) {
        type(word);
        assert(titles().includes(title), word + ' finds: ' + titles().join(' | '));
      }
      box.dispatchEvent(new (win().KeyboardEvent)('keydown', { key: 'Escape', keyCode: 27, bubbles: true, cancelable: true }));
    }
    for (const [language, word, title] of [['en', 'help', 'Manual'], ['en', 'command line', 'Let an AI assistant tidy your desktop'], ['ja', 'ヘルプ', null], ['de', 'Hilfe', null], ['ru', 'справка', null]]) {
      change(doc, 'language', language); await settle();
      const box = doc.getElementById('settingsSearch');
      box.focus(); box.value = word; box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
      const found = [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
      assert(found.length && (!title || found.includes(title)), language + ' ' + word + ' finds: ' + found.join(' | '));
    }
    doc = await reset();
  });

  await test('Settings search keys only act on visible results', async () => {
    doc = await reset();
    const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
    const type = text => {
      box.value = text;
      box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
    };
    box.focus();
    for (const clear of [() => press(box, 'Escape', 27), () => type('')]) {
      type('导出');
      assert(!list.hidden && list.querySelector('[role=option] b')?.textContent === '导出 / 导入配置文件', 'Search must find the export card');
      clear();
      assert(list.hidden && box.value === '' && box.getAttribute('aria-expanded') === 'false', 'Clearing a search must hide the results');
      const arrowUnhandled = press(box, 'ArrowDown', 40);
      const enterUnhandled = press(box, 'Enter', 13);
      assert(doc.getElementById('page-general').classList.contains('on'), 'Enter opened a dismissed search result');
      assert(doc.activeElement === box && !box.hasAttribute('aria-activedescendant'), 'A hidden result stayed active');
      assert(arrowUnhandled && enterUnhandled, 'The closed list intercepted a key');
    }
    type('导出');
    press(box, 'Enter', 13);
    assert(doc.getElementById('page-layout').classList.contains('on'), 'Enter did not open the visible search result');
  });

  await test('Keyboard: the nav is one Tab stop, arrow keys move in it, Enter or Space shows the page', async () => {
    doc = await reset();
    const rows = [...doc.querySelectorAll('nav a')], stops = () => rows.filter(a => a.tabIndex === 0).map(a => a.dataset.page).join();
    assert(stops() === 'general', 'Tab stops in the nav at the start: ' + stops());
    rows[0].focus();
    press(rows[0], 'ArrowDown', 40); assert(doc.activeElement === rows[1], 'Arrow down did not move to the next row');
    press(rows[1], 'End', 35); assert(doc.activeElement === rows[6], 'End did not move to the last row');
    press(rows[6], 'ArrowDown', 40); assert(doc.activeElement === rows[6], 'Arrow down left the last row');
    press(rows[6], 'Home', 36); press(rows[0], 'ArrowUp', 38); assert(doc.activeElement === rows[0], 'Home / Arrow up at the first row');
    assert(doc.getElementById('page-general').classList.contains('on') && stops() === 'general', 'Arrow keys alone changed the page');
    press(rows[0], 'ArrowDown', 40); press(rows[1], 'ArrowDown', 40);
    press(rows[2], ' ', 32);
    assert(doc.getElementById('page-fences').classList.contains('on'), 'Space did not show the page');
    assert(stops() === 'fences' && doc.activeElement === rows[2], 'The Tab stop did not follow the page: ' + stops());
    // What Tab reaches next: the first control after the row that can take the focus.
    const next = [...doc.querySelectorAll('nav a, main input, main select, main button, main [tabindex]')].filter(el => el.tabIndex >= 0 && el.getClientRects().length);
    // The list of fences is one Tab stop: the row of the fence that is edited.
    const afterNav = next[next.indexOf(rows[2]) + 1];
    assert(afterNav === fenceRow(doc, 'fence-a') && next.filter(el => el.classList.contains('fence-row')).length === 1, 'Tab after the nav does not reach the list as one stop: ' + afterNav.outerHTML.slice(0, 80));
    doc.getElementById('settingsSearch').focus();
    assert(next.indexOf(rows[2]) === 0, 'More than one Tab stop between the search box and the page');
    doc.querySelector('[data-page=general]').click();
    assert(stops() === 'general', 'A click did not move the Tab stop: ' + stops());
  });

  await test('栅栏: the swatches of 色调 and 标签页颜色 stay one line inside their card at the default window width', async () => {
    doc = await reset();
    frame.style.width = '944px';
    try {
      win().testState.tintPalette = ['红', '橙', '黄', '绿', '青', '蓝', '紫', '粉', '灰'].map((name, i) => ({ name, hex: ['E74856', 'F7630C', 'FCE100', '10893E', '00B7C3', '0078D4', '8764B8', 'E3008C', '7A7574'][i] }));
      win().testRefresh(); await settle();
      doc.querySelector('[data-page=fences]').click();
      for (const language of ['zh-CN', 'en', 'de', 'ru', 'ja']) {
        change(doc, 'language', language); await settle();
        for (const fence of ['fence-a', 'fence-b']) {
          pickFence(doc, fence); await settle();
          for (const id of ['fenceTintSwatches', 'fenceTabColorSwatches']) {
            const row = doc.getElementById(id), card = row.closest('.card');
            if (!card.getClientRects().length) continue;
            assert(row.children.length === 11, id + ' has ' + row.children.length + ' swatches');
            const text = card.querySelector('.l').getBoundingClientRect(), box = row.getBoundingClientRect();
            // Beside the list the row is narrower: its eleven swatches are one line under
            // the text, and inside the card.
            const inCard = card.getBoundingClientRect();
            assert(box.height < 40 && box.left >= inCard.left && box.right <= inCard.right && box.top >= text.bottom, language + ' ' + id + ': the swatches are more than one line, beside the text or leave the card: ' + [box.left, box.top, box.width, box.height, inCard.left, inCard.width, text.bottom].map(Math.round).join(' '));
          }
        }
      }
    } finally { frame.style.width = ''; }
    doc = await reset();
  });

  await test('主题风格: a tile caption that wraps breaks after the dot, never inside the Chinese name', async () => {
    doc = await reset();
    try {
      const text = [...doc.querySelector('.tile-glass .cap').childNodes].find(n => n.nodeType === 3);
      const lineOf = i => { const r = doc.createRange(); r.setStart(text, i); r.setEnd(text, i + 1); return Math.round(r.getBoundingClientRect().top); };
      const at = text.nodeValue.indexOf('液态玻璃');
      assert(at > 0, 'Caption changed: ' + text.nodeValue);
      for (let width = 720; width <= 1000; width += 10) {
        frame.style.width = width + 'px'; await settle();
        assert(lineOf(at) === lineOf(at + 3), width + ' px: 液态玻璃 is split over two lines');
      }
    } finally { frame.style.width = ''; }
  });

  await test('A card description that wraps does not leave a few characters alone on its last line', async () => {
    doc = await reset();
    doc.querySelector('[data-page=layout]').click(); await settle();
    const text = doc.getElementById('cfgExport').closest('.card').querySelector('.s');
    // The width of each line of the description.
    const lines = () => {
      const range = doc.createRange(); range.selectNodeContents(text);
      const rows = [];
      for (const box of range.getClientRects()) {
        const last = rows[rows.length - 1];
        if (last && Math.abs(last.top - box.top) < 4) last.right = Math.max(last.right, box.right);
        else rows.push({ top: box.top, left: box.left, right: box.right });
      }
      return rows.map(row => row.right - row.left);
    };
    try {
      for (let width = 720; width <= 1000; width += 20) {
        frame.style.width = width + 'px'; await settle();
        const rows = lines(), room = text.getBoundingClientRect().width;
        assert(rows.length < 2 || rows[rows.length - 1] > 0.3 * room, width + ' px: the last line of the 导出 / 导入 description is ' + Math.round(rows[rows.length - 1]) + ' px of ' + Math.round(room));
      }
    } finally { frame.style.width = ''; }
  });

  await test('The nav at the smallest window size: no sideways scrolling, the search box fits, long page names keep their height', async () => {
    doc = await reset();
    frame.style.width = '704px'; frame.style.height = '441px';
    try {
      for (const language of ['zh-CN', 'de', 'ru', 'fr']) {
        change(doc, 'language', language); await settle();
        const nav = doc.querySelector('nav'), box = doc.getElementById('settingsSearch');
        assert(win().getComputedStyle(nav).overflowX === 'hidden' && nav.scrollWidth <= nav.clientWidth, language + ': the nav scrolls sideways');
        assert(box.getBoundingClientRect().right <= nav.getBoundingClientRect().left + nav.clientWidth, language + ': the search box is cut');
        assert(win().getComputedStyle(box).paddingRight === '32px', language + ': the text runs under the magnifier');
        for (const a of nav.querySelectorAll('a')) assert(a.scrollHeight <= a.clientHeight, language + ': ' + a.textContent.trim() + ' is squeezed');
        if (language === 'zh-CN') assert(nav.scrollHeight <= nav.clientHeight, 'zh-CN: the nav needs a scrollbar (' + nav.scrollHeight + ' in ' + nav.clientHeight + ')');
      }
    } finally { frame.style.width = ''; frame.style.height = ''; }
    doc = await reset();
  });

  await test('Placeholders and small grey text have a contrast of at least 4.5 : 1 in both modes', async () => {
    const parse = text => { const n = text.match(/[\d.]+/g).map(Number); return { r: n[0], g: n[1], b: n[2], a: n.length > 3 ? n[3] : 1 }; };
    const over = (top, under) => ({ r: top.r * top.a + under.r * (1 - top.a), g: top.g * top.a + under.g * (1 - top.a), b: top.b * top.a + under.b * (1 - top.a), a: 1 });
    const lum = c => { const [r, g, b] = [c.r, c.g, c.b].map(v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
    // What is behind an element: its ancestors' fills over each other, down to the sheet.
    const behind = el => {
      const fills = [];
      for (let e = el; e; e = e.parentElement) { const c = parse(win().getComputedStyle(e).backgroundColor); if (c.a > 0) fills.push(c); if (c.a === 1) break; }
      return fills.reverse().reduce((under, top) => over(top, under), { r: 0, g: 0, b: 0, a: 1 });
    };
    const ratio = (el, pseudo) => {
      const back = behind(el), text = over(parse(win().getComputedStyle(el, pseudo).color), back);
      return (Math.max(lum(text), lum(back)) + .05) / (Math.min(lum(text), lum(back)) + .05);
    };
    for (const mode of ['dark', 'light']) {
      doc = await reset();
      doc.querySelector('[data-bind=theme]').value = mode; doc.querySelector('[data-bind=theme]').dispatchEvent(new (win().Event)('change', { bubbles: true })); await settle();
      for (const page of ['general', 'fences', 'rules', 'layout', 'about']) {
        doc.querySelector(`[data-page=${page}]`).click();
        if (page === 'rules') doc.getElementById('nrPanel').open = true;
        const texts = [...[...doc.querySelectorAll('nav input, main .page.on input[placeholder], main .page.on textarea[placeholder]')].map(el => [el, '::placeholder', el.placeholder]),
          ...[...doc.querySelectorAll('#workspaceSummary, main .page.on .picker-count, main .page.on .fb-count, main .page.on .hotkey-box .prompt')].map(el => [el, undefined, el.textContent]),
          ...[...doc.querySelectorAll('main .page.on #ruleList .rule')].map(el => [el, '::before', 'rule number'])];
        for (const [el, pseudo, name] of texts) {
          if (!el.getClientRects().length) continue;
          const value = ratio(el, pseudo);
          assert(value >= 4.5, `${mode} ${page}: "${name}" is ${value.toFixed(2)} : 1`);
        }
      }
    }
    doc = await reset();
  });

  await test('Rule editor: the chosen condition type is shown whole in every language and the check boxes stand in columns', async () => {
    doc = await reset();
    frame.style.width = '944px';
    try {
      rulesPage(doc);
      const kind = doc.getElementById('nrKind'), pen = doc.createElement('canvas').getContext('2d');
      for (const language of ['zh-CN', 'ja', 'en', 'de', 'ru', 'it']) {
        change(doc, 'language', language); await settle();
        rulesPage(doc);
        for (const option of kind.options) {
          change(doc, 'nrKind', option.value);
          pen.font = win().getComputedStyle(kind).font;
          const need = pen.measureText(option.text).width + 11 + 32, has = kind.getBoundingClientRect().width;
          assert(has >= need - 1, `${language}: "${option.text}" needs ${Math.round(need)} px and has ${Math.round(has)}`);
          assert(kind.getBoundingClientRect().right <= kind.closest('.c-main').getBoundingClientRect().right + 1, language + ': the type list leaves its box');
        }
        for (const [value, id] of [['type', 'nrCats'], ['weekday', 'nrWeek']]) {
          change(doc, 'nrKind', value);
          const boxes = [...doc.querySelectorAll('#' + id + ' label')].map(l => l.getBoundingClientRect()), area = doc.getElementById(id).getBoundingClientRect();
          const lefts = [...new Set(boxes.map(b => Math.round(b.left)))], firstRow = boxes.filter(b => Math.round(b.top) === Math.round(boxes[0].top)).map(b => Math.round(b.left));
          assert(lefts.every(x => firstRow.includes(x)), `${language} ${id}: the check boxes are not in columns: ${lefts} / ${firstRow}`);
          boxes.forEach((b, i) => {
            assert(b.right <= area.right + 1, `${language} ${id}: a caption leaves the box`);
            const next = boxes[i + 1];
            assert(!next || Math.round(next.top) !== Math.round(b.top) || b.right <= next.left, `${language} ${id}: two captions overlap`);
          });
        }
        change(doc, 'nrKind', 'type');
      }
    } finally { frame.style.width = ''; }
    doc = await reset();
  });

  await test('Wording: one kind of quotation mark, 关闭 for a switch that is off, plain names in the fence picker, no two cards with one name', async () => {
    doc = await reset();
    win().testState.fences.find(f => f.kind === 'inbox').title = '桌面';
    win().testRefresh(); await settle();
    const text = [...doc.querySelectorAll('nav, main')].map(el => el.textContent).join('\n')
      + [...doc.querySelectorAll('main [title], main [placeholder], main [aria-label]')].map(el => ['title', 'placeholder', 'aria-label'].map(a => el.getAttribute(a) || '').join('\n')).join('\n');
    for (const word of ['「', '」', '关掉', '关上', '标题行', '指针', 'Chameleon', '没有命中']) assert(!text.includes(word), 'The page still says ' + word + ': …' + text.slice(Math.max(0, text.indexOf(word) - 20), text.indexOf(word) + 20) + '…');
    const titles = [...doc.querySelectorAll('main .card .t')].map(el => el.textContent.trim());
    assert(titles.filter(x => x === 'Windows 桌面图标').length === 1 && titles.includes('修复 Windows 桌面图标'), 'Two cards are named Windows 桌面图标');
    assert(titles.includes('退出 PecoFence 时保持 Windows 桌面图标隐藏') && titles.includes('不符合任何规则的项目') && titles.includes('图标融入背景'), 'Titles: ' + titles.join(' | '));
    const help = title => [...doc.querySelectorAll('main .card')].find(c => c.querySelector('.t')?.textContent.trim() === title).querySelector('.s').textContent;
    assert(help('退出 PecoFence 时保持 Windows 桌面图标隐藏').length <= 75, 'The help of the keep-hidden switch has ' + help('退出 PecoFence 时保持 Windows 桌面图标隐藏').length + ' characters');
    assert(help('在桌面空白处拖出矩形时显示“新建栅栏”按钮').length <= 50, 'The help of the new-fence button has ' + help('在桌面空白处拖出矩形时显示“新建栅栏”按钮').length + ' characters');
    assert(/^全透明.*更透明.*更厚实/.test(help('不透明度')), '不透明度 does not explain its choices in order: ' + help('不透明度'));
    assert(!doc.querySelector('#dialogJumpDemo > .s'), 'The demo repeats the help of 对话框跳转');
    const options = () => [...doc.getElementById('fenceSel').options].map(o => o.text);
    assert(options().includes('桌面') && options().includes('Portal（文件夹栅栏）') && !options().some(o => o.includes('（文件夹）')), 'Fence picker: ' + options().join(' | '));
    win().testState.fences.find(f => f.kind === 'inbox').title = '杂物';
    win().testRefresh(); await settle();
    assert(options().includes('杂物（桌面）'), 'A renamed 桌面 fence is not marked: ' + options().join(' | '));
    const box = doc.getElementById('settingsSearch');
    box.focus(); box.value = 'chameleon'; box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
    assert([...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent).includes('图标融入背景'), 'Chameleon no longer finds 图标融入背景');
    change(doc, 'language', 'en'); await settle();
    assert([...doc.querySelectorAll('main .card .t')].some(el => el.textContent.trim() === 'Show the Windows desktop temporarily'), 'English: for now');
    doc = await reset();
  });

  await test('栅栏 page: 视图 and 排序方式 show the chosen fence and change it, in every language, and the search finds them', async () => {
    doc = await reset();
    doc.querySelector('[data-page=fences]').click();
    const view = doc.getElementById('fenceLayout'), sort = doc.getElementById('fenceSort');
    const toggle = prop => doc.querySelector(`#page-fences .toggle[data-fence=${prop}]`), fence = id => win().testState.fences.find(f => f.id === id);
    const order = doc.getElementById('fenceSortOrder');
    assert(view && sort && order && toggle('foldersFirst'), 'The cards are missing');
    assert(view.closest('#fenceLayoutGroup') && view.closest('.card').querySelector('.t').textContent === '视图' && sort.closest('.card').querySelector('.t').textContent === '排序方式', 'The cards are not under 布局');
    assert(view.value === 'icons' && sort.value === 'manual' && order.value === 'ascending', 'fence-a: ' + view.value + ' ' + sort.value);
    pickFence(doc, 'fence-b'); await settle();
    assert(view.value === 'list' && sort.value === 'date' && order.value === 'ascending' && !toggle('foldersFirst').classList.contains('on'), 'fence-b: ' + view.value + ' ' + sort.value);
    assert([...sort.options].map(o => o.text).join() === '手动,按名称,按类型,按修改日期,按大小,按打开次数' && [...view.options].map(o => o.text).join() === '图标,列表,详细信息', 'Choices differ from the fence menu');
    assert([...order.options].map(o => o.text).join() === '升序,降序', 'Directions: ' + [...order.options].map(o => o.text).join());
    change(doc, 'fenceSort', 'size'); await settle();
    assert(order.value === 'descending', '按大小 does not start with 降序: ' + order.value);
    change(doc, 'fenceSort', 'name'); await settle();
    assert(order.value === 'ascending', '按名称 does not start with 升序: ' + order.value);
    change(doc, 'fenceSort', 'name'); change(doc, 'fenceLayout', 'details'); change(doc, 'fenceSortOrder', 'descending'); toggle('foldersFirst').click(); await settle();
    const sent = win().testMessages.filter(m => m.type === 'setFence' && m.id === 'fence-b').slice(-4).map(m => m.prop + '=' + m.value).join();
    assert(sent === 'sort=name,layout=details,sortOrder=descending,foldersFirst=true', 'Sent: ' + sent);
    assert(fence('fence-b').sort === 'name' && fence('fence-b').layout === 'details' && fence('fence-a').sort === 'manual', 'Another fence changed');
    // A tool fence holds no icons: no view, no order.
    fence('fence-a').tool = { kind: 'note' }; win().testRefresh(); await settle();
    pickFence(doc, 'fence-a'); await settle();
    assert(!view.getClientRects().length && !sort.getClientRects().length, 'A note fence shows 视图 and 排序方式');
    pickFence(doc, 'fence-b'); await settle();
    const box = doc.getElementById('settingsSearch'), found = () => [...doc.querySelectorAll('#settingsSearchList [role=option] b')].map(b => b.textContent);
    const type = text => { box.focus(); box.value = text; box.dispatchEvent(new (win().Event)('input', { bubbles: true })); };
    type('排序'); assert(found()[0] === '排序方式', '排序 finds: ' + found().join(' | '));
    type('视图'); assert(found()[0] === '视图', '视图 finds: ' + found().join(' | '));
    type('排序方向'); assert(found()[0] === '排序方向', '排序方向 finds: ' + found().join(' | '));
    const catalogs = JSON.parse(doc.getElementById('fixture-catalogs').textContent);
    for (const language of Object.keys(catalogs)) {
      change(doc, 'language', language); await settle();
      const texts = [view.closest('.card').querySelector('.t'), sort.closest('.card').querySelector('.t'), order.closest('.card').querySelector('.t'), toggle('foldersFirst').closest('.card').querySelector('.t'), ...view.options, ...sort.options, ...order.options].map(el => el.textContent);
      assert(texts.join() === ['视图', '排序方式', '排序方向', '文件夹优先', '图标', '列表', '详细信息', '手动', '按名称', '按类型', '按修改日期', '按大小', '按打开次数', '升序', '降序'].map(k => catalogs[language][k]).join(), language + ': ' + texts.join(' | '));
    }
    doc = await reset();
  });

  await test('The nav marks the selected page with a tint and the accent colour, without a bar at the row edge', async () => {
    // A computed colour over what is behind it: rgb(…) / rgba(…), or color(srgb … / a) for a color-mix().
    const parse = (text, under = [0, 0, 0]) => {
      const n = text.match(/[\d.]+/g).map(Number), a = n.length > 3 ? n[3] : 1;
      return n.slice(0, 3).map((v, i) => (text.startsWith('color(') ? v * 255 : v) * a + under[i] * (1 - a));
    };
    const lum = c => { const [r, g, b] = c.map(v => { v /= 255; return v <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
    const ratio = (a, b) => (Math.max(lum(a), lum(b)) + .05) / (Math.min(lum(a), lum(b)) + .05);
    for (const mode of ['dark', 'light']) {
      doc = await reset();
      doc.querySelector('[data-bind=theme]').value = mode; doc.querySelector('[data-bind=theme]').dispatchEvent(new (win().Event)('change', { bubbles: true })); await settle();
      const rows = [...doc.querySelectorAll('nav a')], css = (el, pseudo) => win().getComputedStyle(el, pseudo);
      const heights = rows.map(a => a.getBoundingClientRect().height);
      doc.querySelector('[data-page=layout]').click();
      // The rows' colours change over 150 ms.
      await new Promise(resolve => setTimeout(resolve, 300));
      const sel = doc.querySelector('nav a.sel'), other = rows[0];
      assert(sel.dataset.page === 'layout' && ['none', 'normal'].includes(css(sel, '::before').content), mode + ': the selected row still has a bar: ' + css(sel, '::before').content);
      for (const a of rows) for (const side of ['Left', 'Right', 'Top', 'Bottom']) assert(css(a)['border' + side + 'Width'] === '0px', mode + ': a nav row has a border');
      const sheet = parse(css(doc.body).backgroundColor), tint = parse(css(sel).backgroundColor, sheet);
      assert(css(other).backgroundColor === 'rgba(0, 0, 0, 0)' && ratio(tint, sheet) >= 1.2, mode + ': the tint is ' + ratio(tint, sheet).toFixed(2) + ' : 1 against the sheet');
      assert(css(sel).color !== css(other).color && css(sel.querySelector('.ic')).color === css(sel).color, mode + ': the selected name and icon are not in the accent colour');
      assert(ratio(parse(css(sel).color), tint) >= 4.5, mode + ': the selected name is ' + ratio(parse(css(sel).color), tint).toFixed(2) + ' : 1 on its tint');
      assert(rows.map(a => a.getBoundingClientRect().height).join() === heights.join(), mode + ': a row changed height when selected');
    }
    doc = await reset();
  });

  await test('Deleting a rule shows a notice with 撤销 that puts the rule back at its place', async () => {
    doc = await reset();
    rulesPage(doc);
    const before = structuredClone(current().rules.list);
    const toast = doc.getElementById('toast'), undo = doc.getElementById('toastUndo');
    const clickable = () => frame.contentWindow.getComputedStyle(toast).pointerEvents === 'auto';
    assert(undo.hidden && !clickable(), 'The notice bar takes clicks before any delete');
    doc.querySelector('#ruleList [data-act=del]').click(); await settle();
    assert(current().rules.list.length === before.length - 1 && current().rules.list[0].id === 'rule-b', 'One click did not delete the rule');
    assert(toast.classList.contains('on') && doc.getElementById('toastText').textContent === '已删除规则“Documents”', 'No notice names the deleted rule: ' + doc.getElementById('toastText').textContent);
    assert(!undo.hidden && visible(undo) && clickable(), '撤销 is not shown or cannot be clicked');
    undo.click(); await settle();
    assert(JSON.stringify(current().rules.list) === JSON.stringify(before), 'The rule did not come back at its place with all its fields: ' + JSON.stringify(current().rules.list));
    assert(ruleCount(doc) === before.length && !toast.classList.contains('on') && !clickable(), 'The list or the notice did not follow the undo');
    // The second of two, then the first: each undo puts back the rule of its own notice only.
    doc.querySelectorAll('#ruleList [data-act=del]')[1].click(); await settle();
    doc.querySelector('#ruleList [data-act=del]').click(); await settle();
    assert(current().rules.list.length === 0 && doc.getElementById('toastText').textContent === '已删除规则“Documents”', 'The second delete did not replace the notice');
    undo.click(); await settle();
    assert(current().rules.list.length === 1 && current().rules.list[0].id === 'rule-a', 'Undo did not put back the rule deleted last');
    // A notice without an undo has no button and lets clicks through.
    doc.querySelector('#ruleList [data-act=del]').click(); await settle();
    frame.contentWindow.testHost({ type: 'toast', text: '已保存快照' }); await settle();
    assert(undo.hidden && !clickable() && toast.classList.contains('on'), 'A plain notice kept 撤销');
    assert(current().rules.list.length === 0, 'A plain notice brought the rule back');
  });
  await test('Deleting a snapshot: the notice of the host carries 撤销, which asks the host to put it back', async () => {
    doc = await reset();
    doc.querySelector('[data-page=layout]').click();
    const undo = doc.getElementById('toastUndo');
    doc.querySelector('#snapList [data-act=del]').click(); await settle();
    assert(current().snapshots.length === 0 && !doc.querySelector('#snapList [data-row-id]'), 'One click did not delete the snapshot');
    assert(doc.getElementById('toast').classList.contains('on') && doc.getElementById('toastText').textContent === '已删除快照“Before changes”' && !undo.hidden,
      'No notice with 撤销 names the snapshot: ' + doc.getElementById('toastText').textContent);
    undo.click(); await settle();
    assert(frame.contentWindow.testMessages.filter(m => m.name === 'restoreDeletedSnapshot').length === 1, '撤销 did not ask the host once: ' + JSON.stringify(frame.contentWindow.testMessages.slice(-3)));
    assert(current().snapshots.length === 1 && doc.querySelector('#snapList [data-row-id=snapshot-a]'), 'The snapshot did not come back');
    assert(!doc.getElementById('toast').classList.contains('on'), 'The notice stayed after 撤销');
  });
  await test('The page tells the host once that it has drawn the state', async () => {
    doc = await reset();
    const sent = type => frame.contentWindow.testMessages.filter(m => m.type === type);
    // The page sends it two frames after a state. A headless run with a virtual clock may draw
    // no frame between two timers, so the frames of this window come by timer from here on:
    // whether the first state's frames came or not, one more state leaves exactly one drawn.
    frame.contentWindow.requestAnimationFrame = callback => setTimeout(callback, 0);
    frame.contentWindow.testRefresh();
    for (let i = 0; i < 3; i++) await settle();
    assert(sent('drawn').length === 1, 'drawn was not sent once after the first states: ' + sent('drawn').length);
    const all = frame.contentWindow.testMessages;
    assert(all.findIndex(m => m.type === 'drawn') > all.findIndex(m => m.type === 'ready'), 'drawn came before ready');
    assert(doc.documentElement.classList.contains('ready'), 'drawn came before the page allowed transitions');
    frame.contentWindow.testRefresh();
    for (let i = 0; i < 3; i++) await settle();
    assert(sent('drawn').length === 1, 'A later state sent drawn again');
  });
  await test('The page tells the host which page it shows and how far it is scrolled, and goes back there', async () => {
    doc = await reset();
    const sent = type => frame.contentWindow.testMessages.filter(m => m.type === type);
    const until = async ok => { for (let i = 0; i < 50 && !ok(); i++) await settle(); return ok(); };
    doc.querySelector('[data-page=fences]').click();
    doc.querySelector('main').scrollTop = 120;
    doc.querySelector('main').dispatchEvent(new frame.contentWindow.Event('scroll'));
    assert(await until(() => sent('view').some(m => m.page === 'fences' && m.scroll === 120)), 'The page and its scroll offset were not reported: ' + JSON.stringify(sent('view')));
    assert(sent('view').at(-1).page === 'fences' && sent('view').at(-1).scroll === 120, 'The last report is not the page as it is: ' + JSON.stringify(sent('view').at(-1)));
    // A reopened window: the host asks for that page and offset. Without an offset the page
    // starts at the top.
    doc = await reset();
    frame.contentWindow.testHost({ type: 'showPage', page: 'fences', scroll: 120 });
    assert(doc.querySelector('nav a.sel').dataset.page === 'fences' && doc.querySelector('main').scrollTop === 120, 'showPage did not restore the page and its scroll offset: ' + doc.querySelector('main').scrollTop);
    frame.contentWindow.testHost({ type: 'showPage', page: 'general' });
    assert(doc.querySelector('nav a.sel').dataset.page === 'general' && doc.querySelector('main').scrollTop === 0, 'showPage without an offset did not start at the top');
    doc = await reset();
  });

  // ---- motion (owner round 2026-11-12): what moves, and what must not, after a gesture.
  // The transitions and animations running right now, as "element property" lines.
  const moving = () => doc.getAnimations().map(a => {
    const target = a.effect.target;
    return (target.id ? '#' + target.id : target.tagName.toLowerCase() + '.' + target.className) + (a.effect.pseudoElement || '') + ' ' + (a.transitionProperty || a.animationName);
  });
  const until = async ok => { for (let i = 0; i < 50 && !ok(); i++) await settle(); return ok(); };
  const motionReady = () => until(() => doc.documentElement.classList.contains('ready'));
  await test('A colour mode switch lands in one frame: no control fades behind the page', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    Object.assign(current(), { themeMode: 'light', accent: '#005FB8' });
    current().settings.theme = 'light';
    frame.contentWindow.testRefresh();
    const fading = moving().filter(line => line.includes('color'));
    assert(doc.documentElement.classList.contains('light'), 'The page did not switch to light');
    assert(fading.length === 0, fading.length + ' colours fade after the switch: ' + fading.slice(0, 4).join(', '));
    assert(await motionReady(), 'Transitions stayed off after the switch');
    // The same mode again leaves the transitions on.
    frame.contentWindow.testRefresh();
    assert(doc.documentElement.classList.contains('ready'), 'A state without a change of mode switched the transitions off');
    doc = await reset();
  });
  await test('A switch: the knob changes colour with its track, not ahead of it', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-bind=autostart]').click();
    const lines = moving().filter(line => line.includes('::after'));
    assert(lines.some(line => line.endsWith('transform')), 'The knob does not slide: ' + lines.join(', '));
    assert(lines.some(line => line.endsWith('background-color')), 'The knob takes its new colour at once: ' + lines.join(', '));
    doc = await reset();
  });
  await test('The switch of a rule slides, and its row stays when the host echoes the change', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-page=rules]').click();
    const row = doc.querySelector('#ruleList [data-row-id=rule-a]'), knob = row.querySelector('.toggle');
    knob.click();
    assert(moving().some(line => line.includes('::after') && line.endsWith('transform')), 'The knob of a rule does not slide: ' + moving().join(', '));
    assert(!knob.classList.contains('on') && knob.getAttribute('aria-checked') === 'false' && row.classList.contains('disabled'), 'The row does not show the rule as off');
    const sent = frame.contentWindow.testMessages.filter(m => m.type === 'setRules').at(-1);
    assert(sent && sent.rules.list[0].enabled === false, 'The switch was not posted');
    await settle();
    assert(doc.querySelector('#ruleList [data-row-id=rule-a]') === row && row.querySelector('.toggle') === knob, 'The echo of the host rebuilt the row');
    // The row that stayed acts on the newest state.
    row.querySelector('[data-act=down]').click();
    await settle();
    assert([...doc.querySelectorAll('#ruleList [data-row-id]')].map(e => e.dataset.rowId).join() === 'rule-b,rule-a', '下移 on a kept row did not move the rule');
    assert(current().rules.list.map(r => r.id + ':' + r.enabled).join() === 'rule-b:true,rule-a:false', 'The host has ' + JSON.stringify(current().rules.list.map(r => [r.id, r.enabled])));
    // A change of another kind (a fence renamed) still redraws the rows.
    current().fences[0].title = '文档与表格';
    frame.contentWindow.testRefresh();
    assert(doc.querySelector('#ruleList [data-row-id=rule-a] .conds').textContent.includes('文档与表格'), 'A renamed target fence did not reach the rule rows');
    doc = await reset();
  });
  await test('栅栏: another fence shows its values at once and the body of the page comes in again', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-page=fences]').click();
    assert(await until(() => !moving().some(line => line.endsWith('page-in'))), 'The page never finished coming in');
    // 桌面 differs from the first fence in several switches (锁定, 空的时候隐藏, …).
    pickFence(doc, 'inbox');
    const lines = moving();
    assert(doc.querySelector('[data-fence=locked]').classList.contains('on'), 'The page does not show the other fence');
    assert(!lines.some(line => line.includes('toggle')), 'Switches slide to the other fence\'s values: ' + lines.filter(line => line.includes('toggle')).slice(0, 3).join(', '));
    assert(lines.some(line => line.startsWith('#fenceBody') && line.endsWith('fence-in')), 'The body of the page does not come in again: ' + lines.join(', '));
    const first = doc.getAnimations().find(a => a.animationName === 'fence-in').effect.getKeyframes()[0];
    assert(Number(first.opacity) >= .3, 'The first frame of the other fence\'s settings shows next to nothing: opacity ' + first.opacity);
    assert(await motionReady(), 'Transitions stayed off after the change of fence');
    // A switch flipped by the user still slides.
    const knob = [...doc.querySelectorAll('#fenceBody .toggle')].find(el => el.offsetParent);
    knob.click();
    assert(moving().some(line => line.includes('::after') && line.endsWith('transform')), 'A switch no longer slides after a change of fence');
    doc = await reset();
  });
  await test('栅栏: while fences are ticked and unticked the settings stay in place, and one that shares none comes in', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-page=fences]').click();
    const still = () => until(() => !moving().some(line => line.endsWith('page-in') || line.endsWith('fence-in')));
    assert(await still(), 'The page never finished coming in');
    const rows = [...doc.querySelectorAll('#fenceList .fence-row:not(.all)')].map(r => r.dataset.id);
    const click = (id, part) => doc.querySelector('#fenceList .fence-row[data-id="' + id + '"] ' + part).click();
    const comesIn = () => moving().some(line => line.startsWith('#fenceBody'));
    click(rows[0], '.name'); assert(await still(), 'The first fence never finished coming in');
    for (const [what, step] of [['ticked', () => click(rows[1], '.box')], ['unticked', () => click(rows[1], '.box')], ['all of them', () => click('all', '.name')], ['back at one', () => click('all', '.name')]]) {
      step();
      assert(!comesIn(), what + ': the settings go and come in again');
      await settle();
    }
    click(rows[1], '.name');
    assert(comesIn(), 'The settings of another fence do not come in');
    doc = await reset();
  });
  // Rows gliding or fading in after their list was drawn again: "row id, first keyframe".
  const glides = () => doc.getAnimations().filter(a => !a.transitionProperty && !a.animationName && a.effect.target.dataset.rowId).map(a => {
    const from = a.effect.getKeyframes()[0];
    return a.effect.target.dataset.rowId + ' ' + (from.transform && from.transform !== 'none' ? (from.transform.includes('(-') ? 'from above' : 'from below') : 'fades in');
  }).sort().join(', ');
  await test('A rule moved, deleted or put back: the rows glide to their places and a new row fades in', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-page=rules]').click();
    const row = id => doc.querySelector(`#ruleList [data-row-id=${id}]`);
    assert(glides() === '', 'Rows move on the first look at the page: ' + glides());
    row('rule-a').querySelector('[data-act=down]').click();
    assert(glides() === 'rule-a from above, rule-b from below', '下移: ' + (glides() || 'nothing moves'));
    await settle();
    row('rule-b').querySelector('[data-act=del]').click();
    assert(glides() === 'rule-a from below', '删除: ' + (glides() || 'nothing moves'));
    // What stands under the list comes up with it (the rows on their way would lie over it).
    const under = doc.getAnimations().filter(a => !a.transitionProperty && !a.animationName && a.effect.target.id === 'nrPanel').map(a => a.effect.getKeyframes()[0].transform);
    assert(under.length === 1 && /^translateY\(\d/.test(under[0]), '删除: 「新建规则」 under the list does not glide up: ' + under.join());
    await settle();
    doc.getElementById('toastUndo').click();
    assert(glides() === 'rule-a from above, rule-b fades in', '撤销: ' + (glides() || 'nothing moves'));
    assert(await until(() => glides() === ''), 'The rows never came to rest: ' + glides());
    // A snapshot saved: it comes in at the top and the older one glides down.
    doc.querySelector('[data-page=layout]').click();
    current().snapshots.push({ id: 'snapshot-b', name: '整理之后', date: '2026-11-12', fenceCount: 4 });
    frame.contentWindow.testRefresh();
    assert(glides() === 'snapshot-a from above, snapshot-b fades in', 'A new snapshot: ' + (glides() || 'nothing moves'));
    doc = await reset();
  });
  await test('A page switch: the title stands, what is under it rises 24 px and fades in over 250 ms', async () => {
    doc = await reset();
    for (const name of ['layout', 'tools', 'about']) {
      doc.querySelector(`[data-page=${name}]`).click();
      const page = doc.getElementById('page-' + name), main = doc.querySelector('main');
      const rising = doc.getAnimations().filter(a => a.animationName === 'page-in');
      assert(rising.length > 0 && rising.every(a => a.effect.target.parentElement === page), name + ': the parts under the title do not come in (' + rising.length + ' animations)');
      assert(!rising.some(a => a.effect.target.matches('.page-header')), name + ': the title moves with the page');
      const from = rising[0].effect.getKeyframes()[0];
      assert(rising[0].effect.getComputedTiming().duration === 250 && from.transform === 'translateY(24px)' && from.opacity === '0', name + ': ' + rising[0].effect.getComputedTiming().duration + ' ms from ' + from.transform);
      // The rise must not make the page taller for its time (a scrollbar would flash).
      const during = main.scrollHeight;
      rising.forEach(a => a.finish());
      assert(main.scrollHeight === during, name + ': the page is ' + (during - main.scrollHeight) + ' px taller while it comes in');
    }
    doc = await reset();
  });
  await test('The 查找设置 list fades in when it opens, and typing on does not replay it', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const box = doc.getElementById('settingsSearch');
    const type = text => { box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); };
    box.focus();
    type('自');
    const opening = moving().filter(line => line.startsWith('#settingsSearchList'));
    assert(!doc.getElementById('settingsSearchList').hidden && opening.some(line => line.endsWith('opacity')) && opening.some(line => line.endsWith('transform')), 'The list appears in one frame: ' + opening.join(', '));
    assert(await until(() => !moving().some(line => line.startsWith('#settingsSearchList'))), 'The list never came to rest');
    type('自动');
    assert(!moving().some(line => line.startsWith('#settingsSearchList')), 'The list comes in again at every key');
    doc = await reset();
  });
  await test('The notice with 撤销 stays while the pointer is on it, and leaves after the pointer does', async () => {
    doc = await reset();
    // The page's long timers run 100 times faster here: the notice's 6 s are 60 ms.
    const w = frame.contentWindow, realTimeout = w.setTimeout;
    w.setTimeout = (run, ms, ...rest) => realTimeout(run, ms >= 1000 ? ms / 100 : ms, ...rest);
    const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
    doc.querySelector('[data-page=rules]').click();
    const bar = doc.getElementById('toast');
    doc.querySelector('#ruleList [data-act=del]').click();
    assert(bar.classList.contains('on') && bar.classList.contains('undo'), 'No notice with 撤销 after a delete');
    bar.dispatchEvent(new w.PointerEvent('pointerenter'));
    await pause(250);
    assert(bar.classList.contains('on'), 'The notice left while the pointer was on it');
    bar.dispatchEvent(new w.PointerEvent('pointerleave'));
    await pause(5);
    assert(bar.classList.contains('on'), 'The notice left the moment the pointer did');
    assert(await until(() => !bar.classList.contains('on')), 'The notice never left after the pointer did');
    // Left alone it goes by itself.
    doc.querySelector('#ruleList [data-act=del]').click();
    assert(bar.classList.contains('on'), 'No notice after the second delete');
    assert(await until(() => !bar.classList.contains('on')), 'A notice that nobody points at stays');
    doc = await reset();
  });
  await test('A notice that replaces one still on screen comes in again; the same notice again does not', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const bar = doc.getElementById('toast'), comingIn = () => moving().some(line => line === '#toast opacity');
    frame.contentWindow.testHost({ type: 'toast', text: '已保存快照' });
    assert(bar.classList.contains('on') && comingIn(), 'The first notice does not fade in');
    assert(await until(() => !comingIn()), 'The first notice never came to rest');
    frame.contentWindow.testHost({ type: 'toast', text: '已恢复布局' });
    assert(bar.classList.contains('on') && doc.getElementById('toastText').textContent === '已恢复布局' && comingIn(), 'The second notice changes the text in place');
    assert(await until(() => !comingIn()), 'The second notice never came to rest');
    frame.contentWindow.testHost({ type: 'toast', text: '已恢复布局' });
    assert(bar.classList.contains('on') && !comingIn(), 'The same notice again blinks');
    doc = await reset();
  });
  await test('Smart fence editor: when a row is added or removed, the rows under it glide and the new row fades in', async () => {
    doc = await openEditor('fence=new');
    assert(await motionReady(), 'The editor never allowed transitions');
    // "row index, where it comes from" for every row that is moving.
    const rowGlides = () => doc.getAnimations().filter(a => !a.transitionProperty && !a.animationName && a.effect.target.classList.contains('se-row')).map(a => {
      const from = a.effect.getKeyframes()[0];
      return rowsOf(doc).indexOf(a.effect.target) + (from.transform && from.transform !== 'none' ? (from.transform.includes('(-') ? ' from above' : ' from below') : ' fades in');
    }).sort().join(', ');
    rowsOf(doc)[0].querySelector('.se-plus').click();
    assert(kindsOf(doc) === 'where,name,name' && rowGlides() === '1 fades in, 2 from above', 'A row added: ' + (rowGlides() || 'nothing moves'));
    assert(await until(() => rowGlides() === ''), 'The rows never came to rest');
    rowsOf(doc)[1].querySelector('.se-minus').click();
    assert(kindsOf(doc) === 'where,name' && rowGlides() === '1 from below', 'A row removed: ' + (rowGlides() || 'nothing moves'));
    assert(await until(() => rowGlides() === ''), 'The rows never came to rest after a row was removed');
    // A template puts other rows there: every one of them fades in.
    doc.querySelector('#seWindow [data-preset=downloads]').click();
    const fresh = rowsOf(doc).map((_, i) => i + ' fades in').join(', ');
    assert(rowsOf(doc).length >= 3 && rowGlides() === fresh, 'A template: ' + (rowGlides() || 'nothing moves') + ' (rows ' + kindsOf(doc) + ')');
    doc = await reset();
  });
  await test('A card that another setting shows grows open and closes; a page that comes in does not replay it', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const card = doc.getElementById('keepIconsCard'), growing = () => moving().filter(line => line.startsWith('#keepIconsCard')).join(', ');
    assert(card.hidden && growing() === '', 'The card of 「隐藏」 shows, or moves, before the list is changed: ' + growing());
    change(doc, 'desktopIcons', 'hide');
    assert(!card.hidden && growing().includes('height'), 'The card appears in one frame: ' + (growing() || 'nothing moves'));
    assert(await until(() => growing() === ''), 'The card never came to rest');
    assert(card.getBoundingClientRect().height >= 52, 'The open card is ' + card.getBoundingClientRect().height + ' px tall');
    change(doc, 'desktopIcons', 'showNoInbox');
    assert(card.hidden && growing().includes('height') && frame.contentWindow.getComputedStyle(card).display !== 'none', 'The card is gone in one frame: ' + (growing() || 'nothing moves'));
    assert(await until(() => frame.contentWindow.getComputedStyle(card).display === 'none'), 'The closed card stays drawn');
    // Shown again, then away to another page and back after its motion: nothing grows.
    change(doc, 'desktopIcons', 'hide');
    assert(await until(() => !card.classList.contains('reveal')), 'The card keeps its motion class');
    doc.querySelector('[data-page=fences]').click();
    doc.querySelector('[data-page=general]').click();
    assert(growing() === '', 'The card grows again when its page comes in: ' + growing());
    // 栅栏: a tint brings up 「只给标题栏上色」 the same way; another fence shows it without a motion.
    doc.querySelector('[data-page=fences]').click();
    const tintCard = doc.getElementById('fenceTintTitleOnly'), tintGrows = () => moving().some(line => line.startsWith('#fenceTintTitleOnly') && line.endsWith('height'));
    assert(tintCard.hidden, '「只给标题栏上色」 shows for a fence without a tint');
    change(doc, 'fenceTint', '0078D4');
    await settle();
    assert(!tintCard.hidden && tintGrows(), '「只给标题栏上色」 appears in one frame');
    assert(await until(() => !tintGrows() && !tintCard.classList.contains('reveal')), 'The tint card never came to rest');
    pickFence(doc, 'fence-b');
    assert(tintCard.hidden && !tintGrows(), 'Another fence closes the card with a motion');
    doc = await reset();
  });
  await test('A row that its master switch greys out fades with that switch', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    // Everything's card under its switch (速览与搜索): the one row left that a master switch greys out.
    doc.querySelector('[data-page=peek]').click(); await settle();
    const master = doc.querySelector('[data-bind="tools.everything"]'), row = doc.getElementById('everythingCard');
    if (row.classList.contains('disabled')) { master.click(); await until(() => !row.classList.contains('disabled') && !doc.getAnimations().some(a => row.contains(a.effect.target))); }
    assert(!row.classList.contains('disabled'), "Everything's card is greyed out while its switch is on");
    master.click();
    assert(row.classList.contains('disabled'), "Everything's card is not greyed out while its switch is off");
    const fading = doc.getAnimations().filter(a => a.transitionProperty === 'color' && row.contains(a.effect.target)).map(a => a.effect.target.className);
    assert(fading.includes('t'), 'The text of the row turns grey in one frame while its switch fades: ' + fading.join());
    doc = await reset();
  });
  await test('The arrow of 「新建规则」 turns for as long as its body opens or closes', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    doc.querySelector('[data-page=rules]').click();
    const panel = doc.getElementById('nrPanel');
    const turn = () => doc.getAnimations().filter(a => a.transitionProperty === 'transform' && a.effect.target.classList.contains('chev')).map(a => a.effect.getComputedTiming().duration).join();
    panel.open = true;
    assert(turn() === '333', 'Opening: the arrow turns in ' + (turn() || 'no time') + ' ms, the body opens in 333');
    assert(await until(() => turn() === ''), 'The arrow never came to rest');
    panel.open = false;
    assert(turn() === '167', 'Closing: the arrow turns in ' + (turn() || 'no time') + ' ms, the body closes in 167');
    doc = await reset();
  });
  await test('Smart fence editor: the count dims the old number only when the answer takes a moment', async () => {
    doc = await openEditor('fence=new');
    assert(await motionReady(), 'The editor never allowed transitions');
    const w = doc.getElementById('seWindow'), number = () => w.querySelector('.se-count .se-n');
    const shade = () => Number(ew().getComputedStyle(number()).opacity);
    seType(rowsOf(doc)[1].querySelector('.se-text'), 'rep');
    assert(await until(() => number() && /\d/.test(number().textContent)), 'No first count');
    // The next answer is kept back. The count is asked 350 ms after the key, and the number
    // starts to dim 250 ms after that. Both reads follow the page (the moment the count is asked,
    // the moment the number is dim): two fixed waits of 450 ms missed them once in a while, in a
    // browser whose timers ran late (pull request #337: 187 of 188 on a repeat in Edge).
    ew().testHoldCount = true;
    seType(rowsOf(doc)[1].querySelector('.se-text'), 'repo');
    assert(await until(() => w.querySelector('.se-count').classList.contains('busy')), 'The count was never asked');
    const dimming = number().getAnimations().map(a => a.transitionProperty + ' ' + a.effect.getComputedTiming().delay + ' ' + a.effect.getComputedTiming().duration).join();
    assert(dimming === 'opacity 250 83', 'The number dims the moment the count is asked (it blinks when the answer is fast): ' + (dimming || 'no transition') + ', opacity ' + shade());
    assert(await until(() => shade() < 0.7), 'The number is not dimmed while a slow count is on its way: opacity ' + shade());
    ew().testHoldCount = false;
    ew().testReceive(ew().testHeld.at(-1));
    assert(shade() === 1 && !w.querySelector('.se-count').classList.contains('busy'), 'The new number is dim');
    doc = await reset();
  });
  await test('The navigation follows the window\'s width between 740 and 900 px, and its fold to icons glides', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const was = frame.style.width;
    try {
      const nav = doc.querySelector('nav'), width = () => nav.getBoundingClientRect().width;
      const card = () => doc.querySelector('.page.on .card').getBoundingClientRect().left;
      let last = null, worst = 0, worstAt = 0;
      for (let w = 960; w >= 548; w -= 8) {
        frame.style.width = w + 'px'; await settle();
        const now = [width(), card()];
        const step = last ? Math.max(Math.abs(now[0] - last[0]), Math.abs(now[1] - last[1])) : 0;
        if (step > worst) { worst = step; worstAt = w; }
        last = now;
      }
      assert(worst <= 5, 'Between two window widths 8 px apart the navigation or the cards\' left edge moves by ' + worst + ' px (at ' + worstAt + ' px)');
      frame.style.width = '900px'; await settle();
      assert(width() === 240, 'At 900 px the navigation is ' + width() + ' px wide');
      frame.style.width = '740px'; await settle();
      assert(width() === 172, 'At 740 px the navigation is ' + width() + ' px wide');
      const glide = () => doc.getAnimations().filter(a => a.effect.target === nav).map(a => a.effect.getComputedTiming().duration).join();
      frame.style.width = '544px'; await settle();
      frame.style.width = '536px'; await settle();
      assert(glide() === '167', 'Folding to icons: the navigation\'s width glides for ' + (glide() || 'no time') + ' ms');
      assert(await until(() => glide() === '') && width() === 56, 'Folded, the navigation is ' + width() + ' px wide');
      frame.style.width = '544px'; await settle();
      assert(glide() === '167', 'Opening again: the navigation\'s width glides for ' + (glide() || 'no time') + ' ms');
      assert(await until(() => glide() === '') && width() === 172 && !doc.querySelector('.app').classList.contains('folding'), 'Open again, the navigation is ' + width() + ' px wide');
    } finally { frame.style.width = was; }
    doc = await reset();
  });
  await test('Empty lists say what to do, the fence picker goes with the last fence, and a long fence name ends before the arrow', async () => {
    doc = await reset();
    const w = win();
    w.testState.rules.list = []; w.testState.snapshots = []; w.testState.backups = []; w.testRefresh(); await settle();
    const rules = doc.getElementById('ruleList').textContent, snaps = doc.getElementById('snapList').textContent, backups = doc.getElementById('backupList').textContent;
    assert(backups.includes('尚无每日备份') && backups.includes('7'), 'No daily backups: the list says only: ' + backups);
    assert(rules.includes('尚未添加规则') && rules.includes('快速添加') && rules.includes('新建规则'), 'No rules: the list says only: ' + rules);
    assert(snaps.includes('尚无快照') && snaps.includes('保存快照'), 'No snapshots: the list says only: ' + snaps);
    doc.querySelector('[data-page=fences]').click();
    w.testState.fences[0].title = '二〇二六年第四季度项目资料与设计稿归档（请勿删除，等待审核通过后再整理）ABCDEFGHIJKLMNOPQRSTUVWXYZ'; w.testRefresh(); await settle();
    // In the list a long name ends with an ellipsis inside its row; the whole name is the row's tip.
    const long = fenceRow(doc, 'fence-a'), name = long.querySelector('.name'), listBox = doc.getElementById('fenceList').getBoundingClientRect();
    assert(name.scrollWidth > name.clientWidth && long.getBoundingClientRect().right <= listBox.right && long.title.includes('ABCDEFGHIJKLMNOPQRSTUVWXYZ'), 'A long fence name is not cut inside its row');
    // The drop-down of a window too narrow for the list.
    frame.style.width = '800px'; await settle();
    const sel = doc.getElementById('fenceSel'), count = doc.getElementById('fenceBadge'), box = sel.getBoundingClientRect();
    assert(box.width > 0 && box.width <= 460, 'A long fence name makes the picker ' + Math.round(box.width) + ' px wide');
    assert(count.getBoundingClientRect().top < box.bottom, 'The number of fences wrapped under the picker');
    assert(!w.CSS.supports('appearance: base-select') || w.getComputedStyle(sel).overflowClipMargin.includes('content-box'), 'The name runs under the arrow of the list: ' + w.getComputedStyle(sel).overflowClipMargin);
    assert(!w.CSS.supports('appearance: base-select') || w.getComputedStyle(sel.options[0]).whiteSpace === 'normal', 'A name longer than the window cannot wrap in the open list');
    w.testState.fences = []; w.testRefresh(); await settle();
    assert(!sel.offsetParent && !count.offsetParent, 'With no fence the empty picker is still there');
    frame.style.width = ''; await settle();
    assert(!doc.getElementById('fenceList').offsetParent && doc.getElementById('fenceScopeBar').hidden, 'With no fence the list or the bar is still there');
    assert(doc.getElementById('fenceEmpty').offsetParent, 'With no fence nothing says how to make one');
    assert(doc.getElementById('nrTarget').disabled, 'With no fence the empty 目标栅栏 list of a new rule still opens');
    w.testState.fences = [{ id: 'f1', title: '工作', kind: 'user' }]; w.testRefresh(); await settle();
    assert(!doc.getElementById('nrTarget').disabled && fenceRow(doc, 'f1') && doc.getElementById('fenceList').offsetParent, 'With a fence again the lists stay off');
    // One fence: nothing to edit together, so no 所有栅栏 row.
    assert(!fenceRow(doc, 'all'), 'One fence, and the list has a row 所有栅栏');
    doc = await reset();
  });
  await test('The update card: its title glides when a check\'s status line comes under it, and what is under a failed check\'s taller card glides down', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const w = win(), was = frame.style.width;
    try {
      frame.style.width = '944px';
      doc.querySelector('[data-page=about]').click(); await settle();
      w.testUpdate({ state: 'checking', version: '', edition: 'installer', hasSetup: true }); await settle();
      const card = doc.getElementById('updateCard'), next = doc.getElementById('updateAutoCard'), height = card.offsetHeight;
      assert(height > 0, 'The update card does not show while the check runs');
      const gliding = () => doc.getAnimations().filter(a => a.effect.target === next && !a.animationName).length;
      assert(await until(() => !doc.getAnimations().filter(a => a.animationName !== 'ring-turn').length), 'The page never came to rest');
      // At rest the card has its title alone; the status line of a check moves the title up.
      const title = card.querySelector('.t'), rising = () => doc.getAnimations().filter(a => a.effect.target === title && !a.animationName && !a.transitionProperty).length;
      w.testUpdate({ state: 'idle', version: '', edition: 'installer', hasSetup: true });
      assert(await until(() => !doc.getAnimations().filter(a => a.animationName !== 'ring-turn').length), 'The card never came to rest');
      w.testUpdate({ state: 'checking', version: '', edition: 'installer', hasSetup: true });
      assert(rising() === 1, 'A click on 检查更新: the title jumps up to make room for the status line');
      assert(await until(() => !doc.getAnimations().filter(a => a.animationName !== 'ring-turn').length), 'The card never came to rest');
      w.testUpdate({ state: 'checkFailed', version: '', edition: 'installer', hasSetup: true });
      assert(card.offsetHeight > height, 'The failed check no longer needs a second line (the test needs another width)');
      assert(gliding() === 1, 'The card grew by ' + (card.offsetHeight - height) + ' px and the card under it jumped');
    } finally { frame.style.width = was; }
    doc = await reset();
  });
  await test('The selected page, the rows of 查找设置, a list\'s options and a text box have a look under the pointer and pressed', async () => {
    doc = await reset();
    const selectors = [];
    const walk = rules => { for (const rule of rules) { if (rule.cssRules?.length) walk(rule.cssRules); if (rule.selectorText) selectors.push(rule.selectorText); } };
    walk(doc.styleSheets[0].cssRules);
    const has = text => selectors.some(s => s.includes(text));
    for (const wanted of ['nav a.sel:hover', 'nav a.sel:active', '.search-list [role="option"]:active', '.search-list [role="option"][aria-selected="true"]:hover', '.search-list [role="option"][aria-selected="true"]:active',
      'select option:active', 'select option:checked:hover', 'select option:checked:active', 'textarea):where(:enabled):hover'])
      assert(has(wanted), 'No rule for ' + wanted);
    doc = await reset();
  });
  await test('Smart fence editor: the line that says how many files were found leaves no character alone on its second line', async () => {
    const was = frame.style.width;
    try {
      frame.style.width = '640px';
      doc = await openEditor('fence=new');
      const text = [...doc.querySelectorAll('#seWindow .se-count > div *')].flatMap(el => [...el.childNodes]).find(n => n.nodeType === 3 && n.data.trim().length > 6);
      assert(text, 'The count shows no text');
      const range = doc.createRange(), lines = [];
      for (let i = 0, last = null; i < text.length; i++) {
        range.setStart(text, i); range.setEnd(text, i + 1);
        const top = Math.round(range.getBoundingClientRect().top);
        if (top !== last) { lines.push(''); last = top; }
        lines[lines.length - 1] += text.data[i];
      }
      assert(lines.length === 1 || lines.at(-1).length >= 3, 'In a 640 px window the text breaks as: ' + lines.join(' / '));
    } finally { frame.style.width = was; }
    doc = await reset();
  });
  // The explanations of the rows: behind an info mark, shown as a tip.
  const infoTip = () => doc.getElementById('infoTip');
  const tipOn = () => infoTip().classList.contains('on');
  const rectOf = el => el.getBoundingClientRect();
  const apart = (a, b) => a.bottom <= b.top || a.top >= b.bottom || a.right <= b.left || a.left >= b.right;
  const pointer = (el, type) => el.dispatchEvent(new frame.contentWindow.PointerEvent(type, { bubbles: true, cancelable: true }));
  const markOf = sel => doc.querySelector(sel).closest('.card').querySelector('.info');
  await test('Info marks: a row\'s explanation is behind a mark; data, states and what is sent stay in the row', async () => {
    doc = await reset();
    // The mock's 「桌面」 is arranged like the desktop, which greys a choice of Windows 桌面图标: the
    // line beside the small picture is then a reason and shows in its row (the next test). Here
    // every line is an explanation.
    current().fences.find(f => f.kind === 'inbox').desktopLayout = false;
    frame.contentWindow.testRefresh(); await settle();
    const lines = [...doc.querySelectorAll('main .card .s.more')], marks = [...doc.querySelectorAll('main .card .info')];
    assert(lines.length >= 80 && marks.length === lines.length && marks.every(m => m.nextElementSibling.matches('.s.more') && m.previousElementSibling.matches('.t')), 'Marks and lines: ' + marks.length + ' / ' + lines.length);
    const shown = [];
    for (const page of doc.querySelectorAll('.page')) {
      doc.querySelector('nav a[data-page=' + page.id.replace('page-', '') + ']').click();
      shown.push(...[...page.querySelectorAll('.card .s.more')].filter(s => s.offsetHeight).map(s => s.textContent));
      // A mark shows exactly where a line with text is behind it.
      for (const m of page.querySelectorAll('.card .info')) {
        const line = m.nextElementSibling, has = !line.hidden && !!line.textContent;
        assert(!m.closest('.card').offsetHeight || !!m.offsetWidth === has, 'Mark of ' + m.previousElementSibling.textContent + ' shown: ' + !!m.offsetWidth);
      }
    }
    assert(!shown.length, 'Lines still in their rows: ' + shown.join(' | '));
    // The title's text is the title alone (查找设置 reads it), the mark is named and no Tab stop.
    const language = doc.querySelector('[data-bind=language]').closest('.card'), mark = language.querySelector('.info');
    assert(language.querySelector('.t').textContent === '显示语言' && mark.getAttribute('aria-label') === '说明' && mark.getAttribute('role') === 'img' && mark.tabIndex === -1, 'Mark: ' + mark.outerHTML);
    // The controls of the row are described by the hidden line, a button's row too.
    const described = el => doc.getElementById(el.getAttribute('aria-describedby') || '-')?.textContent || '';
    assert(described(doc.querySelector('[data-bind=language]')).includes('立即切换界面语言'), 'The language list is not described by its line');
    assert(described(doc.getElementById('fenceDock')).includes('贴到屏幕顶边'), 'The 停靠 button is not described by its line');
    // The row is as high as a row without a line, its title in the middle as there.
    doc.querySelector('[data-page=general]').click();
    const plain = doc.querySelector('[data-bind=theme]').closest('.card'), mid = c => { const t = rectOf(c.querySelector('.t')), r = rectOf(c); return Math.round(t.top + t.height / 2 - r.top); };
    assert(language.offsetHeight === plain.offsetHeight && language.offsetHeight === 68 && Math.abs(mid(language) - mid(plain)) <= 1, 'Row heights ' + language.offsetHeight + ' / ' + plain.offsetHeight + ', title middles ' + mid(language) + ' / ' + mid(plain));
    // A title that ends in a full-width mark: its info mark is as near the text as on the other rows.
    const pen = doc.createElement('canvas').getContext('2d');
    const gap = m => {
      const title = m.previousElementSibling, last = title.textContent.slice(-1);
      pen.font = frame.contentWindow.getComputedStyle(title).font;
      const blank = /[\u3000-\u303f\uff00-\uff65]/.test(last) ? pen.measureText(last).width - pen.measureText(last).actualBoundingBoxRight : 0;
      return rectOf(m).left - ([...title.getClientRects()].at(-1).right - blank);
    };
    doc.querySelector('[data-page=peek]').click();
    const wide = markOf('[data-bind="tools.everything"]'), usual = markOf('[data-bind="peek.dim"]');
    assert(wide.previousElementSibling.textContent.endsWith('）') && Math.abs(gap(wide) - gap(usual)) <= 1.5 && gap(usual) >= 3, 'Gap after （Everything）: ' + gap(wide).toFixed(1) + ', after a plain title: ' + gap(usual).toFixed(1));
    doc.querySelector('[data-page=about]').click();
    const asks = markOf('#starRepo');
    assert(asks.previousElementSibling.textContent.endsWith('？') && Math.abs(gap(asks) - gap(markOf('#openManual'))) <= 1.5, 'Gap after 吗？: ' + gap(asks).toFixed(1) + ', after a plain title: ' + gap(markOf('#openManual')).toFixed(1));
    // What stays in the row: what is sent, data and states.
    doc.querySelector('[data-page=about]').click();
    const stats = doc.querySelector('[data-bind=usageStats]').closest('.card'), sent = stats.querySelector('.s');
    assert(sent.offsetHeight && sent.textContent.includes('文件名、路径和你输入的文字不会发送') && !stats.querySelector('.info'), 'The line of 帮助改进 PecoFence is not in its row');
    assert(doc.getElementById('fbAttachHelp').offsetHeight && !doc.getElementById('fbAttachHelp').closest('.card').querySelector('.info'), 'The line of 附带诊断日志 is not in its row');
    assert(doc.getElementById('desktopIconsStatus').offsetHeight, 'The state of the Windows icons is not in its row');
    doc.querySelector('[data-page=layout]').click();
    assert(doc.getElementById('cfgPath').offsetHeight && doc.querySelector('#snapList .s').offsetHeight && doc.querySelector('#backupList .s').offsetHeight, 'A path or a date is not in its row');
    // The mark's name follows the language.
    change(doc, 'language', 'de'); await settle();
    assert(mark.getAttribute('aria-label') === 'Mehr Informationen', 'German name: ' + mark.getAttribute('aria-label'));
    change(doc, 'language', 'zh-CN'); await settle();
    doc = await reset();
  });
  await test('Info marks: the tip shows on hover, pinned by a click or tap until a press elsewhere or Esc, and while a control of the row has the keyboard focus', async () => {
    doc = await reset();
    const mark = markOf('[data-bind=showTrayIcon]'), card = mark.closest('.card'), line = mark.nextElementSibling.textContent;
    card.scrollIntoView({ block: 'center' });
    // Hover: at once, the row's line, over or under the row and inside the window.
    pointer(mark, 'pointerover');
    const win = frame.contentWindow, tip = rectOf(infoTip());
    assert(tipOn() && infoTip().textContent === line && mark.classList.contains('open'), 'Hover shows no tip: ' + infoTip().textContent);
    assert(apart(tip, rectOf(card)) && tip.left >= 0 && tip.top >= 0 && tip.right <= win.innerWidth && tip.bottom <= win.innerHeight, 'Tip at ' + JSON.stringify(tip) + ', row at ' + JSON.stringify(rectOf(card)));
    assert(infoTip().getAttribute('role') === 'tooltip', 'The tip is no tooltip');
    pointer(mark, 'pointerout');
    assert(!tipOn() && !mark.classList.contains('open'), 'The tip stayed after the pointer left');
    // A click (a tap ends in one): pinned while the pointer leaves, it follows the page, and a press elsewhere closes it.
    pointer(mark, 'pointerover'); pointer(mark, 'pointerdown'); mark.click();
    pointer(mark, 'pointerout');
    assert(tipOn(), 'A click did not pin the tip');
    const main = doc.querySelector('main'), before = rectOf(infoTip()).top;
    main.scrollTop += 24; main.dispatchEvent(new win.Event('scroll'));
    assert(Math.abs(before - rectOf(infoTip()).top - 24) <= 1, 'The pinned tip did not follow the page: ' + before + ' to ' + rectOf(infoTip()).top);
    pointer(doc.querySelector('h2'), 'pointerdown');
    assert(!tipOn(), 'A press elsewhere left the tip');
    // Esc closes a pinned tip; the wheel too.
    mark.click();
    key(doc.body, 'Escape', 27);
    assert(!tipOn(), 'Esc left the tip');
    mark.click();
    main.dispatchEvent(new win.WheelEvent('wheel', { bubbles: true, deltaY: 40 }));
    assert(!tipOn(), 'The wheel left the tip');
    // Keyboard: the tip shows while a control of the row has the focus; the mark is no Tab stop.
    const toggle = doc.querySelector('[data-bind=showTrayIcon]');
    key(doc.body, 'Tab', 9);
    toggle.focus();
    assert(toggle.matches(':focus-visible') && tipOn() && infoTip().textContent === line, 'The focus on the row\'s switch shows no tip');
    toggle.blur();
    assert(!tipOn(), 'The tip stayed after the focus left');
    // A text box: a click into it is for typing and shows no tip; the focus a key brings does.
    doc.querySelector('[data-page=layout]').click();
    const name = doc.getElementById('snapName');
    pointer(name, 'pointerdown'); name.focus();
    assert(name.matches(':focus-visible') && !tipOn(), 'A click into a text box shows the row\'s tip');
    name.blur();
    key(doc.body, 'Tab', 9); name.focus();
    assert(tipOn() && infoTip().textContent === markOf('#snapName').nextElementSibling.textContent, 'The focus a key brought to a text box shows no tip');
    key(name, 'a', 65);
    assert(!tipOn(), 'The tip stayed while typing');
    name.blur();
    doc.querySelector('[data-page=general]').click();
    // A row without a line has no mark and no tip.
    key(doc.body, 'Tab', 9);
    doc.querySelector('[data-bind=theme]').focus();
    assert(!tipOn() && !doc.querySelector('[data-bind=theme]').closest('.card').querySelector('.info'), 'A row without a line shows a tip');
    doc.activeElement.blur();
    // A warning shows in the row and the mark goes: a shortcut another program holds.
    current().windowsDesktopHotkey = { chosen: { mods: 3, vk: 68, keys: ['Ctrl', 'Alt', 'D'], label: 'Ctrl+Alt+D' }, registered: false };
    frame.contentWindow.testRefresh(); await settle();
    const help = doc.getElementById('wdHotkeyHelp');
    assert(help.classList.contains('error') && help.offsetHeight && help.textContent.includes('已被其他程序占用') && !markOf('#wdHotkey').offsetWidth, 'The warning of a taken shortcut is not in its row: ' + help.className);
    current().windowsDesktopHotkey = { chosen: null, registered: false };
    frame.contentWindow.testRefresh(); await settle();
    assert(!help.offsetHeight && markOf('#wdHotkey').offsetWidth, 'The plain line of the shortcut came back into the row');
    // The reason of a greyed row shows in the row: icon names of a list fence.
    doc.querySelector('[data-page=fences]').click();
    pickFence(doc, 'fence-b'); await settle();
    const names = doc.getElementById('fenceNameLines');
    assert(names.classList.contains('disabled') && names.querySelector('.s').offsetHeight && names.querySelector('.s').textContent === '只用于图标视图' && !names.querySelector('.info').offsetWidth, 'The reason of the greyed row is not in the row');
    pickFence(doc, 'fence-a'); await settle();
    assert(!names.querySelector('.s').offsetHeight && names.querySelector('.info').offsetWidth, 'The line of 图标名称 is not behind its mark again');
    // The reason of a greyed choice shows in the row too: 跟随色调 of 标题颜色 for a fence without a 色调.
    const colour = doc.getElementById('fenceTitleColor'), why = colour.closest('.card').querySelector('.s');
    pickFence(doc, 'fence-b'); await settle();
    assert(colour.querySelector('[value=tint]').disabled && why.offsetHeight && why.textContent === '要跟随色调，请先选一种色调' && !colour.closest('.card').querySelector('.info'), 'Why 跟随色调 is greyed is not in the row');
    pickFence(doc, 'inbox'); await settle();
    assert(!colour.querySelector('[value=tint]').disabled && !why.offsetHeight, 'The line of 标题颜色 shows for a fence with a 色调');
    // And 显示，也显示“桌面”栅栏 of Windows 桌面图标 while 「桌面」 is arranged like the desktop (the mock's state).
    doc.querySelector('[data-page=general]').click();
    const icons = doc.getElementById('desktopIcons'), picHelp = doc.getElementById('desktopIconsPicHelp'), picMark = picHelp.previousElementSibling;
    assert(icons.value === 'showNoInbox' && icons.querySelector('[value=showWithInbox]').disabled && picHelp.offsetHeight && picHelp.textContent.includes('先在“栅栏”页关闭它的“像桌面一样排列”') && !picMark.offsetWidth,
      'Why 显示，也显示“桌面”栅栏 is greyed is not in the row: ' + picHelp.className);
    change(doc, 'desktopIcons', 'hide'); await settle();
    assert(!picHelp.offsetHeight && picMark.matches('.info') && picMark.offsetWidth, 'Hidden icons: the line beside the picture is not behind its mark');
    change(doc, 'desktopIcons', 'showNoInbox'); await settle();
    current().fences.find(f => f.kind === 'inbox').desktopLayout = false;
    frame.contentWindow.testRefresh(); await settle();
    assert(!icons.querySelector('[value=showWithInbox]').disabled && !picHelp.offsetHeight && picMark.offsetWidth, 'No choice greyed: the line beside the picture is not behind its mark');
    doc = await reset();
  });
  await test('Info marks: every tip stays inside the window and off its own row, at the smallest window too, with German and Russian texts', async () => {
    doc = await reset();
    try {
      for (const [language, width, height] of [['zh-CN', 944, 621], ['de', 704, 441], ['ru', 704, 441], ['de', 944, 621]]) {
        frame.style.width = width + 'px'; frame.style.height = height + 'px';
        change(doc, 'language', language); await settle();
        const win = frame.contentWindow, bad = [];
        let seen = 0;
        for (const page of doc.querySelectorAll('.page')) {
          doc.querySelector('nav a[data-page=' + page.id.replace('page-', '') + ']').click();
          for (const mark of page.querySelectorAll('.card .info')) {
            if (!mark.offsetWidth) continue;
            const card = mark.closest('.card'), title = mark.previousElementSibling;
            card.scrollIntoView({ block: 'center' });
            mark.click();
            const tip = rectOf(infoTip()), name = language + ' ' + width + ' ' + title.textContent;
            seen++;
            if (!tipOn() || !infoTip().textContent) bad.push(name + ': no tip');
            else if (tip.left < 0 || tip.top < 0 || tip.right > win.innerWidth || tip.bottom > win.innerHeight) bad.push(name + ': outside the window ' + [tip.left, tip.top, tip.right, tip.bottom].map(Math.round));
            else if (!apart(tip, rectOf(card))) bad.push(name + ': on its own row');
            // The mark stands on the title's last line, never alone on a line of its own.
            const last = [...title.getClientRects()].at(-1), m = rectOf(mark);
            if (m.top >= last.bottom - 2) bad.push(name + ': the mark is alone on a line');
            pointer(doc.body, 'pointerdown');
          }
        }
        assert(seen >= 55 && !bad.length, language + ' at ' + width + ': ' + seen + ' tips, ' + bad.length + ' wrong: ' + bad.slice(0, 6).join(' | '));
      }
    } finally { frame.style.width = ''; frame.style.height = ''; }
    doc = await reset();
  });
  await test('查找设置 finds a row by a word of its hidden line, shows the words in the list and opens the line with the pick', async () => {
    doc = await reset();
    const box = doc.getElementById('settingsSearch'), list = doc.getElementById('settingsSearchList');
    const type = text => { box.focus(); box.value = text; box.dispatchEvent(new frame.contentWindow.Event('input', { bubbles: true })); };
    const rows = () => [...list.querySelectorAll('[role=option]')];
    type('Backspace');
    const hit = rows().find(r => r.querySelector('b').textContent === '双击文件夹或文件夹快捷方式时在此栅栏内打开');
    assert(hit && hit.querySelector('small mark')?.textContent === 'Backspace', 'Not found by its hidden line, or the words are not shown: ' + rows().map(r => r.textContent).join(' | '));
    // Enter: the row's page, and the line as its tip, so the pick says why.
    for (let i = 0; i < rows().indexOf(hit); i++) key(box, 'ArrowDown', 40);
    key(box, 'Enter', 13);
    // (The page comes in with a motion of 250 ms; the tip is put to its row again when it ends.)
    await new Promise(resolve => setTimeout(resolve, 400));
    const card = doc.getElementById('fenceOpenFolders');
    assert(doc.getElementById('page-fences').classList.contains('on') && card.classList.contains('found'), 'The pick did not open its row');
    assert(tipOn() && infoTip().textContent.includes('Backspace') && apart(rectOf(infoTip()), rectOf(card)), 'The line of the picked row does not show: on ' + tipOn() + ', text ' + infoTip().textContent + ', tip ' + JSON.stringify(rectOf(infoTip())) + ', row ' + JSON.stringify(rectOf(card)));
    // A click on a hit does the same.
    pointer(doc.body, 'pointerdown');
    type('管理员权限');
    const every = rows().find(r => r.querySelector('small').textContent.includes('管理员权限'));
    assert(every, 'Not found by a state\'s line: ' + rows().map(r => r.textContent).join(' | '));
    every.dispatchEvent(new frame.contentWindow.MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    every.click(); await settle();
    assert(tipOn() && infoTip().textContent.includes('管理员权限'), 'A click on the hit did not show the line');
    pointer(doc.body, 'pointerdown');
    // A hit by its title opens no pinned tip of another row.
    type('标题对齐'); key(box, 'Enter', 13); await settle();
    assert(!tipOn(), 'A row without a line shows a tip after the pick');
    doc = await reset();
  });
  await test('No description on a page ends with one character alone on its last line', async () => {
    doc = await reset();
    const was = frame.style.width;
    try {
      frame.style.width = '944px'; await settle();
      doc.querySelectorAll('details').forEach(d => { d.open = true; });
      const alone = [];
      for (const page of doc.querySelectorAll('.page')) {
        doc.querySelector(`nav a[data-page=${page.id.replace('page-', '')}]`).click();
        for (const el of page.querySelectorAll('.card .s, .card .t')) {
          const text = el.firstChild;
          if (!el.offsetParent || el.children.length || !text || text.nodeType !== 3 || text.length < 8) continue;
          const range = doc.createRange(), lines = [];
          for (let i = 0, last = null; i < text.length; i++) {
            range.setStart(text, i); range.setEnd(text, i + 1);
            const top = Math.round(range.getBoundingClientRect().top);
            if (top !== last) { lines.push(''); last = top; }
            lines[lines.length - 1] += text.data[i];
          }
          if (lines.length > 1 && lines.at(-1).trim().length < 2) alone.push(lines.at(-2).slice(-8) + ' / ' + lines.at(-1));
        }
      }
      assert(!alone.length, alone.length + ' descriptions end with one character alone: ' + alone.join(' | '));
    } finally { frame.style.width = was; }
    doc = await reset();
  });
  await test('The notice at the bottom comes in decelerating and leaves accelerating', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const bar = doc.getElementById('toast');
    const curve = () => doc.getAnimations().filter(a => a.effect.target === bar && a.transitionProperty === 'transform').map(a => a.effect.getComputedTiming().easing).join();
    win().testHost({ type: 'toast', text: '已保存快照' });
    assert(curve() === 'cubic-bezier(0, 0, 0, 1)', 'Coming in, the notice moves on ' + (curve() || 'no curve'));
    assert(await until(() => curve() === ''), 'The notice never came to rest');
    bar.classList.remove('on');
    assert(curve() === 'cubic-bezier(1, 0, 1, 1)', 'Leaving, the notice moves on ' + (curve() || 'no curve'));
    doc = await reset();
  });
  await test('Every transition and animation of the page takes one of the app\'s four times', async () => {
    doc = await reset();
    assert(await motionReady(), 'The page never allowed transitions');
    const root = win().getComputedStyle(doc.documentElement);
    const times = ['--faster', '--fast', '--normal', '--slow'].map(name => root.getPropertyValue(name).trim()).join();
    assert(times === '83ms,167ms,250ms,333ms', 'The four times of the motion language are ' + times);
    // No declaration names a time of its own (0s is a switch at the end of a wait).
    const own = [];
    const walk = rules => {
      for (const rule of rules) {
        if (rule.cssRules?.length) walk(rule.cssRules);
        for (const property of rule.style ? ['transition', 'animation'] : []) {
          const value = rule.style.getPropertyValue(property);
          const literal = (value.replace(/var\([^)]*\)|cubic-bezier\([^)]*\)/g, '').match(/[\d.]+m?s\b/g) || []).filter(time => parseFloat(time) !== 0);
          if (literal.length) own.push((rule.selectorText || '') + ' { ' + property + ': ' + value + ' }');
        }
      }
    };
    walk(doc.styleSheets[0].cssRules);
    assert(!own.length, own.length + ' declarations with a time of their own: ' + own.slice(0, 3).join(' | '));
    // What runs: a switch slides and a hovered button fades in the app's times.
    const toggle = doc.querySelector('[data-bind=autostart]');
    toggle.click();
    const ran = [...new Set(doc.getAnimations().map(a => Math.round(a.effect.getComputedTiming().duration)))];
    assert(ran.includes(167) && ran.every(ms => [83, 167, 250, 333].includes(ms)), 'After a click on a switch, motion of ' + (ran.join(', ') || 'no time') + ' ms runs');
    doc = await reset();
  });

  // ---- 栅栏: the list of fences beside the settings, and several fences edited together.
  // Six fences: Work with its tab Plans (the state lists the tab after another fence), Apps,
  // Photos (tinted, title in the tint, locked), the note Todo and 「桌面」 arranged like the desktop.
  const listFences = (w, more = 0) => {
    const base = { kind: 'virtual', host: null, iconSize: 48, spacing: 'normal', spacingPx: 0, labelLines: 2, layout: 'icons', iconAlign: 'left', sort: 'manual', sortOrder: 'ascending', foldersFirst: false, blendIcons: true, autoHeight: false, locked: false, excludeFromQuickHide: false, hideWhenEmpty: false, expandUpward: false, opacity: 'default', tint: null, tintTitleOnly: false, transparentOnHover: false, titleColor: 'theme', titleSize: 'normal', titleOnHover: 'default', textSize: 'normal', openFoldersInside: false, portal: null, virtualDesktops: [] };
    const mk = (id, title, also = {}) => ({ ...base, id, title, hostId: id, ...also });
    w.testState.fences = [
      mk('a', 'Work', { tabbed: true }), mk('c', 'Apps', { opacity: 'clear', iconSize: 32 }), mk('b', 'Plans', { host: 'Work', hostId: 'a', tabbed: true, layout: 'list' }),
      mk('d', 'Photos', { tint: 'E74856', titleColor: 'tint', locked: true }), mk('n', 'Todo', { tool: { kind: 'note' } }),
      mk('inbox', '桌面', { kind: 'inbox', desktopLayout: true }),
      ...Array.from({ length: more }, (_, i) => mk('x' + i, 'Extra ' + (i + 1))),
    ];
    w.testRefresh();
  };
  const fenceOf = id => current().fences.find(f => f.id === id);
  const boxOf = (id) => fenceRow(doc, id).querySelector('.box');
  const cardOf = (prop) => doc.querySelector('[data-fence="' + prop + '"]').closest('.card');
  const rowShown = (prop) => !cardOf(prop).classList.contains('scope-hidden') && cardOf(prop).getClientRects().length > 0;
  const rowNote = (prop) => cardOf(prop).querySelector('.fence-mixed-indicator')?.textContent || '';
  const lastBatch = () => win().testMessages.filter(m => m.type === 'setFences').at(-1);
  const lastRing = () => win().testMessages.filter(m => m.type === 'ringFence').at(-1);
  const bar = () => doc.getElementById('fenceScopeBar').hidden ? '' : doc.getElementById('fenceScopeText').textContent;
  const openList = async (more = 0) => { doc = await reset(); doc.querySelector('[data-page=fences]').click(); listFences(win(), more); await settle(); };

  await test('栅栏: the fences are a list beside the settings, a tab under its fence; a click on a row edits that fence alone', async () => {
    await openList();
    const rows = () => [...doc.querySelectorAll('#fenceList .fence-row')].map(r => r.dataset.id).join();
    assert(rows() === 'all,a,b,c,d,n,inbox', 'Rows, each window\'s fence then its tabs: ' + rows());
    assert(fenceRow(doc, 'b').classList.contains('tab') && !fenceRow(doc, 'c').classList.contains('tab'), 'The tab is not marked as one');
    assert(fenceRow(doc, 'all').querySelector('.n').textContent === '6', '所有栅栏 does not count the fences');
    assert(pickedFences(doc).join() === 'a' && bar() === '', 'The page does not open on one fence: ' + pickedFences(doc).join());
    assert(!doc.getElementById('fenceSel').offsetParent && doc.getElementById('fenceListFilter').hidden, 'The drop-down or the filter box shows beside a short list');
    fenceRow(doc, 'c').click(); await settle();
    assert(pickedFences(doc).join() === 'c' && doc.getElementById('fenceTitle').value === 'Apps' && doc.getElementById('fenceOpacity').value === 'clear', 'A click did not show that fence');
    assert(doc.getElementById('fenceSel').value === 'c', 'The drop-down of a narrow window is not kept in step');
    assert(lastRing().id === 'c' && lastRing().ids.join() === 'c' && lastRing().scope === 'one', 'Ring: ' + JSON.stringify(lastRing()));
    // A tab alone: its own settings, the note about its window, the ring on the window.
    fenceRow(doc, 'b').click(); await settle();
    assert(pickedFences(doc).join() === 'b' && doc.getElementById('fenceHostNote').offsetParent && lastRing().ids.join() === 'a', 'A tab picked alone: ' + JSON.stringify(lastRing()));
    // What the drop-down's label says after the name is the row's second line.
    fenceOf('c').hiddenNow = true; fenceOf('d').virtualDesktops = ['{B}']; win().testRefresh(); await settle();
    assert(fenceRow(doc, 'c').querySelector('small')?.textContent === '空，已隐藏' && fenceRow(doc, 'd').querySelector('small')?.textContent === '只在“Games”上显示', 'Marks: ' + fenceRow(doc, 'c').textContent + ' | ' + fenceRow(doc, 'd').textContent);
    assert(fenceRow(doc, 'c').title.includes('（空，已隐藏）') && fenceRow(doc, 'c').getAttribute('aria-label') === fenceRow(doc, 'c').title, 'The row\'s tip and its name for a screen reader are not the whole label: ' + fenceRow(doc, 'c').title);
  });

  await test('栅栏: a row\'s check box adds its fence to the ones edited together, a fence comes with its tabs, the bar names them, 只改一个栅栏 ends it', async () => {
    await openList();
    // Before any row was picked in the list, a Shift range starts from the fence that is edited.
    fenceRow(doc, 'd').dispatchEvent(new (win().MouseEvent)('click', { bubbles: true, shiftKey: true })); await settle();
    assert(pickedFences(doc).join() === 'a,b,c,d', 'Shift+click on a page just opened: ' + pickedFences(doc).join());
    // A tab that is edited alone stays alone at a click on its own box.
    fenceRow(doc, 'b').click(); boxOf('b').click(); await settle();
    assert(pickedFences(doc).join() === 'b' && bar() === '', 'The box of the one edited tab took its window: ' + pickedFences(doc).join());
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    assert(pickedFences(doc).join() === 'c,d' && bar() === '同时修改 2 个栅栏：Apps、Photos', 'Two picked: ' + pickedFences(doc).join() + ' | ' + bar());
    assert(!rowShown('title') && !rowShown('autoHeight') && doc.getElementById('fenceLooksAll').classList.contains('scope-hidden') && doc.getElementById('fenceLayoutAll').classList.contains('scope-hidden'), 'A row of one fence shows while two are edited');
    assert(rowShown('opacity') && rowShown('iconSize') && rowShown('locked'), 'A row that the fences share is missing');
    assert(lastRing().id === null && lastRing().ids.join() === 'c,d' && lastRing().scope === 'several', 'Ring: ' + JSON.stringify(lastRing()));
    // The tab's box: its window, that is Work and Plans.
    boxOf('b').click(); await settle();
    assert(pickedFences(doc).join() === 'a,b,c,d' && bar() === '同时修改 4 个栅栏：Work、Plans、Apps、Photos' && lastRing().ids.join() === 'a,c,d', 'A tab did not bring its window, or the bar is not in the list\'s order: ' + pickedFences(doc).join() + ' | ' + bar() + ' | ring ' + lastRing().ids.join());
    boxOf('a').click(); await settle();
    assert(pickedFences(doc).join() === 'c,d', 'The fence did not leave with its tab: ' + pickedFences(doc).join());
    // Down to one, and the last one stays.
    boxOf('c').click(); await settle();
    assert(pickedFences(doc).join() === 'd' && bar() === '' && rowShown('title') && doc.getElementById('fenceTitle').value === 'Photos', 'One fence left: ' + pickedFences(doc).join());
    boxOf('d').click(); await settle();
    assert(pickedFences(doc).join() === 'd', 'The last fence left the pick');
    boxOf('c').click(); await settle();
    assert(pickedFences(doc).join() === 'c,d' && !doc.getElementById('fenceLooksAll').getClientRects().length, 'Not two again');
    doc.getElementById('fenceScopeOne').click(); await settle();
    assert(pickedFences(doc).join() === 'd' && bar() === '' && !doc.getElementById('fenceLooksAll').hidden, '只改一个栅栏 did not go back to the one fence with its 应用到所有栅栏');
    // Ctrl+click adds like the box, Shift+click takes the rows between.
    fenceRow(doc, 'c').click();
    fenceRow(doc, 'n').dispatchEvent(new (win().MouseEvent)('click', { bubbles: true, ctrlKey: true })); await settle();
    assert(pickedFences(doc).join() === 'c,n', 'Ctrl+click: ' + pickedFences(doc).join());
    fenceRow(doc, 'c').click();
    fenceRow(doc, 'n').dispatchEvent(new (win().MouseEvent)('click', { bubbles: true, shiftKey: true })); await settle();
    assert(pickedFences(doc).join() === 'c,d,n', 'Shift+click: ' + pickedFences(doc).join());
  });

  await test('栅栏: several fences show a value they share, 不同设置 where they differ, no row that none of them has, and a count where only some have it', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    const opacity = doc.getElementById('fenceOpacity');
    assert(opacity.value === '__mixed' && opacity.selectedOptions[0].textContent === '不同设置' && opacity.selectedOptions[0].disabled, 'Opacity clear and default: ' + opacity.value);
    assert(doc.getElementById('fenceTitleSize').value === 'normal' && !rowNote('titleSize'), 'A shared value is not shown as it is');
    assert(rowNote('iconSize') === '不同设置' && rowNote('tint') === '不同设置', 'Slider or swatches do not say 不同设置: ' + rowNote('iconSize') + ' | ' + rowNote('tint'));
    const size = doc.getElementById('fenceIconSizeValue');
    size.focus(); size.blur();
    const help = doc.getElementById('fenceIconSize').getAttribute('aria-describedby');
    assert(size.getAttribute('aria-describedby') === help + ' iconSizeNote' && doc.getElementById('iconSizeNote').textContent === '不同设置', 'Number field lacks help or the mixed setting description');
    assert(size.value === '' && doc.getElementById('fenceIconSize').getAttribute('aria-valuetext') === '不同设置', 'Blur showed one fence’s size for the whole selection');
    assert([...doc.getElementById('fenceTintSwatches').children].filter(b => b.tabIndex === 0).length === 1, 'No swatch can take the keyboard while the tints differ');
    const lock = doc.querySelector('[data-fence=locked]');
    assert(lock.classList.contains('mixed') && lock.getAttribute('aria-checked') === 'mixed' && lock.getAttribute('role') === 'checkbox', 'A switch that differs is not shown as mixed');
    assert(!rowShown('textSize') && rowShown('tintTitleOnly') && rowNote('tintTitleOnly') === '只用于其中 1 个', '文字大小 without a note, or 只给标题栏上色 with one tinted fence: ' + rowNote('tintTitleOnly'));
    // The note joins: 文字大小 is its row alone; the layout rows stay for the two others.
    boxOf('n').click(); await settle();
    assert(rowShown('textSize') && rowNote('textSize') === '只用于其中 1 个' && rowShown('layout') && rowNote('layout') === '只用于其中 2 个', 'With the note: ' + rowNote('textSize') + ' | ' + rowNote('layout'));
    assert(doc.getElementById('fenceIconSize').getAttribute('aria-valuetext') === '不同设置', 'A slider whose fences differ does not say so to a screen reader: ' + doc.getElementById('fenceIconSize').getAttribute('aria-valuetext'));
    // 图标名称 is for fences that show icons: Plans is a list.
    boxOf('a').click(); await settle();
    assert(rowNote('labelLines') === '只用于其中 3 个', '图标名称 with a fence in the list view: ' + rowNote('labelLines'));
    // Back to one fence: nothing of it is left on the rows.
    fenceRow(doc, 'c').click(); await settle();
    assert(!doc.querySelector('#fenceBody .fence-mixed-indicator, #fenceBody option[data-mixed], #fenceBody .toggle.mixed, #fenceBody .scope-hidden'), 'Something of the several fences stayed on the rows of one');
    assert(size.getAttribute('aria-describedby') === help, 'Number field lost its help after a batch edit');
    assert(opacity.value === 'clear' && lock.getAttribute('role') === 'switch' && lock.getAttribute('aria-checked') === 'false' && doc.getElementById('fenceLabelLines').options[0].textContent === '不显示', 'One fence again: ' + opacity.value);
  });

  await test('Typing an icon size applies to the selection and a draft stays with its fence', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    const size = doc.getElementById('fenceIconSizeValue');
    const type = v => { size.focus(); size.value = v; size.dispatchEvent(new frame.contentWindow.Event('input')); };
    type('32'); size.blur(); await settle();
    assert(fenceOf('c').iconSize === 32 && fenceOf('d').iconSize === 32, 'Matching the first fence did not update the other');
    type('80'); fenceRow(doc, 'a').click(); await settle(); size.blur(); await settle();
    assert(fenceOf('a').iconSize === 48 && size.value === '48', 'Draft followed the selection');
  });

  await test('栅栏: 图标融入背景 of a fence is offered only while the setting is on, for one fence and for several, and 应用到所有栅栏 does not copy it (GitHub #222)', async () => {
    await openList();
    fenceRow(doc, 'c').click(); await settle();
    const card = doc.getElementById('fenceBlendIcons'), box = card.querySelector('.toggle');
    const messages = () => win().testMessages.filter(m => m.type === 'setFence');
    assert(card.hidden, 'Offered while the setting is off');
    current().settings.icons.chameleon = true; win().testRefresh(); await settle();
    assert(!card.hidden && box.getAttribute('aria-checked') === 'true', 'Not offered, or not on, with the setting on');
    box.click(); await settle();
    const one = messages().at(-1);
    assert(one.id === 'c' && one.prop === 'blendIcons' && one.value === false && fenceOf('c').blendIcons === false, 'Posted: ' + JSON.stringify(one));
    doc.getElementById('fenceLayoutAllBtn').click(); await settle();
    assert(!lastBatch().changes.some(c => c.prop === 'blendIcons') && fenceOf('d').blendIcons === true, '应用到所有栅栏 copied it: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    // Several fences, a note and 「桌面」 arranged like the desktop among them: the note has no icons.
    boxOf('d').click(); boxOf('n').click(); boxOf('inbox').click(); await settle();
    assert(rowShown('blendIcons') && box.classList.contains('mixed'), 'Not a shared row, or not shown as mixed');
    box.click(); await settle();
    assert(lastBatch().changes.map(c => c.id + c.value).join() === 'ctrue', 'On again for several: ' + JSON.stringify(lastBatch().changes));
    box.click(); await settle();
    assert(lastBatch().changes.map(c => c.id + c.value).sort().join() === 'cfalse,dfalse,inboxfalse' && !box.classList.contains('mixed'), 'Off for several: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    current().settings.icons.chameleon = false; win().testRefresh(); await settle();
    assert(!rowShown('blendIcons'), 'Offered for several while the setting is off');
    fenceRow(doc, 'c').click(); await settle();
  });

  await test('栅栏: a change of several fences is one setFences with a change per fence, a window\'s option once per window, and 撤销 sets back what each had', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); boxOf('b').click(); await settle();
    change(doc, 'fenceOpacity', 'solid'); await settle();
    let sent = lastBatch();
    assert(sent.what === 'batch' && JSON.stringify(sent.changes) === JSON.stringify(['a', 'c', 'd'].map(id => ({ id, prop: 'opacity', value: 'solid' }))), 'Opacity for Work with its tab, Apps and Photos: ' + JSON.stringify(sent));
    assert(['a', 'b', 'c', 'd'].every(id => fenceOf(id).opacity === 'solid') && fenceOf('n').opacity === 'default', 'The fences did not take it, or another one did');
    assert(doc.getElementById('toastText').textContent === '已应用到 4 个栅栏' && !doc.getElementById('toastUndo').hidden, 'Notice: ' + doc.getElementById('toastText').textContent);
    doc.getElementById('toastUndo').click(); await settle();
    sent = lastBatch();
    assert(sent.what === 'batch_undo' && JSON.stringify(sent.changes) === JSON.stringify([{ id: 'a', prop: 'opacity', value: 'default' }, { id: 'c', prop: 'opacity', value: 'clear' }, { id: 'd', prop: 'opacity', value: 'default' }]), 'Undo: ' + JSON.stringify(sent));
    assert(fenceOf('c').opacity === 'clear' && fenceOf('a').opacity === 'default' && fenceOf('b').opacity === 'default', 'Undo did not set each fence back');
    // Every edited fence gets the value, also one that has it already: the page's state can be
    // a change behind the program's.
    change(doc, 'fenceOpacity', 'clear'); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'a,c,d' && doc.getElementById('toastText').textContent === '已应用到 4 个栅栏', 'Not every edited window was sent the value: ' + JSON.stringify(lastBatch().changes));
    // A title colour of its own is not 撤销's to set back: only one that followed a cleared tint.
    fenceOf('c').tint = '0078D4'; fenceOf('c').titleColor = '000000'; win().testRefresh(); await settle();
    doc.querySelector('#fenceTintSwatches [data-value="E74856"]').click(); await settle();
    doc.getElementById('toastUndo').click(); await settle();
    assert(!lastBatch().changes.some(c => c.prop === 'titleColor') && lastBatch().changes.filter(c => c.prop === 'tint').length === 3, 'Undo of a tint sets a title colour that the change left alone: ' + JSON.stringify(lastBatch().changes));
    fenceOf('c').tint = null; fenceOf('c').titleColor = 'theme'; win().testRefresh(); await settle();
    // An option of each fence (标题字号) goes to every picked fence, the tab too.
    change(doc, 'fenceTitleSize', 'large'); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'a,c,b,d' && fenceOf('b').titleSize === 'large', 'Title size per fence: ' + lastBatch().changes.map(c => c.id).join());
    // A cleared tint clears the title colour that followed it: 撤销 puts both back.
    doc.querySelector('#fenceTintSwatches [data-value=""]').click(); await settle();
    assert(JSON.stringify(lastBatch().changes) === JSON.stringify(['a', 'c', 'd'].map(id => ({ id, prop: 'tint', value: null }))) && fenceOf('d').titleColor === 'theme', 'Clearing the tint: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    assert(JSON.stringify(lastBatch().changes.filter(c => c.id === 'd')) === JSON.stringify([{ id: 'd', prop: 'tint', value: 'E74856' }, { id: 'd', prop: 'titleColor', value: 'tint' }]) && fenceOf('d').titleColor === 'tint', 'Undo of a cleared tint: ' + JSON.stringify(lastBatch().changes));
    // 文件夹优先 ends the manual order in the program: 撤销 carries the order too.
    doc.querySelector('[data-fence=foldersFirst]').click(); await settle();
    assert(lastBatch().changes.every(c => c.prop === 'foldersFirst' && c.value === true) && lastBatch().changes.length === 4, '文件夹优先: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    const undone = lastBatch().changes.map(c => c.prop + '=' + c.value);
    assert(undone.filter(p => p === 'foldersFirst=false').length === 4 && undone.filter(p => p === 'sort=manual').length === 4 && undone.indexOf('sort=manual') > undone.lastIndexOf('foldersFirst=false'), 'Undo of 文件夹优先: ' + undone.join());
    // A fence that became a tab of another window meanwhile: 撤销 leaves the window's option
    // alone there, and gives the fence its own option back.
    change(doc, 'fenceOpacity', 'transparent'); await settle();
    fenceOf('c').hostId = 'n'; fenceOf('c').host = 'Todo'; win().testRefresh(); await settle();
    doc.getElementById('toastUndo').click(); await settle();
    assert(lastBatch().what === 'batch_undo' && !lastBatch().changes.some(c => c.id === 'c') && lastBatch().changes.some(c => c.id === 'd'), 'Undo of a window\'s option after a merge: ' + JSON.stringify(lastBatch().changes));
    fenceOf('c').hostId = 'c'; fenceOf('c').host = null; win().testRefresh(); await settle();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    change(doc, 'fenceTitleSize', 'small'); await settle();
    fenceOf('c').hostId = 'n'; fenceOf('c').host = 'Todo'; win().testRefresh(); await settle();
    doc.getElementById('toastUndo').click(); await settle();
    assert(lastBatch().what === 'batch_undo' && lastBatch().changes.some(c => c.id === 'c' && c.prop === 'titleSize') && lastBatch().changes.some(c => c.id === 'd'), 'Undo of a fence\'s own option after a merge: ' + JSON.stringify(lastBatch().changes));
  });

  await test('栅栏: four switches of 行为 can be set for several fences; the other rows of 行为 stay with one fence', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); boxOf('n').click(); await settle();
    for (const prop of ['locked', 'hideWhenEmpty', 'excludeFromQuickHide', 'expandUpward']) assert(rowShown(prop), prop + ' is not offered for several fences');
    assert(!cardOf('locked').closest('#fenceBody').querySelector('h3.scope-hidden + .card:not(.scope-hidden)'), 'A heading is hidden over a row that shows');
    for (const id of ['fenceDock', 'fenceVd']) assert(doc.getElementById(id).closest('.card').classList.contains('scope-hidden'), id + ' shows for several fences');
    assert(!rowShown('openFoldersInside') && !rowShown('autoHeight') && !rowShown('raiseOnHover'), 'A row of one fence shows for several');
    // 锁定: Photos is locked, the two others get it.
    doc.querySelector('[data-fence=locked]').click(); await settle();
    assert(lastBatch().what === 'batch' && JSON.stringify(lastBatch().changes) === JSON.stringify(['c', 'n'].map(id => ({ id, prop: 'locked', value: true }))), '锁定: ' + JSON.stringify(lastBatch().changes));
    // A switch goes to the fences that differ: 向上展开 set again on a fence that has it would
    // move that fence's title bar, and 撤销 could not take that back.
    fenceOf('d').expandUpward = true; win().testRefresh(); await settle();
    doc.querySelector('[data-fence=expandUpward]').click(); await settle();
    assert(lastBatch().changes.map(c => c.id + '=' + c.value).join() === 'c=true,n=true' && doc.getElementById('toastText').textContent === '已应用到 2 个栅栏', '向上展开 with one fence that has it: ' + JSON.stringify(lastBatch().changes) + ' ' + doc.getElementById('toastText').textContent);
    doc.getElementById('toastUndo').click(); await settle();
    assert(lastBatch().what === 'batch_undo' && lastBatch().changes.map(c => c.id + '=' + c.value).join() === 'c=false,n=false' && fenceOf('d').expandUpward === true, 'Undo of 向上展开 touched the fence that had it: ' + JSON.stringify(lastBatch().changes));
    // 为空时自动隐藏 is not for a tool fence, and says so by its count.
    assert(rowNote('hideWhenEmpty') === '只用于其中 2 个', '为空时自动隐藏 does not say that it leaves the note out: ' + rowNote('hideWhenEmpty'));
    doc.querySelector('[data-fence=hideWhenEmpty]').click(); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'c,d' && lastBatch().changes.every(c => c.prop === 'hideWhenEmpty' && c.value === true), '为空时自动隐藏: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    assert(lastBatch().what === 'batch_undo' && !fenceOf('c').hideWhenEmpty && fenceOf('c').locked, 'Undo set back more than the last change');
    // 「桌面」 arranged like the desktop has no plate and no view, and has the switches.
    fenceRow(doc, 'inbox').click(); boxOf('c').click(); await settle();
    assert(rowNote('opacity') === '' && rowShown('excludeFromQuickHide'), 'With the desktop-like 「桌面」: ' + rowNote('opacity'));
    change(doc, 'fenceOpacity', 'solid'); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'c', 'The desktop-like 「桌面」 took a look: ' + JSON.stringify(lastBatch().changes));
    doc.querySelector('[data-fence=excludeFromQuickHide]').click(); await settle();
    assert(lastBatch().changes.map(c => c.id).sort().join() === 'c,inbox', '双击桌面隐藏时保留: ' + JSON.stringify(lastBatch().changes));
  });

  await test('栅栏: 所有栅栏 edits every fence, a fence made meanwhile joins, and a second click goes back to the one fence', async () => {
    await openList();
    fenceRow(doc, 'c').click(); fenceRow(doc, 'all').click(); await settle();
    assert(pickedFences(doc).join() === 'all,a,b,c,d,n,inbox' && bar() === '同时修改全部 6 个栅栏' && lastRing().scope === 'all' && lastRing().ids.join() === 'a,c,d,n,inbox', '所有栅栏: ' + pickedFences(doc).join() + ' | ' + bar() + ' | ' + JSON.stringify(lastRing()));
    current().fences.push({ ...fenceOf('c'), id: 'new', hostId: 'new', title: 'New' }); win().testRefresh(); await settle();
    assert(bar() === '同时修改全部 7 个栅栏' && pickedFences(doc).includes('new'), 'A new fence is not among all: ' + bar());
    fenceRow(doc, 'all').click(); await settle();
    assert(pickedFences(doc).join() === 'c' && bar() === '', 'A second click did not go back to the fence it came from: ' + pickedFences(doc).join());
    // Every box checked by hand is all fences too.
    for (const id of ['a', 'd', 'n', 'inbox', 'new']) boxOf(id).click();
    await settle();
    assert(fenceRow(doc, 'all').getAttribute('aria-selected') === 'true' && bar() === '同时修改全部 7 个栅栏', 'All boxes checked is not all fences: ' + bar());
  });

  await test('栅栏: fences that are deleted, merged or pulled out while they are edited together', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); boxOf('n').click(); await settle();
    current().fences = current().fences.filter(f => f.id !== 'd'); win().testRefresh(); await settle();
    assert(pickedFences(doc).join() === 'c,n' && bar() === '同时修改 2 个栅栏：Apps、Todo', 'A deleted fence did not leave the pick: ' + pickedFences(doc).join());
    // The fence the page came from is deleted: the one that is left is edited, not the first of the list.
    current().fences = current().fences.filter(f => f.id !== 'c'); win().testRefresh(); await settle();
    assert(pickedFences(doc).join() === 'n' && bar() === '' && doc.getElementById('fenceTitle').value === 'Todo', 'One fence left: ' + pickedFences(doc).join());
    // A picked fence becomes a tab of a window that is not picked: the pick ends.
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    fenceOf('c').hostId = 'n'; fenceOf('c').host = 'Todo'; win().testRefresh(); await settle();
    assert(pickedFences(doc).length === 1 && bar() === '', 'A fence merged into an unpicked window kept the pick: ' + pickedFences(doc).join());
    // A tab pulled out of a picked window: both are whole windows, the pick stays.
    await openList();
    fenceRow(doc, 'c').click(); boxOf('a').click(); await settle();
    fenceOf('b').hostId = 'b'; fenceOf('b').host = null; win().testRefresh(); await settle();
    assert(pickedFences(doc).join() === 'a,c,b', 'A tab pulled out: ' + pickedFences(doc).join());
    // The fences that were not picked are deleted: what is left is every fence, 所有栅栏.
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    current().fences = current().fences.filter(f => ['c', 'd'].includes(f.id)); win().testRefresh(); await settle();
    assert(fenceRow(doc, 'all').getAttribute('aria-selected') === 'true' && bar() === '同时修改全部 2 个栅栏', 'The two picked fences are all that is left, and 所有栅栏 is not checked: ' + bar());
    current().fences.push({ ...fenceOf('c'), id: 'new', hostId: 'new', title: 'New' }); win().testRefresh(); await settle();
    assert(bar() === '同时修改全部 3 个栅栏', 'A new fence did not join every fence: ' + bar());
    await openList();
    // The last two fences: all, then one is deleted.
    current().fences = current().fences.filter(f => ['c', 'd'].includes(f.id)); win().testRefresh(); await settle();
    fenceRow(doc, 'all').click(); await settle();
    current().fences = current().fences.filter(f => f.id === 'd'); win().testRefresh(); await settle();
    assert(pickedFences(doc).join() === 'd' && bar() === '' && !fenceRow(doc, 'all'), 'One fence left of all: ' + pickedFences(doc).join());
  });

  await test('栅栏: the keyboard in the list: one Tab stop, arrows pick while one fence is edited and only move while several are, Space checks, Shift extends, Ctrl+A is all', async () => {
    await openList();
    const stops = () => [...doc.querySelectorAll('#fenceList .fence-row')].filter(r => r.tabIndex === 0).map(r => r.dataset.id).join();
    const at = () => doc.activeElement.dataset.id;
    assert(stops() === 'a', 'Tab stops: ' + stops());
    fenceRow(doc, 'a').focus();
    press(fenceRow(doc, 'a'), 'ArrowDown', 40); await settle();
    assert(at() === 'b' && pickedFences(doc).join() === 'b' && stops() === 'b', 'Arrow down: at ' + at() + ', picked ' + pickedFences(doc).join());
    press(doc.activeElement, 'End', 35); await settle();
    assert(at() === 'inbox' && pickedFences(doc).join() === 'inbox', 'End: ' + at());
    press(doc.activeElement, 'Home', 36); await settle();
    assert(at() === 'all' && pickedFences(doc).join() === 'inbox', 'Home goes to 所有栅栏 without picking it: ' + at() + ' ' + pickedFences(doc).join());
    // Ctrl moves without picking; Space checks the row the keyboard is on.
    press(doc.activeElement, 'ArrowDown', 40, { ctrlKey: true }); press(doc.activeElement, 'ArrowDown', 40, { ctrlKey: true }); press(doc.activeElement, 'ArrowDown', 40, { ctrlKey: true }); await settle();
    assert(at() === 'c' && pickedFences(doc).join() === 'inbox', 'Ctrl+arrow picked: ' + at() + ' ' + pickedFences(doc).join());
    assert(stops() === 'c', 'The row with the keyboard is not the list\'s one Tab stop (Tab would land on another row): ' + stops());
    win().testRefresh(); await settle();
    assert(stops() === 'c' && at() === 'c', 'A new state moved the Tab stop or the keyboard: stop ' + stops() + ', keyboard on ' + at());
    press(doc.activeElement, ' ', 32); await settle();
    assert(at() === 'c' && pickedFences(doc).join() === 'c,inbox', 'Space: at ' + at() + ', picked ' + pickedFences(doc).join());
    // Several are edited: an arrow moves and leaves the pick.
    press(doc.activeElement, 'ArrowDown', 40); await settle();
    assert(at() === 'd' && pickedFences(doc).join() === 'c,inbox', 'An arrow changed a pick of several: ' + pickedFences(doc).join());
    // Shift takes the rows from the one the range began at.
    press(doc.activeElement, 'Enter', 13); await settle();
    assert(pickedFences(doc).join() === 'd', 'Enter does not pick the row alone: ' + pickedFences(doc).join());
    press(doc.activeElement, 'ArrowDown', 40, { shiftKey: true }); press(doc.activeElement, 'ArrowDown', 40, { shiftKey: true }); await settle();
    assert(at() === 'inbox' && pickedFences(doc).join() === 'd,n,inbox', 'Shift+arrows: ' + pickedFences(doc).join());
    press(doc.activeElement, 'a', 65, { ctrlKey: true }); await settle();
    assert(fenceRow(doc, 'all').getAttribute('aria-selected') === 'true' && doc.activeElement.classList.contains('fence-row'), 'Ctrl+A: ' + pickedFences(doc).join());
    // Space on 所有栅栏 goes back to the one fence.
    fenceRow(doc, 'all').focus(); press(doc.activeElement, ' ', 32); await settle();
    assert(pickedFences(doc).length === 1 && at() === 'all', 'Space on 所有栅栏: ' + pickedFences(doc).join());
    // The list says what it is to a screen reader.
    const list = doc.getElementById('fenceList');
    assert(list.getAttribute('role') === 'listbox' && list.getAttribute('aria-multiselectable') === 'true' && fenceRow(doc, 'c').getAttribute('role') === 'option' && doc.getElementById('fenceScopeBar').getAttribute('role') === 'status', 'Roles of the list');
    assert([...list.children].every(e => e.getAttribute('role') === 'option' || e.getAttribute('role') === 'none'), 'Something in the list is neither a row nor without a role');
  });

  await test('栅栏: from 13 fences on a box filters the rows; the pick stays, 30 fences scroll in the list, and 栅栏选项… clears the filter', async () => {
    await openList(6);
    const filter = doc.getElementById('fenceListFilter');
    assert(filter.hidden, 'A filter box with 12 fences');
    await openList(24);
    const rows = () => [...doc.querySelectorAll('#fenceList .fence-row')].map(r => r.dataset.id);
    const list = doc.getElementById('fenceList'), first = cardOf('title').getBoundingClientRect().top;
    assert(!doc.getElementById('fenceListFilter').hidden && rows().length === 31, 'No filter box with 30 fences, or rows missing: ' + rows().length);
    assert(list.scrollHeight > list.clientHeight && list.getBoundingClientRect().bottom <= win().innerHeight && first < 200, 'The list does not scroll by itself beside the settings: list ' + Math.round(list.getBoundingClientRect().bottom) + ', first row at ' + Math.round(first));
    const type = (text) => { const box = doc.getElementById('fenceListFilter'); box.value = text; box.dispatchEvent(new (win().Event)('input', { bubbles: true })); };
    fenceRow(doc, 'c').click(); await settle();
    type('extra 2'); await settle();
    assert(rows().join() === 'all,x1,x19,x20,x21,x22,x23' && pickedFences(doc).join() === '' && doc.getElementById('fenceTitle').value === 'Apps', 'Filter: ' + rows().join() + ' picked ' + pickedFences(doc).join());
    assert([...doc.querySelectorAll('#fenceList .fence-row')].filter(r => r.tabIndex === 0).length === 1, 'The filtered list is no Tab stop');
    fenceRow(doc, 'x19').click(); boxOf('x21').click(); await settle();
    type(''); await settle();
    assert(pickedFences(doc).join() === 'x19,x21' && rows().length === 31, 'The pick did not outlast the filter: ' + pickedFences(doc).join());
    // Shift+click takes the rows that show, not the ones the filter hides between them.
    fenceRow(doc, 'c').click(); type('extra 1'); await settle();
    fenceRow(doc, 'x0').click();
    fenceRow(doc, 'x10').dispatchEvent(new (win().MouseEvent)('click', { bubbles: true, shiftKey: true })); await settle();
    assert(pickedFences(doc).join() === 'x0,x9,x10', 'A range over filtered rows: ' + pickedFences(doc).join());
    // Ctrl+A with a text in the box: the fences it shows.
    fenceRow(doc, 'x0').focus(); press(doc.activeElement, 'a', 65, { ctrlKey: true }); await settle();
    assert(pickedFences(doc).length === 11 && bar().startsWith('同时修改 11 个栅栏：'), 'Ctrl+A with a filter: ' + pickedFences(doc).length + ' rows, ' + bar());
    // The filter finds a mark of the row too.
    fenceOf('d').hiddenNow = true; win().testRefresh(); type('已隐藏'); await settle();
    assert(rows().join() === 'all,d', 'The filter does not find 空，已隐藏: ' + rows().join());
    // A Shift range starts from the fence that is edited alone, however it was picked.
    type(''); await settle();
    fenceRow(doc, 'a').click(); await settle();
    win().testShowFence('d'); await settle();
    fenceRow(doc, 'n').dispatchEvent(new (win().MouseEvent)('click', { bubbles: true, shiftKey: true })); await settle();
    assert(pickedFences(doc).join() === 'd,n', 'Shift+click after 栅栏选项… of another fence: ' + pickedFences(doc).join());
    fenceRow(doc, 'c').click(); await settle();
    // A fence's own menu asks for a fence the filter hides.
    type('extra'); await settle();
    win().testShowFence('n'); await settle();
    assert(doc.getElementById('fenceListFilter').value === '' && doc.activeElement === fenceRow(doc, 'n') && pickedFences(doc).join() === 'n', '栅栏选项… with a filter: ' + pickedFences(doc).join());
    const r = fenceRow(doc, 'n').getBoundingClientRect(), l = list.getBoundingClientRect();
    assert(r.top >= l.top && r.bottom <= l.bottom, 'The row asked for is not in view in the list');
  });

  await test('栅栏: a window too narrow for the list shows the drop-down, with 所有栅栏 beside it', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    frame.style.width = '800px'; await settle();
    try {
      const sel = doc.getElementById('fenceSel'), all = doc.getElementById('fenceAllBtn');
      assert(!doc.getElementById('fenceList').offsetParent && sel.offsetParent && all.offsetParent, 'Narrow: the list shows, or the drop-down does not');
      assert(sel.selectedOptions[0].textContent === '2 个栅栏' && sel.selectedOptions[0].disabled && bar() === '同时修改 2 个栅栏：Apps、Photos', 'Several picked, narrow: ' + sel.selectedOptions[0].textContent + ' | ' + bar());
      const card = cardOf('opacity'), body = doc.getElementById('fenceBody').getBoundingClientRect();
      assert(Math.abs(card.getBoundingClientRect().width - body.width) < 2 && body.width > 440, 'Narrow: the rows do not have the page\'s width: ' + Math.round(body.width));
      change(doc, 'fenceSel', 'a'); await settle();
      assert(sel.value === 'a' && bar() === '' && doc.getElementById('fenceTitle').value === 'Work' && sel.options.length === 6, 'The drop-down did not pick one fence: ' + sel.value);
      all.click(); await settle();
      assert(all.getAttribute('aria-pressed') === 'true' && bar() === '同时修改全部 6 个栅栏' && sel.selectedOptions[0].textContent === '所有栅栏', '所有栅栏 beside the drop-down: ' + bar());
      all.click(); await settle();
      assert(all.getAttribute('aria-pressed') === 'false' && bar() === '' && sel.value === 'a', 'A second press did not go back');
    } finally { frame.style.width = ''; }
    await settle();
    assert(doc.getElementById('fenceList').offsetParent && pickedFences(doc).join() === 'a', 'Wide again: ' + pickedFences(doc).join());
  });

  await test('栅栏: 查找设置 opens a row of one fence by ending the edit of several, and leaves a row they share alone', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    const box = doc.getElementById('settingsSearch'), found = doc.getElementById('settingsSearchList');
    const find = async (text, title) => {
      box.focus(); box.value = text; box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
      const rows = [...found.querySelectorAll('[role=option]')], at = rows.findIndex(r => r.querySelector('b').textContent === title);
      assert(at >= 0, title + ' is not found by ' + text + ': ' + rows.map(r => r.querySelector('b').textContent).join(' | '));
      for (let i = 0; i < at; i++) key(box, 'ArrowDown', 40);
      key(box, 'Enter', 13); await settle();
    };
    await find('不透明', '不透明度');
    assert(pickedFences(doc).join() === 'c,d' && cardOf('opacity').classList.contains('found'), 'A shared row ended the pick: ' + pickedFences(doc).join());
    await find('栅栏名称', '栅栏名称');
    assert(pickedFences(doc).join() === 'c' && rowShown('title') && cardOf('title').classList.contains('found') && doc.activeElement.id === 'fenceTitle', 'A row of one fence: picked ' + pickedFences(doc).join());
    // Tool fences only have no row of 布局: 查找设置 does not offer one.
    current().fences.push({ ...fenceOf('n'), id: 'n2', hostId: 'n2', title: 'Clock', tool: { kind: 'clock' } }); win().testRefresh(); await settle();
    fenceRow(doc, 'n').click(); boxOf('n2').click(); await settle();
    box.focus(); box.value = '视图'; box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
    assert(![...found.querySelectorAll('[role=option] b')].some(b => b.textContent === '视图'), '视图 is offered while two tool fences are edited');
    key(box, 'Escape', 27);
    fenceRow(doc, 'c').click(); await settle();
    // 不同设置 is what a row says, no choice to look for.
    boxOf('d').click(); await settle();
    box.focus(); box.value = '不同设置'; box.dispatchEvent(new (win().Event)('input', { bubbles: true }));
    assert(![...found.querySelectorAll('[role=option]')].some(r => r.textContent.includes('不透明度')), '不同设置 finds a row');
    key(box, 'Escape', 27);
  });

  await test('栅栏: a slider moved for several fences sends its value once, at the release, and a state that arrives meanwhile leaves the thumb alone', async () => {
    await openList();
    fenceRow(doc, 'c').click(); boxOf('d').click(); await settle();
    const batches = () => win().testMessages.filter(m => m.type === 'setFences').length, single = () => win().testMessages.filter(m => m.type === 'setFence').length;
    const before = [batches(), single()];
    const input = slide('fenceIconSize', '52', '56', '61'); await settle();
    assert(batches() === before[0] && single() === before[1], 'A value went out before the release');
    const held = input.value;
    assert(held !== '32' && held !== '48', 'The slider did not move: ' + held);
    win().testRefresh(); await settle();
    assert(input.value === held, 'A state during the drag moved the thumb: ' + held + ' to ' + input.value);
    release('fenceIconSize'); await settle();
    assert(batches() === before[0] + 1 && single() === before[1] && JSON.stringify(lastBatch().changes) === JSON.stringify([{ id: 'c', prop: 'iconSize', value: Number(held) }, { id: 'd', prop: 'iconSize', value: Number(held) }]), 'The release: ' + JSON.stringify(lastBatch().changes));
    // One fence again: its slider sends live ticks as before.
    fenceRow(doc, 'c').click(); await settle();
    slide('fenceIconSize', '40'); await settle();
    assert(win().testMessages.filter(m => m.type === 'setFence').at(-1)?.live === true, 'One fence: no live tick after several were edited');
    release('fenceIconSize');
  });

  await test('栅栏: 「桌面」 arranged like the desktop takes 图标大小, 图标间距, 图标名称 and 排序方式 with the other fences; its look and its view stay out', async () => {
    await openList();
    fenceRow(doc, 'c').click(); fenceRow(doc, 'all').click(); await settle();
    // 排序方式: every fence that holds icons, 「桌面」 among them; the note is left out and the row says so.
    assert(rowNote('sort') === '只用于其中 5 个' && rowNote('opacity') === '', 'The counts with 「桌面」 and a note among all: ' + rowNote('sort') + ' | ' + rowNote('opacity'));
    change(doc, 'fenceSort', 'name'); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'a,c,b,d,inbox' && fenceOf('inbox').sort === 'name' && doc.getElementById('toastText').textContent === '已应用到 5 个栅栏', '排序方式 for all fences: ' + JSON.stringify(lastBatch().changes));
    doc.getElementById('toastUndo').click(); await settle();
    assert(lastBatch().what === 'batch_undo' && fenceOf('inbox').sort === 'manual' && fenceOf('c').sort === 'manual' && fenceOf('c').sortOrder === 'ascending', 'Undo of 排序方式 did not reach 「桌面」: ' + JSON.stringify(lastBatch().changes));
    // 图标名称 (Plans is a list and shows no icons), 图标大小 and 图标间距.
    change(doc, 'fenceLabelLines', '1'); await settle();
    assert(lastBatch().changes.map(c => c.id).join() === 'a,c,d,inbox' && fenceOf('inbox').labelLines === 1, '图标名称 for all fences: ' + JSON.stringify(lastBatch().changes));
    slide('fenceIconSize', '96'); release('fenceIconSize'); await settle();
    assert(lastBatch().changes.map(c => c.id + '=' + c.value).join() === 'a=96,c=96,b=96,d=96,inbox=96' && fenceOf('inbox').iconSize === 96, '图标大小 for all fences: ' + JSON.stringify(lastBatch().changes));
    slide('fenceSpacing', '16'); release('fenceSpacing'); await settle();
    assert(lastBatch().changes.some(c => c.id === 'inbox' && c.prop === 'spacingPx' && c.value === 16), '图标间距 for all fences: ' + JSON.stringify(lastBatch().changes));
    // Its look and its view: not sent, and not counted.
    change(doc, 'fenceOpacity', 'solid'); await settle();
    assert(!lastBatch().changes.some(c => c.id === 'inbox') && lastBatch().changes.length === 4, '不透明度 reached 「桌面」: ' + JSON.stringify(lastBatch().changes));
    change(doc, 'fenceLayout', 'list'); await settle();
    assert(!lastBatch().changes.some(c => c.id === 'inbox') && fenceOf('inbox').layout === 'icons', '视图 reached 「桌面」: ' + JSON.stringify(lastBatch().changes));
    change(doc, 'fenceSortOrder', 'descending'); await settle();
    assert(!lastBatch().changes.some(c => c.id === 'inbox'), '排序方向 reached 「桌面」: ' + JSON.stringify(lastBatch().changes));
    // 「桌面」 and one fence by the check boxes: the same.
    fenceRow(doc, 'inbox').click(); boxOf('d').click(); await settle();
    assert(rowShown('iconSize') && rowShown('sort') && rowNote('iconSize') === '' && rowShown('opacity'), 'Rows for 「桌面」 and one fence: ' + rowNote('iconSize'));
    slide('fenceIconSize', '32'); release('fenceIconSize'); await settle();
    assert(lastBatch().changes.map(c => c.id + '=' + c.value).sort().join() === 'd=32,inbox=32', '图标大小 for 「桌面」 and one fence: ' + JSON.stringify(lastBatch().changes));
    // 「桌面」 shown as an ordinary fence (像桌面一样排列 off) takes everything.
    fenceOf('inbox').desktopLayout = false; win().testRefresh(); await settle();
    change(doc, 'fenceOpacity', 'clear'); await settle();
    assert(lastBatch().changes.map(c => c.id).sort().join() === 'd,inbox', '不透明度 for 「桌面」 shown as an ordinary fence: ' + JSON.stringify(lastBatch().changes));
  });

  document.getElementById('summary').textContent = `${passed} passed; ${failed} failed`;
  document.title = failed ? 'FAIL — settings UI regressions' : 'PASS — settings UI regressions';
  window.testResults = { passed, failed };
}

const server = http.createServer(async (request, response) => {
  try {
    const url = new URL(request.url, 'http://127.0.0.1');
    response.setHeader('Content-Type', 'text/html; charset=utf-8');
    if (url.pathname === '/results') {
      let body = '';
      for await (const chunk of request) body += chunk;
      response.end();
      if (headless) finish(JSON.parse(body));
      return;
    }
    if (url.pathname === '/i18n.js') {
      response.setHeader('Content-Type', 'text/javascript; charset=utf-8');
      response.end(await readFile(new URL('../ui/i18n.js', import.meta.url), 'utf8'));
      return;
    }
    if (url.pathname === '/editor') {
      // The smart fence editor: ?fence=new|dl|every, &language=, &mode=light.
      const language = url.searchParams.get('language') || 'zh-CN';
      const initial = structuredClone(fixture);
      initial.settings.language = language;
      initial.locale = language;
      initial.translations = catalogs[language] || {};
      if (url.searchParams.get('mode') === 'light') { initial.settings.theme = 'light'; initial.themeMode = 'light'; initial.accent = '#005FB8'; }
      const editor = editorFixtures[url.searchParams.get('fence') || 'new'];
      const safeJson = value => JSON.stringify(value).replace(/</g, '\\u003c');
      let html = await readFile(settingsUrl, 'utf8');
      html = html.replace('<!-- PECOFENCE_LOCALE -->', `<script>window.PECOFENCE_LOCALE=${safeJson({ locale: language, translations: initial.translations })};window.PECOFENCE_MODE='smartEditor';</script>`);
      const setup = `<script type="application/json" id="fixture">${safeJson(initial)}</script><script type="application/json" id="fixture-editor">${safeJson(editor)}</script><script type="application/json" id="fixture-catalogs">${safeJson(catalogs)}</script><script>(${editorBridge})();</script>`;
      response.end(html.replace('<body>', '<body>' + setup).replace('<html lang="zh-CN">', '<html lang="zh-CN" class="no-mica">'));
      return;
    }
    if (url.pathname === '/settings' || url.pathname === '/preview') {
      let html = await readFile(settingsUrl, 'utf8');
      const initial = structuredClone(fixture);
      const language = url.searchParams.get('language') || 'zh-CN';
      initial.settings.language = language;
      initial.locale = language;
      initial.translations = catalogs[language] || {};
      if (url.pathname === '/preview') {
        html = html.replace('<title>PecoFence 设置</title>', '<title>PecoFence · 设计预览</title>');
        if (url.searchParams.get('style') === 'liquidGlass') initial.settings.themeStyle = 'liquidGlass';
        if (url.searchParams.get('mode') === 'light') {
          initial.settings.theme = 'light';
          initial.themeMode = 'light';
          initial.accent = '#005FB8';
        }
      }
      const safeJson = value => JSON.stringify(value).replace(/</g, '\\u003c');
      html = html.replace('<!-- PECOFENCE_LOCALE -->', `<script>window.PECOFENCE_LOCALE=${safeJson({locale: language, translations: initial.translations})};</script>`);
      const setup = `<script type="application/json" id="fixture">${safeJson(initial)}</script><script type="application/json" id="fixture-catalogs">${safeJson(catalogs)}</script><script>(${bridge})();</script>`;
      response.end(html.replace('<body>', '<body>' + setup).replace('<html lang="zh-CN">', '<html lang="zh-CN" class="no-mica">'));
    } else {
      response.end(`<!doctype html><meta charset="utf-8"><title>Settings UI regressions</title>
        <style>body{font:15px system-ui;margin:24px;background:#fafafa;color:#222}iframe{width:960px;height:480px;border:1px solid #888}.pass{color:#176923}.fail{color:#b31d16}li{margin:6px 0}</style>
        <h1>Settings UI regressions</h1><p id="summary">Running…</p><ol id="results"></ol><iframe title="Settings under test"></iframe>
        <script>(${runTests})().catch(e=>{document.getElementById('summary').textContent=e.stack;document.title='FAIL — test runner';})
          .finally(()=>fetch('/results',{method:'POST',body:JSON.stringify({passed:window.testResults?.failed===0&&window.testResults.passed>0,summary:document.getElementById('summary').textContent,failures:[...document.querySelectorAll('li.fail')].map(li=>li.textContent)})}));</script>`);
    }
  } catch (error) {
    response.statusCode = 500;
    response.end(String(error));
  }
});
let finish = () => {};
server.listen(port, '127.0.0.1', () => {
  const address = `http://127.0.0.1:${server.address().port}`;
  if (headless) runHeadless(address);
  else console.log(`Settings UI tests: ${address}`);
});

function runHeadless(address) {
  const playwright = join(homedir(), '.cache/ms-playwright');
  const browser = [
    process.env.PECOFENCE_UI_TEST_BROWSER,
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    ...(existsSync(playwright) ? readdirSync(playwright).filter(name => name.startsWith('chromium-')).sort().reverse() : [])
      .flatMap(name => readdirSync(join(playwright, name)).map(folder => join(playwright, name, folder, 'chrome'))),
  ].find(path => path && existsSync(path));
  if (!browser) {
    console.error('No Edge, Chrome or Chromium found: set PECOFENCE_UI_TEST_BROWSER to one');
    process.exit(2);
  }
  const profile = mkdtempSync(join(tmpdir(), 'pecofence-ui-test-'));
  const only = process.argv.find(arg => arg.startsWith('--only='))?.slice('--only='.length);
  const child = spawn(browser, [
    '--headless=new', '--no-first-run', '--window-size=1200,900', `--user-data-dir=${profile}`,
    // The tests watch the page's animations, also where Windows has animations switched off.
    '--force-prefers-no-reduced-motion',
    // Playwright's Chromium has no sandbox profile on Ubuntu; the page is this server's own.
    ...(process.platform === 'linux' ? ['--no-sandbox'] : []),
    address + (only ? '/?only=' + encodeURIComponent(only) : '/'),
  ], { stdio: 'ignore' });
  finish = ({ passed, summary, failures }) => {
    finish = () => {};
    for (const failure of failures) console.log(failure);
    console.log(summary);
    const end = () => {
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      process.exit(passed ? 0 : 1);
    };
    if (child.exitCode !== null || !child.pid) return end();
    child.once('exit', end);
    child.kill();
  };
  const fail = summary => finish({ passed: false, summary, failures: [] });
  child.once('error', error => fail(`The browser did not start: ${error.message}`));
  child.once('exit', code => fail(`The browser ended before the tests did (exit code ${code})`));
  setTimeout(() => fail('No result after 10 minutes'), 600_000);
}
