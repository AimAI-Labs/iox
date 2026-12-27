/// <reference lib="es2022.intl" />
import { diffArrays } from 'diff';

export type EditSpan = { kind: 'same' | 'add' | 'remove'; text: string };

const words = new Intl.Segmenter(undefined, { granularity: 'word' });
const letters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const split = (text: string) => Array.from(words.segment(text), part => part.segment);

export function lineEndings(text: string) {
  return text.replace(/\r\n?/g, '\n');
}

/** Bounded work for wholesale rewrites. Both sides always reconstruct exactly. */
export function editSpans(source: string, result: string): EditSpan[] {
  if (source === result) return [{ kind: 'same', text: source }];
  if (source.length + result.length <= 80_000) {
    const edits = diffArrays(split(source), split(result), { maxEditLength: 900, timeout: 60 });
    if (edits && edits.length < 1000) {
      const spans: EditSpan[] = [];
      for (let i = 0; i < edits.length; i++) {
        const part = edits[i];
        const text = part.value.join('');
        const next = edits[i + 1];
        // Within a single word, highlight only the typo, keeping emoji and accents whole.
        if (part.removed && next?.added && part.value.length === 1 && next.value.length === 1
          && text.length + next.value[0].length <= 100) {
          const left = Array.from(letters.segment(text), s => s.segment);
          const right = Array.from(letters.segment(next.value[0]), s => s.segment);
          let prefix = 0, suffix = 0;
          const shorter = Math.min(left.length, right.length);
          while (prefix < shorter && left[prefix] === right[prefix]) prefix++;
          while (suffix < shorter - prefix && left[left.length - suffix - 1] === right[right.length - suffix - 1]) suffix++;
          if (prefix + suffix === shorter) {
            if (prefix) spans.push({ kind: 'same', text: left.slice(0, prefix).join('') });
            const longer = left.length > right.length ? left : right;
            spans.push({ kind: longer === left ? 'remove' : 'add', text: longer.slice(prefix, longer.length - suffix).join('') });
            if (suffix) spans.push({ kind: 'same', text: left.slice(-suffix).join('') });
            i++;
            continue;
          }
        }
        spans.push({ kind: part.added ? 'add' : part.removed ? 'remove' : 'same', text });
      }
      return spans;
    }
  }
  return [{ kind: 'remove', text: source }, { kind: 'add', text: result }];
}
