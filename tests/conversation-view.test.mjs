import test from 'node:test';
import assert from 'node:assert/strict';
import { mountConversationView, nodes } from './helpers/conversation-view.mjs';
const action={id:'a',name:'Action',icon:'Sparkles',providerId:'p'};

test('finished editing selection and follow-up turns preview replacement against original text while keeping applied state', () => {
  const editing = { ...action, actionType: 'edit' };
  const input = { action: editing, selectedText: '  old', editSelectionId: 42 };
  const selected = turn({ kind: 'selection', prompt: '  old', answer: '<think>reasoning</think>\n  new' });
  const { view } = mount(conversation({ ...input, turns: [selected] }));
  const preview = nodes(view.tree, 'EditPreview')[0].props;
  assert.equal(preview.original, '  old');
  assert.equal(preview.corrected, '  new');
  assert.equal(preview.selectionId, 42);
  assert.equal(preview.applied, false);

  const followUp = turn({ id: 't2', kind: 'followUp', prompt: 'make formal', answer: '  formal' });
  view.render({ conversation: conversation({ ...input, turns: [selected, followUp], appliedEditTurnId: 't2' }) });
  const previews = nodes(view.tree, 'EditPreview');
  assert.equal(previews.length, 2);
  assert.equal(previews[1].props.original, '  old');
  assert.equal(previews[1].props.corrected, '  formal');
  assert.equal(previews[1].props.applied, true);
  assert.equal(previews[1].props.selectionId, undefined);

  for (const patch of [{ status: 'streaming' }, { status: 'canceled' }, { status: 'error' },
    { answer: '<think>unfinished' }, { answer: '   ' }]) {
    view.render({ conversation: conversation({ ...input, turns: [{ ...selected, ...patch }] }) });
    assert.equal(nodes(view.tree, 'EditPreview').length, 0);
  }
  view.render({ conversation: conversation({ ...input, selectedText: '', turns: [{ ...selected, kind: 'followUp' }] }) });
  assert.equal(nodes(view.tree, 'EditPreview').length, 0);
});
const turn=(patch={})=>({id:'t1',kind:'followUp',prompt:'question',answer:'literal\n\n---\n**追问：** still answer\n\n<!-- iox:answer -->\n\ntext',model:'historic',duration:1.7,status:'complete',...patch});
const conversation=(patch={})=>({id:'c1',action,selectedText:'',selectedModel:'current',thinkingMode:'quick',initialInput:'',turns:[turn()],generation:null,error:null,...patch});
function mount(c=conversation()) {const calls=[];return {calls,view:mountConversationView({conversation:c,providers:[],isPinned:false,tabs:[{id:'c1',title:'One',isLoading:false},{id:'c2',title:'Two',isLoading:false}],activeTabId:'c1',chatSessions:{isPanelOpen:false,sessions:[]},onSelectTab:id=>calls.push(id),onCloseTab(){},onCloseOtherTabs(){},onCloseLeftTabs(){},onCloseRightTabs(){},onNewChat(){},onModelChange(){},onSendFollowUp(){},onCancel(){},onPinToggle(){},onClose(){}})};}
test('ResultCard renders structured turns literally and uses persisted turn metadata',()=>{const {view}=mount();assert.equal(nodes(view.tree,'MarkdownContent')[0]?.props.content,turn().answer);assert.equal(nodes(view.tree,'ResponseToolbar')[0]?.props.durationSeconds,1.7);assert.equal(nodes(view.tree,'UserBubble')[0]?.props.content,'question');assert.ok(nodes(view.tree,'span').some(n=>n.props.children.includes('historic')));});
test('ResultCard delegates tab changes and never restores a local transcript snapshot',()=>{const {view,calls}=mount();let header=nodes(view.tree,'CardHeader')[0];header.props.onSelectTab('c2');assert.deepEqual(calls,['c2']);assert.equal(nodes(view.tree,'CardHeader')[0].props.activeTabId,'c1');view.render({conversation:conversation({id:'c2',selectedModel:'other',turns:[turn({answer:'second',model:'second-model',duration:9})]}),activeTabId:'c2'});assert.equal(nodes(view.tree,'MarkdownContent')[0]?.props.content,'second');assert.equal(nodes(view.tree,'ResponseToolbar')[0]?.props.durationSeconds,9);});
test('first follow-up waiting for tokens keeps its user bubble and spinner',()=>{const {view}=mount(conversation({turns:[turn({answer:'',status:'streaming'})],generation:{id:'g'}}));assert.equal(nodes(view.tree,'UserBubble')[0]?.props.content,'question');assert.equal(nodes(view.tree,'LoadingState').length,1);});
test('a failed latest turn keeps previous completed answers visible',()=>{const {view}=mount(conversation({turns:[turn({answer:'previous'}),turn({id:'t2',answer:'',prompt:'next',status:'error',error:'failed'})],error:'failed'}));assert.equal(nodes(view.tree,'MarkdownContent')[0]?.props.content,'previous');});

test('draft survives updates to the same conversation and resets on conversation switch',()=>{const {view}=mount(conversation({initialInput:'prefill'}));assert.equal(nodes(view.tree,'PromptBar')[0].props.value,'prefill');nodes(view.tree,'PromptBar')[0].props.onChange('user draft');view.render({conversation:conversation({initialInput:'prefill',turns:[turn({answer:'updated'})]})});assert.equal(nodes(view.tree,'PromptBar')[0].props.value,'user draft');view.render({conversation:conversation({id:'c2',initialInput:'other prefill'})});assert.equal(nodes(view.tree,'PromptBar')[0].props.value,'other prefill');});
test('latest answer tools read only the latest answer',()=>{const {view}=mount(conversation({turns:[turn({answer:'<think>unfinished older reasoning'}),turn({id:'t2',answer:'new complete answer'})]}));nodes(view.tree,'CardHeader')[0].props.tools.props.onClick();assert.deepEqual(view.copied,['new complete answer']);});

test('follow-up submission preserves leading and trailing whitespace',()=>{const {view}=mount();const submitted=[];view.render({onSendFollowUp:prompt=>submitted.push(prompt)});const prompt='  \n\nquestion\n\n  ';nodes(view.tree,'PromptBar')[0].props.onSubmit(prompt);assert.deepEqual(submitted,[prompt]);});
