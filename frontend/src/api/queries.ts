import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { readJson, writeJson } from '../shared/storage';
import { request, type Again, type Basket, type Menu, type Outlet, type RequestKind, type Round, type Seat, type Weather } from './client';

// Another name than in B3: that copy has no sizes and options.
const MENU_COPY = 'kopi-menu-2';

export function useMenu() {
  return useQuery({
    queryKey: ['menu'],
    queryFn: async () => {
      const menu = await request<Menu>('/menu');
      writeJson(MENU_COPY, menu);
      return menu;
    },
    // The last menu this phone saw, until the server answers.
    initialData: () => readJson<Menu | undefined>(MENU_COPY, undefined),
    initialDataUpdatedAt: 0,
  });
}

export const useOutlet = () =>
  useQuery({
    queryKey: ['outlet'],
    queryFn: () => request<Outlet>('/outlet'),
    // Busy and paused end by themselves, without a message from the server.
    refetchInterval: ({ state: { data } }) =>
      data?.service.until ? Math.max(1_000, Date.parse(data.service.until) - Date.now() + 1_000) : false,
  });

export const useWeather = () =>
  useQuery({
    queryKey: ['weather'],
    queryFn: () => request<Weather>('/weather'),
    staleTime: 15 * 60_000,
  });

/** The table this phone sits at. Fails with `no_guest` or `session_closed`. */
export const useSeat = () =>
  useQuery({ queryKey: ['seat'], queryFn: () => request<Seat>('/guest/session') });

/** Everything ordered at this phone's table. */
const TABLE_ORDERS = ['rounds', 'mine'];
export const useTableOrders = () =>
  useQuery({ queryKey: TABLE_ORDERS, queryFn: () => request<Round[]>('/guest/rounds') });

export function useSendOrder() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ lineIds, sendKey }: { lineIds: string[]; sendKey: string }) =>
      request<Round>('/guest/rounds', {
        method: 'POST',
        body: { lineIds },
        headers: { 'Idempotency-Key': sendKey },
      }),
    onSuccess: (round, { lineIds }) => {
      client.setQueryData<Round[]>(TABLE_ORDERS, (rounds = []) => [
        round,
        ...rounds.filter((other) => other.id !== round.id),
      ]);
      client.setQueryData<Basket>(
        ['basket'],
        (basket) =>
          basket && { ...basket, lines: basket.lines.filter(({ id }) => !lineIds.includes(id)) },
      );
    },
    // Even after a lost reply the order may exist, so look.
    onSettled: () => {
      void client.invalidateQueries({ queryKey: TABLE_ORDERS });
      void client.invalidateQueries({ queryKey: ['basket'] });
    },
  });
}

export function useOrderAgain() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => request<Again>(`/guest/rounds/${id}/copy`, { method: 'POST' }),
    onSuccess: () => client.invalidateQueries({ queryKey: ['basket'] }),
  });
}

export function useRemoveSoldOut() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: () => request<Basket>('/guest/basket/sold-out', { method: 'DELETE' }),
    onSuccess: (basket) => client.setQueryData(['basket'], basket),
  });
}

export function useAskFor() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (kind: RequestKind) =>
      request('/guest/service-requests', { method: 'POST', body: { kind } }),
    onSuccess: () => client.invalidateQueries({ queryKey: ['seat'] }),
  });
}

export function useNickname() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (nickname: string) =>
      request('/guest/nickname', { method: 'PUT', body: { nickname } }),
    onSuccess: () => client.invalidateQueries({ queryKey: ['seat'] }),
  });
}
