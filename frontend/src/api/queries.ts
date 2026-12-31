import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { readJson, writeJson } from '../shared/storage';
import { ApiProblem, request, type LineInput, type Menu, type OrderInput, type Outlet, type Quote, type Round, type Weather } from './client';

const MENU_COPY = 'kopi-menu';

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
  useQuery({ queryKey: ['outlet'], queryFn: () => request<Outlet>('/outlet') });

export const useWeather = () =>
  useQuery({
    queryKey: ['weather'],
    queryFn: () => request<Weather>('/weather'),
    staleTime: 15 * 60_000,
  });

/** This phone's orders today. The first answer also gives the phone its cookie. */
const loadMyRounds = () => request<Round[]>('/guest/rounds');
export const useMyRounds = () => useQuery({ queryKey: ['rounds', 'mine'], queryFn: loadMyRounds });

/** Runs a guest request, and once more if the phone had lost its cookie. */
export async function asGuest<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (error) {
    if (!(error instanceof ApiProblem) || error.code !== 'no_guest') throw error;
    await loadMyRounds();
    return work();
  }
}

export const useQuote = (lines: LineInput[], enabled: boolean) =>
  useQuery({
    queryKey: ['quote', lines],
    queryFn: () => request<Quote>('/guest/basket/quote', { method: 'POST', body: { lines } }),
    enabled: enabled && lines.length > 0,
    placeholderData: undefined,
  });

export function useSendOrder() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ order, sendKey }: { order: OrderInput; sendKey: string }) =>
      asGuest(() =>
        request<Round>('/guest/rounds', {
          method: 'POST',
          body: order,
          headers: { 'Idempotency-Key': sendKey },
        }),
      ),
    onSuccess: (round) => {
      client.setQueryData<Round[]>(['rounds', 'mine'], (rounds = []) => [
        round,
        ...rounds.filter((other) => other.id !== round.id),
      ]);
    },
    // Even after a lost reply the order may exist, so look.
    onSettled: () => client.invalidateQueries({ queryKey: ['rounds', 'mine'] }),
  });
}
