import type { ReasoningEffort } from '@/lib/reasoning';

export interface ActionStreamRequest {
  actionId: string;
  slotId?: string;
  text: string;
  modelOverride?: string;
  providerOverride?: string;
  promptOverride?: string | null;
  thinkingEnabled?: boolean;
  reasoningEffort?: ReasoningEffort;
}

interface StreamPayload {
  actionId: string;
  requestId: string;
  token?: string;
  canceled?: boolean;
  error?: string;
}

interface StreamClientOptions {
  invoke: (command: string, args: Record<string, unknown>) => Promise<unknown>;
  listen: (name: string, handler: (event: { payload: StreamPayload }) => void) => Promise<() => void>;
  createRequestId: () => string;
  onToken: (token: string, owner?: string) => void;
  onDone: (canceled: boolean, owner?: string) => void;
  onError: (error: string, owner?: string) => void;
}

interface Execution {
  owner?: string;
  slotKey: string;
  slotId?: string;
  actionId: string;
  requestId: string;
  submitted: boolean;
  accepted: boolean;
  canceled: boolean;
  terminal: boolean;
  settled: Promise<void>;
  settle: () => void;
  cancellation?: Promise<void>;
}

/** One live request per slot (tab id when supplied, otherwise action id). All tabs share the listeners. */
export function createActionStreamClient(options: StreamClientOptions) {
  const executions = new Map<string, Execution>();
  const byRequest = new Map<string, Execution>();
  let disposed = false;
  let connection: Promise<void> | undefined;
  const unlisteners = new Set<() => void>();
  const starts = new Map<string, Promise<void>>();

  const drop = (execution: Execution) => {
    if (executions.get(execution.slotKey) === execution) executions.delete(execution.slotKey);
    if (byRequest.get(execution.requestId) === execution) byRequest.delete(execution.requestId);
  };

  const owns = (execution: Execution) =>
    !disposed && executions.get(execution.slotKey) === execution && !execution.terminal;

  function finish(execution: Execution, error?: string, canceled = false) {
    if (!owns(execution)) return;
    execution.terminal = true;
    drop(execution);
    if (error !== undefined) options.onError(error, execution.owner);
    else options.onDone(canceled, execution.owner);
  }

  function receive(kind: 'token' | 'done' | 'error', payload: StreamPayload) {
    const execution = byRequest.get(payload?.requestId);
    if (!execution || !owns(execution) || !execution.submitted ||
        payload?.actionId !== execution.actionId || payload.requestId !== execution.requestId) return;
    if (kind === 'token' && typeof payload.token === 'string') options.onToken(payload.token, execution.owner);
    if (kind === 'done') finish(execution, undefined, payload.canceled === true);
    if (kind === 'error' && typeof payload.error === 'string') finish(execution, payload.error);
  }

  function clearListeners() {
    unlisteners.forEach((unlisten) => unlisten());
    unlisteners.clear();
  }

  function connect(): Promise<void> {
    if (disposed) return Promise.reject(new Error('Stream client is disposed'));
    if (!connection) {
      let failed = false;
      connection = Promise.all((['token', 'done', 'error'] as const).map(async (kind) => {
        const unlisten = await options.listen(`action-stream-${kind}`, (event) => receive(kind, event.payload));
        if (disposed || failed) unlisten();
        else unlisteners.add(unlisten);
      })).then(() => undefined).catch((error: unknown) => {
        failed = true;
        clearListeners();
        throw error;
      });
    }
    return connection;
  }

  function cancelExecution(execution: Execution): Promise<void> {
    if (execution.cancellation) return execution.cancellation;
    execution.canceled = true;
    if (!execution.submitted) {
      finish(execution, undefined, true);
      return Promise.resolve();
    }
    execution.cancellation = (async () => {
      await execution.settled;
      if (!execution.accepted || execution.terminal) return;
      try {
        await options.invoke('cancel_action', {
          actionId: execution.actionId,
          requestId: execution.requestId,
          ...(execution.slotId ? { slotId: execution.slotId } : {}),
        });
      } catch (error) {
        // A detached execution cannot report into a newer view.
        finish(execution, String(error));
      }
    })();
    return execution.cancellation;
  }

  async function start(args: ActionStreamRequest, prepare?: () => Promise<void>, owner?: string): Promise<void> {
    if (disposed) return;
    const slotKey = args.slotId ?? args.actionId;
    const previous = executions.get(slotKey);
    let settle!: () => void;
    const execution: Execution = {
      owner,
      slotKey,
      slotId: args.slotId,
      actionId: args.actionId,
      requestId: options.createRequestId(),
      submitted: false,
      accepted: false,
      canceled: false,
      terminal: false,
      settled: new Promise<void>((resolve) => { settle = resolve; }),
      settle: () => settle(),
    };
    executions.set(slotKey, execution);
    byRequest.set(execution.requestId, execution);
    if (previous) {
      if (byRequest.get(previous.requestId) === previous) byRequest.delete(previous.requestId);
      // Revoke ownership before cancellation. A late terminal event cannot finish the new run.
      void cancelExecution(previous);
      if (previous.owner) options.onDone(true, previous.owner);
    }

    try {
      await connect();
      if (!owns(execution) || execution.canceled) return;
      // Preparation does not block newer requests from reaching the acceptance queue.
      await prepare?.();
      if (!owns(execution) || execution.canceled) return;

      const preceding = starts.get(slotKey) ?? Promise.resolve();
      const starting = preceding.then(async () => {
        if (!owns(execution) || execution.canceled) return;
        execution.submitted = true;
        try {
          await options.invoke('trigger_api_action', { ...args, requestId: execution.requestId });
          execution.accepted = true;
        } finally {
          execution.settle();
        }
      });
      // Failed acceptance must not poison the next start for this slot.
      const tail = starting.catch(() => undefined);
      starts.set(slotKey, tail);
      try {
        await starting;
      } finally {
        if (starts.get(slotKey) === tail) starts.delete(slotKey);
      }
    } catch (error) {
      finish(execution, String(error));
    } finally {
      execution.settle();
    }
  }

  async function detach(cancel = true, keep?: ReadonlySet<string>): Promise<void> {
    const pending = [];
    for (const execution of Array.from(executions.values())) {
      if (execution.owner && keep?.has(execution.owner)) continue;
      drop(execution);
      if (cancel) pending.push(cancelExecution(execution));
    }
    await Promise.all(pending);
  }

  function dispose() {
    void detach();
    disposed = true;
    byRequest.clear();
    clearListeners();
  }

  return {
    connect,
    start,
    cancel: (owner?: string) => {
      const execution = Array.from(executions.values()).find((item) => item.owner === owner);
      return execution ? cancelExecution(execution) : Promise.resolve();
    },
    detach,
    dispose,
  };
}

export type ActionStreamClient = ReturnType<typeof createActionStreamClient>;
