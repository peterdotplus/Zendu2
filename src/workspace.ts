import { invoke } from '@tauri-apps/api/core';
import { create } from 'zustand';

type Workspace = { handle: string; name: string; path: string; last_checklist: string | null };
export type Entry = { name: string; path: string; children: Entry[] | null };
type Row =
  | { kind: 'task'; id: string; label: string; done: boolean; depth: number }
  | { kind: 'note'; id: string; text: string };
export type Checklist = {
  title: string;
  sections: { title: string | null; span: { start: number }; rows: Row[] }[];
};

type Action = 'restore_workspace' | 'choose_workspace' | 'check_workspace' | 'refresh' | 'open';
type View = {
  workspace: Workspace | null;
  tree: Entry[];
  expanded: Set<string>;
  selected: string | null;
  checklist: Checklist | null;
  busy: boolean;
  error: string | null;
  fileError: string | null;
  toggle: (path: string) => void;
  run: (action: Action, path?: string) => Promise<void>;
};

function contains(entries: Entry[], path: string): boolean {
  return entries.some(entry => entry.children ? contains(entry.children, path) : entry.path === path);
}

const empty = { tree: [], expanded: new Set<string>(), selected: null, checklist: null, fileError: null };

export const useView = create<View>((set, get) => ({
  ...empty,
  workspace: null,
  busy: false,
  error: null,
  toggle(path) {
    const expanded = new Set(get().expanded);
    if (expanded.has(path)) expanded.delete(path);
    else expanded.add(path);
    set({ expanded });
  },
  async run(action, path) {
    if (get().busy) return;
    set({ busy: true });
    try {
      if (action === 'check_workspace') {
        await invoke(action);
        return;
      }
      if (action === 'restore_workspace' || action === 'choose_workspace') {
        const workspace = await invoke<Workspace | null>(action);
        if (!workspace && action === 'choose_workspace') return;
        set({ ...empty, workspace, error: null });
      }
      const { workspace, selected } = get();
      if (!workspace) return;
      const { handle } = workspace;
      if (action !== 'open') {
        const tree = await invoke<Entry[]>('list_tree', { handle });
        path = action === 'refresh' ? selected ?? undefined : workspace.last_checklist ?? undefined;
        set({ tree, error: null });
        if (!path || !contains(tree, path)) {
          set({ selected: null, checklist: null, fileError: null });
          return;
        }
      }
      if (!path) return;
      const expanded = new Set(get().expanded);
      if (action !== 'refresh') {
        for (let i = path.indexOf('/'); i >= 0; i = path.indexOf('/', i + 1)) expanded.add(path.slice(0, i));
      }
      set({ selected: path, expanded, checklist: null, fileError: null });
      try {
        const checklist = await invoke<Checklist>('open_checklist', { handle, path });
        set({ checklist });
      } catch (reason) {
        set({ fileError: String(reason) });
      }
    } catch (reason) {
      set({ error: String(reason) });
    } finally {
      set({ busy: false });
    }
  },
}));
