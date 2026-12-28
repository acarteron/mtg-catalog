import { getRandomBytes } from 'expo-crypto';

/** An Idempotency-Key. Not randomUUID: browsers refuse it on http pages. */
export const newKey = () => Array.from(getRandomBytes(16), (b) => b.toString(16).padStart(2, '0')).join('');
