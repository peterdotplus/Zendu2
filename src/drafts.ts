import { useLayoutEffect, useRef } from 'react';
import type { Operation } from './workspace';

type Draft = { warn: (message: string) => void; operation?: Operation };
// Several section inputs can contain unsubmitted text even when none has focus.
const drafts = new Map<HTMLInputElement, Draft>();

export function useDraft(dirty: boolean, warn: Draft['warn'], operation?: Operation) {
  const ref = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    const input = ref.current;
    if (!input || !dirty) return;
    drafts.set(input, { warn, operation });
    return () => { drafts.delete(input); };
  });
  return ref;
}

export function hasDraft() {
  return drafts.size > 0;
}

export function hasChecklistDraft() {
  return Array.from(drafts.values()).some(draft => draft.operation);
}

export function copyDrafts(): Operation[] | null {
  const result: Operation[] = [];
  for (const [input, { operation, warn }] of drafts) {
    if (!operation) continue;
    const text = operation.kind === 'add_section' ? operation.title : 'label' in operation ? operation.label : '';
    if (!text.trim() || text.includes('<!--')) {
      warn('Enter a nonblank line without an HTML comment before saving a copy.');
      input.focus();
      return null;
    }
    result.push(operation);
  }
  // Position-based edits must run before additions that shift their byte offsets.
  return result.sort((a, b) => Number('id' in b) - Number('id' in a));
}

export function clearChecklistDrafts() {
  for (const [input, draft] of drafts) if (draft.operation) drafts.delete(input);
}

export function canLeave(except?: HTMLInputElement | null) {
  for (const [input, { warn }] of drafts) {
    if (input === except) continue;
    warn('Finish this entry with Enter or press Escape to cancel before leaving.');
    input.focus();
    return false;
  }
  return true;
}
