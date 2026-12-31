import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { create } from 'zustand';
import { restartLive } from '../app/live';
import { translate, useLanguage } from '../i18n';
import { staffTexts, type StaffText } from '../i18n/staff';
import { ApiProblem, NetworkProblem, request, type Board, type Round, type RoundEdit, type Settings } from './client';

const text = (key: StaffText) => translate(staffTexts, useLanguage.getState().language, key);

/** True after someone closed the key question. Nothing asks again by itself. */
export const useSignedOut = create<{ signedOut: boolean }>(() => ({ signedOut: false }));

let signingIn: Promise<boolean> | null = null;

/** Asks for the counter key until it is right. Staff accounts replace this in B2. */
async function askForKey(): Promise<boolean> {
  let question = text('signInPrompt');
  for (;;) {
    const key = window.prompt(question);
    if (!key) return false;
    try {
      await request('/staff/sign-in', { method: 'POST', body: { key } });
      restartLive();
      return true;
    } catch (error) {
      if (!(error instanceof ApiProblem)) throw error;
      const problem = text(error.code === 'slow_down' ? 'slowDown' : 'wrongKey');
      question = `${problem} ${text('signInPrompt')}`;
    }
  }
}

async function signIn(): Promise<boolean> {
  // Several requests can fail at once. They share one question.
  signingIn ??= askForKey().finally(() => {
    signingIn = null;
  });
  const done = await signingIn;
  useSignedOut.setState({ signedOut: !done });
  return done;
}

/** Runs a staff request, signing in first when the server asks for it. */
export async function asStaff<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (error) {
    const needsKey = error instanceof ApiProblem && error.code === 'not_signed_in';
    if (!needsKey || useSignedOut.getState().signedOut || !(await signIn())) throw error;
    return work();
  }
}

export function useSignIn() {
  const client = useQueryClient();
  return async () => {
    if (await signIn()) await client.invalidateQueries();
  };
}

const PROBLEMS: Record<string, StaffText> = {
  version_conflict: 'changedElsewhere',
  invalid_transition: 'changedElsewhere',
  not_found: 'changedElsewhere',
  not_signed_in: 'signedOut',
  photos_off: 'photosOff',
  duplicate: 'duplicate',
  busy: 'busy',
  slow_down: 'busy',
};

/** Values the server can refuse even though the form accepted them. */
const FIELDS: Record<string, StaffText> = {
  note_chips: 'chipPrice',
  photo_url: 'badPhotoUrl',
  price: 'badPrice',
};

/** What to tell staff. The server's own words are the last resort for broken rules. */
export function problemText(error: unknown): string {
  if (error instanceof NetworkProblem) return text('noConnection');
  if (!(error instanceof ApiProblem)) return text('failed');
  const known = PROBLEMS[error.code];
  if (known) return text(known);
  const field = FIELDS[error.field ?? ''];
  if (field) return text(field);
  return error.code === 'rule_violation' || error.code === 'lines_unavailable'
    ? error.message
    : text('failed');
}

const BOARD = ['rounds', 'board'];
export const useBoard = () =>
  useQuery({ queryKey: BOARD, queryFn: () => asStaff(() => request<Board>('/rounds')) });

export type RoundStep = 'accept' | 'start' | 'ready' | 'serve';
type RoundChange =
  | { round: Round; step: RoundStep }
  | { round: Round; reason: string }
  | { round: Round; edit: Omit<RoundEdit, 'version'> };

function sendChange(change: RoundChange): Promise<Round> {
  const { id, version } = change.round;
  if ('edit' in change) {
    return request(`/rounds/${id}`, { method: 'PATCH', body: { ...change.edit, version } });
  }
  return 'step' in change
    ? request(`/rounds/${id}/${change.step}`, { method: 'POST', body: { version } })
    : request(`/rounds/${id}/cancel`, { method: 'POST', body: { version, reason: change.reason } });
}

/** Moves, cancels or edits an order. Everyone else hears about it live. */
export function useChangeRound() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (change: RoundChange) => asStaff(() => sendChange(change)),
    onSuccess: (round) =>
      client.setQueryData<Board>(BOARD, (board) =>
        board && {
          ...board,
          rounds: board.rounds.map((other) => (other.id === round.id ? round : other)),
        },
      ),
    onSettled: () => client.invalidateQueries({ queryKey: BOARD }),
  });
}

/** For menu and settings changes, which need no answer beyond "done". */
export function useStaffChange<Input>(key: string, send: (input: Input) => Promise<unknown>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (input: Input) => asStaff(() => send(input)),
    // Also after a failure: a conflict means there is something newer to show.
    onSettled: () => client.invalidateQueries({ queryKey: [key] }),
  });
}

export const useSettings = () =>
  useQuery({
    queryKey: ['settings'],
    queryFn: () => asStaff(() => request<Settings>('/admin/settings')),
  });
