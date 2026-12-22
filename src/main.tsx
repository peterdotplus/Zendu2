import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { create } from 'zustand';
import './style.css';

type View = 'Empty view' | 'Sample checklist';
const useView = create<{ view: View; select: (view: View) => void }>((set) => ({
  view: 'Empty view',
  select: (view) => set({ view }),
}));

function Task({ label, done = false }: { label: string; done?: boolean }) {
  return (
    <label className="flex items-start gap-3 py-2">
      <input type="checkbox" disabled checked={done} className="mt-1 size-4 shrink-0" />
      <span className={done ? 'text-zinc-500 line-through dark:text-zinc-400' : ''}>
        {label}
      </span>
    </label>
  );
}

type Row =
  | { kind: 'task'; id: string; label: string; done: boolean; depth: number }
  | { kind: 'note'; id: string; text: string };

type Checklist = {
  title: string;
  sections: { title: string | null; span: { start: number }; rows: Row[] }[];
};

function SampleChecklist() {
  const [sample, setSample] = useState<Checklist>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    if (!isTauri()) {
      setError('Open Zendu2 in the desktop app to view the Rust-parsed sample.');
      return;
    }
    invoke<Checklist>('sample_checklist').then(setSample).catch((reason) => setError(String(reason)));
  }, []);

  if (error) return <p role="alert" className="p-5">{error}</p>;
  if (!sample) return <p role="status" className="p-5">Loading sample…</p>;
  const tasks = sample.sections.flatMap(({ rows }) => rows).filter(row => row.kind === 'task');
  const completed = tasks.filter(task => task.done).length;

  return (
    <article className="mx-auto max-w-2xl space-y-7 p-5 wrap-anywhere sm:p-9">
      <header className="space-y-2">
        <p className="text-sm text-teal-700 dark:text-teal-300">Sample · peter.plus / Marketing</p>
        <h1 className="text-3xl font-semibold">{sample.title}</h1>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span>{completed} of {tasks.length} completed · Read-only</span>
          <button disabled className="border">Add section</button>
        </div>
      </header>
      {sample.sections.map(section => (
        <section key={section.span.start}>
          {section.title && <h2 className="mb-1 text-lg font-semibold">{section.title}</h2>}
          {section.rows.map(row => row.kind === 'task' ? (
            <div key={row.id} style={{ paddingLeft: `min(${row.depth * 1.5}rem, 50%)` }}>
              <Task label={row.label} done={row.done} />
            </div>
          ) : (
            <p key={row.id} className="mt-4 border-l-2 border-teal-600 pl-3 text-sm whitespace-pre-wrap">
              {row.text}
            </p>
          ))}
        </section>
      ))}
    </article>
  );
}

function App() {
  const { view, select } = useView();
  return (
    <div className="flex h-screen">
      <aside className="w-44 shrink-0 overflow-y-auto border-r border-zinc-200 bg-zinc-50 p-3 sm:w-56 dark:border-zinc-800 dark:bg-zinc-900">
        <h2 className="px-3 py-4 text-lg font-semibold">Zendu2</h2>
        <nav aria-label="Views" className="grid gap-2">
          {(['Empty view', 'Sample checklist'] as const).map((name) => (
            <button key={name} aria-pressed={view === name} onClick={() => select(name)}>
              {name}
            </button>
          ))}
        </nav>
        <div className="mt-6 grid border-t border-zinc-200 pt-4 dark:border-zinc-700">
          <p className="px-3 pb-2 text-sm">No folder open</p>
          <button disabled>Open folder</button>
          <button disabled>New folder</button>
          <button disabled>New checklist</button>
        </div>
      </aside>
      <main className="min-w-0 flex-1 overflow-y-auto" aria-label={view}>
        {view === 'Sample checklist' && <SampleChecklist />}
      </main>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
