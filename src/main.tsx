import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { ChecklistView, FolderTree } from './Browser';
import { CreationControls } from './Creation';
import { useView, waitForIdle } from './workspace';
import { canLeave } from './drafts';
import './style.css';


function App() {
  const { workspace, busy, error, run, selected, checklist, fileError, tree, watchWarning } = useView();
  const [settings, setSettings] = useState(false);
  const desktop = isTauri();
  const navigationLocked = busy || !!useView.getState().failure;

  useEffect(() => {
    if (!desktop) return;
    const guard = getCurrentWindow().onCloseRequested(async event => {
      // Closing via the title bar does not always blur the active WebView input.
      if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
      await waitForIdle();
      const view = useView.getState();
      if (!canLeave() || view.pending.length || view.saving || view.busy) {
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

  useEffect(() => {
    if (!desktop || !workspace) return;
    const { handle } = workspace;
    let stopped = false;
    const current = () => !stopped && useView.getState().workspace?.handle === handle;
    const listener = listen<[string, boolean]>('workspace-change', ({ payload: [key, failed] }) => {
      if (!current() || key !== handle) return;
      if (failed) useView.setState({ watchWarning: true });
      void useView.getState().checkExternal();
    });
    void listener.then(async () => {
      if (!current()) return;
      await invoke('watch_workspace', { handle });
      if (current()) await useView.getState().checkExternal();
    }).catch(() => { if (current()) useView.setState({ watchWarning: true }); });
    return () => {
      stopped = true;
      void listener.then(stop => stop(), () => {});
    };
  }, [desktop, workspace]);

  const choose = async () => {
    await run('choose_workspace');
    setSettings(false);
  };

  return (
    <div className="flex h-screen">
      <aside className="flex w-44 shrink-0 flex-col overflow-y-auto border-r border-zinc-200 bg-zinc-50 p-3 sm:w-56 dark:border-zinc-800 dark:bg-zinc-900">
        <h2 className="px-3 py-4 text-lg font-semibold">Zendu2</h2>
        <CreationControls key={workspace?.handle} />
        {workspace && !error && (
          <nav aria-label="Checklists" className="my-3 border-t border-zinc-200 pt-2 dark:border-zinc-700">
            <button className="mb-2 w-full text-teal-700 dark:text-teal-300" disabled={navigationLocked} onClick={() => run('refresh')}>Refresh</button>
            {watchWarning && <p role="alert" className="px-3 pb-3 text-sm text-amber-800 dark:text-amber-300">Automatic updates may be unavailable. Use Refresh to check for changes.</p>}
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
            {fileError ? <p role="alert">{fileError}</p> : checklist ? <ChecklistView key={selected} checklist={checklist} /> : <p role="status">Loading checklist…</p>}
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
              <p>{busy ? 'Loading…' : tree.length ? 'Select a checklist in the sidebar.' : 'No checklists yet. Choose New checklist to get started.'}</p>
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
