import { useState } from 'react';
import { canLeave, useDraft } from './drafts';
import { useView, type Creation, type Operation } from './workspace';

export function CreationControls() {
  const { directory, workspace, toggle, createItem, busy, pending, error, failure } = useView();
  const [kind, setKind] = useState<Creation | null>(null);
  const [name, setName] = useState('');
  const [message, setMessage] = useState('');
  const nameInput = useDraft(!!name || !!message, setMessage);
  const locked = !workspace || !!error || !!failure || busy || pending.length > 0;
  function start(next: Creation | null) {
    if (next && !canLeave()) return;
    setKind(next);
    setName('');
    setMessage('');
  }
  return (
    <>
      <button className="font-semibold wrap-anywhere hover:underline" title={workspace?.path}
        disabled={!workspace || busy} onClick={() => canLeave() && toggle('')}>
        {workspace?.name ?? 'No folder open'}
      </button>
      {directory && <p className="px-3 py-1 text-xs wrap-anywhere opacity-75">In: {directory}</p>}
      <button disabled={locked} onClick={() => start('folder')}>New folder</button>
      <button disabled={locked} onClick={() => start('checklist')}>New checklist</button>
      {kind && workspace && (
        <form className="grid gap-2 p-1 text-sm" onSubmit={async event => {
          event.preventDefault();
          if (locked || !canLeave(nameInput.current)) return;
          try {
            await createItem(kind, name, nameInput.current);
            start(null);
          } catch (reason) { setMessage(String(reason)); }
        }}>
          <label className="wrap-anywhere" htmlFor="new-item">Create in {directory || workspace.name}</label>
          <input ref={nameInput} key={kind} autoFocus id="new-item" aria-label={`${kind === 'folder' ? 'Folder' : 'Checklist'} name`}
            value={name} placeholder="Name" readOnly={locked}
            onChange={event => { setName(event.target.value); setMessage(''); }}
            onKeyDown={event => { if (event.key === 'Escape') start(null); }} />
          {message && <p role="alert" className="wrap-anywhere text-red-700 dark:text-red-300">{message}</p>}
          <div className="flex flex-wrap gap-1">
            <button type="submit" disabled={locked} className="primary">Create</button>
            <button type="button" onClick={() => start(null)}>Cancel</button>
          </div>
        </form>
      )}
    </>
  );
}

type InputProps = {
  label: string;
  sectionName?: boolean;
  focus?: boolean;
  operation: (value: string) => Operation;
  submit: (value: string) => void;
  cancel?: () => void;
};

export function AddInput({ label, sectionName, focus, operation, submit, cancel }: InputProps) {
  const [value, setValue] = useState('');
  const [error, setError] = useState('');
  const { busy, failure, saving } = useView();
  const locked = busy || !!failure;
  const dirty = !!value || !!error;
  const input = useDraft(dirty, setError, operation(value.trim()));
  return (
    <form className="mt-3 text-sm" onSubmit={event => {
      event.preventDefault();
      if (locked) return;
      if (!value.trim() || value.includes('<!--')) {
        setError('Enter a nonblank line without an HTML comment.');
        return;
      }
      submit(value.trim());
      setValue('');
      setError('');
    }}>
      <div className="flex flex-wrap gap-2">
        <input ref={input} autoFocus={focus} className="flex-1" value={value} readOnly={busy || (!!failure && (saving || !dirty))} aria-label={label}
          placeholder={sectionName ? 'Section name' : '+ Add task'}
          onChange={event => { setValue(event.target.value); setError(''); }}
          onPaste={event => {
            if (/[\r\n]/.test(event.clipboardData.getData('text'))) {
              event.preventDefault();
              setError('Enter one line at a time.');
            }
          }}
          onKeyDown={event => {
            if (event.key === 'Escape') {
              setValue('');
              setError('');
              cancel?.();
            }
          }} />
        {sectionName && <button className="primary" disabled={locked}>Add</button>}
      </div>
      {error && <p role="alert" className="mt-2 text-red-700 dark:text-red-300">{error}</p>}
    </form>
  );
}
