import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    tabIndent: {
      increaseIndent: () => ReturnType;
      decreaseIndent: () => ReturnType;
    };
  }
}

const INDENT_STEP_PX = 36;
const MAX_INDENT_PX = 216;

/**
 * Google Docs-faithful Tab / Shift+Tab handler:
 * - Never allows Tab focus to escape the editor canvas into browser chrome.
 * - Inside tables: moves cleanly to next / previous cell.
 * - Inside lists: indents / outdents nested list items (and falls back to tab stop instead of escaping).
 * - Inside paragraphs & headings: inserts/removes real tab stops (\t) repeatedly on every Tab press.
 * - Also provides paragraph indentation (`padding-left`) commands & DOCX indent preservation.
 */
export const TabIndentExtension = Extension.create({
  name: 'tabIndent',

  addGlobalAttributes() {
    return [
      {
        types: ['paragraph', 'heading'],
        attributes: {
          indent: {
            default: 0,
            parseHTML: (element) => {
              const raw = element.style.paddingLeft || element.style.marginLeft;
              if (!raw) return 0;
              const px = parseInt(raw, 10);
              return Number.isFinite(px) && px > 0 ? Math.min(px, MAX_INDENT_PX) : 0;
            },
            renderHTML: (attributes) => {
              const px = Number(attributes.indent) || 0;
              if (px <= 0) return {};
              return { style: `padding-left: ${px}px` };
            },
          },
        },
      },
    ];
  },

  addCommands() {
    return {
      increaseIndent:
        () =>
        ({ editor, state, dispatch }) => {
          if (editor.isActive('listItem')) {
            if (editor.commands.sinkListItem('listItem')) return true;
          }
          const { from, to } = state.selection;
          let changed = false;
          const tr = state.tr;
          state.doc.nodesBetween(from, to, (node, pos) => {
            if (node.type.name === 'paragraph' || node.type.name === 'heading') {
              const cur = Number(node.attrs.indent) || 0;
              const next = Math.min(cur + INDENT_STEP_PX, MAX_INDENT_PX);
              if (next !== cur) {
                tr.setNodeMarkup(pos, undefined, { ...node.attrs, indent: next });
                changed = true;
              }
            }
          });
          if (changed && dispatch) dispatch(tr);
          return changed;
        },

      decreaseIndent:
        () =>
        ({ editor, state, dispatch }) => {
          if (editor.isActive('listItem')) {
            if (editor.commands.liftListItem('listItem')) return true;
          }
          const { from, to } = state.selection;
          let changed = false;
          const tr = state.tr;
          state.doc.nodesBetween(from, to, (node, pos) => {
            if (node.type.name === 'paragraph' || node.type.name === 'heading') {
              const cur = Number(node.attrs.indent) || 0;
              const next = Math.max(cur - INDENT_STEP_PX, 0);
              if (next !== cur) {
                tr.setNodeMarkup(pos, undefined, { ...node.attrs, indent: next });
                changed = true;
              }
            }
          });
          if (changed && dispatch) dispatch(tr);
          return changed;
        },
    };
  },

  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: new PluginKey('tabIndentGuard'),
        props: {
          handleKeyDown(view, event) {
            if (event.key !== 'Tab') return false;
            if (!editor.isEditable) return false;

            // Always trap Tab / Shift+Tab inside the document editor
            event.preventDefault();

            if (event.shiftKey) {
              if (editor.isActive('table')) {
                editor.commands.goToPreviousCell();
                return true;
              }
              if (editor.isActive('listItem')) {
                if (editor.commands.liftListItem('listItem')) return true;
              }
              const { from, empty } = view.state.selection;
              if (empty && from > 1) {
                const prevChar = view.state.doc.textBetween(from - 1, from);
                if (prevChar === '\t') {
                  view.dispatch(view.state.tr.delete(from - 1, from));
                  return true;
                }
              }
              editor.commands.decreaseIndent();
              return true;
            }

            // Forward Tab
            if (editor.isActive('table')) {
              editor.commands.goToNextCell();
              return true;
            }
            if (editor.isActive('listItem')) {
              if (editor.commands.sinkListItem('listItem')) return true;
            }

            // Insert a real tab stop (\t) at cursor — works repeatedly without ever leaving the page
            const { from, to } = view.state.selection;
            view.dispatch(view.state.tr.insertText('\t', from, to));
            return true;
          },
        },
      }),
    ];
  },
});
