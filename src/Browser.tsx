import { useLayoutEffect, useRef, useState } from 'react';
import { TaskRow } from './TaskRow';
import { canLeave } from './drafts';
import { AddInput } from './Creation';
import { useView, type Checklist, type Entry } from './workspace';

export function FolderTree({ entries }: { entries: Entry[] }) {
  const { expanded, directory, selected, toggle, busy, failure, run } = useView();
  return (
    <ul className="space-y-1">
      {entries.map(({ name, path, children }) => {
        const open = expanded.has(path);
        return (
          <li key={path}>
            <button
              className="flex w-full items-start gap-2 wrap-anywhere aria-current:bg-teal-100 aria-current:text-teal-950 dark:aria-current:bg-teal-900 dark:aria-current:text-teal-50"
              aria-expanded={children ? open : undefined}
              aria-current={selected === path ? 'page' : directory === path ? 'location' : undefined}
              disabled={busy || (!children && !!failure)}
              onClick={() => children ? canLeave() && toggle(path) : run('open', path)}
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
      {failure.kind === 'conflict' && failure.message && <p>{failure.message}</p>}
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
  const { pending, enqueue, saving, saved, failure, busy } = useView();
  const [addingSection, setAddingSection] = useState(false);
  const [focusSection, setFocusSection] = useState<number>();
  const draft = new Map(pending.filter(edit => edit.kind === 'task').map(task => [task.id, !task.done]));
  const shifting = pending.some(edit => edit.kind !== 'task' && edit.kind !== 'add_section');
  const article = useRef<HTMLElement>(null);
  const focusAfterSave = useRef<{ section: number; task: number } | null>(null);
  useLayoutEffect(() => {
    const target = focusAfterSave.current;
    if (!target || saving || pending.length) return;
    focusAfterSave.current = null;
    const section = article.current?.querySelectorAll('section')[target.section];
    const tasks = section?.querySelectorAll<HTMLInputElement>('input[type=checkbox]');
    (tasks?.[target.task] ?? tasks?.[target.task - 1] ?? section?.querySelector<HTMLInputElement>('input:not([type=checkbox])'))?.focus();
  }, [saving, pending]);
  // Slot zero always exists so adding the first ungrouped task keeps the input mounted.
  const sections = checklist.sections.map(({ title, rows }) => ({ title, rows: [...rows] }));
  if (sections[0]?.title !== null) sections.unshift({ title: null, rows: [] });
  pending.forEach((edit, index) => {
    if (edit.kind === 'add_section') sections.push({ title: edit.title, rows: [] });
    if (edit.kind === 'rename' || edit.kind === 'delete_subtree' || edit.kind === 'add_subtask') {
      for (const { rows } of sections) {
        const at = rows.findIndex(row => row.id === edit.id);
        const task = rows[at];
        if (!task || task.kind !== 'task') continue;
        if (edit.kind === 'rename') rows[at] = { ...task, label: edit.label };
        if (edit.kind === 'delete_subtree') rows.splice(at, edit.descendants + 1);
        if (edit.kind === 'add_subtask') {
          let end = at + 1;
          for (const child of rows.slice(end)) {
            if (child.kind !== 'task' || child.depth <= task.depth) break;
            end++;
          }
          rows.splice(end, 0, { kind: 'task', label: edit.label, depth: task.depth + 1, done: false, id: `pending:child-${index}` });
        }
        break;
      }
    }
    if (edit.kind === 'add_task') {
      const rows = sections[edit.section === null ? 0 : edit.section + 1].rows;
      const last = rows.map(row => row.kind).lastIndexOf('task');
      rows.splice(last + 1, 0, { kind: 'task', label: edit.label, depth: 0, done: false, id: `pending:new-${index}` });
    }
  });
  const tasks = sections.flatMap(section => section.rows).filter(row => row.kind === 'task');
  const completed = tasks.filter(task => draft.get(task.id) ?? task.done).length;
  return (
    <article ref={article} className="space-y-7">
      <header className="space-y-2">
        <h1 className="text-3xl font-semibold">{checklist.title}</h1>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span role="status">{completed} of {tasks.length} completed{saving ? ' · Saving…' : failure ? ' · Not saved' : saved ? ' · Saved locally' : ''}</span>
          <button className="border" disabled={busy || !!failure} onClick={() => { if (canLeave()) setAddingSection(!addingSection); }}>Add section</button>
        </div>
      </header>
      <Recovery />
      {addingSection && <AddInput label="Section name" sectionName focus cancel={() => setAddingSection(false)}
        operation={title => ({ kind: 'add_section', title })} submit={title => {
        setFocusSection(sections.length);
        setAddingSection(false);
        enqueue({ kind: 'add_section', title });
      }} />}
      {!tasks.length && sections.length === 1 && !sections[0].rows.length && <p>This checklist is empty.</p>}
      {sections.map((section, index) => (
        <section key={index}>
          {section.title && <h2 className="mb-1 text-lg font-semibold">{section.title}</h2>}
          {section.rows.map((row, position) => {
            if (row.kind === 'note') return <p key={row.id} className="my-3 border-l-2 border-teal-600 pl-3 text-sm whitespace-pre-wrap">{row.text}</p>;
            const done = draft.get(row.id) ?? row.done;
            return (
              <TaskRow key={row.id.split(':')[1]} task={row} done={done} shifting={shifting} commit={edit => {
                const task = section.rows.slice(0, position).filter(item => item.kind === 'task').length;
                focusAfterSave.current = { section: index, task };
                enqueue(edit);
              }} />
            );
          })}
          <AddInput key="input" label={section.title ? `Add task to ${section.title}` : 'Add ungrouped task'}
            focus={focusSection === index} operation={label => ({ kind: 'add_task', section: index ? index - 1 : null, label })}
            submit={label => enqueue({ kind: 'add_task', section: index ? index - 1 : null, label })} />
        </section>
      ))}
    </article>
  );
}
