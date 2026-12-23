import { invoke } from '@tauri-apps/api/core';
import { useLayoutEffect, useRef, useState } from 'react';
import { AddInput } from './Creation';
import { canLeave, useDraft } from './drafts';
import { useView, type RowEdit, type Task } from './workspace';

type Props = {
  task: Task;
  done: boolean;
  shifting: boolean;
  commit: (edit: RowEdit) => void;
};

function ZenView({ label, exit, complete }: { label: string; exit: () => void; complete: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const view = dialog.current!;
    view.showModal();
    view.focus();
    return () => view.close();
  }, []);

  return (
    <dialog ref={dialog} aria-label="Zen mode" className="zen" onCancel={exit}>
      <button className="justify-self-end text-2xl" aria-label="Exit Zen mode" title="Exit Zen mode (Esc)" onClick={exit}>×</button>
      <div className="flex min-h-0 overflow-y-auto px-[7vw]">
        <h1 className="m-auto text-center font-mono text-[clamp(2rem,7vmin,6rem)] leading-tight font-semibold tracking-tight whitespace-pre-wrap wrap-anywhere">{label}</h1>
      </div>
      <button className="justify-self-center rounded-full border px-6 py-3" onClick={complete}>Mark as done</button>
    </dialog>
  );
}

export function TaskRow({ task, done, shifting, commit }: Props) {
  const { busy, pending, failure, saving, enqueue, workspace, selected } = useView();
  const [mode, setMode] = useState<'idle' | 'rename' | 'actions' | 'zen' | 'child' | 'confirm'>('idle');
  const [value, setValue] = useState('');
  const [message, setMessage] = useState('');
  const [count, setCount] = useState<number | null>();
  const trigger = useRef<HTMLButtonElement>(null);
  const editing = useRef(false);
  const input = useDraft(mode === 'rename' && value !== task.label, setMessage, { kind: 'rename', id: task.id, label: value });
  const locked = busy || !!failure || pending.length > 0;
  const context = { handle: workspace?.handle, path: selected };

  function cancel() {
    editing.current = false;
    setMessage('');
    setMode('idle');
    trigger.current?.focus();
  }

  function rename() {
    if (locked || !canLeave()) return;
    editing.current = true;
    setValue(task.label);
    setMessage('');
    setMode('rename');
  }

  function accept() {
    if (!editing.current || locked) return;
    if (!value.trim() || value.includes('<!--')) {
      setMessage('Enter a nonblank task label without an HTML comment.');
      return;
    }
    editing.current = false;
    setMode('idle');
    setMessage('');
    if (value !== task.label) commit({ kind: 'rename', id: task.id, label: value });
  }

  async function actions() {
    if (!canLeave()) return;
    if (mode !== 'idle') { cancel(); return; }
    setCount(undefined);
    setMode('actions');
    try {
      setCount(await invoke<number | null>('deletion_preview', { ...context, id: task.id }));
    } catch (reason) { setMessage(String(reason)); }
  }

  return (
    <div style={{ paddingLeft: `min(${task.depth * 1.5}rem, 50%)` }}
      onKeyDown={event => {
        if (event.key === 'F2' && mode === 'idle') { event.preventDefault(); rename(); }
        if (event.key === 'Escape' && mode !== 'idle' && mode !== 'zen') cancel();
      }}>
      <div className="flex items-start gap-3 py-1">
        <input type="checkbox" aria-label={task.label} checked={done} disabled={busy || !!failure || shifting}
          className="mt-2 size-4 shrink-0 cursor-pointer accent-teal-700" onChange={() => enqueue({ ...task, done })} />
        {mode === 'rename' ? (
          <input ref={input} autoFocus aria-label="Edit task" aria-invalid={!!message} className="flex-1" value={value}
            onFocus={event => event.currentTarget.select()} readOnly={busy || saving}
            onChange={event => { setValue(event.target.value); setMessage(''); }}
            onPaste={event => {
              if (/[\r\n]/.test(event.clipboardData.getData('text'))) {
                event.preventDefault();
                setMessage('Task labels must fit on one line.');
              }
            }}
            onKeyDown={event => {
              if (event.key === 'Enter' && !event.nativeEvent.isComposing) { event.preventDefault(); accept(); }
            }} onBlur={() => { if (document.hasFocus()) accept(); }} />
        ) : (
          <button type="button" className={`min-w-0 flex-1 p-0 py-1 text-base font-normal whitespace-pre-wrap hover:underline ${done ? 'text-zinc-500 line-through dark:text-zinc-400' : ''}`}
            disabled={locked} onClick={rename}>{task.label}</button>
        )}
        <button ref={trigger} aria-label={`Actions for ${task.label}`} aria-expanded={mode === 'actions'}
          className="shrink-0 px-2 py-1 hover:bg-zinc-100 dark:hover:bg-zinc-800" disabled={locked} onClick={actions}>•••</button>
      </div>
      {message && <p role="alert" className="ml-7 text-sm text-red-700 dark:text-red-300">{message}</p>}
      {mode === 'actions' && (
        <div className="ml-7 flex flex-wrap items-center gap-2 rounded-md border border-zinc-300 p-2 dark:border-zinc-700">
          {!done && <button disabled={locked} onClick={() => {
                      trigger.current?.focus();
                      setMode('zen');
                    }}>Zen mode</button>}
          <button disabled={locked} onClick={() => setMode('child')}>Add subtask</button>
          <button disabled={locked || count == null} className="text-red-700 dark:text-red-300" onClick={() => setMode('confirm')}>Delete task</button>
          {count === null && <>
            <p className="text-sm">A note or unclear indentation interrupts this task. Review it externally before deleting.</p>
            <button className="border" disabled={locked} onClick={() => invoke('open_external', context).catch(reason => setMessage(String(reason)))}>Open in Notepad</button>
          </>}
        </div>
      )}
      {mode === 'zen' && <ZenView label={task.label} exit={cancel} complete={() => {
        cancel();
        if (!locked && !done) enqueue(task);
      }} />}
      {mode === 'child' && <div className="ml-7">
        <AddInput focus label={`Add subtask to ${task.label}`} cancel={cancel}
          operation={label => ({ kind: 'add_subtask', id: task.id, label })} submit={label => {
          setMode('idle');
          commit({ kind: 'add_subtask', id: task.id, label });
        }} />
      </div>}
      {mode === 'confirm' && count != null && (
        <div role="group" aria-label="Confirm deletion" className="ml-7 space-y-2 rounded-md border border-red-400 p-3">
          <p>Delete “{task.label}” and {count} {count === 1 ? 'subtask' : 'subtasks'}?</p>
          <button autoFocus className="border" onClick={cancel}>Cancel</button>
          <button className="ml-2 bg-red-700 text-white" disabled={locked} onClick={() => {
            if (!canLeave()) return;
            setMode('idle');
            commit({ kind: 'delete_subtree', id: task.id, descendants: count });
          }}>Confirm delete</button>
        </div>
      )}
    </div>
  );
}
