import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from 'react';

import type { TopicId } from './guide';

interface Help {
  /** `null`: closed. `index`: the list of topics. */
  topic: TopicId | 'index' | null;
  open: (topic: TopicId | 'index') => void;
  close: () => void;
}

const NONE: Help = { topic: null, open: () => undefined, close: () => undefined };
const HelpContext = createContext<Help>(NONE);

export function HelpProvider({ children }: { children: ReactNode }) {
  const [topic, setTopic] = useState<Help['topic']>(null);
  const close = useCallback(() => setTopic(null), []);
  const value = useMemo<Help>(() => ({ topic, open: setTopic, close }), [topic, close]);
  return <HelpContext.Provider value={value}>{children}</HelpContext.Provider>;
}

export const useHelp = () => useContext(HelpContext);
