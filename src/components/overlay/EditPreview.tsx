import { useMemo, useState } from 'react';
import { Check, Replace } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from '@/hooks/useTranslation';
import { useCopyFeedback } from '@/hooks/useCopyFeedback';
import { editSpans, lineEndings } from '@/lib/textEdit';
import { cn } from '@/lib/utils';

interface Props {
  original: string;
  corrected: string;
  selectionId?: number;
}

export function EditPreview({ original, corrected, selectionId }: Props) {
  const { t } = useTranslation();
  const { copy, copied } = useCopyFeedback();
  const [view, setView] = useState<'changes' | 'revised' | 'original'>('changes');
  const [status, setStatus] = useState<'ready' | 'pending' | 'applied' | 'changed' | 'failed'>('ready');
  const before = lineEndings(original);
  const after = lineEndings(corrected);
  const same = before === after;
  const spans = useMemo(() => editSpans(before, after), [before, after]);
  const added = spans.filter(span => span.kind === 'add').length;
  const removed = spans.filter(span => span.kind === 'remove').length;

  const replace = async () => {
    if (!selectionId || status !== 'ready' || same || !after.trim()) return;
    setStatus('pending');
    try {
      await invoke('replace_selection', { selectionId, original, corrected });
      setStatus('applied');
    } catch (error) {
      setStatus(error === 'selectionChanged' ? 'changed' : 'failed');
    }
  };

  const notice = same ? t('card.edit.unchanged')
    : status === 'changed' ? t('card.edit.changed')
    : status === 'failed' ? t('card.edit.failed')
    : !selectionId ? t('card.edit.copyOnly') : '';

  return (
    <section className="mt-1 overflow-hidden rounded-xl border border-border bg-background/60" aria-label={t('card.edit.changes')}>
      <div className="flex flex-wrap items-center gap-1 border-b border-border px-2 py-1.5 select-none">
        {(['changes', 'revised', 'original'] as const).map(key => (
          <button key={key} type="button" aria-pressed={view === key} onClick={() => setView(key)}
            className={cn('rounded-md px-2 py-1 text-xs transition-colors',
              view === key ? 'bg-primary/10 font-medium text-primary' : 'text-ink-3 hover:bg-hover hover:text-ink')}>
            {t(`card.edit.${key}`)}
          </button>
        ))}
        {!same && view === 'changes' && (
          <span className="ml-auto flex gap-2 px-1.5 text-xs font-medium tabular-nums">
            {added > 0 && <span className="text-emerald-700 dark:text-emerald-300" aria-label={t('card.edit.added', { count: added })}>+{added}</span>}
            {removed > 0 && <span className="text-rose-700 dark:text-rose-300" aria-label={t('card.edit.removed', { count: removed })}>−{removed}</span>}
          </span>
        )}
      </div>
      <div className="whitespace-pre-wrap break-words px-3.5 py-3 leading-relaxed [overflow-wrap:anywhere]" dir="auto">
        {view === 'original' ? before : view === 'revised' ? after : spans.map(({ kind, text }, i) =>
          kind === 'remove' ? <del key={i} className="rounded-sm bg-rose-500/15 px-0.5 text-rose-800 dark:text-rose-300">{text}</del>
          : kind === 'add' ? <ins key={i} className="rounded-sm bg-emerald-500/20 px-0.5 text-emerald-800 underline-offset-2 dark:text-emerald-300">{text}</ins>
          : text)}
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2 border-t border-border px-3 py-2 select-none">
        <span role="status" className="mr-auto text-xs text-ink-3">{notice}</span>
        {notice && !same && (
          <button type="button" onClick={() => void copy(corrected)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-primary/10 px-3 py-1.5 text-xs font-medium text-primary hover:bg-primary/20">
            {copied && <Check size={14} />}{t('card.edit.copy')}
          </button>
        )}
        {!notice && (
          <button type="button" disabled={status !== 'ready'} onClick={replace}
            className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground hover:opacity-90 disabled:opacity-70">
            {status === 'applied' ? <Check size={14} /> : <Replace size={14} />}
            {status === 'applied' ? t('card.edit.applied') : status === 'pending' ? t('card.edit.applying') : t('card.edit.replace')}
          </button>
        )}
      </div>
    </section>
  );
}
