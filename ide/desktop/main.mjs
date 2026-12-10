import { app, BrowserWindow, dialog, ipcMain, Menu, nativeTheme, protocol, shell } from 'electron';
import { cp, mkdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { randomUUID } from 'node:crypto';
import { basename, dirname, extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { toolchain, Workspace } from './workspace.mjs';

const base = dirname(dirname(fileURLToPath(import.meta.url)));
const assets = join(base, 'dist');
const appURL = 'draftroom://app/';
const mime = new Map([
  ['.html', 'text/html; charset=utf-8'], ['.js', 'text/javascript; charset=utf-8'],
  ['.mjs', 'text/javascript; charset=utf-8'], ['.css', 'text/css; charset=utf-8'],
  ['.woff2', 'font/woff2'], ['.svg', 'image/svg+xml'], ['.wasm', 'application/wasm']
]);

protocol.registerSchemesAsPrivileged([{
  scheme: 'draftroom', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true }
}]);

let window;
let workspace;
let switching = false;
const themes = new Set(['system', 'light', 'dark']);

function texOptions() {
  return {
    bundle: app.isPackaged ? join(process.resourcesPath, 'texlive') : undefined,
    cache: join(app.getPath('userData'), 'texlive', app.getVersion())
  };
}

function themeFile() {
  return join(app.getPath('userData'), 'appearance');
}

async function loadTheme() {
  try {
    const saved = (await readFile(themeFile(), 'utf8')).trim();
    if (themes.has(saved)) nativeTheme.themeSource = saved;
  } catch (error) {
    if (error.code !== 'ENOENT') console.warn('Could not read appearance preference:', error.message);
  }
}

async function setTheme(source) {
  if (!themes.has(source)) throw new Error('Choose System, Light, or Dark.');
  const target = themeFile();
  const temporary = target + '-' + randomUUID();
  try {
    await mkdir(dirname(target), { recursive: true });
    await writeFile(temporary, source + '\n', { flag: 'wx' });
    await rename(temporary, target);
  } finally {
    await rm(temporary, { force: true });
  }
  nativeTheme.themeSource = source;
  return source;
}

function windowBackground() {
  return nativeTheme.shouldUseDarkColors ? '#1d2420' : '#faf9f5';
}

async function activate(folder, buildOnOpen = false) {
  if (workspace?.building || switching) throw new Error('Wait for the current operation to finish.');
  switching = true;
  let next;
  try {
    next = await Workspace.open(folder, texOptions());
    const details = await next.describe();
    if (workspace) await workspace.close();
    workspace = next;
    return { ...details, buildOnOpen };
  } catch (error) {
    if (next) await next.close();
    throw error;
  } finally {
    switching = false;
  }
}

async function example() {
  const directory = join(app.getPath('userData'), 'projects', 'Field Notes');
  const existing = await stat(directory).catch(error => {
    if (error.code !== 'ENOENT') throw error;
    return null;
  });
  if (!existing) {
    await mkdir(dirname(directory), { recursive: true });
    await cp(join(base, 'starter'), directory, { recursive: true, errorOnExist: true, force: false });
  }
  return activate(directory, true);
}

async function openProject() {
  const selected = await dialog.showOpenDialog(window, { title: 'Open a LaTeX project', properties: ['openDirectory'] });
  if (selected.canceled) return null;
  const folder = selected.filePaths[0];
  const trust = await dialog.showMessageBox(window, {
    type: 'question', buttons: ['Open and Trust', 'Cancel'], defaultId: 1, cancelId: 1,
    message: 'Trust this LaTeX project?',
    detail: basename(folder) + ' can run its latexmk configuration when you build it. Open projects you trust.'
  });
  return trust.response === 0 ? activate(folder) : null;
}

async function newProject(name) {
  if (typeof name !== 'string') throw new Error('Enter a project name.');
  name = name.trim();
  if (!name || name.endsWith('.') || /[\\/:*?"<>|\u0000-\u001f]/.test(name)) {
    throw new Error('Enter a valid project folder name.');
  }
  const selected = await dialog.showOpenDialog(window, {
    title: 'Choose where to create ' + name, properties: ['openDirectory', 'createDirectory']
  });
  if (selected.canceled) return null;
  const directory = join(selected.filePaths[0], name);
  await mkdir(directory);
  await writeFile(join(directory, 'main.tex'),
    String.raw`\documentclass[11pt]{article}
\usepackage[margin=1in]{geometry}

\begin{document}

\section{Introduction}

\end{document}
`, { flag: 'wx' });
  return activate(directory, true);
}

function register(name, handler, requiresWorkspace = true) {
  ipcMain.handle('draftroom:' + name, async (event, ...args) => {
    if (event.sender !== window?.webContents || event.senderFrame?.url !== appURL + 'index.html') {
      throw new Error('This operation is available in the TeX Draftroom window only.');
    }
    if (requiresWorkspace && (!workspace || switching)) throw new Error('Open a project first.');
    return handler(...args);
  });
}

function registerActions() {
  register('example', example, false);
  register('open', openProject, false);
  register('new', newProject, false);
  register('appearance', () => nativeTheme.themeSource, false);
  register('set-appearance', setTheme, false);
  register('tools', async () => {
    const tools = await toolchain(texOptions());
    return { latexmk: Boolean(tools.latexmk), synctex: Boolean(tools.synctex), source: tools.source };
  }, false);
  register('read', file => workspace.read(file));
  register('save', (file, text, expected) => workspace.save(file, text, expected));
  register('create-file', file => workspace.createFile(file));
  register('open-asset', async file => {
    const path = await workspace.resolveFile(file);
    if (!/\.(pdf|png|jpe?g|svg|gif|webp)$/i.test(path)) throw new Error('Open this asset from your project folder.');
    const failure = await shell.openPath(path);
    if (failure) throw new Error(failure);
  });
  register('build', (file, engine) => workspace.build(file, engine));
  register('forward', (file, line, column) => workspace.forward(file, line, column));
  register('inverse', (page, x, y) => workspace.inverse(page, x, y));
  register('export', async () => {
    const pdf = workspace.snapshot?.pdf;
    if (!pdf) throw new Error('Build the project to export a PDF.');
    const bytes = await readFile(pdf);
    const selected = await dialog.showSaveDialog(window, {
      title: 'Export PDF', defaultPath: join(workspace.root, basename(pdf)),
      filters: [{ name: 'PDF', extensions: ['pdf'] }]
    });
    if (!selected.canceled) await writeFile(selected.filePath, bytes);
    return !selected.canceled;
  });
}

function openWindow() {
  window = new BrowserWindow({
    title: 'TeX Draftroom', width: 1440, height: 960, minWidth: 760, minHeight: 550,
    backgroundColor: windowBackground(), show: false, autoHideMenuBar: true,
    webPreferences: {
      preload: join(base, 'desktop', 'preload.cjs'),
      contextIsolation: true, sandbox: true, nodeIntegration: false
    }
  });
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  window.webContents.on('will-navigate', event => event.preventDefault());
  window.webContents.on('will-prevent-unload', event => {
    const answer = dialog.showMessageBoxSync(window, {
      type: 'question', buttons: ['Keep working', 'Close anyway'], defaultId: 0, cancelId: 0,
      message: 'A build or unsaved edit is still in progress.'
    });
    if (answer === 1) event.preventDefault();
  });
  window.once('ready-to-show', () => window.show());
  window.on('closed', () => { window = null; });
  window.loadURL(appURL + 'index.html');
}

app.setName('TeX Draftroom');
app.whenReady().then(async () => {
  await loadTheme();
  nativeTheme.on('updated', () => window?.setBackgroundColor(windowBackground()));
  protocol.handle('draftroom', async request => {
    try {
      const url = new URL(request.url);
      const path = resolve(assets, '.' + decodeURIComponent(url.pathname));
      if (url.host !== 'app' || !path.startsWith(assets + sep)) return new Response(null, { status: 403 });
      const bytes = await readFile(path);
      return new Response(bytes, { headers: { 'Content-Type': mime.get(extname(path)) || 'application/octet-stream' } });
    } catch {
      return new Response(null, { status: 404 });
    }
  });
  if (process.platform === 'darwin') {
    Menu.setApplicationMenu(Menu.buildFromTemplate([
      { role: 'appMenu' }, { role: 'editMenu' }, { role: 'windowMenu' }
    ]));
  } else {
    Menu.setApplicationMenu(null);
  }
  registerActions();
  openWindow();
  app.on('activate', () => { if (!window) openWindow(); });
});

app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
app.on('will-quit', event => {
  if (!workspace || workspace.building) return;
  event.preventDefault();
  const current = workspace;
  workspace = null;
  current.close().finally(() => app.quit());
});
