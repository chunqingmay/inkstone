import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { Markdown } from '@tiptap/markdown';
import { TableKit } from '@tiptap/extension-table';
import TaskList from '@tiptap/extension-task-list';
import TaskItem from '@tiptap/extension-task-item';
import Image from '@tiptap/extension-image';
import Placeholder from '@tiptap/extension-placeholder';
import CodeBlockLowlight from '@tiptap/extension-code-block-lowlight';
import { common, createLowlight } from 'lowlight';
import { createIcons, BookOpen, FileText, Plus, FolderOpen, Search as SearchIcon, PanelLeftClose, PanelLeftOpen, ChevronDown, ChevronRight, Heading1, Heading2, Bold, Italic, List, ListOrdered, ListTodo, Quote, Code, Table, Undo2, Redo2, Download, Sun, Moon, Focus, Check, X, MoreHorizontal, ArrowUp, ArrowDown, ImagePlus, Link, Save, FileCode2, Columns2, CircleHelp, PencilLine } from './icons';
import { Search, searchKey } from './search';
import './style.css';

const icons = { BookOpen, FileText, Plus, FolderOpen, Search: SearchIcon, PanelLeftClose, PanelLeftOpen, ChevronDown, ChevronRight, Heading1, Heading2, Bold, Italic, List, ListOrdered, ListTodo, Quote, Code, Table, Undo2, Redo2, Download, Sun, Moon, Focus, Check, X, MoreHorizontal, ArrowUp, ArrowDown, ImagePlus, Link, Save, FileCode2, Columns2, CircleHelp, PencilLine };
const icon = name => `<i data-lucide="${name}"></i>`;
const $ = selector => document.querySelector(selector);
const escape = value => String(value).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const STORAGE = 'inkstone.workspace.v1';
const welcome = `# 让想法，落在纸上

一张白纸，一点灵感。欢迎来到 **墨页**，你的本地 Markdown 写作空间。

这里没有复杂的排版按钮。只要开始写，文字就会自然地呈现。

## 从这一行开始

试着修改这份文档，或点击左上角的 **新建文档**。输入 Markdown 标记，按下空格，就能看见排版发生。

- 输入 \`#\` + 空格，开始一个标题
- 输入 \`-\` + 空格，记下一条想法
- 用 **加粗** 和 *斜体*，为文字增添一点层次
- 按 \`Ctrl + /\`，随时切换到源码模式

> 写作不是把已经想好的东西记下来，\n> 而是在写的过程中，让想法逐渐清晰。

## 给灵感留一个位置

墨页会在本机自动保留草稿。重要的文档，记得用 **Ctrl + S** 保存为 Markdown 文件。

### 一个小小的计划

- [x] 找一个安静的写作角落
- [x] 写下第一个标题
- [ ] 把脑海里的想法，变成一段文字

### 文字，也可以很有条理

| 你想做什么 | 试试这个 |
| --- | --- |
| 查看文档结构 | 左侧「大纲」 |
| 安静地写一会儿 | F8 专注模式 |
| 分享一份排版好的文档 | 右上角「导出」 |

## 为代码留白

\`\`\`javascript
const idea = '从一行文字开始';
function write(thought) {
  return thought.trim();
}
console.log(write(idea));
\`\`\`

---

不必等一切准备好。**现在，就开始写吧。**
`;
let storageError = false;
let stored;
try { stored = JSON.parse(localStorage.getItem(STORAGE) || 'null'); } catch { storageError = true; }
const validDoc = doc => doc && typeof doc.id === 'string' && typeof doc.content === 'string' && typeof doc.name === 'string';
let docs = Array.isArray(stored?.docs) ? stored.docs.filter(validDoc) : [];
if (!docs.length) docs = [{ id: crypto.randomUUID(), name: '写作，从这里开始.md', path: null, content: welcome, saved: welcome, updated: Date.now() }];
let activeId = docs.some(d => d.id === stored?.activeId) ? stored.activeId : docs[0].id;
let sourceMode = false, focusMode = false, sidebarHidden = false, tab = 'outline', hydrating = false, persistTimer, toastTimer, searchIndex = -1;
let theme = stored?.theme === 'dark' ? 'dark' : 'light';
const current = () => docs.find(d => d.id === activeId);
const titleOf = doc => doc.name.replace(/\.(md|markdown|mdown|txt)$/i, '');
const btn = (action, name, title, text = '') => `<button type="button" data-action="${action}" title="${title}" aria-label="${title}" class="${text ? 'text-button' : 'icon-button'}">${icon(name)}${text ? `<span>${text}</span>` : ''}</button>`;

$('#app').innerHTML = `
<aside class="sidebar" aria-label="文档导航">
  <div class="brand"><div class="brand-mark">${icon('BookOpen')}</div><span>墨页<span class="brand-en">INKSTONE</span></span>${btn('sidebar','PanelLeftClose','收起侧栏')}</div>
  <button class="new-document" data-action="new">${icon('Plus')}<span>新建文档</span><kbd>Ctrl N</kbd></button>
  <button class="open-document" data-action="open">${icon('FolderOpen')}<span>打开本地文件</span><kbd>Ctrl O</kbd></button>
  <div class="sidebar-tabs" role="tablist"><button id="outline-tab" class="active" role="tab" aria-selected="true" data-tab="outline">大纲</button><button id="files-tab" role="tab" aria-selected="false" data-tab="files">文档</button></div>
  <nav id="outline" aria-label="文档大纲"></nav><div id="document-list" hidden></div>
  <div class="sidebar-bottom"><div class="local-note"><span class="live-dot"></span> 本地写作，安心留存</div><div class="sidebar-bottom-actions">${btn('theme','Moon','切换深浅主题')}<span id="theme-label">浅色主题</span>${btn('help','CircleHelp','快捷键与使用说明')}</div></div>
</aside>
<main class="workspace">
  <header class="topbar"><div class="document-breadcrumb">${btn('sidebar','PanelLeftOpen','展开侧栏')}<span class="workspace-label">我的文档</span>${icon('ChevronRight')}<span id="document-name"></span><span id="dirty-indicator" title="尚未保存到文件"></span></div><div class="top-actions"><span id="save-status" class="save-status">${icon('Check')}草稿已恢复</span>${btn('find','Search','查找与替换 (Ctrl+F)')}${btn('focus','Focus','专注模式 (F8)')}<div class="export-wrapper">${btn('export','Download','导出文档','导出')}<div id="export-menu" class="popover" hidden><button data-action="save">${icon('Save')}保存 Markdown <kbd>Ctrl S</kbd></button><button data-action="saveAs">${icon('FileText')}另存为 Markdown</button><button data-action="html">${icon('FileCode2')}导出 HTML</button><button data-action="pdf">${icon('Download')}导出 PDF</button></div></div></div></header>
  <div class="editor-bar"><div class="format-tools" aria-label="文本格式">${btn('h1','Heading1','一级标题')}${btn('h2','Heading2','二级标题')}<span class="tool-divider"></span>${btn('bold','Bold','加粗 (Ctrl+B)')}${btn('italic','Italic','斜体 (Ctrl+I)')}${btn('link','Link','插入链接')}<span class="tool-divider"></span>${btn('bullet','List','无序列表')}${btn('ordered','ListOrdered','有序列表')}${btn('task','ListTodo','任务列表')}${btn('quote','Quote','引用')}${btn('code','Code','代码块')}${btn('table','Table','插入表格')}${btn('image','ImagePlus','插入图片')}<span class="tool-divider"></span>${btn('undo','Undo2','撤销')}${btn('redo','Redo2','重做')}</div><button id="source-toggle" data-action="source" class="mode-button" aria-pressed="false">${icon('Code')}<span>源码</span><kbd>Ctrl /</kbd></button></div>
  <section id="find-panel" aria-label="查找和替换" hidden><div class="find-row"><label>${icon('Search')}<input id="find-input" placeholder="查找文档内容" aria-label="查找内容"></label><span id="find-count">0 / 0</span>${btn('findPrev','ArrowUp','上一处')}${btn('findNext','ArrowDown','下一处')}${btn('closeFind','X','关闭查找')}</div><div class="find-row"><label><input id="replace-input" placeholder="替换为…" aria-label="替换内容"></label><button data-action="replace">替换</button><button data-action="replaceAll">全部替换</button></div></section>
  <div class="writing-scroll"><div class="paper"><div class="document-eyebrow"><span id="document-type">MARKDOWN / 随心记录</span><span id="document-date"></span></div><div id="editor" aria-label="可视化 Markdown 编辑器"></div><textarea id="source" aria-label="Markdown 源码" spellcheck="false" hidden></textarea><div class="page-end"><span></span><i>把下一页，留给下一个想法。</i><span></span></div></div></div>
  <footer class="statusbar"><div><span class="live-dot"></span><span id="footer-save">草稿保存在本机</span><span class="status-separator">/</span><span id="mode-label">即时排版</span></div><div><span id="word-count"></span><span id="read-time"></span><span class="status-separator">/</span><span>UTF-8</span><span>Markdown</span></div></footer>
</main>
<button id="exit-focus" data-action="focus" hidden>${icon('Focus')}退出专注 <kbd>F8</kbd></button>
<div id="toast" role="status" aria-live="polite"></div>
<dialog id="input-dialog"><form method="dialog"><div class="dialog-eyebrow">INKSTONE</div><h2 id="dialog-title"></h2><p id="dialog-description"></p><label id="dialog-field-label" for="dialog-input"></label><input id="dialog-input" autocomplete="off"><div class="dialog-actions"><button value="cancel" class="secondary">取消</button><button value="confirm" class="primary">确定</button></div></form></dialog>
<dialog id="help-dialog"><div class="dialog-eyebrow">给写作者的一点提示</div><h2>让文字自然发生</h2><p>输入 Markdown 标记后按空格，即刻排版。所有文档均保存在本机，草稿会自动恢复。</p><div class="shortcut-list"><span>新建文档</span><kbd>Ctrl N</kbd><span>打开 / 保存</span><kbd>Ctrl O / S</kbd><span>源码模式</span><kbd>Ctrl /</kbd><span>查找与替换</span><kbd>Ctrl F</kbd><span>专注模式</span><kbd>F8</kbd><span>撤销 / 重做</span><kbd>Ctrl Z / Shift Z</kbd></div><p class="help-footnote">草稿恢复不等于文件已保存。源码与可视化互转可能规范化 Markdown 格式；未支持的语法请保留在源码模式编辑。</p><button class="primary" data-action="closeHelp">开始写作</button></dialog>
<input type="file" id="file-input" accept=".md,.markdown,.mdown,.txt,text/plain,text/markdown" hidden>
`;

let editor;
editor = new Editor({
  element: $('#editor'),
  extensions: [StarterKit.configure({ codeBlock: false, link: { openOnClick: false, autolink: true } }), Markdown, TableKit.configure({ table: { resizable: true } }), TaskList, TaskItem.configure({ nested: true, HTMLAttributes: { 'data-type': 'taskItem' } }), Image.configure({ allowBase64: true }), Placeholder.configure({ placeholder: '从一个标题，或一个想法开始…' }), CodeBlockLowlight.configure({ lowlight: createLowlight(common) }), Search],
  content: current().content, contentType: 'markdown',
  editorProps: { attributes: { class: 'prose', spellcheck: 'false', 'aria-label': '文档正文', role: 'textbox', 'aria-multiline': 'true' } },
  onUpdate() {
    if (hydrating || sourceMode) return;
    current().content = editor.getMarkdown();
    changed();
  },
  onSelectionUpdate() { updateTools(); }
});
function refreshIcons() { createIcons({ icons, attrs: { 'stroke-width': 1.65 } }); }
function toast(message) { $('#toast').textContent = message; $('#toast').classList.add('visible'); clearTimeout(toastTimer); toastTimer = setTimeout(() => $('#toast').classList.remove('visible'), 3500); }
function persist() {
  clearTimeout(persistTimer);
  try {
    localStorage.setItem(STORAGE, JSON.stringify({ docs, activeId, theme }));
    $('#save-status').innerHTML = `${icon('Check')}草稿已恢复保护`;
    $('#footer-save').textContent = current().path ? (current().content === current().saved ? '已保存到文件 · 草稿已保护' : '文件有未保存修改 · 草稿已保护') : '草稿保存在本机';
    storageError = false;
  } catch {
    storageError = true;
    $('#save-status').textContent = '草稿存储空间不足';
    $('#footer-save').textContent = '请立即保存到文件，当前草稿未备份';
    toast('本机草稿存储不可用，请用 Ctrl+S 保存文件。');
  }
  refreshIcons();
}
function changed() {
  current().updated = Date.now();
  updateMeta(); renderOutline();
  if (!$('#find-panel').hidden) updateSearch(false);
  $('#save-status').textContent = '正在保护草稿…';
  clearTimeout(persistTimer); persistTimer = setTimeout(persist, 180);
}
function updateMeta() {
  const doc = current();
  $('#document-name').textContent = titleOf(doc);
  const dirty = doc.path && doc.saved !== doc.content;
  $('#dirty-indicator').classList.toggle('dirty', !!dirty);
  document.title = `${dirty ? '● ' : ''}${titleOf(doc)} — 墨页`;
  window.desktop?.title(titleOf(doc), !!dirty);
  $('#document-date').textContent = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric' }).format(doc.updated || Date.now());
  const plain = sourceMode ? doc.content.replace(/[#*`>\[\]()-]/g, '') : editor.getText();
  const words = (plain.match(/[\u3400-\u9fff]|[a-zA-Z0-9]+(?:['’-][a-zA-Z0-9]+)*/g) || []).length;
  $('#word-count').textContent = `${words.toLocaleString()} 字词`;
  $('#read-time').textContent = `约 ${Math.max(1, Math.ceil(words / 350))} 分钟阅读`;
  updateTools();
}
function updateTools() {
  if (!editor) return;
  const active = { h1: editor.isActive('heading', { level: 1 }), h2: editor.isActive('heading', { level: 2 }), bold: editor.isActive('bold'), italic: editor.isActive('italic'), bullet: editor.isActive('bulletList'), ordered: editor.isActive('orderedList'), task: editor.isActive('taskList'), quote: editor.isActive('blockquote'), code: editor.isActive('codeBlock') };
  for (const [action, value] of Object.entries(active)) {
    const button = $(`[data-action="${action}"]`);
    button.classList.toggle('active', value && !sourceMode);
    button.setAttribute('aria-pressed', String(value && !sourceMode));
  }
  $('.format-tools').classList.toggle('source-disabled', sourceMode);
}
function renderOutline() {
  const headings = [];
  if (sourceMode) {
    let fence = null;
    current().content.split('\n').forEach((line, index) => {
      const marker = /^\s*(`{3,}|~{3,})/.exec(line);
      if (marker) { if (!fence) fence = marker[1][0]; else if (fence === marker[1][0]) fence = null; return; }
      const match = !fence && /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(line);
      if (match) headings.push({ level: match[1].length, text: match[2], pos: index });
    });
  } else editor.state.doc.descendants((node, pos) => { if (node.type.name === 'heading') headings.push({ level: node.attrs.level, text: node.textContent, pos }); });
  $('#outline').innerHTML = headings.length ? `<div class="nav-caption">在这一页 <span>${headings.length}</span></div>` + headings.map((h, i) => `<button class="outline-item ${i === 0 ? 'selected' : ''}" data-position="${h.pos}" style="--level:${h.level}" title="${escape(h.text)}"><span class="outline-bullet"></span><span>${escape(h.text || '无标题')}</span></button>`).join('') : '<div class="empty-state">写下一个标题，<br>让想法有迹可循。</div>';
}
function renderDocuments() {
  $('#document-list').innerHTML = '<div class="nav-caption">本机草稿 <span>' + docs.length + '</span></div>' + docs.map(doc => `<div class="document-row ${doc.id === activeId ? 'selected' : ''}"><button class="document-entry" data-doc="${escape(doc.id)}">${icon('FileText')}<span>${escape(titleOf(doc))}<small>${doc.path ? '本地文件' : '未导出的草稿'}${doc.path && doc.saved !== doc.content ? ' · 已修改' : ''}</small></span></button><button class="close-document" data-close-doc="${escape(doc.id)}" title="移除此草稿" aria-label="移除此草稿">${icon('X')}</button></div>`).join('');
  refreshIcons();
}
function selectDoc(id) {
  activeId = id;
  hydrating = true;
  editor.commands.setContent(current().content, { contentType: 'markdown', emitUpdate: false });
  hydrating = false;
  $('#source').value = current().content;
  $('.writing-scroll').scrollTop = 0;
  updateMeta(); renderOutline(); renderDocuments(); persist();
  if (!$('#find-panel').hidden) updateSearch(false);
}
async function ask(title, description, label, initial = '') {
  $('#dialog-title').textContent = title; $('#dialog-description').textContent = description;
  $('#dialog-field-label').textContent = label; $('#dialog-input').value = initial;
  $('#input-dialog').showModal(); $('#dialog-input').focus(); $('#dialog-input').select();
  return new Promise(resolve => $('#input-dialog').addEventListener('close', () => resolve($('#input-dialog').returnValue === 'confirm' ? $('#dialog-input').value.trim() : null), { once: true }));
}
function toggleSource(force) {
  const next = typeof force === 'boolean' ? force : !sourceMode;
  if (next === sourceMode) return;
  if (next) $('#source').value = current().content;
  else {
    hydrating = true;
    editor.commands.setContent(current().content, { contentType: 'markdown', emitUpdate: false });
    hydrating = false;
  }
  sourceMode = next;
  $('#source').hidden = !sourceMode; $('#editor').hidden = sourceMode;
  $('#source-toggle').classList.toggle('active', sourceMode);
  $('#source-toggle').setAttribute('aria-pressed', String(sourceMode));
  $('#document-type').textContent = sourceMode ? 'MARKDOWN / 源码编辑' : 'MARKDOWN / 随心记录';
  $('#mode-label').textContent = sourceMode ? '源码模式' : '即时排版';
  updateMeta(); renderOutline(); updateSearch(false);
  if (sourceMode) $('#source').focus(); else editor.commands.focus();
}
function sourceMatches() {
  const query = $('#find-input').value.toLocaleLowerCase(), text = current().content.toLocaleLowerCase(), matches = [];
  if (!query) return matches;
  let from = 0;
  while ((from = text.indexOf(query, from)) >= 0 && matches.length < 4000) { matches.push({ from, to: from + query.length }); from += query.length; }
  return matches;
}
function updateSearch(reset = true) {
  editor.view.dispatch(editor.state.tr.setMeta(searchKey, $('#find-panel').hidden || sourceMode ? '' : $('#find-input').value));
  if (reset) searchIndex = -1;
  const matches = sourceMode ? sourceMatches() : searchKey.getState(editor.state).matches;
  if (searchIndex >= matches.length) searchIndex = matches.length - 1;
  $('#find-count').textContent = `${matches.length ? Math.max(0, searchIndex + 1) : 0} / ${matches.length}${matches.length === 4000 ? '+' : ''}`;
  return matches;
}
function findNext(direction = 1) {
  const matches = updateSearch(false);
  if (!matches.length) return;
  searchIndex = (searchIndex + direction + matches.length) % matches.length;
  const match = matches[searchIndex];
  if (sourceMode) { $('#source').focus(); $('#source').setSelectionRange(match.from, match.to); }
  else {
    editor.commands.setTextSelection(match);
    const dom = editor.view.domAtPos(match.from).node;
    (dom.nodeType === 1 ? dom : dom.parentElement)?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }
  $('#find-count').textContent = `${searchIndex + 1} / ${matches.length}`;
}
function replace(all = false) {
  const matches = updateSearch(false);
  if (!matches.length) return;
  if (!all && searchIndex < 0) searchIndex = 0;
  const selected = all ? matches : [matches[searchIndex]], value = $('#replace-input').value;
  if (sourceMode) {
    let content = current().content;
    [...selected].reverse().forEach(m => { content = content.slice(0, m.from) + value + content.slice(m.to); });
    current().content = content; $('#source').value = content; changed();
  } else {
    let tr = editor.state.tr;
    [...selected].reverse().forEach(m => { tr = tr.insertText(value, m.from, m.to); });
    editor.view.dispatch(tr);
  }
  updateSearch(); toast(`已替换 ${selected.length} 处`);
}
function download(content, name, type) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  const a = document.createElement('a'); a.href = url; a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(url), 2000);
}
function acceptResult(result) {
  if (result?.error) { toast(result.error); return false; }
  return !!result;
}
async function save(saveAs = false) {
  const doc = current(), snapshot = doc.content;
  if (!window.desktop) {
    download(snapshot, doc.name.endsWith('.md') ? doc.name : titleOf(doc) + '.md', 'text/markdown;charset=utf-8');
    toast('已下载 Markdown 文件'); return;
  }
  const result = await window.desktop.save({ path: doc.path, name: doc.name, content: snapshot, saved: doc.saved }, saveAs);
  if (!acceptResult(result)) return;
  Object.assign(doc, { path: result.path, name: result.name, saved: snapshot });
  updateMeta(); renderDocuments(); persist(); toast('已保存 Markdown 文件');
}
async function open() {
  if (!window.desktop) return $('#file-input').click();
  const result = await window.desktop.open();
  if (!acceptResult(result)) return;
  const existing = docs.find(d => d.path === result.path);
  if (existing) { selectDoc(existing.id); toast('已切换到已打开的文档；保留当前草稿'); return; }
  const doc = { id: crypto.randomUUID(), name: result.name, path: result.path, content: result.content, saved: result.content, updated: Date.now() };
  docs.push(doc); selectDoc(doc.id);
}
const exportCSS = `body{max-width:780px;margin:60px auto;padding:0 30px;font:17px/1.85 Georgia,'Microsoft YaHei',serif;color:#27352f}h1,h2,h3{line-height:1.4}h1{font-size:2.4em}h2{margin-top:2em;border-bottom:1px solid #ddd;padding-bottom:.4em}a{color:#34705b}pre{background:#f3f4f1;padding:20px;overflow:auto}code{font-family:Consolas,monospace}blockquote{border-left:3px solid #7b9c89;margin-left:0;padding-left:20px;color:#66756c}table{border-collapse:collapse;width:100%}td,th{border:1px solid #d6ddd7;padding:8px}img{max-width:100%}ul[data-type=taskList]{list-style:none;padding-left:0}li[data-type=taskItem]{display:flex;gap:8px}li[data-type=taskItem]>div{flex:1}@media print{body{margin:0;max-width:none}}`;
async function exportDocument(type) {
  // Render current source without rewriting its canonical text.
  if (sourceMode) toggleSource(false);
  const name = titleOf(current());
  if (type === 'html') {
    const html = `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${escape(name)}</title><style>${exportCSS}</style></head><body>${editor.getHTML()}</body></html>`;
    if (window.desktop) { if (acceptResult(await window.desktop.html(name, html))) toast('HTML 已导出'); }
    else { download(html, name + '.html', 'text/html;charset=utf-8'); toast('HTML 已下载'); }
  } else {
    if (window.desktop) { if (acceptResult(await window.desktop.pdf(name))) toast('PDF 已导出'); }
    else window.print();
  }
}
const actions = {
  async new() {
    const name = await ask('给新的一页起个名字', '从一个标题，开始一段新的记录。', '文档名称', '未命名文档');
    if (name === null) return;
    const clean = name || '未命名文档';
    const doc = { id: crypto.randomUUID(), name: clean.replace(/\.md$/i, '') + '.md', path: null, content: '', saved: '', updated: Date.now() };
    docs.push(doc); selectDoc(doc.id); if (sourceMode) $('#source').focus(); else editor.commands.focus();
  }, open, save: () => save(), saveAs: () => save(true), pdf: () => exportDocument('pdf'), html: () => exportDocument('html'),
  source: toggleSource,
  sidebar() { sidebarHidden = !sidebarHidden; document.body.classList.toggle('sidebar-hidden', sidebarHidden); },
  focus() { focusMode = !focusMode; document.body.classList.toggle('focus-mode', focusMode); $('#exit-focus').hidden = !focusMode; if (!sourceMode) editor.commands.focus(); },
  theme() { theme = theme === 'light' ? 'dark' : 'light'; applyTheme(); persist(); },
  export() { $('#export-menu').hidden = !$('#export-menu').hidden; },
  find() { $('#find-panel').hidden = false; $('#find-input').focus(); $('#find-input').select(); updateSearch(); },
  closeFind() { $('#find-panel').hidden = true; updateSearch(); },
  findNext: () => findNext(), findPrev: () => findNext(-1), replace: () => replace(), replaceAll: () => replace(true),
  help() { $('#help-dialog').showModal(); }, closeHelp() { $('#help-dialog').close(); },
  h1: () => editor.chain().focus().toggleHeading({ level: 1 }).run(), h2: () => editor.chain().focus().toggleHeading({ level: 2 }).run(),
  bold: () => editor.chain().focus().toggleBold().run(), italic: () => editor.chain().focus().toggleItalic().run(),
  bullet: () => editor.chain().focus().toggleBulletList().run(), ordered: () => editor.chain().focus().toggleOrderedList().run(), task: () => editor.chain().focus().toggleTaskList().run(),
  quote: () => editor.chain().focus().toggleBlockquote().run(), code: () => editor.chain().focus().toggleCodeBlock().run(),
  table: () => editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
  undo: () => sourceMode ? document.execCommand('undo') : editor.chain().focus().undo().run(), redo: () => sourceMode ? document.execCommand('redo') : editor.chain().focus().redo().run(),
  async link() {
    const url = await ask('插入链接', '为文字连接更多可能。留空可移除当前链接。', '链接地址', editor.getAttributes('link').href || 'https://');
    if (url === null) return;
    if (!url) editor.chain().focus().extendMarkRange('link').unsetLink().run();
    else if (/^(https?:\/\/|mailto:|#)/i.test(url)) {
      if (editor.state.selection.empty) editor.chain().focus().insertContent({ type: 'text', text: url, marks: [{ type: 'link', attrs: { href: url } }] }).run();
      else editor.chain().focus().setLink({ href: url }).run();
    } else toast('请输入 http、https、mailto 链接或 #锚点');
  },
  async image() {
    const url = await ask('插入图片', '输入图片地址。联网图片需要网络连接才能显示。', '图片 URL', 'https://');
    if (url === null) return;
    if (/^https?:\/\//i.test(url)) editor.chain().focus().setImage({ src: url }).run();
    else toast('请输入 http 或 https 图片地址');
  }
};
function applyTheme() {
  document.documentElement.dataset.theme = theme;
  $('#theme-label').textContent = theme === 'dark' ? '深色主题' : '浅色主题';
  const button = $('[data-action="theme"]'); button.innerHTML = icon(theme === 'dark' ? 'Sun' : 'Moon'); refreshIcons();
}
document.addEventListener('click', async event => {
  const action = event.target.closest('[data-action]')?.dataset.action;
  if (action) {
    if (sourceMode && event.target.closest('.format-tools') && !['undo','redo'].includes(action)) { toast('请切换到即时排版模式后使用格式工具'); return; }
    if (action !== 'export') $('#export-menu').hidden = true;
    try { await actions[action]?.(); } catch (error) { console.error(error); toast(`操作失败：${error.message}`); }
  } else if (!event.target.closest('.export-wrapper')) $('#export-menu').hidden = true;
  const tabButton = event.target.closest('[data-tab]');
  if (tabButton) {
    tab = tabButton.dataset.tab;
    for (const button of document.querySelectorAll('[data-tab]')) { button.classList.toggle('active', button.dataset.tab === tab); button.setAttribute('aria-selected', String(button.dataset.tab === tab)); }
    $('#outline').hidden = tab !== 'outline'; $('#document-list').hidden = tab !== 'files'; renderDocuments();
  }
  const docButton = event.target.closest('[data-doc]');
  if (docButton) selectDoc(docButton.dataset.doc);
  const remove = event.target.closest('[data-close-doc]');
  if (remove) {
    const doc = docs.find(d => d.id === remove.dataset.closeDoc);
    if (!confirm(`从草稿列表移除「${titleOf(doc)}」？${!doc.path || doc.content !== doc.saved ? '\n它包含尚未保存到文件的内容，建议先取消并保存。' : ''}\n磁盘上的文件不会删除。`)) return;
    if (docs.length === 1) { toast('请先新建另一份文档，再移除最后一份草稿'); return; }
    docs = docs.filter(d => d !== doc); selectDoc(activeId === doc.id ? docs[0].id : activeId);
  }
  const heading = event.target.closest('[data-position]');
  if (heading) {
    for (const button of document.querySelectorAll('.outline-item')) button.classList.toggle('selected', button === heading);
    const pos = +heading.dataset.position;
    if (sourceMode) {
      const offset = current().content.split('\n').slice(0, pos).reduce((n, line) => n + line.length + 1, 0);
      $('#source').focus(); $('#source').setSelectionRange(offset, offset); $('#source').scrollTop = pos * 27;
    } else {
      editor.commands.setTextSelection(pos + 1);
      editor.view.nodeDOM(pos)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  }
});
$('#source').addEventListener('input', () => { current().content = $('#source').value; changed(); });
$('#source').addEventListener('keydown', event => {
  if (event.key === 'Tab') { event.preventDefault(); const input = $('#source'); input.setRangeText('  ', input.selectionStart, input.selectionEnd, 'end'); current().content = input.value; changed(); }
});
$('#find-input').addEventListener('input', () => updateSearch());
$('#find-input').addEventListener('keydown', event => { if (event.key === 'Enter') { event.preventDefault(); findNext(event.shiftKey ? -1 : 1); } });
$('#file-input').addEventListener('change', async event => {
  const file = event.target.files[0];
  if (!file) return;
  if (file.size > 8 * 1024 * 1024) return toast('文档超过 8 MB');
  const content = await file.text(), doc = { id: crypto.randomUUID(), name: file.name, path: null, content, saved: content, updated: Date.now() };
  docs.push(doc); selectDoc(doc.id); event.target.value = '';
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape') { $('#export-menu').hidden = true; actions.closeFind(); if (focusMode) actions.focus(); }
  if (event.key === 'F8') { event.preventDefault(); actions.focus(); }
  if (window.desktop || (!event.ctrlKey && !event.metaKey) || event.altKey) return;
  const key = event.key.toLowerCase();
  const action = { s: event.shiftKey ? 'saveAs' : 'save', o: 'open', n: 'new', f: 'find', '/': 'source' }[key];
  if (action && !document.querySelector('dialog[open]')) { event.preventDefault(); actions[action](); }
});
window.addEventListener('beforeunload', event => { persist(); if (storageError) { event.preventDefault(); event.returnValue = ''; } });
window.desktop?.onAction(action => { if (!document.querySelector('dialog[open]')) Promise.resolve(actions[action]?.()).catch(e => toast(e.message)); });
applyTheme(); updateMeta(); renderOutline(); renderDocuments(); persist(); refreshIcons();
if (storageError) toast('无法读取之前的草稿，请及时保存文件。');
