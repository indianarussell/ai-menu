import { useQuery } from '@tanstack/react-query';
import { request, type DeviceCode, type Printing, type PrintingHealth } from './client';
import { useStaffChange } from './staff';

/** A print program that goes silent sends nothing, so somebody has to look. */
const LOOK_MS = 30_000;

export const usePrintingHealth = (enabled: boolean) =>
  useQuery({
    queryKey: ['printing', 'health'],
    queryFn: () => request<PrintingHealth>('/printing'),
    enabled,
    refetchInterval: ({ state }) => (state.data?.isOn ? LOOK_MS : false),
  });
export const usePrinting = () =>
  useQuery({
    queryKey: ['printing', 'setup'],
    queryFn: () => request<Printing>('/admin/printing'),
    refetchInterval: LOOK_MS,
  });

export const makePrintCode = () =>
  request<DeviceCode>('/admin/printing/code', { method: 'POST' });

export const useDisconnect = () =>
  useStaffChange('printing', (id: string) =>
    request(`/admin/printing/agents/${id}`, { method: 'DELETE' }),
  );
export const useSetRoute = () =>
  useStaffChange('printing', (route: { purpose: string; printerId: string | null }) =>
    request(`/admin/printing/routes/${route.purpose}`, {
      method: 'PUT',
      body: { printerId: route.printerId },
    }),
  );

/** A slip from the list of problems: print it, or take it off the list. */
export const useProblem = () =>
  useStaffChange('printing', ({ id, step }: { id: string; step: 'print' | 'done' }) =>
    request(`/printing/jobs/${id}/${step}`, { method: 'POST' }),
  );
export const usePrintRound = () =>
  useStaffChange('printing', (id: string) => request(`/rounds/${id}/print`, { method: 'POST' }));
