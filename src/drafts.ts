import { useLayoutEffect, useRef } from 'react';

// Several section inputs can contain unsubmitted text even when none has focus.
const drafts = new Map<HTMLInputElement, (message: string) => void>();

export function useDraft(dirty: boolean, warn: (message: string) => void) {
  const ref = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    const input = ref.current;
    if (!input || !dirty) return;
    drafts.set(input, warn);
    return () => { drafts.delete(input); };
  });
  return ref;
}

export function hasDraft() {
  return drafts.size > 0;
}

export function canLeave(except?: HTMLInputElement | null) {
  for (const [input, warn] of drafts) {
    if (input === except) continue;
    warn('Finish this entry with Enter or press Escape to cancel before leaving.');
    input.focus();
    return false;
  }
  return true;
}
