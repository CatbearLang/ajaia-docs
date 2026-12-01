import { Extension } from '@tiptap/core';
import Image from '@tiptap/extension-image';
import Table from '@tiptap/extension-table';
import TableCell from '@tiptap/extension-table-cell';
import TableHeader from '@tiptap/extension-table-header';

/**
 * Preserves Word/Google Docs paragraph spacing (margin-top, margin-bottom,
 * line-height, first-line text-indent, left indent), keeps page-break classes
 * on <hr>, and adds Google Docs' Ctrl+Enter page break shortcut.
 */
export const DocxLayoutExtension = Extension.create({
  name: 'docxLayout',

  addGlobalAttributes() {
    return [
      {
        types: ['paragraph', 'heading'],
        attributes: {
          marginTop: {
            default: null,
            keepOnSplit: false,
            parseHTML: (element) => element.style.marginTop || null,
            renderHTML: (attributes) =>
              attributes.marginTop ? { style: `margin-top: ${attributes.marginTop}` } : {},
          },
          marginBottom: {
            default: null,
            keepOnSplit: false,
            parseHTML: (element) => element.style.marginBottom || null,
            renderHTML: (attributes) =>
              attributes.marginBottom ? { style: `margin-bottom: ${attributes.marginBottom}` } : {},
          },
          lineHeight: {
            default: null,
            parseHTML: (element) => element.style.lineHeight || null,
            renderHTML: (attributes) =>
              attributes.lineHeight ? { style: `line-height: ${attributes.lineHeight}` } : {},
          },
          textIndent: {
            default: null,
            parseHTML: (element) => element.style.textIndent || null,
            renderHTML: (attributes) =>
              attributes.textIndent ? { style: `text-indent: ${attributes.textIndent}` } : {},
          },
          paddingLeft: {
            default: null,
            parseHTML: (element) => element.style.paddingLeft || null,
            renderHTML: (attributes) =>
              attributes.paddingLeft ? { style: `padding-left: ${attributes.paddingLeft}` } : {},
          },
        },
      },
      {
        types: ['horizontalRule'],
        attributes: {
          class: {
            default: 'doc-page-break',
            parseHTML: (element) => element.getAttribute('class') || 'doc-page-break',
            renderHTML: (attributes) => (attributes.class ? { class: attributes.class } : {}),
          },
        },
      },
    ];
  },

  addKeyboardShortcuts() {
    return {
      'Mod-Enter': () => {
        if (!this.editor.isEditable) return false;
        return this.editor.commands.setHorizontalRule();
      },
    };
  },
});

/**
 * Extended Table / TableCell / TableHeader / Image nodes that preserve
 * borderless layout tables (e.g. university header banners), cell shading,
 * colspan/rowspan, and exact image widths imported from real .docx files.
 */
export const DocxTable = Table.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      class: {
        default: 'doc-table-grid',
        parseHTML: (element) => element.getAttribute('class') || 'doc-table-grid',
        renderHTML: (attributes) => {
          return attributes.class ? { class: attributes.class } : {};
        },
      },
    };
  },
});

export const DocxTableCell = TableCell.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      backgroundColor: {
        default: null,
        parseHTML: (element) => element.style.backgroundColor || null,
        renderHTML: (attributes) => {
          if (!attributes.backgroundColor) return {};
          return { style: `background-color: ${attributes.backgroundColor}` };
        },
      },
    };
  },
});

export const DocxTableHeader = TableHeader.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      backgroundColor: {
        default: null,
        parseHTML: (element) => element.style.backgroundColor || null,
        renderHTML: (attributes) => {
          if (!attributes.backgroundColor) return {};
          return { style: `background-color: ${attributes.backgroundColor}` };
        },
      },
    };
  },
});

export const DocxImage = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      width: {
        default: null,
        parseHTML: (element) => element.getAttribute('width') || element.style.width || null,
        renderHTML: (attributes) => {
          if (!attributes.width) return {};
          const val = String(attributes.width);
          const css = /^\d+$/.test(val) ? `${val}px` : val;
          return { width: val.replace(/px$/i, ''), style: `width: ${css}; max-width: 100%; height: auto;` };
        },
      },
    };
  },
});
