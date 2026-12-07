const { test } = require('node:test');
const assert = require('node:assert/strict');
const { JSDOM } = require('jsdom');
test('Markdown survives visual edits with headings, inline marks, tables, tasks and code', async () => {
  const dom = new JSDOM('<!doctype html><div id="editor"></div>', { pretendToBeVisual: true });
  for (const key of ['window', 'document', 'DOMParser', 'Node', 'HTMLElement', 'Element', 'MutationObserver', 'getComputedStyle']) global[key] = typeof dom.window[key] === 'function' && key === 'getComputedStyle' ? dom.window[key].bind(dom.window) : dom.window[key];
  Object.defineProperty(global, 'navigator', { value: dom.window.navigator, configurable: true });
  global.requestAnimationFrame = dom.window.requestAnimationFrame.bind(dom.window);
  global.cancelAnimationFrame = dom.window.cancelAnimationFrame.bind(dom.window);
  const { Editor } = await import('@tiptap/core');
  const { default: StarterKit } = await import('@tiptap/starter-kit');
  const { Markdown } = await import('@tiptap/markdown');
  const { TableKit } = await import('@tiptap/extension-table');
  const { default: TaskList } = await import('@tiptap/extension-task-list');
  const { default: TaskItem } = await import('@tiptap/extension-task-item');
  const editor = new Editor({ element: document.querySelector('#editor'), extensions: [StarterKit, Markdown, TableKit, TaskList, TaskItem.configure({ nested: true, HTMLAttributes: { 'data-type': 'taskItem' } })], contentType: 'markdown', content: '# 中文标题\n\n**加粗** 和 *斜体*\n\n- [x] 完成\n- [ ] 待办\n\n| 列一 | 列二 |\n| --- | --- |\n| A | B |\n\n```js\nconst n = 1;\n```\n' });
  try {
    assert.equal(document.querySelector('h1').textContent, '中文标题');
    assert.ok(document.querySelector('strong'));
    assert.equal(document.querySelectorAll('table tr').length, 2);
    assert.equal(document.querySelectorAll('li[data-type="taskItem"]').length, 2);
    assert.equal(document.querySelectorAll('input[type="checkbox"]:checked').length, 1);
    const before = editor.getMarkdown();
    assert.match(before, /\[x\]/i);
    assert.match(before, /const n = 1/);
    editor.commands.insertContentAt(1, '新的');
    assert.match(editor.getMarkdown(), /^# 新的中文标题/);
    editor.commands.undo();
    assert.equal(editor.getMarkdown().trimEnd(), before.trimEnd());
    editor.commands.setContent(before, { contentType: 'markdown', emitUpdate: false });
    assert.equal(document.querySelector('h1').textContent, '中文标题');
    assert.equal(editor.getMarkdown().trimEnd(), before.trimEnd());
  } finally { editor.destroy(); dom.window.close(); }
});
