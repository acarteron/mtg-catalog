import { useState } from 'react';
import { ScrollView, View } from 'react-native';

import type { Card } from '@/api/client';
import { AddForm } from '@/ui/add-form';
import { FindCard, useFinder } from '@/ui/find-card';
import { Notice, styles } from '@/ui/kit';

export default function Add() {
  const finder = useFinder();
  const [found, setFound] = useState<{ card: Card; asked: string; sure: boolean } | null>(null);
  const [added, setAdded] = useState('');
  return (
    <ScrollView keyboardShouldPersistTaps="handled">
      <View style={styles.page}>
        {found ? (
          <AddForm
            {...found}
            onCancel={() => setFound(null)}
            onAdded={(text) => {
              setAdded(text);
              setFound(null);
              finder.next();
            }}
          />
        ) : (
          <>
            {added ? <Notice>{added}</Notice> : null}
            <FindCard
              finder={finder}
              onFound={(card, asked, sure) => {
                setAdded('');
                setFound({ card, asked, sure });
              }}
            />
          </>
        )}
      </View>
    </ScrollView>
  );
}
