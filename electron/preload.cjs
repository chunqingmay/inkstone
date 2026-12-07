const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('desktop', {
  open: () => ipcRenderer.invoke('open-file'),
  save: (doc, saveAs) => ipcRenderer.invoke('save-file', doc, saveAs),
  pdf: name => ipcRenderer.invoke('export-pdf', name),
  html: (name, html) => ipcRenderer.invoke('export-html', name, html),
  title: (name, dirty) => ipcRenderer.invoke('set-title', name, dirty),
  onAction: handler => ipcRenderer.on('action', (_event, action) => handler(action))
});
