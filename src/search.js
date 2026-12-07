import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
export const searchKey = new PluginKey('inkstone-search');
export function findMatches(doc, query) {
  const matches = [];
  if (!query) return matches;
  const needle = query.toLocaleLowerCase();
  doc.descendants((node, pos) => {
    if (!node.isTextblock || matches.length >= 4000) return;
    const text = node.textContent.toLocaleLowerCase();
    // Leaf inline objects occupy a position even though their text is empty.
    const positions = [];
    node.forEach((child, offset) => {
      if (child.isText) for (let i = 0; i < child.text.length; i++) positions.push(pos + 1 + offset + i);
    });
    let from = 0;
    while ((from = text.indexOf(needle, from)) !== -1 && matches.length < 4000) {
      const start = positions[from], end = positions[from + query.length - 1];
      if (start != null && end != null) matches.push({ from: start, to: end + 1 });
      from += Math.max(query.length, 1);
    }
    return false;
  });
  return matches;
}
export const Search = Extension.create({
  name: 'inkstoneSearch',
  addProseMirrorPlugins() {
    return [new Plugin({
      key: searchKey,
      state: {
        init: () => ({ query: '', matches: [], decorations: DecorationSet.empty }),
        apply(tr, previous) {
          const query = tr.getMeta(searchKey) ?? previous.query;
          if (!tr.docChanged && query === previous.query) return previous;
          const matches = findMatches(tr.doc, query);
          return { query, matches, decorations: DecorationSet.create(tr.doc, matches.map(m => Decoration.inline(m.from, m.to, { class: 'search-hit' }))) };
        }
      },
      props: { decorations(state) { return searchKey.getState(state).decorations; } }
    })];
  }
});
