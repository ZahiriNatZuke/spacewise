// `localStorage` of the app's profile, closed to the example data of the tour: the example drive is
// also called C:, so without this its figures would replace those of the real one. It goes by where
// the reader lives in the tree, because the real app stays mounted behind the example.
import { useStage } from '../app/stage';

export interface Profile {
  get: (key: string) => string | null;
  set: (key: string, value: string) => void;
}

export const APP_PROFILE: Profile = {
  get: (key) => window.localStorage.getItem(key),
  set: (key, value) => window.localStorage.setItem(key, value),
};

const NO_PROFILE: Profile = { get: () => null, set: () => undefined };

export const useProfile = (): Profile => (useStage() === 'demo' ? NO_PROFILE : APP_PROFILE);
