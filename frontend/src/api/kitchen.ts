import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { request, type Kitchen, type Menu, type Round } from './client';
import { useStaffChange } from './staff';

const KITCHEN = ['kitchen'];
const TICKET = ['ticket'];

export const useKitchen = (isOn: boolean) =>
  useQuery({
    queryKey: KITCHEN,
    queryFn: () => request<Kitchen>('/kitchen/tickets'),
    enabled: isOn,
  });

export type TicketStep = 'start' | 'ready' | 'dismiss';

/** Shows at once. A refusal brings the ticket back as the server has it. */
export function useTicketStep() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, step }: { id: string; step: TicketStep }) =>
      request(`/kitchen/tickets/${id}/${step}`, { method: 'POST' }),
    onMutate: async ({ id, step }) => {
      await client.cancelQueries({ queryKey: KITCHEN });
      client.setQueryData<Kitchen>(
        KITCHEN,
        (kitchen) =>
          kitchen && {
            ...kitchen,
            tickets: kitchen.tickets.flatMap((ticket) => {
              if (ticket.id !== id) return ticket;
              // A ticket that is done or seen leaves the screen.
              return step === 'start' ? { ...ticket, status: 'cooking' as const } : [];
            }),
          },
      );
    },
    onSettled: () => {
      // While another tap is on its way, its own answer brings the truth.
      if (client.isMutating({ mutationKey: TICKET }) <= 1) {
        void client.invalidateQueries({ queryKey: KITCHEN });
      }
    },
    mutationKey: TICKET,
  });
}
export const useRush = () =>
  useStaffChange('rounds', ({ id, isRush }: Pick<Round, 'id' | 'isRush'>) =>
    request(`/rounds/${id}/rush`, { method: 'POST', body: { isRush: !isRush } }),
  );

/** Shows at once, because a dish can run out in the middle of a rush. */
export function useSetStock() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isAvailable }: { id: string; isAvailable: boolean }) =>
      request(`/menu/items/${id}/availability`, { method: 'POST', body: { isAvailable } }),
    onMutate: async ({ id, isAvailable }) => {
      await client.cancelQueries({ queryKey: ['menu'] });
      client.setQueryData<Menu>(
        ['menu'],
        (menu) =>
          menu && {
            ...menu,
            dishes: menu.dishes.map((dish) => (dish.id === id ? { ...dish, isAvailable } : dish)),
          },
      );
    },
    onSettled: () => client.invalidateQueries({ queryKey: ['menu'] }),
  });
}
