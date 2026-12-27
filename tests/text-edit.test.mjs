import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import ts from 'typescript';
import { loadConversationModule } from './helpers/conversation-module.mjs';
import { mountActionStream } from './helpers/action-stream-hook.mjs';

async function load(path) {
  const source = readFileSync(new URL('../src/' + path + '.ts', import.meta.url), 'utf8');
  const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } })
    .outputText.replace(/from ['"](diff|zod)['"]/g, (_, name) => "from '" + import.meta.resolve(name) + "'");
  return import('data:text/javascript;base64,' + Buffer.from(js).toString('base64'));
}
const { editSpans, lineEndings } = await load('lib/textEdit');
const { PRESET_ACTIONS } = await load('lib/presetActions');
const { actionConfigSchema } = await load('types/config');
const { createConversationWorkspace } = await loadConversationModule('conversation/workspace');
const preset = PRESET_ACTIONS.find(p => p.template.actionType === 'edit').template;
const action = actionConfigSchema.parse({ ...preset, id: preset.defaultIdPrefix, providerId: 'provider' });

test('proofread is a configurable API-backed editing action in both languages', () => {
  assert.equal(action.actionType, 'edit');
  assert.match(action.promptTemplate, /\{text\}/);
  assert.match(preset.promptTemplateZh, /\{text\}/);
  assert.equal(action.enabled, true);
});

test('inline changes preserve both sides, including CJK, line breaks, whitespace, emoji and long rewrites', () => {
  assert.equal(lineEndings('a\r\nb\rc'), 'a\nb\nc');
  for (const [before, after] of [
    ['他去上班班了。', '他去上班了。'],
    ['a  b\n👩🏽‍💻\t<b>', 'a b\n👩🏽‍💻\t<em>'], ['abc', ''], ['', 'xyz'],
    ['same', 'same'], ['x'.repeat(80001), 'long'],
  ]) {
    const parts = editSpans(before, after);
    assert.equal(parts.filter(x => x.kind !== 'add').map(x => x.text).join(''), before);
    assert.equal(parts.filter(x => x.kind !== 'remove').map(x => x.text).join(''), after);
  }
  const changes = editSpans('I has tea', 'I have tea');
  assert.deepEqual(changes.map(x => x.kind), ['same', 'remove', 'add', 'same']);
  assert.deepEqual(editSpans('Its time', "It's time").filter(x => x.kind !== 'same'), [{ kind: 'add', text: "'" }]);
});

test('normal and pinned selections retain distinct live handles, history and revised prompts have none', async t => {
  const h = mountActionStream({ isPinned: true, editSelectionId: 7, config: {
    actions: [action], providers: [{ id: 'provider', models: ['model'] }],
  } });
  t.after(h.unmount);
  await h.hook.handleTriggerAction(action);
  const first = h.calls.find(x => x.command === 'trigger_api_action').args;
  assert.equal(first.promptOverride, action.promptTemplate);
  assert.ok(!('editSelectionId' in first));
  h.emit('token', { ...first, token: 'first answer' });
  h.emit('done', first);
  await h.hook.handleBubbleAction(action.id, 'second selection', 'click', 8);
  const second = h.calls.filter(x => x.command === 'trigger_api_action').at(-1).args;
  h.emit('token', { ...second, token: 'second answer' });
  h.emit('done', second);
  const [a, b] = h.workspace.getSnapshot().tabs;
  assert.equal(a.editSelectionId, 7);
  assert.equal(b.editSelectionId, 8);
  const pending = h.workspace.beginSave(b.id);
  const saved = pending.data;
  assert.ok(!JSON.stringify(saved).includes('editSelectionId'));
  h.workspace.completeSave(pending.ticket, 'saved-edit');
  const restored = createConversationWorkspace();
  restored.restore(saved, []);
  assert.equal(restored.getSnapshot().active.action.actionType, 'edit');
  assert.equal(restored.getSnapshot().active.editSelectionId, undefined);
  const revBeforeApply = h.workspace.getSnapshot().tabs[1].revision;
  h.workspace.markEditApplied(b.id, b.turns[0].id);
  assert.equal(h.workspace.getSnapshot().tabs[1].editSelectionId, undefined);
  assert.equal(h.workspace.getSnapshot().tabs[1].appliedEditTurnId, b.turns[0].id);
  assert.equal(h.workspace.getSnapshot().tabs[1].revision, revBeforeApply);
  h.workspace.chooseModel('model-2');
  assert.ok(!JSON.stringify(h.workspace.beginSave(b.id).data).includes('appliedEditTurnId'));
  h.workspace.edit(0, 'different text', 5);
  assert.equal(h.workspace.getSnapshot().active.editSelectionId, undefined);
  assert.equal(h.workspace.getSnapshot().active.appliedEditTurnId, undefined);
});

test('thinking parser preserves leading indentation after closing think tag', async () => {
  const { parseThinkingAndMain } = await load('lib/thinkingParser');
  const parsed = parseThinkingAndMain('<think>check spacing</think>\n    indented line');
  assert.equal(parsed.thinkingText, 'check spacing');
  assert.equal(parsed.mainText, '    indented line');
  assert.equal(parsed.isThinking, false);
});
