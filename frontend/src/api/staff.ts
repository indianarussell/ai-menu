import { useCallback, useState } from 'react';
import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { restartLive } from '../app/live';
import { translate, useLanguage } from '../i18n';
import { kitchenTexts, type KitchenText } from '../i18n/kitchen';
import { isMoneyText, moneyTexts } from '../i18n/money';
import { printingTexts } from '../i18n/printing';
import { peopleTexts, type PeopleText } from '../i18n/people';
import { staffTexts, type StaffText } from '../i18n/staff';
import { tableTexts, type TableText } from '../i18n/tables';
import {
  ApiProblem,
  NetworkProblem,
  request,
  type ApprovalAction,
  type AuditPage,
  type Board,
  type Device,
  type Door,
  type Person,
  type Round,
  type RoundEdit,
  type Settings,
} from './client';

const PROBLEMS: Record<string, StaffText> = {
  version_conflict: 'changedElsewhere',
  retry_mismatch: 'changedElsewhere',
  invalid_transition: 'changedElsewhere',
  not_found: 'changedElsewhere',
  photos_off: 'photosOff',
  duplicate: 'duplicate',
  busy: 'busy',
  slow_down: 'busy',
};
const PEOPLE_PROBLEMS: Record<string, PeopleText> = {
  not_signed_in: 'whoHint',
  not_allowed: 'notAllowed',
  pin_locked: 'pinLocked',
  wrong_code: 'wrongCode',
};
/** Values the server can refuse even though the form accepted them. */
const FIELDS: Record<string, StaffText> = {
  note_chips: 'chipPrice',
  photo_url: 'badPhotoUrl',
  price: 'badPrice',
};
const PEOPLE_FIELDS: Record<string, PeopleText> = {
  pin: 'badPin',
  pin_too_easy: 'easyPin',
  last_owner: 'lastOwner',
};

const KITCHEN_FIELDS: Record<string, KitchenText> = {
  sizes: 'badChoices',
  choices: 'badChoices',
  how_many: 'badGroups',
  combo: 'badCombo',
  minutes: 'badMinutes',
};
const REASONS: Record<string, KitchenText> = {
  not_enough: 'notEnough',
  choose_again: 'chooseAgain',
  sold_out: 'soldOutLines',
};

const TABLE_PROBLEMS: Record<string, TableText> = { table_taken: 'tableTaken' };
const TABLE_FIELDS: Record<string, TableText> = {
  open_orders: 'openOrdersLeft',
  zone_in_use: 'zoneInUse',
  table_label: 'badRange',
};

/** What to tell staff. The server's own words are the last resort for broken rules. */
export function problemText(error: unknown): string {
  const { language } = useLanguage.getState();
  const text = (key: StaffText) => translate(staffTexts, language, key);
  const people = (key: PeopleText, count = 0) => translate(peopleTexts, language, key, { count });
  if (error instanceof NetworkProblem) return text('noConnection');
  if (!(error instanceof ApiProblem)) return text('failed');
  const { code, field = '', triesLeft } = error;
  if (code === 'wrong_pin') return people(triesLeft === 1 ? 'wrongPinOne' : 'wrongPin', triesLeft);
  const known = PROBLEMS[code] ?? FIELDS[field];
  if (known) return text(known);
  const aboutMoney = `problem_${field}`;
  if (isMoneyText(aboutMoney)) return translate(moneyTexts, language, aboutMoney);
  const aboutPrinting = `problem_${field}`;
  if (aboutPrinting === 'problem_no_printer' || aboutPrinting === 'problem_nothing_to_print') {
    return translate(printingTexts, language, aboutPrinting);
  }
  const aboutTables = TABLE_PROBLEMS[code] ?? TABLE_FIELDS[field];
  if (aboutTables) return translate(tableTexts, language, aboutTables);
  const aboutPeople = PEOPLE_PROBLEMS[code] ?? PEOPLE_FIELDS[field];
  if (aboutPeople) return people(aboutPeople);
  const reason = KITCHEN_FIELDS[field] ?? REASONS[error.lines[0]?.reason ?? ''];
  if (reason) {
    const names = error.lines.map(({ name }) => name).join(', ');
    return translate(kitchenTexts, language, reason, { names });
  }
  return code === 'rule_violation' ? error.message : text('failed');
}

/** Whether this device is set up, and who is using it. */
export const useDoor = () =>
  useQuery({ queryKey: ['door'], queryFn: () => request<Door>('/staff/door'), retry: 1 });

/**
 * Setting up a device, signing in and locking. Afterwards somebody else is
 * looking at the screen, so nothing of the last person's may stay on it.
 */
export function useDoorChange<Input>(send: (input: Input) => Promise<unknown>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSuccess: async () => {
      for (const key of ['settings', 'people', 'devices', 'audit', 'tables', 'kitchen', 'bills', 'shifts', 'reports']) {
        client.removeQueries({ queryKey: [key] });
      }
      restartLive();
      await client.invalidateQueries({ queryKey: ['door'] });
      await client.invalidateQueries({ queryKey: ['rounds'] });
    },
  });
}

export const signIn = (input: { staffId: string; pin: string }) =>
  request('/staff/sign-in', { method: 'POST', body: input });
export const signOut = () => request('/staff/sign-out', { method: 'POST' });

const BOARD = ['rounds', 'board'];
export const useBoard = () =>
  useQuery({ queryKey: BOARD, queryFn: () => request<Board>('/rounds') });

export type RoundStep = 'accept' | 'start' | 'ready' | 'serve';
type RoundChange =
  | { round: Round; step: RoundStep }
  | { round: Round; reason: string }
  | { round: Round; edit: Omit<RoundEdit, 'version'> };

function sendChange(change: RoundChange, approvalId?: string): Promise<Round> {
  const { id, version } = change.round;
  if ('edit' in change) {
    const body = { ...change.edit, version };
    return request(`/rounds/${id}`, { method: 'PATCH', body });
  }
  return 'step' in change
    ? request(`/rounds/${id}/${change.step}`, { method: 'POST', body: { version } })
    : request(`/rounds/${id}/cancel`, {
        method: 'POST',
        body: { version, reason: change.reason, approvalId },
      });
}

type Handlers = { onSuccess?: (round: Round) => void; onError?: (error: Error) => void };

/** A change that waits for a manager's PIN. */
export type WaitingApproval = {
  action: ApprovalAction;
  targetId: string;
  amountSen: number;
  approve: (approvalId: string) => void;
  giveUp: () => void;
};

/**
 * Moves, cancels or edits an order. Everyone else hears about it live. When
 * the server wants a manager's approval, `waiting` says for what, and the same
 * change is sent again once it is given.
 */
export function useChangeRound() {
  const client = useQueryClient();
  const [waiting, setWaiting] = useState<WaitingApproval | null>(null);
  const { mutate, isPending } = useMutation({
    mutationFn: ({ change, approvalId }: { change: RoundChange; approvalId?: string }) =>
      sendChange(change, approvalId),
    onSuccess: (round) =>
      client.setQueryData<Board>(
        BOARD,
        (board) =>
          board && {
            ...board,
            rounds: board.rounds.map((other) => (other.id === round.id ? round : other)),
          },
      ),
    onSettled: () => client.invalidateQueries({ queryKey: BOARD }),
  });

  const changeRound = useCallback(
    function send(change: RoundChange, handlers: Handlers = {}, approvalId?: string) {
      mutate(
        { change, ...(approvalId && { approvalId }) },
        {
          onSuccess: (round) => {
            setWaiting(null);
            handlers.onSuccess?.(round);
          },
          onError: (error) => {
            if (error instanceof ApiProblem && error.code === 'approval_needed') {
              setWaiting({
                action: 'void_round',
                targetId: change.round.id,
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
  return { changeRound, isPending, waiting };
}

/** For menu, settings and staff changes, which need no answer beyond "done". */
export function useStaffChange<Input>(key: string, send: (input: Input) => Promise<unknown>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: send,
    // Also after a failure: a conflict means there is something newer to show.
    onSettled: () => client.invalidateQueries({ queryKey: [key] }),
  });
}

export const useSettings = () =>
  useQuery({ queryKey: ['settings'], queryFn: () => request<Settings>('/admin/settings') });
export const usePeople = () =>
  useQuery({ queryKey: ['people'], queryFn: () => request<Person[]>('/admin/staff') });
export const useDevices = () =>
  useQuery({ queryKey: ['devices'], queryFn: () => request<Device[]>('/admin/devices') });

/** One trading day of the activity log. An empty day means today. */
export const useAuditLog = (day: string) =>
  useInfiniteQuery({
    queryKey: ['audit', day],
    queryFn: ({ pageParam }) => {
      const query = new URLSearchParams();
      if (day) query.set('date', day);
      if (pageParam) query.set('before', pageParam);
      return request<AuditPage>(`/admin/audit?${query}`);
    },
    initialPageParam: '',
    getNextPageParam: (page) => (page.hasMore ? page.entries.at(-1)?.id : undefined),
    // Always looked up again, because nothing announces a new entry.
    staleTime: 0,
  });
