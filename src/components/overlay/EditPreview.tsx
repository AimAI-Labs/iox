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
  applied?: boolean;
  readOnly?: boolean;
  onApplied?: () => void;
  onExpired?: () => void;
}

export function EditPreview({
  original,
  corrected,
  selectionId,
  applied = false,
  readOnly = false,
  onApplied,
  onExpired,
}: Props) {
  const { t } = useTranslation();
  const { copy, copied } = useCopyFeedback();
  const [view, setView] = useState<'changes' | 'revised' | 'original'>('changes');
  const [status, setStatus] = useState<'ready' | 'pending' | 'applied' | 'modifiers' | 'changed' | 'failed'>('ready');
  const before = lineEndings(original);
  const after = lineEndings(corrected);
  const same = before === after;
  const spans = useMemo(() => editSpans(before, after), [before, after]);
  const added = spans.filter(span => span.kind === 'add').length;
  const removed = spans.filter(span => span.kind === 'remove').length;
  const showApplied = applied || status === 'applied';
  const canRetryReplace = status === 'ready' || status === 'modifiers';
  const showReplace = !readOnly && !same && (showApplied || (Boolean(selectionId) && (canRetryReplace || status === 'pending')));

  const replace = async () => {
    if (!selectionId || showApplied || !canRetryReplace || same || !after.trim()) return;
    setStatus('pending');
    try {
      await invoke('replace_selection', { selectionId, original, corrected });
      setStatus('applied');
      onApplied?.();
    } catch (error) {
      if (error === 'modifiersHeld') {
        setStatus('modifiers');
      } else if (error === 'selectionChanged') {
        setStatus('changed');
        onExpired?.();
      } else {
        setStatus('failed');
      }
    }
  };

  const notice = same ? t('card.edit.unchanged')
    : showApplied ? ''
    : status === 'modifiers' ? t('card.edit.modifiersHeld')
    : status === 'changed' ? t('card.edit.changed')
    : status === 'failed' ? t('card.edit.failed')
    : (!readOnly && !selectionId) ? t('card.edit.copyOnly') : '';

  const showCopy = !same && (readOnly || (!showReplace && !showApplied));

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
            {added > 0 && (
              <span className="text-emerald-700 dark:text-emerald-300" aria-label={t(added === 1 ? 'card.edit.addedOne' : 'card.edit.added', { count: added })}>
                +{added}
              </span>
            )}
            {removed > 0 && (
              <span className="text-rose-700 dark:text-rose-300" aria-label={t(removed === 1 ? 'card.edit.removedOne' : 'card.edit.removed', { count: removed })}>
                −{removed}
              </span>
            )}
          </span>
        )}
      </div>
      <div className="whitespace-pre-wrap break-words px-3.5 py-3 leading-relaxed [overflow-wrap:anywhere]" dir="auto">
        {view === 'original' ? before : view === 'revised' ? after : spans.map(({ kind, text }, i) =>
          kind === 'remove' ? <del key={i} className="rounded-sm bg-rose-500/15 px-0.5 text-rose-800 dark:text-rose-300">{text}</del>
          : kind === 'add' ? <ins key={i} className="rounded-sm bg-emerald-500/20 px-0.5 text-emerald-800 underline-offset-2 dark:text-emerald-300">{text}</ins>
          : text)}
      </div>
      {(notice || showCopy || showReplace) && (
        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-border px-3 py-2 select-none">
          <span role="status" className="mr-auto text-xs text-ink-3">{notice}</span>
          {showCopy && (
            <button type="button" onClick={() => void copy(corrected)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-primary/10 px-3 py-1.5 text-xs font-medium text-primary hover:bg-primary/20">
              {copied && <Check size={14} />}{t('card.edit.copy')}
            </button>
          )}
          {showReplace && (
            <button type="button" disabled={showApplied || status === 'pending'} onClick={replace}
              className="inline-flex items-center gap-1.5 rounded-lg bg-primary px-3 py-1.5 text-xs font-medium text-primary-foreground hover:opacity-90 disabled:opacity-70">
              {showApplied ? <Check size={14} /> : <Replace size={14} />}
              {showApplied ? t('card.edit.applied') : status === 'pending' ? t('card.edit.applying') : t('card.edit.replace')}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
