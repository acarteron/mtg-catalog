import { QueryClient, useMutation, useQuery } from '@tanstack/react-query';

import { type Addition, api, ApiError, type Change, type Item, type Value } from '@/api/client';
import { deleteCopy, readCopy, writeCopy } from './offline';
import { type Row, toRow } from './rows';

// Only what may pass by itself is tried again.
const retry = (failures: number, e: Error) => e instanceof ApiError && e.code === 'unreachable' && failures < 2;
const retryDelay = (failures: number) => 500 * 2 ** failures;

export const queryClient = new QueryClient({
  defaultOptions: {
    // "always": the server may be on this machine or network, whatever the browser thinks of the connection.
    queries: { retry, retryDelay, networkMode: 'always', staleTime: 60_000 },
    mutations: { retry, retryDelay, networkMode: 'always' },
  },
});

const collectionKey = ['collection'];
const valueKey = ['value'];

async function wholeCollection(): Promise<Row[]> {
  // By id: a line changed meanwhile can come up on two pages.
  const rows = new Map<string, Row>();
  let cursor: string | undefined;
  do {
    const page = await api.collectionPage(cursor);
    for (const i of page.items) if (!rows.has(i.id)) rows.set(i.id, toRow(i));
    cursor = page.next_cursor ?? undefined;
  } while (cursor);
  return [...rows.values()];
}

export const useCollection = () =>
  useQuery({ queryKey: collectionKey, queryFn: wholeCollection, gcTime: Infinity });
export const useValue = () => useQuery({ queryKey: valueKey, queryFn: api.value, gcTime: Infinity });

export const useCard = (row: Row | undefined) =>
  useQuery({
    queryKey: ['card', row?.set, row?.number, row?.cardLang],
    queryFn: () => api.resolve(row!.set, row!.number, row!.cardLang),
    enabled: !!row?.set,
  });

function putFirst(i: Item) {
  // An answer to an older request must not replace this line.
  void queryClient.cancelQueries({ queryKey: collectionKey });
  queryClient.setQueryData<Row[]>(collectionKey, (rows) => rows && [toRow(i), ...rows.filter((r) => r.id !== i.id)]);
  void queryClient.invalidateQueries({ queryKey: valueKey });
}

export const useAdd = () =>
  useMutation({ mutationFn: ({ addition, key }: { addition: Addition; key: string }) => api.add(addition, key), onSuccess: putFirst });

export const useUpdate = (id: string) =>
  useMutation({ mutationFn: (change: Change) => api.update(id, change), onSuccess: putFirst });

export const useRemove = (id: string) =>
  useMutation({
    mutationFn: async () => {
      try {
        await api.remove(id);
      } catch (e) {
        // Already gone: a first try whose answer was lost, or another device.
        if (!(e instanceof ApiError && e.code === 'item_not_found')) throw e;
      }
    },
    onSuccess: () => {
      void queryClient.cancelQueries({ queryKey: collectionKey });
      queryClient.setQueryData<Row[]>(collectionKey, (rows) => rows?.filter((r) => r.id !== id));
      void queryClient.invalidateQueries({ queryKey: valueKey });
    },
  });

// The local copy of the collection, to read it without the server.

type Copy = { version: 1; email: string; at: number; rows: Row[]; value?: Value };

/** Puts the copy in the cache, then keeps it up to date until the returned function is called. */
export async function openCopy(email: string): Promise<() => Promise<void>> {
  try {
    const copy = JSON.parse((await readCopy()) ?? 'null') as Copy | null;
    if (copy?.version === 1 && copy.email === email) {
      queryClient.setQueryData(collectionKey, copy.rows, { updatedAt: copy.at });
      if (copy.value) queryClient.setQueryData(valueKey, copy.value, { updatedAt: copy.at });
      // However recent, a copy only stands in until the server answers.
      await queryClient.invalidateQueries();
    }
  } catch {
    // Unreadable copy: the server has the original.
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  let writing: Promise<void> = Promise.resolve();
  const write = () => {
    timer = undefined;
    const rows = queryClient.getQueryState<Row[]>(collectionKey);
    if (!rows?.data) return;
    const copy: Copy = { version: 1, email, at: rows.dataUpdatedAt, rows: rows.data, value: queryClient.getQueryData(valueKey) };
    // Without a copy (storage full, private browsing), the app works, but only online.
    writing = writing.then(() => writeCopy(JSON.stringify(copy))).catch(() => {});
  };
  const stop = queryClient.getQueryCache().subscribe((event) => {
    const known = event.query.queryKey[0] === collectionKey[0] || event.query.queryKey[0] === valueKey[0];
    // One write for changes that come together.
    if (known && event.type === 'updated' && event.action.type === 'success') timer ??= setTimeout(write, 1000);
  });
  return async () => {
    stop();
    clearTimeout(timer);
    await writing;
  };
}

export async function forget(): Promise<void> {
  queryClient.clear();
  await deleteCopy().catch(() => {});
}
