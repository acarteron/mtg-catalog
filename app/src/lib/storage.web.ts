// Browsers have no keychain. The content security policy of deploy/Caddyfile limits what could read this.
export const read = async (key: string): Promise<string | null> => localStorage.getItem(key);
export const write = async (key: string, value: string): Promise<void> => localStorage.setItem(key, value);
export const erase = async (key: string): Promise<void> => localStorage.removeItem(key);
