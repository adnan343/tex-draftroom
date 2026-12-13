import '@fontsource-variable/inter';
import '@fontsource/ibm-plex-mono/latin-400.css';
import './style.css';
import { EditorView } from '@codemirror/view';
import { documentState, moveCursor } from './editor.js';
import { icon, mountIcons } from './icons.js';
import { Preview } from './preview.js';
import { sourceControl } from './source-control.js';

const api = window.draftroom;
if (api) document.documentElement.dataset.platform = api.platform;
const $ = id => document.getElementById(id);
const ui = {
  workspace: $('workspace'), name: $('project-name'), root: $('root-label'),
  files: $('file-tree'), outline: $('outline'), tabs: $('tabs'), tools: $('toolchain'),
  editor: $('editor'), editorEmpty: $('editor-empty'), buildStatus: $('build-status'),
  cursor: $('cursor-status'), compile: $('compile'), save: $('save'), forward: $('forward'),
  log: $('log-panel'), logToggle: $('log-toggle'), diagnostics: $('diagnostics'), logText: $('build-log'),
  settings: $('build-settings'), mainFile: $('main-file'), engine: $('engine'), autoBuild: $('build-on-save'),
  notice: $('notice'), nameDialog: $('name-dialog'), nameInput: $('name-input')
};

mountIcons();
const themeToggle = $('theme-toggle');
const themeMenu = $('theme-menu');
const themeOptions = [...themeMenu.querySelectorAll('[name="appearance"]')];
const themeIcons = { system: 'monitor', light: 'sun', dark: 'moon' };
let theme = 'system';

function reflectTheme(source) {
  theme = source;
  const selected = themeOptions.find(option => option.value === theme);
  selected.checked = true;
  themeToggle.replaceChildren(icon(themeIcons[theme]));
  themeToggle.title = 'Appearance: ' + selected.labels[0].textContent.trim();
  themeToggle.setAttribute('aria-label', themeToggle.title);
}

themeMenu.addEventListener('change', async event => {
  const option = event.target;
  if (!themeOptions.includes(option)) return;
  for (const input of themeOptions) input.disabled = true;
  try {
    reflectTheme(await api.setAppearance(option.value));
    themeMenu.hidePopover();
    themeToggle.focus();
  } catch (error) {
    reflectTheme(theme);
    report(error);
  } finally {
    for (const input of themeOptions) input.disabled = false;
  }
});

let project;
let active;
let rootFile;
let engine = 'pdf';
let buildOnSave = true;
let canBuild = false;
let texInstallation = { phase: 'idle', available: false };
let building = false;
let queuedBuild = false;
let busy = false;
let nameAction;
let noticeTimer;
let saveTail = Promise.resolve();
const buffers = new Map();
const folders = new Map();
const git = sourceControl(api, {
  before: () => saveTail,
  reconcile: refreshProjectFiles,
  friendly,
  unsaved: () => [...buffers.values()].some(dirty)
});

function friendly(error) {
  return String(error?.message || error).replace(/^Error invoking remote method '[^']+': (?:Error: )?/, '');
}

function notify(message) {
  clearTimeout(noticeTimer);
  ui.notice.hidden = false;
  ui.notice.textContent = message;
  noticeTimer = setTimeout(() => { ui.notice.hidden = true; }, 5000);
}

function report(error) { notify(friendly(error)); }

const preview = new Preview({
  scroll: $('preview-scroll'), empty: $('preview-empty'), holder: $('page-holder'),
  count: $('page-count'), previous: $('page-prev'),
  next: $('page-next'), zoom: $('zoom-fit'), zoomIn: $('zoom-in'), zoomOut: $('zoom-out'), exportButton: $('export')
}, (page, x, y) => {
  if (building) return;
  api.inverse(page, x, y).then(({ file, line, column }) => openFile(file, line, column)).catch(report);
}, report);

const editor = new EditorView({ parent: ui.editor });
const basename = file => file.split('/').at(-1);

function dirty(buffer) { return buffer.state.doc.toString() !== buffer.saved; }

function updateStatus(state, message) {
  ui.buildStatus.dataset.state = state;
  ui.buildStatus.lastElementChild.textContent = message;
}

function updateControls() {
  ui.compile.disabled = building || busy || !rootFile || !canBuild;
  ui.compile.lastElementChild.textContent = building ? 'Compiling…' : 'Compile';
  ui.save.disabled = !active || busy;
  ui.forward.disabled = !active || !preview.sync || building || busy;
  $('open-project').disabled = busy || building || !api;
  $('new-project').disabled = busy || building || !api;
  $('source-control').disabled = busy || building || !project;
  $('new-file').disabled = !project || busy || building;
  $('settings').disabled = !project || busy;
}

function updateCursor() {
  if (!active) {
    ui.cursor.textContent = '—';
    return;
  }
  const at = editor.state.selection.main.head;
  const row = editor.state.doc.lineAt(at);
  ui.cursor.textContent = 'Ln ' + row.number + ', Col ' + (at - row.from + 1);
}

function onEditorUpdate(update) {
  const buffer = buffers.get(active);
  if (!buffer) return;
  buffer.state = update.state;
  if (update.docChanged) {
    ui.tabs.querySelector('.tab.active')?.classList.toggle('open-dirty', dirty(buffer));
    paintOutline();
  }
  if (update.docChanged || update.selectionSet) updateCursor();
}

function textButton(label, styles, action) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = styles;
  const caption = document.createElement('span');
  caption.textContent = label;
  button.append(caption);
  button.addEventListener('click', action);
  return button;
}

function fileIcon(file) {
  if (/\.bib$/i.test(file)) return 'bib';
  if (/\.pdf$/i.test(file)) return 'pdf';
  return /\.(tex|ltx)$/i.test(file) ? 'tex' : 'file';
}

function paintActiveFile() {
  for (const item of ui.files.querySelectorAll('[data-file]')) {
    const selected = item.dataset.file === active;
    item.classList.toggle('active', selected);
    if (selected) {
      item.setAttribute('aria-current', 'true');
      for (let folder = item.closest('details'); folder; folder = folder.parentElement.closest('details')) {
        folder.open = true;
      }
    } else item.removeAttribute('aria-current');
  }
}

function paintFiles() {
  const root = { dirs: new Map(), files: [] };
  for (const file of project.files) {
    const parts = file.path.split('/');
    let branch = root;
    let folder = '';
    for (const part of parts.slice(0, -1)) {
      folder += part + '/';
      if (!branch.dirs.has(part)) branch.dirs.set(part, { path: folder, dirs: new Map(), files: [] });
      branch = branch.dirs.get(part);
    }
    if (file.path === rootFile) branch.files.unshift(file);
    else branch.files.push(file);
  }
  function render(branch, container) {
    for (const { path, editable } of branch.files) {
      const row = textButton(basename(path), 'tree-row', () => {
        if (editable) openFile(path).catch(report);
        else api.openAsset(path).catch(report);
      });
      row.dataset.file = path;
      row.title = path;
      row.prepend(icon(fileIcon(path)));
      row.classList.toggle('bibliography', /\.bib$/i.test(path));
      container.append(row);
    }
    for (const [label, node] of branch.dirs) {
      const details = document.createElement('details');
      details.className = 'tree-folder';
      details.open = folders.get(node.path) ?? true;
      details.addEventListener('toggle', () => folders.set(node.path, details.open));
      const summary = document.createElement('summary');
      summary.className = 'tree-row';
      const caption = document.createElement('span');
      caption.textContent = label;
      summary.append(icon('chevron-down'), icon('folder'), caption);
      const contents = document.createElement('div');
      contents.className = 'tree-children';
      render(node, contents);
      details.append(summary, contents);
      container.append(details);
    }
  }
  ui.files.replaceChildren();
  render(root, ui.files);
  paintActiveFile();
}

function paintTabs() {
  ui.tabs.replaceChildren();
  for (const [file, buffer] of buffers) {
    const tab = document.createElement('div');
    tab.className = 'tab';
    tab.classList.toggle('active', file === active);
    tab.classList.toggle('open-dirty', dirty(buffer));
    const select = textButton(basename(file), 'button tab-name', () => openFile(file).catch(report));
    select.prepend(icon(fileIcon(file)));
    select.title = file;
    if (file === active) select.setAttribute('aria-current', 'true');
    const close = document.createElement('button');
    close.type = 'button';
    close.className = 'tab-close icon-button';
    close.title = 'Close ' + basename(file);
    close.setAttribute('aria-label', close.title);
    close.append(icon('x'));
    close.addEventListener('click', () => closeTab(file).catch(report));
    tab.append(select, close);
    ui.tabs.append(tab);
  }
}

function paintOutline() {
  ui.outline.replaceChildren();
  const file = active;
  const buffer = buffers.get(file);
  if (!buffer) return;
  const titles = [...buffer.state.doc.toString().matchAll(/^\s*\\(chapter|section|subsection|subsubsection)\*?(?:\[[^\]]*\])?\{([^}\n]+)\}/gm)];
  let index = 0;
  for (const title of titles) {
    const nested = title[1].startsWith('sub');
    const line = buffer.state.doc.lineAt(title.index + title[0].indexOf('\\')).number;
    const row = textButton(title[2], 'outline-row' + (nested ? ' nested' : ''), () => openFile(file, line, 1).catch(report));
    const tag = document.createElement('span');
    tag.className = 'outline-position';
    tag.textContent = nested ? '·' : String(++index).padStart(2, '0');
    tag.setAttribute('aria-hidden', 'true');
    row.prepend(tag);
    ui.outline.append(row);
  }
}

async function openFile(file, line, column = 1) {
  if (!project || !file) return;
  if (!buffers.has(file)) {
    const currentProject = project;
    const saved = await api.read(file);
    if (project !== currentProject) return;
    if (!buffers.has(file)) buffers.set(file, { saved, state: documentState(file, saved, onEditorUpdate) });
  }
  if (active !== file) {
    active = file;
    editor.setState(buffers.get(file).state);
  }
  ui.editor.hidden = false;
  ui.editorEmpty.hidden = true;
  paintTabs();
  paintOutline();
  paintActiveFile();
  updateCursor();
  updateControls();
  if (line) moveCursor(editor, line, column);
}

async function closeTab(file) {
  if (dirty(buffers.get(file)) && !window.confirm('Discard unsaved changes to ' + basename(file) + '?')) return;
  buffers.delete(file);
  if (file === active) {
    active = undefined;
    const next = [...buffers.keys()].at(-1);
    if (next) return openFile(next);
    editor.setState(documentState('', '', onEditorUpdate));
    ui.editor.hidden = true;
    ui.editorEmpty.hidden = false;
  }
  paintTabs();
  paintActiveFile();
  paintOutline();
  updateCursor();
  updateControls();
}

function saveBuffer(file, buffer) {
  const operation = saveTail.then(async () => {
    if (!buffers.has(file) || !dirty(buffer)) return false;
    const text = buffer.state.doc.toString();
    await api.save(file, text, buffer.saved);
    buffer.saved = text;
    paintTabs();
    return true;
  });
  saveTail = operation.catch(() => {});
  return operation;
}

async function saveCurrent() {
  if (!active) return;
  const changed = await saveBuffer(active, buffers.get(active));
  if (changed && buildOnSave && canBuild && rootFile) await compile();
  else if (changed) notify('Source saved.');
}

function showLog(value) {
  ui.log.hidden = !value;
  ui.logToggle.setAttribute('aria-expanded', String(value));
}

function showDiagnostics(issues, log) {
  ui.logText.textContent = log;
  ui.diagnostics.replaceChildren(...issues.map(issue => textButton(
    issue.file + ':' + issue.line + '  ' + issue.detail,
    'diagnostic', () => openFile(issue.file, issue.line).catch(report)
  )));
}

async function compile() {
  if (building) {
    queuedBuild = true;
    return;
  }
  if (!rootFile || !canBuild || busy) return;
  building = true;
  updateStatus('working', 'Building ' + basename(rootFile) + '…');
  updateControls();
  try {
    for (const [file, buffer] of buffers) await saveBuffer(file, buffer);
    const result = await api.build(rootFile, engine);
    showDiagnostics(result.issues, result.log);
    if (result.ok) {
      await preview.load(result.pdf, result.sync);
      updateStatus('ok', 'Built in ' + result.seconds.toFixed(1) + ' s · ' + preview.pages + (preview.pages === 1 ? ' page' : ' pages'));
    } else {
      updateStatus('error', result.issues.length ? 'Build failed · ' + result.issues.length + ' source issue(s)' : 'Build failed');
      showLog(true);
    }
  } catch (error) {
    updateStatus('error', 'Build failed');
    showDiagnostics([], friendly(error));
    showLog(true);
    report(error);
  } finally {
    building = false;
    updateControls();
    if (queuedBuild) {
      queuedBuild = false;
      await compile();
    }
  }
}

async function forward() {
  if (!active || !preview.sync || building) return;
  const head = editor.state.selection.main.head;
  const row = editor.state.doc.lineAt(head);
  const point = await api.forward(active, row.number, head - row.from + 1);
  await preview.jump(point);
}

function updateRoot() {
  ui.root.textContent = rootFile || 'Choose a root document';
  ui.root.title = project.root;
  ui.mainFile.replaceChildren();
  for (const file of project.files.filter(entry => /\.(tex|ltx)$/i.test(entry.path))) {
    const option = document.createElement('option');
    option.value = file.path;
    option.textContent = file.path;
    ui.mainFile.append(option);
  }
  ui.mainFile.value = rootFile || '';
}

async function activate(next) {
  await preview.clear();
  active = undefined;
  buffers.clear();
  folders.clear();
  project = next;
  git.reset();
  rootFile = next.main;
  engine = next.defaultEngine;
  buildOnSave = true;
  ui.name.textContent = next.name;
  updateRoot();
  paintFiles();
  paintTabs();
  paintOutline();
  updateCursor();
  ui.editor.hidden = true;
  ui.editorEmpty.hidden = false;
  showLog(false);
  showDiagnostics([], '');
  updateStatus(canBuild ? 'ready' : 'error', canBuild ? 'Ready to build' : 'Install TeX Live to build');
  if (rootFile) await openFile(rootFile);
  else {
    const first = next.files.find(file => file.editable);
    if (first) await openFile(first.path);
  }
  updateControls();
}

async function refreshProjectFiles() {
  await preview.clear();
  const next = await api.refreshProject();
  const available = new Set(next.files.filter(file => file.editable).map(file => file.path));
  for (const [file, buffer] of buffers) {
    if (dirty(buffer)) continue;
    if (!available.has(file)) {
      buffers.delete(file);
      continue;
    }
    const saved = await api.read(file);
    if (saved === buffer.saved) continue;
    const position = Math.min(buffer.state.selection.main.head, saved.length);
    const state = documentState(file, saved, onEditorUpdate);
    buffers.set(file, { saved, state: state.update({ selection: { anchor: position } }).state });
  }
  if (engine === project.defaultEngine) engine = next.defaultEngine;
  rootFile = available.has(rootFile) ? rootFile : next.main;
  project = next;
  updateRoot();
  paintFiles();
  showLog(false);
  showDiagnostics([], '');
  updateStatus(canBuild ? 'ready' : 'error', canBuild ? 'Ready to build' : 'Install TeX Live to build');
  if (buffers.has(active)) editor.setState(buffers.get(active).state);
  else {
    active = undefined;
    const file = rootFile || buffers.keys().next().value || available.values().next().value;
    if (file) return openFile(file);
    editor.setState(documentState('', '', onEditorUpdate));
    ui.editor.hidden = true;
    ui.editorEmpty.hidden = false;
  }
  paintTabs();
  paintOutline();
  paintActiveFile();
  updateCursor();
  updateControls();
}

async function changeProject(action) {
  if (busy || building) return;
  if ([...buffers.values()].some(dirty) && !window.confirm('Discard unsaved edits and open another project?')) return;
  busy = true;
  updateControls();
  let next;
  try {
    await saveTail;
    next = await action();
    if (next) await activate(next);
  } finally {
    busy = false;
    updateControls();
  }
  if (next?.buildOnOpen) await compile();
}

function promptName(title, label, placeholder, action) {
  $('name-title').textContent = title;
  $('name-label').firstChild.textContent = label;
  ui.nameInput.placeholder = placeholder;
  ui.nameInput.value = '';
  nameAction = action;
  ui.nameDialog.showModal();
  ui.nameInput.focus();
}

function bind(id, action) {
  $(id).addEventListener('click', () => Promise.resolve().then(action).catch(report));
}

bind('open-project', () => changeProject(() => api.open()));
bind('source-control', () => git.open());
bind('new-project', () => promptName('New project', 'Project name', 'My paper',
  name => changeProject(() => api.newProject(name))));
bind('new-file', () => promptName('New file', 'Filename', 'methods.tex', async file => {
  if (!project || busy || building) return;
  const next = await api.createFile(file);
  project = { ...project, files: next.files };
  rootFile ||= next.main;
  updateRoot();
  paintFiles();
  await openFile(file.replaceAll('\\', '/'));
}));
$('name-form').addEventListener('submit', event => {
  event.preventDefault();
  const name = ui.nameInput.value.trim();
  if (!name) return;
  ui.nameDialog.close();
  Promise.resolve().then(() => nameAction(name)).catch(report);
});
bind('compile', compile);
bind('save', saveCurrent);
bind('forward', forward);
bind('log-toggle', () => showLog(ui.log.hidden));
bind('log-close', () => showLog(false));
bind('page-prev', () => preview.pageBy(-1));
bind('page-next', () => preview.pageBy(1));
bind('zoom-out', () => preview.zoomBy(-.2));
bind('zoom-in', () => preview.zoomBy(.2));
bind('zoom-fit', () => preview.zoomBy(0));
bind('export', async () => { if (await api.exportPdf()) notify('PDF exported.'); });
bind('settings', async () => {
  updateRoot();
  ui.engine.value = engine;
  ui.autoBuild.checked = buildOnSave;
  paintFullTex(await api.fullTexStatus());
  ui.settings.showModal();
});
bind('full-tex-install', async () => paintFullTex(await api.startFullTex()));
bind('full-tex-cancel', async () => paintFullTex(await api.cancelFullTex()));
$('settings-form').addEventListener('submit', event => {
  event.preventDefault();
  rootFile = ui.mainFile.value || null;
  engine = ui.engine.value;
  buildOnSave = ui.autoBuild.checked;
  updateRoot();
  updateControls();
  ui.settings.close();
});
for (const button of document.querySelectorAll('.dialog-close')) {
  button.addEventListener('click', () => button.closest('dialog').close());
}

const sidebarToggle = $('toggle-sidebar');
function toggleSidebar() {
  const collapsed = ui.workspace.classList.toggle('sidebar-hidden');
  sidebarToggle.setAttribute('aria-expanded', String(!collapsed));
}
bind('toggle-sidebar', toggleSidebar);
if (matchMedia('(max-width: 650px)').matches) toggleSidebar();

const splitter = $('splitter');
let split = .49;
function splitAt(value) {
  split = Math.max(.28, Math.min(.7, value));
  ui.workspace.style.setProperty('--editor-share', String(split));
  splitter.setAttribute('aria-valuenow', String(Math.round(split * 100)));
}
splitter.addEventListener('keydown', event => {
  if (!['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
  event.preventDefault();
  splitAt(split + (event.key === 'ArrowLeft' ? -.03 : .03));
});
splitter.addEventListener('pointerdown', event => {
  if (event.button !== 0) return;
  splitter.setPointerCapture(event.pointerId);
  document.body.classList.add('is-resizing');
});
splitter.addEventListener('pointermove', event => {
  if (!splitter.hasPointerCapture(event.pointerId)) return;
  const left = ui.editor.getBoundingClientRect().left;
  const available = ui.workspace.getBoundingClientRect().right - left;
  splitAt((event.clientX - left) / available);
});
splitter.addEventListener('lostpointercapture', () => document.body.classList.remove('is-resizing'));

document.addEventListener('keydown', event => {
  if ((!event.ctrlKey && !event.metaKey) || document.querySelector('dialog[open]')) return;
  let action;
  const key = event.key.toLowerCase();
  if (key === 's') action = saveCurrent;
  else if (key === 'enter') action = compile;
  else if (key === 'j' && event.altKey) action = forward;
  else if (key === 'o' && api) action = () => changeProject(() => api.open());
  if (!action) return;
  event.preventDefault();
  action().catch(report);
});
window.addEventListener('beforeunload', event => {
  if (building || git.running || [...buffers.values()].some(dirty)) {
    event.preventDefault();
    event.returnValue = '';
  }
});

function paintFullTex(state) {
  texInstallation = { ...texInstallation, completed: undefined, total: undefined, detail: undefined, ...state };
  const { phase, available, installed, completed, total, detail } = texInstallation;
  const complete = Boolean(installed || phase === 'complete');
  const running = ['preparing', 'downloading', 'switching', 'finishing', 'canceling'].includes(phase);
  const labels = {
    idle: 'Adds the full package set for offline builds. About 1.5–2 GiB to download.',
    preparing: 'Preparing the private TeX installation…',
    downloading: completed ? 'Installing package ' + completed + ' of ' + total + '…' : 'Downloading TeX Live packages…',
    switching: 'Trying another CTAN mirror…',
    finishing: 'Verifying the full installation…',
    canceling: 'Stopping the download…',
    canceled: 'Download paused. Click Resume to continue.',
    error: 'The download stopped. Check the details and try again.'
  };
  $('full-tex-settings').hidden = !available && !complete;
  $('full-tex-status').textContent = complete ? 'Full TeX Live is ready.' : labels[phase];
  const install = $('full-tex-install');
  install.hidden = complete || running;
  install.textContent = phase === 'error' || phase === 'canceled' ? 'Resume download' : 'Download Full TeX Live';
  const cancel = $('full-tex-cancel');
  cancel.hidden = !running;
  cancel.disabled = phase === 'canceling';
  const progress = $('full-tex-progress');
  progress.hidden = !running;
  if (phase === 'downloading' && total) {
    progress.max = total;
    progress.value = completed;
  } else {
    progress.removeAttribute('value');
  }
  $('full-tex-error').hidden = phase !== 'error';
  $('full-tex-log').textContent = phase === 'error' ? detail : '';
}

async function refreshTools() {
  const tools = await api.tools();
  canBuild = tools.latexmk;
  ui.tools.dataset.state = tools.latexmk ? 'ok' : 'error';
  const labels = { bundled: 'Bundled LaTeX ready', managed: 'Full TeX Live ready', system: 'TeX toolchain ready' };
  ui.tools.lastElementChild.textContent = labels[tools.source] || 'TeX Live required';
  updateControls();
}

async function start() {
  updateControls();
  ui.editor.hidden = true;
  if (!api) {
    themeToggle.disabled = true;
    ui.tools.lastElementChild.textContent = 'Open the desktop app';
    return;
  }
  reflectTheme(await api.appearance());
  api.onFullTexState(state => {
    paintFullTex(state);
    if (state.phase === 'complete') refreshTools().then(() => notify('Full TeX Live is ready.')).catch(report);
    if (state.phase === 'error') notify('Full TeX Live download stopped. See Build settings.');
  });
  await refreshTools();
  await changeProject(() => api.example());
  paintFullTex(await api.fullTexStatus());
  await api.offerFullTex();
}
start().catch(report);
