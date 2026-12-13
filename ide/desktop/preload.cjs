const { contextBridge, ipcRenderer } = require('electron');

const invoke = (name, ...args) => ipcRenderer.invoke('draftroom:' + name, ...args);
contextBridge.exposeInMainWorld('draftroom', {
  platform: process.platform,
  example: () => invoke('example'),
  open: () => invoke('open'),
  newProject: name => invoke('new', name),
  appearance: () => invoke('appearance'),
  setAppearance: source => invoke('set-appearance', source),
  tools: () => invoke('tools'),
  fullTexStatus: () => invoke('full-tex-status'),
  offerFullTex: () => invoke('offer-full-tex'),
  startFullTex: () => invoke('start-full-tex'),
  cancelFullTex: () => invoke('cancel-full-tex'),
  onFullTexState: listener => {
    ipcRenderer.on('draftroom:full-tex-state', (_event, state) => listener(state));
  },
  read: file => invoke('read', file),
  save: (file, text, expected) => invoke('save', file, text, expected),
  createFile: file => invoke('create-file', file),
  refreshProject: () => invoke('refresh-project'),
  gitStatus: () => invoke('git-status'),
  gitDiff: (area, path) => invoke('git-diff', area, path),
  gitUpdate: (action, data) => invoke('git-update', action, data),
  openAsset: file => invoke('open-asset', file),
  build: (file, engine) => invoke('build', file, engine),
  forward: (file, line, column) => invoke('forward', file, line, column),
  inverse: (page, x, y) => invoke('inverse', page, x, y),
  exportPdf: () => invoke('export')
});
