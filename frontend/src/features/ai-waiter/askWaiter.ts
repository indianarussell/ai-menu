import { request, type AiMessage, type AiReply } from '../../api/client';

/** Sends the message, and nothing else. The server knows the basket and writes the instructions. */
export const askWaiter = (body: AiMessage) =>
  request<AiReply>('/guest/ai/messages', { method: 'POST', body });
