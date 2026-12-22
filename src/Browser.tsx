import { useState } from 'react';
import { useView, type Checklist, type Entry } from './workspace';

export function FolderTree({ entries }: { entries: Entry[] }) {
  const { expanded, selected, toggle, busy, pending, run } = useView();
  return (
    <ul className="space-y-1">
      {entries.map(({ name, path, children }) => {
        const open = expanded.has(path);
        return (
          <li key={path}>
            <button
              className="flex w-full items-start gap-2 wrap-anywhere aria-current:bg-teal-100 aria-current:text-teal-950 dark:aria-current:bg-teal-900 dark:aria-current:text-teal-50"
              aria-expanded={children ? open : undefined}
              aria-current={selected === path ? 'page' : undefined}
              disabled={busy || (!children && pending.length > 0)}
              onClick={() => children ? toggle(path) : run('open', path)}
            >
              <span aria-hidden="true" className="w-3 shrink-0 text-center opacity-70">{children ? (open ? '▾' : '▸') : '☑'}</span>
              {name}
            </button>
            {children && open && (
              <div className="ml-3 border-l border-zinc-300 pl-1 dark:border-zinc-700">
                {children.length ? <FolderTree entries={children} /> : <p className="p-2 text-sm opacity-70">Empty folder</p>}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function Recovery() {
  const { failure, save, saving, discard } = useView();
  const [confirm, setConfirm] = useState(false);
  if (!failure) return null;
  return (
    <div className="space-y-3 rounded-lg border border-amber-500 p-4 text-sm">
      <p role="alert">{failure.kind === 'conflict' ? 'This file changed outside the app. It may have been moved or deleted.'
        : failure.kind === 'stale' ? 'The task no longer matches this revision. Saving stopped.'
        : `Couldn’t save: ${failure.message}`}</p>
      <p>Your changes are still shown here, but haven’t been saved.</p>
      {confirm ? (
        <div className="flex flex-wrap gap-2">
          <p className="w-full">Discard your unsaved changes and reload from disk?</p>
          <button className="border" onClick={() => setConfirm(false)}>Keep draft</button>
          <button className="border" onClick={discard}>Discard changes</button>
        </div>
      ) : (
        <div className="flex flex-wrap gap-2">
          {failure.kind === 'io' && <button className="border" disabled={saving} onClick={() => save()}>Retry</button>}
          <button className="primary" disabled={saving} onClick={() => save(true)}>Save my version as a copy</button>
          <button className="border" disabled={saving} onClick={() => setConfirm(true)}>Reload from disk</button>
        </div>
      )}
    </div>
  );
}

export function ChecklistView({ checklist }: { checklist: Checklist }) {
  const { pending, check, saving, saved, failure, busy } = useView();
  const draft = new Map(pending.map(task => [task.id, !task.done]));
  const tasks = checklist.sections.flatMap(section => section.rows).filter(row => row.kind === 'task');
  const completed = tasks.filter(task => draft.get(task.id) ?? task.done).length;
  return (
    <article className="space-y-7">
      <header className="space-y-2">
        <h1 className="text-3xl font-semibold">{checklist.title}</h1>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span role="status">{completed} of {tasks.length} completed{saving ? ' · Saving…' : failure ? ' · Not saved' : saved ? ' · Saved locally' : ''}</span>
          <button className="border" disabled>Add section</button>
        </div>
      </header>
      <Recovery />
      {!checklist.sections.length && <p>This checklist is empty.</p>}
      {checklist.sections.map(section => (
        <section key={section.span.start}>
          {section.title && <h2 className="mb-1 text-lg font-semibold">{section.title}</h2>}
          {section.rows.map(row => {
            if (row.kind === 'note') return <p key={row.id} className="my-3 border-l-2 border-teal-600 pl-3 text-sm whitespace-pre-wrap">{row.text}</p>;
            const done = draft.get(row.id) ?? row.done;
            return (
              <div key={row.id.split(':')[1]} className="flex items-start gap-3 py-2" style={{ paddingLeft: `min(${row.depth * 1.5}rem, 50%)` }}>
                <input type="checkbox" aria-label={row.label} disabled={busy || !!failure} checked={done}
                  onChange={() => check({ ...row, done })} className="mt-1 size-4 shrink-0 cursor-pointer accent-teal-700" />
                <span className={done ? 'text-zinc-500 line-through dark:text-zinc-400' : ''}>{row.label}</span>
              </div>
            );
          })}
        </section>
      ))}
    </article>
  );
}
