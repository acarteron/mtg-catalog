import { useEffect, useState } from 'react';
import { useWindowDimensions } from 'react-native';

import { read, write } from './storage';

export const gap = 12;
const widest = 1200;

/** Whether cards are shown as pictures, as chosen last time, and how many fit side by side. */
export function useCardView() {
  const [grid, setGrid] = useState(false);
  useEffect(() => {
    read('view').then((kept) => setGrid(kept === 'grid'), () => {});
  }, []);
  const toggle = () => {
    setGrid(!grid);
    write('view', grid ? 'list' : 'grid').catch(() => {});
  };
  const page = Math.min(useWindowDimensions().width, widest) - 32;
  const columns = grid ? Math.max(2, Math.floor((page + gap) / (180 + gap))) : 1;
  return { grid, toggle, columns, tile: Math.floor((page - gap * (columns - 1)) / columns), maxWidth: grid ? widest : undefined };
}

/** From there on the menu fits at the top. */
export const useWide = (): boolean => useWindowDimensions().width >= 768;
