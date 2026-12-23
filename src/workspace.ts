import { invoke } from '@tauri-apps/api/core';
import { create } from 'zustand';
import { canLeave, clearChecklistDrafts, copyDrafts, hasChecklistDraft, hasDraft } from './drafts';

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
export type SectionMove = { kind: 'move_section'; start: number; direction: 'up' | 'down' };
export type Operation = Task | RowEdit | SectionMove | { kind: 'add_section'; title: string } | { kind: 'add_task'; section: number | null; label: string };
export type Creation = 'folder' | 'checklist';
type Action = 'restore_workspace' | 'choose_workspace' | 'check_workspace' | 'refresh' | 'open';
type Failure = { kind: 'conflict' | 'stale' | 'io'; message?: string };
type View = {
  pending: Operation[];
  watchWarning: boolean;
  checkExternal: () => Promise<void>;
  directory: string;
  createItem: (kind: Creation, name: string, nameInput: HTMLInputElement | null) => Promise<void>;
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
  run: (action: Action, path?: string, submittedInput?: HTMLInputElement | null) => Promise<void>;
};

function contains(entries: Entry[], path: string, folder = false): boolean {
  return entries.some(entry => entry.path === path ? !!entry.children === folder :
    !!entry.children && path.startsWith(`${entry.path}/`) && contains(entry.children, path, folder));
}

// A second navigation request while saving supersedes the first, not the save itself.
let navigation = 0;
let inspection = 0;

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

const empty = { watchWarning: false, directory: '', tree: [], expanded: new Set<string>(), selected: null, checklist: null, fileError: null };

export const useView = create<View>((set, get) => ({
  ...empty,
  pending: [],
  saving: false,
  saved: false,
  failure: null,
  async checkExternal() {
    const request = ++inspection;
    if (get().saving || get().busy) await waitForIdle();
    const { workspace, selected, checklist, error } = get();
    if (!workspace || request !== inspection || error) return;
    const { handle } = workspace;
    const current = () => request === inspection && get().workspace === workspace && get().selected === selected
      && get().checklist === checklist && !get().busy && !get().saving;
    try {
      const tree = await invoke<Entry[]>('list_tree', { handle });
      if (!current()) return;
      const directory = get().directory;
      set({ tree, directory: directory && contains(tree, directory, true) ? directory : '' });
      if (!selected) return;
      const present = contains(tree, selected);
      if (present && checklist) {
        const changed = await invoke<boolean>('checklist_changed', { handle, path: selected, revision: checklist.revision });
        if (!changed || !current()) return;
      }
      if (get().pending.length || hasChecklistDraft() || get().failure) {
        set({ failure: { kind: 'conflict' }, saved: false });
        return;
      }
      if (!present) {
        set({ selected: null, checklist: null, fileError: null, saved: false });
        return;
      }
      // Freeze editing only during a confirmed reload, not while probing unchanged files.
      set({ busy: true, saved: false, checklist: null });
      try {
        const updated = await invoke<Checklist>('open_checklist', { handle, path: selected });
        set({ checklist: updated, fileError: null });
      } catch (reason) {
        set({ checklist: null, fileError: String(reason) });
      } finally {
        set({ busy: false });
      }
    } catch (reason) {
      if (!current()) return;
      set({ watchWarning: true });
      if (!hasDraft() && !get().pending.length && !get().failure) {
        try { await invoke('check_workspace'); } catch { if (current()) set({ error: String(reason) }); }
      }
    }
  },
  async createItem(kind, name, nameInput) {
    const { workspace, directory, busy, pending, saving } = get();
    if (!workspace || busy || saving || pending.length || get().failure) throw new Error('Wait for the current operation to finish.');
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
      // The creation form stays mounted until this navigation completes.
            await get().run('open', path, nameInput);
    } finally {
      set({ busy: false });
    }
  },
  enqueue(edit) {
    const { busy, pending, failure, saving } = get();
    if (busy || failure || pending[0]?.kind === 'move_section' || (edit.kind === 'move_section' && (saving || pending.length))) return;
    set({ pending: [...pending, edit], saved: false });
    if (!saving) void get().save();
  },
  async save(asCopy = false) {
    if (get().saving) return;
    const fields = asCopy ? copyDrafts() : [];
    if (!fields) return;
    if (!get().pending.length && !fields.length) {
      if (asCopy) set({ failure: { kind: 'conflict', message: 'No draft remains to copy. Reload from disk to continue.' } });
      return;
    }
    const { workspace, selected } = get();
    const current = () => get().workspace?.handle === workspace?.handle && get().selected === selected;
    set({ saving: true, failure: asCopy ? get().failure : null });
    try {
      while (get().pending.length || fields.length) {
        const { checklist, pending } = get();
        if (!workspace || !selected || !checklist) throw { kind: 'stale' };
        const operations = asCopy ? [...pending, ...fields] : pending.slice(0, 1);
        const [path, confirmed] = await invoke<[string, Checklist]>('apply_edit', {
          handle: workspace.handle, path: selected, revision: checklist.revision, operations, asCopy,
        });
        if (!current()) return;
        if (get().checklist !== checklist || get().pending[0] !== pending[0]) throw { kind: 'stale' };
        if (asCopy) {
          clearChecklistDrafts();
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
      set({ failure: asCopy ? { kind: 'conflict', message: failure?.message ?? 'Could not save the copy.' } : failure?.kind ? failure : { kind: 'io', message: String(reason) } });
    } finally {
      if (current()) set({ saving: false });
    }
  },
  discard() {
    if (get().saving || !get().failure) return;
    clearChecklistDrafts();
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
  async run(action, path, submittedInput) {
    if (get().busy) return;
    if (action === 'check_workspace') {
      return get().checkExternal();
    }
    if (!canLeave(submittedInput) || get().failure) return;
    const request = ++navigation;
    if (get().saving) await waitForIdle();
    if (request !== navigation || get().busy || get().failure || get().pending.length || !canLeave(submittedInput)) return;
    ++inspection;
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
