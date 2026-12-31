import { asGuest } from '../../api/queries';
import { request, type AiMessage, type AiReply, type Mood } from '../../api/client';
import type { BasketLine } from '../basket/basketStore';

/** Sends the message and the basket, and nothing else. The server writes the instructions. */
export const askWaiter = (message: string, tableLabel: string, basket: BasketLine[], mood?: Mood) => {
  const body: AiMessage = {
    message,
    tableLabel,
    basket: basket.map(({ lineId, dishId, quantity, note }) => ({ lineId, dishId, quantity, note })),
    ...(mood && { mood }),
  };
  return asGuest(() => request<AiReply>('/guest/ai/messages', { method: 'POST', body }));
};

/** For the results report. Losing one doesn't matter, so failures are ignored. */
export const reportSuggestionAdded = (dishId: string) =>
  void request('/guest/ai/added', { method: 'POST', body: { dishId } }).catch(() => undefined);
