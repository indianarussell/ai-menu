import { useCallback, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ApiProblem,
  request,
  type ApprovalAction,
  type Bill,
  type SalesReport,
  type Shift,
  type ShiftSummary,
} from './client';
import type { WaitingApproval } from './staff';

/** Every unpaid bill, and those paid on one trading day. An empty day means today. */
export const useBills = (day: string) =>
  useQuery({
    queryKey: ['bills', 'day', day],
    queryFn: () => request<Bill[]>(`/bills${day ? `?date=${day}` : ''}`),
  });

export const useBill = (id: string) =>
  useQuery({ queryKey: ['bills', id], queryFn: () => request<Bill>(`/bills/${id}`) });

export const useCurrentShift = (enabled = true) =>
  useQuery({
    queryKey: ['shifts', 'current'],
    queryFn: () => request<{ shift: Shift | null }>('/shifts/current'),
    enabled,
  });
export const useShifts = () =>
  useQuery({ queryKey: ['shifts', 'list'], queryFn: () => request<ShiftSummary[]>('/shifts') });
export const useShift = (id: string) =>
  useQuery({ queryKey: ['shifts', id], queryFn: () => request<Shift>(`/shifts/${id}`) });

export const useSalesReport = (from: string, to: string) =>
  useQuery({
    queryKey: ['reports', from, to],
    queryFn: () => request<SalesReport>(`/admin/reports/sales?from=${from}&to=${to}`),
    enabled: !!from && !!to,
  });

type Change = {
  path: string;
  method?: 'POST' | 'PUT';
  body?: object;
  /** Reused when trying again, so money is never recorded twice. */
  sendKey?: string;
  /** What a manager approves, when the server asks for one. */
  approval?: { action: ApprovalAction; targetId: string };
};
type Handlers<Answer> = { onSuccess?: (answer: Answer) => void; onError?: (error: Error) => void };

/**
 * Any change to bills, payments and shifts. When the server wants a manager's
 * approval, `waiting` says for what, and the same change is sent again with it.
 */
export function useMoneyChange<Answer = unknown>() {
  const client = useQueryClient();
  const [waiting, setWaiting] = useState<WaitingApproval | null>(null);
  const { mutate, isPending } = useMutation({
    mutationFn: ({ change, approvalId }: { change: Change; approvalId?: string }) =>
      request<Answer>(change.path, {
        method: change.method ?? 'POST',
        body: { ...change.body, ...(approvalId && { approvalId }) },
        ...(change.sendKey && { headers: { 'Idempotency-Key': change.sendKey } }),
      }),
    // Also after a failure: a conflict means there is something newer to show.
    onSettled: async () => {
      await client.invalidateQueries({ queryKey: ['bills'] });
      for (const key of ['tables', 'rounds', 'shifts', 'reports']) {
        void client.invalidateQueries({ queryKey: [key] });
      }
    },
  });

  const run = useCallback(
    function send(change: Change, handlers: Handlers<Answer> = {}, approvalId?: string) {
      mutate(
        { change, ...(approvalId && { approvalId }) },
        {
          onSuccess: (answer) => {
            setWaiting(null);
            handlers.onSuccess?.(answer);
          },
          onError: (error) => {
            const { approval } = change;
            if (approval && error instanceof ApiProblem && error.code === 'approval_needed') {
              setWaiting({
                ...approval,
                amountSen: error.amountSen,
                approve: (id) => send(change, handlers, id),
                giveUp: () => setWaiting(null),
              });
              return;
            }
            setWaiting(null);
            handlers.onError?.(error);
          },
        },
      );
    },
    [mutate],
  );
  return { run, isPending, waiting };
}
