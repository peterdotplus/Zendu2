import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { createServer } from 'vite';

// Load the real TypeScript store through the project's existing Vite transform.
const server = await createServer({
  configFile: false,
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
const { useView, waitForIdle } = await server.ssrLoadModule('/src/workspace.ts');
const view = useView.getState;
const initial = view();
const doc = revision => ({ revision, title: 'Tasks', sections: [] });
const add = label => ({ kind: 'add_task', section: null, label });
const toggle = done => ({ kind: 'task', id: 'r0:9', label: 'One', depth: 0, done });

beforeEach(() => {
  globalThis.window = {};
  useView.setState({ ...initial, workspace: { handle: 'A' }, selected: 'Tasks.md', checklist: doc('r0') });
});
after(async () => { delete globalThis.window; await server.close(); });

test('ten additions drain in order before an immediate list switch', async () => {
  const calls = [];
  mockIPC(async (command, args) => {
    if (command === 'open_checklist') { calls.push(args.path); return doc('other'); }
    calls.push([args.revision, args.operations[0].label]);
    return [args.path, doc(`r${calls.length}`)];
  });
  const labels = Array.from({ length: 10 }, (_, i) => `Entry ${i}`);
  for (const label of labels) view().enqueue(add(label));
  assert.equal(view().pending.length, 10);
  await view().run('open', 'Other.md');
  assert.deepEqual(calls, [...labels.map((label, i) => [`r${i}`, label]), 'Other.md']);
  assert.equal(view().checklist.revision, 'other');
  assert.equal(view().pending.length, 0);
});

test('repeated toggles use the confirmed revision even after appending a heading', async () => {
  const ids = [];
  mockIPC((_command, args) => {
    ids.push(args.operations[0].id);
    return [args.path, doc(`r${ids.length}`)];
  });
  view().enqueue({ kind: 'add_section', title: 'Later' });
  for (const done of [false, true, false]) view().enqueue(toggle(done));
  await waitForIdle();
  assert.deepEqual(ids, [undefined, 'r1:9', 'r2:9', 'r3:9']);
  assert.equal(view().saved, true);
});

test('failed writes cancel navigation and retry only the unconfirmed suffix', async () => {
  const calls = [];
  mockIPC((_command, args) => {
    calls.push([args.revision, args.operations[0].label]);
    if (calls.length === 2) throw { kind: 'io', message: 'locked' };
    return [args.path, doc(`r${calls.length}`)];
  });
  for (const label of ['One', 'Two', 'Three']) view().enqueue(add(label));
  await view().run('open', 'Other.md');
  assert.equal(view().selected, 'Tasks.md');
  assert.equal(view().failure.kind, 'io');
  assert.deepEqual(view().pending, [add('Two'), add('Three')]);
  await view().save();
  assert.deepEqual(calls, [['r0', 'One'], ['r1', 'Two'], ['r1', 'Two'], ['r3', 'Three']]);
  assert.equal(view().saved, true);
});

for (const change of [{ selected: 'Other.md' }, { workspace: { handle: 'B' } }]) {
  test(`late save cannot update a different ${change.selected ? 'file' : 'workspace'}`, async () => {
    const response = Promise.withResolvers();
    mockIPC(() => response.promise);
    view().enqueue(add('Old'));
    const replacement = { ...view(), ...change, checklist: doc('new'), pending: [add('New')] };
    useView.setState(replacement);
    response.resolve(['Tasks.md', doc('late')]);
    await new Promise(resolve => setImmediate(resolve));
    assert.deepEqual(view(), replacement);
  });
}
