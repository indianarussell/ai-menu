import { useEffect, useState, type ComponentType } from 'react';

const RETRY_MS = 3_000;

/**
 * A part of the page that loads right after it, so the menu shows sooner. Null
 * until it has arrived. On a bad connection it keeps trying, instead of
 * failing for good. `load` must stay the same function between renders.
 */
export function useLater<Props>(
  load: () => Promise<{ default: ComponentType<Props> }>,
): ComponentType<Props> | null {
  const [part, setPart] = useState<{ View: ComponentType<Props> } | null>(null);
  useEffect(() => {
    let retry: number | undefined;
    let isGone = false;
    const start = () =>
      void load().then(
        ({ default: View }) => {
          if (!isGone) setPart({ View });
        },
        () => {
          if (!isGone) retry = window.setTimeout(start, RETRY_MS);
        },
      );
    start();
    return () => {
      isGone = true;
      window.clearTimeout(retry);
    };
  }, [load]);
  return part?.View ?? null;
}
