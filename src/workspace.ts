import { invoke } from '@tauri-apps/api/core';
import { create } from 'zustand';
import { canLeave, hasDraft } from './drafts';

type Workspace = { handle: string; name: string; path: string; last_checklist: string | null };
export type Entry = { name: string; path: string; children: Entry[] | null };
type Row =
  | { kind: 'task'; id: string; label: string; done: boolean; depth: number }
  | { kind: 'note'; id: string; text: string };
export type Task = Extract<Row, { kind: 'task' }>;
export type Checklist = {
  revision: string;
  title: string;
  sections: { title: string | null; span: { start: number }; rows: Row[] }[];
};

export type RowEdit =
  | { kind: 'rename' | 'add_subtask'; id: string; label: string }
  | { kind: 'delete_subtree'; id: string; descendants: number };
type Operation = Task | RowEdit | { kind: 'add_section'; title: string } | { kind: 'add_task'; section: number | null; label: string };
export type Creation = 'folder' | 'checklist';
type Action = 'restore_workspace' | 'choose_workspace' | 'check_workspace' | 'refresh' | 'open';
type Failure = { kind: 'conflict' | 'stale' | 'io'; message?: string };
type View = {
  pending: Operation[];
  directory: string;
  createItem: (kind: Creation, name: string) => Promise<void>;
  saving: boolean;
  saved: boolean;
  failure: Failure | null;
  enqueue: (edit: Operation) => void;
  save: (asCopy?: boolean) => Promise<void>;
  discard: () => void;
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

// A second navigation request while saving supersedes the first, not the save itself.
let navigation = 0;

export function waitForIdle(): Promise<void> {
  const { busy, saving } = useView.getState();
  if (!busy && !saving) return Promise.resolve();
  return new Promise(resolve => {
    const stop = useView.subscribe(view => {
      if (view.busy || view.saving) return;
      stop();
      resolve();
    });
  });
}

function reconcile(pending: Operation[], previous: Checklist, confirmed: Checklist): Operation[] {
  // Only marker toggles and appended headings preserve all previous row offsets.
  const [accepted, ...remaining] = pending;
  if (accepted.kind !== 'task' && accepted.kind !== 'add_section') return remaining;
  return remaining.map(edit => {
    if (edit.kind !== 'task' || !edit.id.startsWith(`${previous.revision}:`)) return edit;
    const id = confirmed.revision + edit.id.slice(previous.revision.length);
    return { ...edit, id };
  });
}

const empty = { directory: '', tree: [], expanded: new Set<string>(), selected: null, checklist: null, fileError: null };

export const useView = create<View>((set, get) => ({
  ...empty,
  pending: [],
  saving: false,
  saved: false,
  failure: null,
  async createItem(kind, name) {
    const { workspace, directory, busy, pending, saving } = get();
    if (!workspace || busy || saving || pending.length) throw new Error('Wait for the current operation to finish.');
    set({ busy: true });
    try {
      const handle = workspace.handle;
      const path = await invoke<string>(`create_${kind}`, { handle, parent: directory, name });
      const tree = await invoke<Entry[]>('list_tree', { handle });
      const expanded = new Set(get().expanded);
      if (directory) expanded.add(directory);
      if (kind === 'folder') {
        expanded.add(path);
        set({ tree, directory: path, expanded });
        return;
      }
      set({ tree, expanded });
      set({ busy: false });
      await get().run('open', path);
    } finally {
      set({ busy: false });
    }
  },
  enqueue(edit) {
    const { busy, pending, failure, saving } = get();
    if (busy || failure) return;
    set({ pending: [...pending, edit], saved: false });
    if (!saving) void get().save();
  },
  async save(asCopy = false) {
    if (get().saving || !get().pending.length || (asCopy && !canLeave())) return;
    const { workspace, selected } = get();
    const current = () => get().workspace?.handle === workspace?.handle && get().selected === selected;
    set({ saving: true, failure: asCopy ? get().failure : null });
    try {
      while (get().pending.length) {
        const { checklist, pending } = get();
        if (!workspace || !selected || !checklist) throw { kind: 'stale' };
        const operations = asCopy ? pending : pending.slice(0, 1);
        const [path, confirmed] = await invoke<[string, Checklist]>('apply_edit', {
          handle: workspace.handle, path: selected, revision: checklist.revision, operations, asCopy,
        });
        if (!current()) return;
        if (get().checklist !== checklist || get().pending[0] !== pending[0]) throw { kind: 'stale' };
        if (asCopy) {
          set({ selected: path, pending: [], checklist: null, saving: false, failure: null });
          await get().run('refresh');
          return;
        }
        const remaining = reconcile(get().pending, checklist, confirmed);
        set({ checklist: confirmed, pending: remaining, saved: !remaining.length });
      }
    } catch (reason) {
      if (!current()) return;
      const failure = reason as Failure;
      set({ failure: failure?.kind ? failure : { kind: 'io', message: String(reason) } });
    } finally {
      if (current()) set({ saving: false });
    }
  },
  discard() {
    if (get().saving || !get().failure || !canLeave()) return;
    set({ pending: [], failure: null, checklist: null });
    void get().run('refresh');
  },
  workspace: null,
  busy: false,
  error: null,
  toggle(path) {
    const expanded = new Set(get().expanded);
    if (expanded.has(path)) expanded.delete(path);
    else if (path) expanded.add(path);
    set({ expanded, directory: path });
  },
  async run(action, path) {
    if (get().busy) return;
    if (action === 'check_workspace') {
      const { workspace } = get();
      if (!workspace || get().pending.length || hasDraft()) return;
      try {
        await invoke(action);
      } catch (reason) {
        if (get().workspace === workspace && !get().busy && !get().pending.length && !hasDraft()) set({ error: String(reason) });
      }
      return;
    }
    if (!canLeave()) return;
    const request = ++navigation;
    if (get().saving) await waitForIdle();
    if (request !== navigation || get().busy || get().pending.length || !canLeave()) return;
    set({ busy: true });
    try {
      if (action === 'restore_workspace' || action === 'choose_workspace') {
        const workspace = await invoke<Workspace | null>(action);
        if (!workspace && action === 'choose_workspace') return;
        set({ ...empty, workspace, error: null, saved: false });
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
      const directory = path.split('/').slice(0, -1).join('/');
      set({ selected: path, expanded, directory, checklist: null, fileError: null, saved: false });
      try {
        const checklist = await invoke<Checklist>('open_checklist', { handle, path });
        if (get().workspace === workspace && get().selected === path) set({ checklist });
      } catch (reason) {
        if (get().workspace === workspace && get().selected === path) set({ fileError: String(reason) });
      }
    } catch (reason) {
      set({ error: String(reason) });
    } finally {
      set({ busy: false });
    }
  },
}));
