import type { Editor } from '@tiptap/react';
import {
  AlignCenter,
  AlignJustify,
  AlignLeft,
  AlignRight,
  Bold,
  FileUp,
  IndentDecrease,
  IndentIncrease,
  Italic,
  List,
  ListOrdered,
  MessageSquarePlus,
  Printer,
  Quote,
  Redo2,
  SeparatorHorizontal,
  Strikethrough,
  Subscript as SubscriptIcon,
  Superscript as SuperscriptIcon,
  Table as TableIcon,
  Trash2,
  Underline,
  Undo2,
} from 'lucide-react';

interface EditorToolbarProps {
  editor: Editor | null;
  disabled: boolean;
  canComment: boolean;
  onAddComment: () => void;
  onImport: () => void;
  onPrint: () => void;
}

const FONT_FAMILIES = [
  { label: 'Arial', value: 'Arial, sans-serif' },
  { label: 'Roboto', value: 'Roboto, sans-serif' },
  { label: 'Times New Roman', value: 'Times New Roman, serif' },
  { label: 'Georgia', value: 'Georgia, serif' },
  { label: 'Calibri', value: 'Calibri, sans-serif' },
  { label: 'Courier New', value: 'Courier New, monospace' },
];

const FONT_SIZES = ['8', '9', '10', '11', '12', '14', '16', '18', '20', '24', '28', '36'];

export function EditorToolbar({
  editor,
  disabled,
  canComment,
  onAddComment,
  onImport,
  onPrint,
}: EditorToolbarProps) {
  if (!editor) return null;

  const currentHeading = editor.isActive('heading', { level: 1 })
    ? '1'
    : editor.isActive('heading', { level: 2 })
      ? '2'
      : editor.isActive('heading', { level: 3 })
        ? '3'
        : editor.isActive('heading', { level: 4 })
          ? '4'
          : '0';

  const textStyleAttrs = editor.getAttributes('textStyle') as {
    fontSize?: string;
    fontFamily?: string;
    color?: string;
  };
  const currentFontSize = textStyleAttrs.fontSize
    ? String(parseInt(textStyleAttrs.fontSize, 10) || 11)
    : '11';
  const currentFontFamily = textStyleAttrs.fontFamily || 'Arial, sans-serif';
  const currentColor = textStyleAttrs.color || '#1f1f1f';
  const inTable = editor.isActive('table');

  function handleHeadingChange(val: string) {
    if (!editor) return;
    if (val === '0') {
      editor.chain().focus().setParagraph().run();
    } else {
      const level = Number(val) as 1 | 2 | 3 | 4;
      editor.chain().focus().setHeading({ level }).run();
    }
  }

  return (
    <div className="gdocs-toolbar-outer">
      <div className="gdocs-toolbar-pill" role="toolbar" aria-label="Document formatting">
        {/* History & Print */}
        <div className="toolbar-group">
          <button
            type="button"
            className="tool-btn"
            onClick={() => editor.chain().focus().undo().run()}
            disabled={disabled || !editor.can().undo()}
            title="Undo (Ctrl+Z)"
            aria-label="Undo"
          >
            <Undo2 size={15} />
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={() => editor.chain().focus().redo().run()}
            disabled={disabled || !editor.can().redo()}
            title="Redo (Ctrl+Y)"
            aria-label="Redo"
          >
            <Redo2 size={15} />
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={onPrint}
            title="Print / Save as PDF (Ctrl+P)"
            aria-label="Print"
          >
            <Printer size={15} />
          </button>
        </div>

        <span className="toolbar-divider" />

        {/* Text Style Dropdown */}
        <div className="toolbar-group">
          <select
            className="toolbar-select toolbar-select-style"
            value={currentHeading}
            onChange={(e) => handleHeadingChange(e.target.value)}
            disabled={disabled}
            aria-label="Text style"
            data-testid="toolbar-style-select"
          >
            <option value="0">Normal text</option>
            <option value="1">Heading 1</option>
            <option value="2">Heading 2</option>
            <option value="3">Heading 3</option>
            <option value="4">Heading 4</option>
          </select>

          <select
            className="toolbar-select toolbar-select-font"
            value={currentFontFamily}
            onChange={(e) => editor.chain().focus().setFontFamily(e.target.value).run()}
            disabled={disabled}
            aria-label="Font family"
            data-testid="toolbar-font-select"
          >
            {FONT_FAMILIES.map((f) => (
              <option key={f.label} value={f.value}>
                {f.label}
              </option>
            ))}
          </select>

          <select
            className="toolbar-select toolbar-select-size"
            value={FONT_SIZES.includes(currentFontSize) ? currentFontSize : '11'}
            onChange={(e) => editor.chain().focus().setFontSize(`${e.target.value}pt`).run()}
            disabled={disabled}
            aria-label="Font size"
            data-testid="toolbar-size-select"
          >
            {FONT_SIZES.map((sz) => (
              <option key={sz} value={sz}>
                {sz}
              </option>
            ))}
          </select>
        </div>

        <span className="toolbar-divider" />

        {/* Inline Marks */}
        <div className="toolbar-group">
          <button
            type="button"
            className={`tool-btn ${editor.isActive('bold') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleBold().run()}
            disabled={disabled}
            title="Bold (Ctrl+B)"
            aria-label="Bold"
            data-testid="toolbar-bold"
          >
            <Bold size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('italic') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleItalic().run()}
            disabled={disabled}
            title="Italic (Ctrl+I)"
            aria-label="Italic"
            data-testid="toolbar-italic"
          >
            <Italic size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('underline') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleUnderline().run()}
            disabled={disabled}
            title="Underline (Ctrl+U)"
            aria-label="Underline"
            data-testid="toolbar-underline"
          >
            <Underline size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('strike') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleStrike().run()}
            disabled={disabled}
            title="Strikethrough"
            aria-label="Strikethrough"
          >
            <Strikethrough size={15} />
          </button>
          <label
            className={`tool-btn color-picker-btn ${disabled ? 'disabled' : ''}`}
            title="Text color"
            aria-label="Text color"
          >
            <span className="color-letter">A</span>
            <span className="color-bar" style={{ backgroundColor: currentColor }} />
            <input
              type="color"
              className="sr-only"
              value={currentColor.startsWith('#') ? currentColor : '#1f1f1f'}
              onChange={(e) => editor.chain().focus().setColor(e.target.value).run()}
              disabled={disabled}
            />
          </label>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('superscript') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleSuperscript().run()}
            disabled={disabled}
            title="Superscript"
            aria-label="Superscript"
          >
            <SuperscriptIcon size={14} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('subscript') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleSubscript().run()}
            disabled={disabled}
            title="Subscript"
            aria-label="Subscript"
          >
            <SubscriptIcon size={14} />
          </button>
        </div>

        <span className="toolbar-divider" />

        {/* Alignment */}
        <div className="toolbar-group">
          <button
            type="button"
            className={`tool-btn ${editor.isActive({ textAlign: 'left' }) ? 'active' : ''}`}
            onClick={() => editor.chain().focus().setTextAlign('left').run()}
            disabled={disabled}
            title="Align left"
            aria-label="Align left"
          >
            <AlignLeft size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive({ textAlign: 'center' }) ? 'active' : ''}`}
            onClick={() => editor.chain().focus().setTextAlign('center').run()}
            disabled={disabled}
            title="Align center"
            aria-label="Align center"
          >
            <AlignCenter size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive({ textAlign: 'right' }) ? 'active' : ''}`}
            onClick={() => editor.chain().focus().setTextAlign('right').run()}
            disabled={disabled}
            title="Align right"
            aria-label="Align right"
          >
            <AlignRight size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive({ textAlign: 'justify' }) ? 'active' : ''}`}
            onClick={() => editor.chain().focus().setTextAlign('justify').run()}
            disabled={disabled}
            title="Justify"
            aria-label="Justify"
          >
            <AlignJustify size={15} />
          </button>
        </div>

        <span className="toolbar-divider" />

        {/* Lists & Indentation */}
        <div className="toolbar-group">
          <button
            type="button"
            className={`tool-btn ${editor.isActive('bulletList') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleBulletList().run()}
            disabled={disabled}
            title="Bulleted list"
            aria-label="Bulleted list"
            data-testid="toolbar-bullet-list"
          >
            <List size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('orderedList') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleOrderedList().run()}
            disabled={disabled}
            title="Numbered list"
            aria-label="Numbered list"
            data-testid="toolbar-ordered-list"
          >
            <ListOrdered size={15} />
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={() => editor.chain().focus().decreaseIndent().run()}
            disabled={disabled}
            title="Decrease indent (Shift+Tab)"
            aria-label="Decrease indent"
          >
            <IndentDecrease size={15} />
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={() => editor.chain().focus().increaseIndent().run()}
            disabled={disabled}
            title="Increase indent (Tab)"
            aria-label="Increase indent"
          >
            <IndentIncrease size={15} />
          </button>
          <button
            type="button"
            className={`tool-btn ${editor.isActive('blockquote') ? 'active' : ''}`}
            onClick={() => editor.chain().focus().toggleBlockquote().run()}
            disabled={disabled}
            title="Blockquote"
            aria-label="Blockquote"
          >
            <Quote size={15} />
          </button>
          <button
            type="button"
            className="tool-btn"
            onClick={() => editor.chain().focus().setHorizontalRule().run()}
            disabled={disabled}
            title="Insert page break (Ctrl+Enter)"
            aria-label="Insert page break"
            data-testid="toolbar-page-break"
          >
            <SeparatorHorizontal size={15} />
          </button>
        </div>

        <span className="toolbar-divider" />

        {/* Table, Import & Comment */}
        <div className="toolbar-group">
          <button
            type="button"
            className={`tool-btn ${inTable ? 'active' : ''}`}
            onClick={() =>
              editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()
            }
            disabled={disabled}
            title="Insert table (3x3)"
            aria-label="Insert table"
            data-testid="toolbar-insert-table"
          >
            <TableIcon size={15} />
          </button>

          {inTable && !disabled && (
            <>
              <button
                type="button"
                className="tool-btn tool-btn-text"
                onClick={() => editor.chain().focus().addRowAfter().run()}
                title="Add row below"
              >
                +Row
              </button>
              <button
                type="button"
                className="tool-btn tool-btn-text"
                onClick={() => editor.chain().focus().addColumnAfter().run()}
                title="Add column right"
              >
                +Col
              </button>
              <button
                type="button"
                className="tool-btn icon-btn-danger"
                onClick={() => editor.chain().focus().deleteTable().run()}
                title="Delete table"
                aria-label="Delete table"
              >
                <Trash2 size={14} />
              </button>
            </>
          )}

          <button
            type="button"
            className="tool-btn tool-btn-text tool-btn-import"
            onClick={onImport}
            title="Import / Upload .docx, .md, or .txt (Ctrl+O)"
            aria-label="Import document"
            data-testid="toolbar-import"
          >
            <FileUp size={15} />
            <span>Import</span>
          </button>

          <button
            type="button"
            className="tool-btn tool-btn-text tool-btn-comment"
            onClick={onAddComment}
            disabled={!canComment}
            title="Add comment (Ctrl+Alt+M)"
            data-testid="toolbar-comment"
          >
            <MessageSquarePlus size={15} />
            <span>Comment</span>
          </button>
        </div>
      </div>
    </div>
  );
}
