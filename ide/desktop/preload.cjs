const { contextBridge, ipcRenderer } = require('electron');

const invoke = (name, ...args) => ipcRenderer.invoke('draftroom:' + name, ...args);
contextBridge.exposeInMainWorld('draftroom', {
  example: () => invoke('example'),
  open: () => invoke('open'),
  newProject: name => invoke('new', name),
  appearance: () => invoke('appearance'),
  setAppearance: source => invoke('set-appearance', source),
  tools: () => invoke('tools'),
  read: file => invoke('read', file),
  save: (file, text, expected) => invoke('save', file, text, expected),
  createFile: file => invoke('create-file', file),
  openAsset: file => invoke('open-asset', file),
  build: (file, engine) => invoke('build', file, engine),
  forward: (file, line, column) => invoke('forward', file, line, column),
  inverse: (page, x, y) => invoke('inverse', page, x, y),
  exportPdf: () => invoke('export')
});
