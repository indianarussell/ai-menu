import { useEffect, useMemo } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { request, type ApiProblem, type Basket, type BasketLine } from '../../api/client';
import { BASKET, basketActions, sendEdits, useUnsent, withEdits } from './basketStore';

const NONE: BasketLine[] = [];

/** `onProblem` must stay the same function between renders. */
export function useBasket(me: string, onProblem: (problem: ApiProblem) => void) {
  const client = useQueryClient();
  const { data } = useQuery({
    queryKey: BASKET,
    queryFn: () => request<Basket>('/guest/basket'),
  });
  const actions = useMemo(() => basketActions(client, me, onProblem), [client, me, onProblem]);
  const edits = useUnsent((state) => state.edits);
  const lines = useMemo(() => withEdits(data?.lines ?? NONE, edits, me), [data, edits, me]);

  // Changes from before a refresh, or from a moment without a connection.
  useEffect(() => {
    const send = () => void sendEdits(client, onProblem);
    send();
    window.addEventListener('online', send);
    return () => window.removeEventListener('online', send);
  }, [client, onProblem]);

  return {
    lines,
    /** The server's sums, or null while it hasn't seen every change. */
    sums: data && Object.keys(edits).length === 0 ? data : null,
    actions,
  };
}
