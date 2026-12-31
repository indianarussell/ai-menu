import { request, type AiReply, type Mood } from '../../api/client';

/** Sends the message, and nothing else. The server knows the basket and writes the instructions. */
export const askWaiter = (message: string, mood?: Mood) =>
  request<AiReply>('/guest/ai/messages', { method: 'POST', body: { message, mood } });
