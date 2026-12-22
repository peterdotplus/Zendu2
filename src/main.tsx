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

function SampleChecklist() {
  return (
    <article className="mx-auto max-w-2xl space-y-7 p-5 wrap-anywhere sm:p-9">
      <header className="space-y-2">
        <p className="text-sm text-teal-700 dark:text-teal-300">Sample · peter.plus / Marketing</p>
        <h1 className="text-3xl font-semibold">Marketing</h1>
        <div className="flex flex-wrap items-center justify-between gap-2 text-sm">
          <span>2 of 6 completed · Read-only</span>
          <button disabled className="border">Add section</button>
        </div>
      </header>
      <section>
        <h2 className="mb-1 text-lg font-semibold">Today</h2>
        <Task label="Follow up" />
        <Task label="Publish LinkedIn post" done />
        <Task label="Follow up" />
      </section>
      <section>
        <h2 className="mb-1 text-lg font-semibold">This week</h2>
        <Task label="Prepare case study" />
        <div className="pl-6">
          <Task label="Collect screenshots" done />
          <Task label="Write café introduction ☕" />
        </div>
        <p className="mt-4 border-l-2 border-teal-600 pl-3 text-sm">Keep client names out of the screenshots.</p>
      </section>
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
