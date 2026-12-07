const { app, BrowserWindow, Menu, dialog, ipcMain, shell } = require('electron');
const fs = require('node:fs/promises');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { saveWithConflictCheck, digest } = require('./files.cjs');
let win;
const knownFiles = new Map();
app.setName('墨页');
const request = action => win?.webContents.send('action', action);
function allowedSender(event) {
  if (event.sender !== win?.webContents || event.senderFrame !== win.webContents.mainFrame) throw new Error('无效窗口');
}
function register(name, handler) {
  ipcMain.handle(name, async (event, ...args) => {
    allowedSender(event);
    try { return await handler(...args); }
    catch (error) { return { error: error.message }; }
  });
}
function markdownText(value) {
  if (typeof value !== 'string' || Buffer.byteLength(value) > 8 * 1024 * 1024) throw new Error('文档过大，最多支持 8 MB 文本');
  return value;
}
register('open-file', async () => {
  const choice = await dialog.showOpenDialog(win, { title: '打开 Markdown', properties: ['openFile'], filters: [{ name: 'Markdown 与文本', extensions: ['md', 'markdown', 'mdown', 'txt'] }] });
  if (choice.canceled) return null;
  const filePath = choice.filePaths[0];
  if ((await fs.stat(filePath)).size > 8 * 1024 * 1024) throw new Error('文档超过 8 MB，暂不支持打开');
  const content = await fs.readFile(filePath, 'utf8');
  knownFiles.set(filePath, digest(content));
  return { path: filePath, content, name: path.basename(filePath) };
});
register('save-file', async (doc, saveAs = false) => {
  const content = markdownText(doc.content);
  let target = doc.path && knownFiles.has(doc.path) && !saveAs ? doc.path : null;
  let expectedDigest = target && typeof doc.saved === 'string' ? digest(markdownText(doc.saved)) : null;
  if (!target) {
    const choice = await dialog.showSaveDialog(win, { title: '保存 Markdown', defaultPath: (doc.name || '未命名').replace(/[<>:"/\\|?*]/g, '_').replace(/\.(md|markdown|txt)$/i, '') + '.md', filters: [{ name: 'Markdown', extensions: ['md'] }] });
    if (choice.canceled) return null;
    target = choice.filePath;
    // A save dialog authorizes the selected file and handles existing-file confirmation.
    expectedDigest = await fs.readFile(target, 'utf8').then(digest).catch(e => e.code === 'ENOENT' ? null : Promise.reject(e));
    knownFiles.set(target, expectedDigest);
  }
  let result = await saveWithConflictCheck(target, content, expectedDigest);
  if (result.conflict) {
    const choice = await dialog.showMessageBox(win, { type: 'warning', title: '文件已被其他程序修改', message: '磁盘文件与上次读取的内容不同。', detail: '覆盖会替换其他程序保存的内容。也可以取消后另存为。', buttons: ['取消', '覆盖磁盘文件'], defaultId: 0, cancelId: 0 });
    if (choice.response !== 1) return null;
    result = await saveWithConflictCheck(target, content, result.actualDigest);
    if (result.conflict) throw new Error('文件再次发生变化，请稍后另存为');
  }
  knownFiles.set(target, result.digest);
  return { path: target, name: path.basename(target) };
});
register('export-pdf', async name => {
  const choice = await dialog.showSaveDialog(win, { title: '导出 PDF', defaultPath: String(name || '文档').replace(/[<>:"/\\|?*]/g, '_') + '.pdf', filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (choice.canceled) return null;
  const data = await win.webContents.printToPDF({ printBackground: true, pageSize: 'A4', margins: { top: 0.5, bottom: 0.5, left: 0.55, right: 0.55 }, preferCSSPageSize: true });
  await fs.writeFile(choice.filePath, data);
  return { path: choice.filePath };
});
register('export-html', async (name, html) => {
  if (typeof html !== 'string' || html.length > 16 * 1024 * 1024) throw new Error('导出内容过大');
  const choice = await dialog.showSaveDialog(win, { title: '导出 HTML', defaultPath: String(name || '文档').replace(/[<>:"/\\|?*]/g, '_') + '.html', filters: [{ name: 'HTML', extensions: ['html'] }] });
  if (choice.canceled) return null;
  await fs.writeFile(choice.filePath, html, 'utf8');
  return { path: choice.filePath };
});
register('set-title', (title, dirty) => {
  win.setTitle(`${dirty ? '● ' : ''}${String(title).slice(0, 180)} — 墨页`);
  return true;
});
const menuTemplate = [
  { label: '文件', submenu: [
    { label: '新建文档', accelerator: 'CmdOrCtrl+N', click: () => request('new') },
    { label: '打开…', accelerator: 'CmdOrCtrl+O', click: () => request('open') },
    { type: 'separator' },
    { label: '保存', accelerator: 'CmdOrCtrl+S', click: () => request('save') },
    { label: '另存为…', accelerator: 'CmdOrCtrl+Shift+S', click: () => request('saveAs') },
    { label: '导出 PDF…', click: () => request('pdf') },
    { label: '导出 HTML…', click: () => request('html') },
    { type: 'separator' }, { role: 'quit', label: '退出' }
  ] },
  { label: '编辑', submenu: [{ role: 'undo', label: '撤销' }, { role: 'redo', label: '重做' }, { type: 'separator' }, { role: 'cut', label: '剪切' }, { role: 'copy', label: '复制' }, { role: 'paste', label: '粘贴' }, { role: 'selectAll', label: '全选' }, { label: '查找', accelerator: 'CmdOrCtrl+F', click: () => request('find') }] },
  { label: '视图', submenu: [{ label: '源码模式', accelerator: 'CmdOrCtrl+/', click: () => request('source') }, { label: '专注模式', accelerator: 'F8', click: () => request('focus') }, { role: 'togglefullscreen', label: '全屏' }, { role: 'resetZoom', label: '实际大小' }, { role: 'zoomIn', label: '放大' }, { role: 'zoomOut', label: '缩小' }] }
];
app.whenReady().then(async () => {
  win = new BrowserWindow({ width: 1320, height: 900, minWidth: 760, minHeight: 540, backgroundColor: '#f7f6f2', autoHideMenuBar: true, webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, nodeIntegration: false, sandbox: true } });
  Menu.setApplicationMenu(Menu.buildFromTemplate(menuTemplate));
  win.webContents.setWindowOpenHandler(({ url }) => { if (/^https?:\/\//i.test(url)) shell.openExternal(url); return { action: 'deny' }; });
  const entry = pathToFileURL(path.join(__dirname, '../dist/index.html')).href;
  win.webContents.on('will-navigate', (event, url) => { if (url.split('#')[0] !== entry) { event.preventDefault(); if (/^https?:\/\//i.test(url)) shell.openExternal(url); } });
  await win.loadURL(entry);
});
app.on('window-all-closed', () => app.quit());
