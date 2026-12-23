import { del, get, set } from 'idb-keyval';

// IndexedDB: localStorage is limited to about 5 MB, too little for a large collection.
const key = 'collection';

export const readCopy = async (): Promise<string | null> => (await get<string>(key)) ?? null;
export const writeCopy = (text: string): Promise<void> => set(key, text);
export const deleteCopy = (): Promise<void> => del(key);
