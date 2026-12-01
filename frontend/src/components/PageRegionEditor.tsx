import { useEffect, useRef } from 'react';
import { EditorContent, useEditor } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import Underline from '@tiptap/extension-underline';
import TextAlign from '@tiptap/extension-text-align';
import TextStyle from '@tiptap/extension-text-style';
import Color from '@tiptap/extension-color';
import FontFamily from '@tiptap/extension-font-family';
import TableRow from '@tiptap/extension-table-row';
import Placeholder from '@tiptap/extension-placeholder';
import {
  DocxImage,
  DocxLayoutExtension,
  DocxTable,
  DocxTableCell,
  DocxTableHeader,
} from '../extensions/docxCompat';
import { FontSize } from '../extensions/fontSize';
import { TabIndentExtension } from '../extensions/tabIndent';

interface PageRegionEditorProps {
  kind: 'header' | 'footer';
  html: string;
  editable: boolean;
  visible: boolean;
  onChange: (nextHtml: string) => void;
}

/**
 * Editable Google Docs Page Header / Footer band.
 * Preserves imported .docx logos, borderless banner tables, alignment, and text styling.
 */
export function PageRegionEditor({
  kind,
  html,
  editable,
  visible,
  onChange,
}: PageRegionEditorProps) {
  const suppressRef = useRef(true);
  const lastHtmlRef = useRef(html || '<p></p>');

  const editor = useEditor({
    extensions: [
      StarterKit.configure({ heading: { levels: [1, 2, 3, 4] } }),
      Underline,
      TextStyle,
      FontSize,
      Color,
      FontFamily,
      TextAlign.configure({ types: ['heading', 'paragraph'] }),
      DocxTable.configure({ resizable: false }),
      TableRow,
      DocxTableHeader,
      DocxTableCell,
      DocxImage.configure({ allowBase64: true, inline: true }),
      DocxLayoutExtension,
      TabIndentExtension,
      Placeholder.configure({
        placeholder: kind === 'header' ? 'Header (click to edit)...' : 'Footer (click to edit)...',
      }),
    ],
    content: html || '<p></p>',
    editable,
    onCreate: ({ editor: ed }) => {
      lastHtmlRef.current = ed.getHTML();
      suppressRef.current = false;
    },
    onUpdate: ({ editor: ed }) => {
      if (suppressRef.current) return;
      const cur = ed.getHTML();
      if (cur === lastHtmlRef.current) return;
      lastHtmlRef.current = cur;
      onChange(cur);
    },
  });

  useEffect(() => {
    if (!editor) return;
    editor.setEditable(editable);
  }, [editor, editable]);

  useEffect(() => {
    if (!editor) return;
    const target = html || '<p></p>';
    if (editor.getHTML() === target) {
      lastHtmlRef.current = target;
      return;
    }
    suppressRef.current = true;
    editor.commands.setContent(target, false);
    lastHtmlRef.current = editor.getHTML();
    suppressRef.current = false;
  }, [editor, html]);

  if (!visible) return null;

  return (
    <div
      className={`page-region page-region-${kind}`}
      data-testid={`doc-page-${kind}`}
    >
      <div className="page-region-label">{kind === 'header' ? 'Header' : 'Footer'}</div>
      <EditorContent editor={editor} className="page-region-editor" />
    </div>
  );
}
