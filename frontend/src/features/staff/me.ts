import { createContext, useContext } from 'react';
import type { PersonName, SignedIn } from '../../api/client';

export type Me = SignedIn & {
  /** Whether to offer something. The server checks every action again. */
  can: (permission: string) => boolean;
  /** Everyone who can sign in here. */
  people: PersonName[];
  /** Managers who can approve on this device. */
  managers: PersonName[];
};

export const MeContext = createContext<Me | null>(null);

/** Who is signed in. Only inside `StaffGate`. */
export function useMe(): Me {
  const me = useContext(MeContext);
  if (!me) throw new Error('useMe needs StaffGate around it');
  return me;
}
