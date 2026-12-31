import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { request, type Floor, type PartyDetail } from './client';

/** Zones, tables, who sits where, and what they asked for. */
export const useFloor = () =>
  useQuery({ queryKey: ['tables'], queryFn: () => request<Floor>('/tables') });

export const useParty = (id: string) =>
  useQuery({ queryKey: ['tables', id], queryFn: () => request<PartyDetail>(`/sessions/${id}`) });

type Change = {
  path: string;
  method?: 'POST' | 'PUT' | 'DELETE';
  body?: object;
  /** Reused when trying again, so an order isn't placed twice. */
  sendKey?: string;
};

/** Any change to tables or the people at them. The floor is read again after it. */
export function useTableChange<Answer = unknown>() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ path, method = 'POST', body = {}, sendKey }: Change) =>
      request<Answer>(path, {
        method,
        body,
        ...(sendKey && { headers: { 'Idempotency-Key': sendKey } }),
      }),
    onSettled: async () => {
      await client.invalidateQueries({ queryKey: ['tables'] });
      void client.invalidateQueries({ queryKey: ['rounds'] });
    },
  });
}

/** What the QR code on a table holds. */
export const tableUrl = (qrKey: string) => `${window.location.origin}/t/${qrKey}`;
