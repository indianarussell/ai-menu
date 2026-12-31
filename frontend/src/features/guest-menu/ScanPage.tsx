import { useEffect } from 'react';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useNavigate, useParams } from 'react-router-dom';
import { request } from '../../api/client';
import Notice from './Notice';

let asking: Promise<void> | null = null;
/**
 * One request at a time. A second one, sent before the first has brought the
 * cookie, would count this phone as two guests.
 */
function takeSeat(qrKey: string): Promise<void> {
  asking ??= request<void>('/guest/session', { method: 'POST', body: { qrKey } }).finally(() => {
    asking = null;
  });
  return asking;
}

/** Where the code on the table leads. It takes a seat, then shows the menu. */
export default function ScanPage() {
  const { qrKey = '' } = useParams();
  const client = useQueryClient();
  const navigate = useNavigate();
  const { mutate, error } = useMutation({
    mutationFn: () => takeSeat(qrKey),
    onSuccess: async () => {
      // Whatever this phone knew may belong to another table.
      for (const key of ['seat', 'basket', 'rounds']) client.removeQueries({ queryKey: [key] });
      await navigate('/menu', { replace: true });
    },
  });
  useEffect(() => mutate(), [mutate]);
  return error ? (
    <Notice error={error} onRetry={() => mutate()} />
  ) : (
    <div aria-busy="true" className="min-h-screen bg-cream" />
  );
}
