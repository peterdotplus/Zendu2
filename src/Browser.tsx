import { useView, type Checklist, type Entry } from './workspace';

export function FolderTree({ entries }: { entries: Entry[] }) {
  const { expanded, selected, toggle, busy, run } = useView();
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
              disabled={busy}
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

export function ChecklistView({ checklist }: { checklist: Checklist }) {
  const tasks = checklist.sections.flatMap(section => section.rows).filter(row => row.kind === 'task');
  const completed = tasks.filter(task => task.done).length;
  return (
    <article className="space-y-7">
      <header className="space-y-2">
        <h1 className="text-3xl font-semibold">{checklist.title}</h1>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span>{completed} of {tasks.length} completed · Read-only</span>
          <button className="border" disabled>Add section</button>
        </div>
      </header>
      {!checklist.sections.length && <p>This checklist is empty.</p>}
      {checklist.sections.map(section => (
        <section key={section.span.start}>
          {section.title && <h2 className="mb-1 text-lg font-semibold">{section.title}</h2>}
          {section.rows.map(row => row.kind === 'task' ? (
            <label key={row.id} className="flex items-start gap-3 py-2" style={{ paddingLeft: `min(${row.depth * 1.5}rem, 50%)` }}>
              <input type="checkbox" disabled checked={row.done} className="mt-1 size-4 shrink-0" />
              <span className={row.done ? 'text-zinc-500 line-through dark:text-zinc-400' : ''}>{row.label}</span>
            </label>
          ) : (
            <p key={row.id} className="my-3 border-l-2 border-teal-600 pl-3 text-sm whitespace-pre-wrap">{row.text}</p>
          ))}
        </section>
      ))}
    </article>
  );
}
