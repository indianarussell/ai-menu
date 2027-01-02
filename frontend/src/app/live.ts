import { useEffect } from 'react';
import type { QueryClient } from '@tanstack/react-query';
import { create } from 'zustand';
import { apiUrl } from '../api/client';

export type LiveStatus = 'live' | 'polling' | 'offline';
export const useLiveStatus = create<{ status: LiveStatus }>(() => ({ status: 'live' }));
const setStatus = (status: LiveStatus) => useLiveStatus.setState({ status });

type Update = { event: string };
type Shared =
  | { kind: 'update'; update: Update }
  | { kind: 'refetch' }
  | { kind: 'status'; status: LiveStatus }
  /** Asks whichever tab holds the stream to open it again. */
  | { kind: 'reconnect' };

const PATIENCE_MS = 10_000;
const POLL_MS = 15_000;
const LONGEST_WAIT_MS = 30_000;

const KEYS: Record<string, string[]> = {
  // The menu too: it counts portions.
  'round.sent': ['rounds', 'basket', 'tables', 'menu'],
  'round.changed': ['rounds', 'tables', 'kitchen'],
  'basket.changed': ['basket'],
  'session.changed': ['seat', 'rounds'],
  'request.changed': ['seat', 'tables'],
  'tables.changed': ['tables', 'rounds'],
  'menu.changed': ['menu', 'basket'],
  'service.changed': ['outlet', 'basket'],
  'bill.changed': ['bills', 'bill', 'tables', 'rounds', 'reports'],
  'shift.changed': ['shifts', 'printing'],
  'printing.changed': ['printing'],
  'staff.changed': ['door', 'people', 'devices'],
  'settings.changed': ['outlet', 'basket', 'settings', 'rounds', 'tables', 'weather', 'kitchen', 'printing'],
};

/**
 * Keeps the page up to date. One tab per browser holds the stream and shares
 * it with the others. Without a stream for 10 seconds, the page asks every 15.
 */
class LiveUpdates {
  private source: EventSource | null = null;
  private retry: number | undefined;
  private wait = 1_000;
  private patience: number | undefined;
  private polling: number | undefined;
  private release: (() => void) | null = null;
  private stopped = false;
  private readonly tabs =
    'BroadcastChannel' in window ? new BroadcastChannel('kopi-live') : null;
  private readonly client: QueryClient;
  private readonly closeWhenHidden: boolean;

  constructor(client: QueryClient, closeWhenHidden: boolean) {
    this.client = client;
    this.closeWhenHidden = closeWhenHidden;
  }

  start() {
    this.tabs?.addEventListener('message', (message: MessageEvent<Shared>) => this.hear(message.data));
    document.addEventListener('visibilitychange', this.onVisibility);
    window.addEventListener('online', this.onOnline);
    window.addEventListener('offline', this.onOffline);
    this.join();
    // Another tab's stream may be older than this tab's cookie.
    this.tabs?.postMessage({ kind: 'reconnect' } satisfies Shared);
  }

  stop() {
    this.stopped = true;
    document.removeEventListener('visibilitychange', this.onVisibility);
    window.removeEventListener('online', this.onOnline);
    window.removeEventListener('offline', this.onOffline);
    this.leave();
    this.tabs?.close();
  }

  /** The server picks the channels when a stream opens, from the cookies it gets. */
  restart() {
    this.share({ kind: 'reconnect' });
  }

  private readonly onVisibility = () => {
    if (!this.closeWhenHidden) return;
    // An open stream costs money even when nobody is looking.
    if (document.hidden) this.leave();
    else this.join();
  };

  private readonly onOnline = () => {
    if (this.release) this.connect();
    this.refetch();
  };

  private readonly onOffline = () => setStatus('offline');

  /** Waits for its turn to hold the stream. Other tabs listen meanwhile. */
  private join() {
    if (this.stopped || this.release) return;
    if (!navigator.locks) {
      this.release = () => undefined;
      this.connect();
      return;
    }
    const cancel = new AbortController();
    this.release = () => cancel.abort();
    navigator.locks
      .request('kopi-live', { signal: cancel.signal }, () => {
        this.connect();
        return new Promise<void>((resolve) => {
          this.release = resolve;
        });
      })
      .catch(() => undefined);
  }

  private leave() {
    window.clearTimeout(this.retry);
    this.retry = undefined;
    window.clearTimeout(this.patience);
    this.patience = undefined;
    this.stopPolling();
    this.source?.close();
    this.source = null;
    this.release?.();
    this.release = null;
  }

  private connect() {
    window.clearTimeout(this.retry);
    this.retry = undefined;
    this.source?.close();
    const source = new EventSource(apiUrl('/events'), { withCredentials: true });
    this.source = source;
    this.patience ??= window.setTimeout(() => this.startPolling(), PATIENCE_MS);

    source.addEventListener('hello', () => {
      this.wait = 1_000;
      window.clearTimeout(this.patience);
      this.patience = undefined;
      this.stopPolling();
      this.share({ kind: 'status', status: 'live' });
      this.share({ kind: 'refetch' });
    });
    source.addEventListener('update', (message) => {
      this.share({ kind: 'update', update: JSON.parse(message.data) });
    });
    source.addEventListener('resync', () => this.share({ kind: 'refetch' }));
    source.addEventListener('error', () => {
      this.patience ??= window.setTimeout(() => this.startPolling(), PATIENCE_MS);
      // The browser reconnects by itself after a normal close, but gives up
      // for good after an error reply such as 503.
      if (source.readyState === EventSource.CLOSED) {
        source.close();
        window.clearTimeout(this.retry);
        this.retry = window.setTimeout(() => this.connect(), this.wait);
        this.wait = Math.min(this.wait * 2, LONGEST_WAIT_MS);
      }
    });
  }

  private startPolling() {
    this.share({ kind: 'status', status: navigator.onLine ? 'polling' : 'offline' });
    this.polling ??= window.setInterval(() => {
      if (!document.hidden) this.share({ kind: 'refetch' });
    }, POLL_MS);
  }

  private stopPolling() {
    window.clearInterval(this.polling);
    this.polling = undefined;
  }

  private share(message: Shared) {
    this.hear(message);
    this.tabs?.postMessage(message);
  }

  private hear(message: Shared) {
    if (message.kind === 'reconnect') {
      if (this.source) this.connect();
    } else if (message.kind === 'status') setStatus(message.status);
    else if (message.kind === 'refetch') this.refetch();
    else {
      // Two tables became one, so this phone now belongs to another session.
      if (message.update.event === 'session.merged' && this.source) this.connect();
      for (const key of KEYS[message.update.event] ?? []) this.invalidate(key);
    }
  }

  private refetch() {
    for (const key of new Set(Object.values(KEYS).flat())) this.invalidate(key);
  }

  private invalidate(key: string) {
    void this.client.invalidateQueries({ queryKey: [key] });
  }
}

let current: LiveUpdates | null = null;
export const restartLive = () => current?.restart();

type Options = {
  /** Diners' streams close when the tab is hidden; staff screens stay on. */
  closeWhenHidden: boolean;
  /**
   * False until this browser has the cookie that says whose updates it may
   * hear. A stream opened earlier would never carry them.
   */
  ready?: boolean;
};

export function useLiveUpdates(client: QueryClient, { closeWhenHidden, ready = true }: Options) {
  useEffect(() => {
    if (!ready) return;
    const live = new LiveUpdates(client, closeWhenHidden);
    current = live;
    live.start();
    return () => {
      live.stop();
      if (current === live) current = null;
    };
  }, [client, closeWhenHidden, ready]);
}
