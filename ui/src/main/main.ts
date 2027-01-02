// One window. Closing or minimizing it ends every process: the engine keeps recording, and its
// tray icon opens the interface again. When the engine quits, the window goes with it.

import { app, BrowserWindow, dialog, ipcMain, Menu, session, shell } from 'electron';
import { mkdir, stat } from 'node:fs/promises';
import path from 'node:path';
import type { Memory, Snapshot } from '../shared/types.ts';
import { Engine } from './engine.ts';
import { declareScheme, ORIGIN, serveFiles } from './files.ts';
import { rememberPlace, savedPlace, SMALLEST } from './place.ts';
import { type Handover, offer } from './selfcut.ts';

/** Long enough for a slow PC to draw the gallery, short enough to never look stuck. */
const SHOW_ANYWAY_MS = 1500;
/** The engine usually answers within milliseconds: past this, it is not running. */
const ENGINE_MS = 400;
/** Changes of the page, such as a moving selection, are sent together. */
const REMEMBER_MS = 1000;

/** The variable is for tests with another copy of the site. */
const SITE = 'https://rollback.alegzandr.com/';
const SELFCUT = process.env.ROLLBACK_SELFCUT ?? 'https://selfcut.alegzandr.com/app/';

/** Same height as the bar at the top of the page. */
const TOP_BAR = 56;
const PAGE_COLOR = '#0E0F12';
const TEXT_COLOR = '#ECEEF1';

/** Some systems give names that dates and numbers cannot be written with. */
const isLocale = (name: string) => {
  try {
    return Intl.getCanonicalLocales(name).length > 0;
  } catch {
    return false;
  }
};

let window: BrowserWindow | null = null;
let memory: Memory | null = null;
let rememberTimer: NodeJS.Timeout | null = null;
let leaving = false;
let savePlace = () => {};
/** The clip that SelfCut is about to take. */
let handover: Handover | null = null;

declareScheme();
// Chromium warms up a second page in advance, for browsers. There will never be one here.
app.commandLine.appendSwitch('disable-features', 'SpareRendererForSitePerProcess,HardwareMediaKeyHandling');
// Nothing here ever goes to the network.
app.commandLine.appendSwitch('disable-component-update');
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required');
// Its own data (caches) stays next to the engine's.
if (process.env.LOCALAPPDATA) app.setPath('userData', path.join(process.env.LOCALAPPDATA, 'Rollback', 'interface'));
if (process.env.ROLLBACK_INTERFACE_DATA) app.setPath('userData', process.env.ROLLBACK_INTERFACE_DATA);
Menu.setApplicationMenu(null);

if (app.requestSingleInstanceLock()) {
  run();
} else {
  app.quit();
}

function run(): void {
  const engine = new Engine((event, data) => {
    // A game starts: its memory comes first. The engine opens the window again if something was going on.
    if (event === 'leave') void leave();
    // Rollback itself ends, and nothing of it may stay.
    else if (event === 'quit') void leave(true);
    else window?.webContents.send('event', event, data);
  });
  setTimeout(() => engine.start(), ENGINE_MS);

  const flush = async () => {
    if (rememberTimer) clearTimeout(rememberTimer);
    rememberTimer = null;
    if (memory) await engine.ask('remember', memory);
    memory = null;
  };

  /** Hides at once, then ends as soon as the state of the window is safe. */
  const leave = async (quitting = false) => {
    if (quitting) handover?.close();
    if (leaving) return;
    leaving = true;
    savePlace();
    window?.hide();
    await Promise.race([flush(), new Promise((resolve) => setTimeout(resolve, 500))]);
    // The browser still has to take its clip.
    await handover?.over;
    // Opened again in the meantime.
    if (!leaving) return;
    await engine.close();
    app.exit();
  };

  app.on('second-instance', () => {
    leaving = false;
    window?.show();
    window?.focus();
  });
  app.on('window-all-closed', () => void leave());

  ipcMain.handle('call', (_, method: string, params: unknown) => engine.call(method, params));
  ipcMain.on('remember', (_, value: Memory) => {
    memory = value;
    rememberTimer ??= setTimeout(flush, REMEMBER_MS);
  });
  ipcMain.on('start-engine', () => engine.start());
  ipcMain.on('show-clip', async (_, id: number) => {
    const file = await engine.ask<string>('clip.path', { id });
    if (file) shell.showItemInFolder(file);
  });
  ipcMain.on('show-export', async () => {
    const file = await engine.ask<string | null>('export.path');
    if (file) shell.showItemInFolder(file);
  });
  ipcMain.handle('open-in-selfcut', async (_, id: number) => {
    const file = await engine.ask<string>('clip.path', { id });
    // One at a time: the last one asked for is the one that matters.
    handover?.close();
    if (!file) return false;
    try {
      const next = await offer(file, SELFCUT);
      handover = next;
      void next.over.then(() => {
        if (handover === next) handover = null;
      });
      await shell.openExternal(next.link);
      return true;
    } catch {
      handover?.close();
      return false;
    }
  });
  ipcMain.on('show-folder', async () => {
    const snapshot = await engine.ask<Snapshot>('snapshot');
    if (!snapshot) return;
    const folder = snapshot.folder.missing ? snapshot.folder.default : snapshot.folder.path;
    // The user may have deleted it with its clips. Theirs to make again when they chose another one.
    if (folder === snapshot.folder.default) await mkdir(folder, { recursive: true }).catch(() => {});
    // Windows would start a program the same way.
    if ((await stat(folder).catch(() => null))?.isDirectory()) void shell.openPath(folder);
  });
  ipcMain.handle('pick-folder', async (_, current: string) => {
    if (!window) return null;
    const picked = await dialog.showOpenDialog(window, {
      defaultPath: current,
      properties: ['openDirectory', 'createDirectory'],
    });
    return picked.filePaths[0] ?? null;
  });

  app.whenReady().then(() => {
    // Or Chromium downloads a dictionary.
    session.defaultSession.setSpellCheckerLanguages([]);
    session.defaultSession.setSpellCheckerEnabled(false);
    serveFiles(path.join(app.getAppPath(), 'dist', 'page'), engine);
    const language = app.getPreferredSystemLanguages()[0] ?? 'en-US';
    const french = language.toLowerCase().startsWith('fr');
    const formats = app.getSystemLocale();
    ipcMain.on('open-help', () => void shell.openExternal(`${SITE}${french ? 'fr/' : ''}docs/`));
    // Dates follow the language shown, in the user's own variant of it.
    const locale = formats.startsWith(french ? 'fr' : 'en') && isLocale(formats) ? formats : french ? 'fr-FR' : 'en-US';

    const place = savedPlace();
    window = new BrowserWindow({
      ...place,
      minWidth: SMALLEST.width,
      minHeight: SMALLEST.height,
      show: false,
      title: 'Rollback',
      backgroundColor: PAGE_COLOR,
      titleBarStyle: 'hidden',
      // The buttons of Windows, over the header of the page.
      titleBarOverlay: { color: '#00000000', symbolColor: TEXT_COLOR, height: TOP_BAR },
      webPreferences: {
        preload: path.join(app.getAppPath(), 'dist', 'preload.cjs'),
        sandbox: true,
        contextIsolation: true,
        nodeIntegration: false,
        spellcheck: false,
        additionalArguments: [`--rollback-language=${french ? 'fr' : 'en'}`, `--rollback-locale=${locale}`],
      },
    });
    const show = () => {
      if (!window || window.isVisible() || leaving) return;
      if (place.maximized) window.maximize();
      window.show();
      window.webContents.send('event', 'shown', null);
    };
    ipcMain.once('ready', show);
    setTimeout(show, SHOW_ANYWAY_MS);

    // Minimizing ends everything too, and a minimized window no longer says that it was maximized.
    let { maximized } = place;
    let placeTimer: NodeJS.Timeout | undefined;
    const moved = () => {
      clearTimeout(placeTimer);
      placeTimer = setTimeout(savePlace, REMEMBER_MS);
    };
    window.on('maximize', () => (maximized = true));
    window.on('unmaximize', () => (maximized = false));
    window.on('move', moved);
    window.on('resize', moved);
    savePlace = () => {
      clearTimeout(placeTimer);
      if (!window?.isVisible()) return;
      const { x, y, width, height } = window.getNormalBounds();
      rememberPlace({ x, y, width, height, maximized });
    };
    window.on('close', (event) => {
      event.preventDefault();
      void leave();
    });
    window.on('minimize', () => void leave());
    window.on('closed', () => {
      window = null;
    });
    // Its place is remembered by the engine: the same screen comes back.
    window.webContents.on('render-process-gone', () => void leave());
    // The page never leads anywhere else.
    window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
    window.webContents.on('will-navigate', (event) => event.preventDefault());
    window.webContents.session.setPermissionRequestHandler((_, __, answer) => answer(false));
    window.webContents.session.setPermissionCheckHandler(() => false);
    void window.loadURL(`${ORIGIN}/`);
  });
}
