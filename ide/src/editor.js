import { basicSetup } from 'codemirror';
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { stex } from '@codemirror/legacy-modes/mode/stex';
import { tags } from '@lezer/highlight';

const colors = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.controlKeyword], color: 'var(--syntax-command)', fontWeight: '500' },
  { tag: [tags.string, tags.special(tags.string)], color: 'var(--syntax-string)' },
  { tag: [tags.comment, tags.lineComment], color: 'var(--muted)', fontStyle: 'italic' },
  { tag: [tags.atom, tags.number, tags.bool], color: 'var(--syntax-number)' },
  { tag: [tags.brace, tags.bracket, tags.punctuation], color: 'var(--syntax-punctuation)' },
  { tag: [tags.variableName, tags.name], color: 'var(--syntax-name)' }
]);

export function documentState(file, text, onUpdate) {
  const latex = /\.(tex|ltx|cls|sty|tikz|bib|bst)$/i.test(file);
  return EditorState.create({
    doc: text,
    extensions: [
      basicSetup, EditorView.lineWrapping,
      syntaxHighlighting(colors),
      ...(latex ? [StreamLanguage.define(stex)] : []),
      EditorView.contentAttributes.of({ 'aria-label': 'Source code editor', spellcheck: 'false' }),
      EditorView.updateListener.of(onUpdate)
    ]
  });
}

export function moveCursor(editor, line, column) {
  const row = editor.state.doc.line(Math.min(editor.state.doc.lines, Math.max(1, line)));
  const position = Math.min(row.to, row.from + Math.max(0, column - 1));
  editor.dispatch({ selection: { anchor: position }, effects: EditorView.scrollIntoView(position, { y: 'center' }) });
  editor.focus();
}
