import { useCallback, useEffect, useRef, useState } from 'react';

/** One short message at a time. */
export function useToast(milliseconds: number) {
  const [toast, setToast] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const show = useCallback(
    (message: string) => {
      window.clearTimeout(timer.current);
      setToast(message);
      timer.current = window.setTimeout(() => setToast(null), milliseconds);
    },
    [milliseconds],
  );
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return [toast, show] as const;
}
