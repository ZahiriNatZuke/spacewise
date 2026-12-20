// Texts of the rules and protected zones in the languages the engine does not send. It sends Spanish
// and English (`name_es`, `name_en`); the rest are read here, by rule id and by folder name.

import fr from '../../docs/rules/rule-texts.fr.json';
import it from '../../docs/rules/rule-texts.it.json';
import pt from '../../docs/rules/rule-texts.pt.json';
import type { Language, MessageKey } from '../i18n';

export interface RuleTexts {
  name: string;
  /** What is lost when it is cleaned. */
  loss: string;
  /** What the user does by hand. */
  steps?: string;
}

const TEXTS: Partial<Record<Language, Readonly<Record<string, RuleTexts>>>> = { pt, fr, it };

export function ruleText(
  ruleId: string,
  lang: Language,
  field: keyof RuleTexts,
): string | undefined {
  const texts = TEXTS[lang];
  return texts !== undefined && Object.hasOwn(texts, ruleId) ? texts[ruleId]?.[field] : undefined;
}

/** Friendly names by the lower-cased last component, the same list as `friendly` in zones.rs. */
const ZONES: Readonly<Record<string, MessageKey>> = {
  windows: 'zones.windows',
  'program files': 'zones.programFiles',
  'program files (x86)': 'zones.programFilesX86',
  windowsapps: 'zones.windowsApps',
  recovery: 'zones.recovery',
  boot: 'zones.boot',
  'system volume information': 'zones.restorePoints',
  '$recycle.bin': 'zones.recycleBin',
  'pagefile.sys': 'zones.pageFile',
  'hiberfil.sys': 'zones.hibernationFile',
  'swapfile.sys': 'zones.swapFile',
  documents: 'zones.documents',
  desktop: 'zones.desktop',
  pictures: 'zones.pictures',
  videos: 'zones.videos',
  music: 'zones.music',
  'package cache': 'zones.installerCache',
};

export function zoneKey(name: string): MessageKey | undefined {
  const folder = name.toLowerCase();
  return Object.hasOwn(ZONES, folder) ? ZONES[folder] : undefined;
}
