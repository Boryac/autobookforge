/**
 * Shared serial gate for expensive local preview renderer calls. One pending
 * job per mounted view is retained. An IPC already started cannot be canceled;
 * its result is ignored and cannot overlap the next call.
 */
type Live = () => boolean;
interface Job {
  owner: symbol;
  cancelled: boolean;
  run: (live: Live) => Promise<unknown>;
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

export function createPreviewQueue() {
  const pending = new Map<symbol, Job>();
  let active: Job | null = null;

  function drain() {
    if (active) return;
    const next = pending.values().next().value as Job | undefined;
    if (!next) return;
    pending.delete(next.owner);
    active = next;
    const live = () => !next.cancelled;
    void Promise.resolve().then(() => live() ? next.run(live) : undefined).then(
      value => next.resolve(live() ? value : undefined),
      error => { if (live()) next.reject(error); else next.resolve(undefined); },
    ).finally(() => { active = null; drain(); });
  }

  function cancel(owner: symbol) {
    const waiting = pending.get(owner);
    if (waiting) {
      pending.delete(owner);
      waiting.cancelled = true;
      waiting.resolve(undefined);
    }
    if (active?.owner === owner) active.cancelled = true;
  }

  function enqueue<T>(owner: symbol, work: (live: Live) => Promise<T>): Promise<T | undefined> {
    cancel(owner);
    return new Promise<T | undefined>((resolve, reject) => {
      pending.set(owner, {
        owner, cancelled: false, run: work,
        resolve: value => resolve(value as T | undefined), reject,
      });
      drain();
    });
  }

  return { enqueue, cancel };
}

export const previewQueue = createPreviewQueue();
