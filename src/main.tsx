import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { ChecklistView, FolderTree } from './Browser';
import { useView } from './workspace';
import './style.css';


function App() {
  const { workspace, busy, error, run, selected, checklist, fileError, tree } = useView();
  const [settings, setSettings] = useState(false);
  const desktop = isTauri();
  const navigationLocked = busy || useView.getState().pending.length > 0;

  useEffect(() => {
    if (!desktop) return;
    const guard = getCurrentWindow().onCloseRequested(async event => {
      if (useView.getState().saving) {
        await new Promise<void>(resolve => {
          const stop = useView.subscribe(view => {
            if (!view.saving) { stop(); resolve(); }
          });
        });
      }
      if (useView.getState().pending.length) {
        event.preventDefault();
        document.querySelector('[role="alert"]')?.scrollIntoView();
      }
    });
    void run('restore_workspace');
    const check = () => {
      const view = useView.getState();
      if (view.workspace && !view.error) void run('check_workspace');
    };
    window.addEventListener('focus', check);
    return () => {
      window.removeEventListener('focus', check);
      void guard.then(unlisten => unlisten());
    };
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
        {workspace && !error && (
          <nav aria-label="Checklists" className="my-3 border-t border-zinc-200 pt-2 dark:border-zinc-700">
            <button className="mb-2 w-full text-teal-700 dark:text-teal-300" disabled={navigationLocked} onClick={() => run('refresh')}>Refresh</button>
            <FolderTree entries={tree} />
          </nav>
        )}
        <nav className="mt-auto grid gap-2 pt-6" aria-label="Workspace settings">
          <button aria-expanded={settings} onClick={() => setSettings(!settings)}>Settings</button>
          {settings && <button disabled={!desktop || navigationLocked} onClick={choose}>Change folder</button>}
        </nav>
      </aside>
      <main className="min-w-0 flex-1 overflow-y-auto p-6" aria-busy={busy}>
        {selected && !error ? (
          <div className="mx-auto max-w-2xl space-y-3 wrap-anywhere">
            <p className="text-sm text-teal-700 dark:text-teal-300">{selected.slice(0, -3).split('/').join(' / ')}</p>
            {fileError ? <p role="alert">{fileError}</p> : checklist ? <ChecklistView checklist={checklist} /> : <p role="status">Loading checklist…</p>}
          </div>
        ) : (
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
              <p>{busy ? 'Loading…' : tree.length ? 'Select a checklist in the sidebar.' : 'No checklists found. Add a Markdown file in Explorer and click Refresh.'}</p>
            </>
          ) : (
            <>
              <h1 className="text-2xl font-semibold">Open a workspace</h1>
              <p>{desktop ? 'Choose a local folder. Zendu2 will remember it without adding files to it.' : 'Use the Zendu2 desktop app to choose a folder.'}</p>
              <button className="primary" disabled={!desktop || busy} onClick={choose}>Open folder</button>
            </>
          )}
        </div>
        )}
      </main>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
