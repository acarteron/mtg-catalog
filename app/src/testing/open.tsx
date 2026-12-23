import { render } from '@testing-library/react-native';
import { ExpoRoot } from 'expo-router';
import { getMockContext } from 'expo-router/testing-library';

process.env.EXPO_ROUTER_IMPORT_MODE = 'sync';

/** The whole app at an address. Like renderRouter, which forces fake timers: network answers then never come. */
export const open = (location = '/') => render(<ExpoRoot context={getMockContext('./src/app')} location={location} />);
