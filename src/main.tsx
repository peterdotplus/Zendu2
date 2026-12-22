import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { create } from 'zustand';
import './style.css';

type Workspace = { handle: string; name: string; path: string };
type Action = 'restore_workspace' | 'choose_workspace' | 'check_workspace';
type View = {
  workspace: Workspace | null;
  busy: boolean;
  error: string | null;
  run: (action: Action) => Promise<void>;
};

const useView = create<View>((set, get) => ({
  workspace: null,
  busy: false,
  error: null,
  async run(action) {
    if (get().busy) return;
    set({ busy: true });
    try {
      const workspace = await invoke<Workspace | null>(action);
      if (workspace || action !== 'choose_workspace') {
        set({ workspace, error: null });
      }
    } catch (reason) {
      set({ error: String(reason) });
    } finally {
      set({ busy: false });
    }
  },
}));

function App() {
  const { workspace, busy, error, run } = useView();
  const [settings, setSettings] = useState(false);
  const desktop = isTauri();

  useEffect(() => {
    if (!desktop) return;
    void run('restore_workspace');
    const check = () => {
      const view = useView.getState();
      if (view.workspace && !view.error) void run('check_workspace');
    };
    window.addEventListener('focus', check);
    return () => window.removeEventListener('focus', check);
  }, [desktop, run]);

  const choose = async () => {
    await run('choose_workspace');
    setSettings(false);
  };

  return (
    <div className="flex h-screen">
      <aside className="flex w-44 shrink-0 flex-col overflow-y-auto border-r border-zinc-200 bg-zinc-50 p-3 sm:w-56 dark:border-zinc-800 dark:bg-zinc-900">
        <h2 className="px-3 py-4 text-lg font-semibold">Zendu2</h2>
        <p className="px-3 py-2 text-sm font-medium wrap-anywhere" title={workspace?.path}>
          {workspace?.name ?? 'No folder open'}
        </p>
        <button disabled>New folder</button>
        <button disabled>New checklist</button>
        <nav className="mt-auto grid gap-2 pt-6" aria-label="Workspace settings">
          <button aria-expanded={settings} onClick={() => setSettings(!settings)}>Settings</button>
          {settings && <button disabled={!desktop || busy} onClick={choose}>Change folder</button>}
        </nav>
      </aside>
      <main className="min-w-0 flex-1 overflow-y-auto p-6" aria-busy={busy}>
        <div className="mx-auto flex min-h-full max-w-md flex-col items-start justify-center gap-4 wrap-anywhere">
          {error ? (
            <>
              <h1 className="text-xl font-semibold">Couldn’t open folder</h1>
              <p role="alert">{error}</p>
              <div className="flex flex-wrap gap-3">
                <button className="border" disabled={busy} onClick={() => run('restore_workspace')}>Retry</button>
                <button className="primary" disabled={busy} onClick={choose}>Choose another folder</button>
              </div>
            </>
          ) : workspace ? (
            <>
              <h1 className="text-2xl font-semibold">{workspace.name}</h1>
              <p className="text-sm opacity-75">{workspace.path}</p>
              <p>Folder connected. Checklist browsing isn’t available yet.</p>
            </>
          ) : (
            <>
              <h1 className="text-2xl font-semibold">Open a workspace</h1>
              <p>{desktop ? 'Choose a local folder. Zendu2 will remember it without adding files to it.' : 'Use the Zendu2 desktop app to choose a folder.'}</p>
              <button className="primary" disabled={!desktop || busy} onClick={choose}>Open folder</button>
            </>
          )}
        </div>
      </main>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
