import { createContext, type PropsWithChildren, use, useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { api, authorize } from '@/api/client';
import { forget, openCopy } from './queries';
import { erase, read, write } from './storage';

type Session = { token: string; email: string };
type Value = {
  /** False until the kept session is read. */
  ready: boolean;
  session: Session | null;
  expired: boolean;
  signIn(email: string, password: string): Promise<void>;
  /** Chooses another password with a code from the server's administrator, and logs in. */
  reset(email: string, code: string, password: string): Promise<void>;
  signOut(): Promise<void>;
};

const Context = createContext<Value | null>(null);
const key = 'session';

export function useSession(): Value {
  const value = use(Context);
  if (!value) throw new Error('useSession needs SessionProvider');
  return value;
}

export function SessionProvider({ children }: PropsWithChildren) {
  const [state, setState] = useState({ ready: false, session: null as Session | null, expired: false });
  const closeCopy = useRef(async () => {});

  const end = useCallback(async (expired: boolean) => {
    authorize(null);
    setState({ ready: true, session: null, expired });
    await erase(key);
    await closeCopy.current();
    await forget();
  }, []);

  const begin = useCallback(
    async (session: Session) => {
      authorize(session.token, () => void end(true));
      closeCopy.current = await openCopy(session.email);
      setState({ ready: true, session, expired: false });
    },
    [end],
  );

  useEffect(() => {
    void (async () => {
      try {
        const kept = JSON.parse((await read(key)) ?? 'null') as Session | null;
        if (kept?.token) return await begin(kept);
      } catch {
        // Unreadable session: log in again.
      }
      setState({ ready: true, session: null, expired: false });
    })();
    return () => void closeCopy.current();
  }, [begin]);

  const enter = useCallback(
    async (asked: ReturnType<typeof api.login>) => {
      const { token, user } = await asked;
      const session = { token, email: user.email };
      await write(key, JSON.stringify(session));
      await begin(session);
    },
    [begin],
  );

  const value = useMemo(
    () => ({
      ...state,
      signIn: (email: string, password: string) => enter(api.login(email, password)),
      reset: (email: string, code: string, password: string) => enter(api.resetPassword(email, code, password)),
      signOut: () => end(false),
    }),
    [state, enter, end],
  );
  return <Context value={value}>{children}</Context>;
}
