import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import type { Node as ProseMirrorNode } from '@tiptap/pm/model';
import type { CommentThread } from '../types';

export interface CommentHighlightMeta {
  comments: CommentThread[];
  activeCommentId: string | null;
}

export const commentHighlightPluginKey = new PluginKey<CommentHighlightMeta>(
  'commentHighlights'
);

interface TextSegment {
  from: number;
  text: string;
}

function buildDecorations(
  doc: ProseMirrorNode,
  comments: CommentThread[],
  activeCommentId: string | null
): DecorationSet {
  const openAnchored = comments.filter((c) => !c.resolved && c.quote.trim().length > 0);
  if (openAnchored.length === 0) {
    return DecorationSet.empty;
  }

  // Collect each textblock's plain text and character-to-ProseMirror-position map
  const blocks: { fullText: string; segments: TextSegment[] }[] = [];
  doc.descendants((node, pos) => {
    if (node.isTextblock) {
      const segments: TextSegment[] = [];
      let fullText = '';
      node.descendants((child, childOffset) => {
        if (child.isText && child.text) {
          segments.push({ from: pos + 1 + childOffset, text: child.text });
          fullText += child.text;
        }
      });
      if (fullText.length > 0) {
        blocks.push({ fullText, segments });
      }
      return false;
    }
    return true;
  });

  const decorations: Decoration[] = [];

  for (const thread of openAnchored) {
    const needle = thread.quote.trim();
    const needleLower = needle.toLowerCase();

    for (const block of blocks) {
      const idx = block.fullText.toLowerCase().indexOf(needleLower);
      if (idx === -1) continue;

      const startPos = offsetToDocPos(block.segments, idx);
      const endPos = offsetToDocPos(block.segments, idx + needle.length);
      if (startPos !== null && endPos !== null && endPos > startPos) {
        const isActive = thread.id === activeCommentId;
        decorations.push(
          Decoration.inline(startPos, endPos, {
            class: isActive ? 'comment-anchor active' : 'comment-anchor',
            'data-comment-id': thread.id,
          })
        );
        break;
      }
    }
  }

  return DecorationSet.create(doc, decorations);
}

function offsetToDocPos(segments: TextSegment[], targetOffset: number): number | null {
  let cursor = 0;
  for (const seg of segments) {
    const segEnd = cursor + seg.text.length;
    if (targetOffset >= cursor && targetOffset <= segEnd) {
      return seg.from + (targetOffset - cursor);
    }
    cursor = segEnd;
  }
  return null;
}

export const CommentHighlightExtension = Extension.create<{
  onSelectComment?: (commentId: string) => void;
}>({
  name: 'commentHighlight',

  addOptions() {
    return {
      onSelectComment: undefined,
    };
  },

  addProseMirrorPlugins() {
    const onSelect = this.options.onSelectComment;
    return [
      new Plugin<CommentHighlightMeta>({
        key: commentHighlightPluginKey,
        state: {
          init: () => ({ comments: [], activeCommentId: null }),
          apply(tr, prev) {
            const meta = tr.getMeta(commentHighlightPluginKey) as
              | CommentHighlightMeta
              | undefined;
            return meta ?? prev;
          },
        },
        props: {
          decorations(state) {
            const pluginState = commentHighlightPluginKey.getState(state);
            if (!pluginState) return DecorationSet.empty;
            return buildDecorations(
              state.doc,
              pluginState.comments,
              pluginState.activeCommentId
            );
          },
          handleClick(_view, _pos, event) {
            const target = event.target as HTMLElement | null;
            const anchor = target?.closest?.('[data-comment-id]') as HTMLElement | null;
            const cid = anchor?.getAttribute('data-comment-id');
            if (cid && onSelect) {
              onSelect(cid);
            }
            return false;
          },
        },
      }),
    ];
  },
});
