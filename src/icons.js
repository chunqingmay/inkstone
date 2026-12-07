export { default as PanelLeftOpen } from '../node_modules/lucide/dist/esm/icons/panel-left-open.js';
export { default as Columns2 } from '../node_modules/lucide/dist/esm/icons/columns-2.js';
export { default as BookOpen } from '../node_modules/lucide/dist/esm/icons/book-open.js';
export { default as PencilLine } from '../node_modules/lucide/dist/esm/icons/pencil-line.js';
export { default as Heading1 } from '../node_modules/lucide/dist/esm/icons/heading-1.js';
export { default as ArrowDown } from '../node_modules/lucide/dist/esm/icons/arrow-down.js';
export { default as PanelLeftClose } from '../node_modules/lucide/dist/esm/icons/panel-left-close.js';
export { default as Bold } from '../node_modules/lucide/dist/esm/icons/bold.js';
export { default as FileText } from '../node_modules/lucide/dist/esm/icons/file-text.js';
export { default as Search } from '../node_modules/lucide/dist/esm/icons/search.js';
export { default as Check } from '../node_modules/lucide/dist/esm/icons/check.js';
export { default as Download } from '../node_modules/lucide/dist/esm/icons/download.js';
export { default as X } from '../node_modules/lucide/dist/esm/icons/x.js';
export { default as FileCode2 } from '../node_modules/lucide/dist/esm/icons/file-code-2.js';
export { default as MoreHorizontal } from '../node_modules/lucide/dist/esm/icons/ellipsis.js';
export { default as ChevronDown } from '../node_modules/lucide/dist/esm/icons/chevron-down.js';
export { default as Save } from '../node_modules/lucide/dist/esm/icons/save.js';
export { default as Link } from '../node_modules/lucide/dist/esm/icons/link.js';
export { default as ArrowUp } from '../node_modules/lucide/dist/esm/icons/arrow-up.js';
export { default as Italic } from '../node_modules/lucide/dist/esm/icons/italic.js';
export { default as Undo2 } from '../node_modules/lucide/dist/esm/icons/undo-2.js';
export { default as ChevronRight } from '../node_modules/lucide/dist/esm/icons/chevron-right.js';
export { default as CircleHelp } from '../node_modules/lucide/dist/esm/icons/circle-help.js';
export { default as Moon } from '../node_modules/lucide/dist/esm/icons/moon.js';
export { default as Code } from '../node_modules/lucide/dist/esm/icons/code.js';
export { default as Plus } from '../node_modules/lucide/dist/esm/icons/plus.js';
export { default as FolderOpen } from '../node_modules/lucide/dist/esm/icons/folder-open.js';
export { default as Table } from '../node_modules/lucide/dist/esm/icons/table.js';
export { default as ImagePlus } from '../node_modules/lucide/dist/esm/icons/image-plus.js';
export { default as Redo2 } from '../node_modules/lucide/dist/esm/icons/redo-2.js';
export { default as Focus } from '../node_modules/lucide/dist/esm/icons/focus.js';
export { default as ListTodo } from '../node_modules/lucide/dist/esm/icons/list-todo.js';
export { default as List } from '../node_modules/lucide/dist/esm/icons/list.js';
export { default as Sun } from '../node_modules/lucide/dist/esm/icons/sun.js';
export { default as Quote } from '../node_modules/lucide/dist/esm/icons/quote.js';
export { default as ListOrdered } from '../node_modules/lucide/dist/esm/icons/list-ordered.js';
export { default as Heading2 } from '../node_modules/lucide/dist/esm/icons/heading-2.js';

import createElement from '../node_modules/lucide/dist/esm/createElement.js';
export function createIcons({ icons, attrs = {} }) {
  document.querySelectorAll('i[data-lucide]').forEach(element => {
    const definition = icons[element.dataset.lucide];
    if (!definition) return;
    const svg = createElement(definition);
    for (const [name, value] of Object.entries(attrs)) svg.setAttribute(name, value);
    svg.setAttribute('aria-hidden', 'true');
    element.replaceWith(svg);
  });
}
