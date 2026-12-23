import { useEffect, useId, useRef, useState, type ReactNode } from 'react';

import { useI18n } from '../../i18n';
import type { IpcApi, LinkId } from '../../ipc/types';
import { chapterOfTopic } from '../tour/script';
import { useTour } from '../tour/tour-context';
import { flatTopics, guideTopics, searchGuide, type Topic } from './guide';
import { useHelp } from './help-context';
import { externalLink } from './links';
import type { Block, Inline } from './markdown';
import './help.css';

interface Follow {
  topics: readonly Topic[];
  onTopic: (id: string) => void;
  onLink: (link: LinkId) => void;
}

function InlineText({ content, follow }: { content: readonly Inline[]; follow: Follow }) {
  return content.map((piece, index) => {
    if (piece.kind !== 'link') {
      if (piece.kind === 'strong') return <strong key={index}>{piece.text}</strong>;
      return piece.kind === 'code' ? <code key={index}>{piece.text}</code> : piece.text;
    }
    const anchor = piece.href.startsWith('#') ? piece.href.slice(1) : null;
    const topic =
      anchor === null
        ? undefined
        : flatTopics(follow.topics).find((t) => t.anchors.includes(anchor));
    const link = externalLink(piece.href);
    if (topic === undefined && link === null) return piece.text;
    return (
      <button
        key={index}
        type="button"
        className="link-btn"
        onClick={() => {
          if (topic !== undefined) follow.onTopic(topic.id);
          else if (link !== null) follow.onLink(link);
        }}
      >
        {piece.text}
      </button>
    );
  });
}

function Blocks({ blocks, follow }: { blocks: readonly Block[]; follow: Follow }): ReactNode {
  return blocks.map((block, index) => {
    switch (block.kind) {
      case 'heading':
        return <h4 key={index}>{block.text}</h4>;
      case 'code':
        return (
          <pre key={index}>
            <code>{block.text}</code>
          </pre>
        );
      case 'paragraph':
        return (
          <p key={index}>
            <InlineText content={block.content} follow={follow} />
          </p>
        );
      case 'list': {
        const items = block.items.map((item, i) => (
          <li key={i}>
            <Blocks blocks={item} follow={follow} />
          </li>
        ));
        return block.ordered ? <ol key={index}>{items}</ol> : <ul key={index}>{items}</ul>;
      }
      case 'table':
        // As a list of pairs: a table does not fit in the width of the panel.
        return (
          <dl key={index}>
            {block.rows.map((row, i) => (
              <div key={i}>
                <dt>
                  <InlineText content={row[0] ?? []} follow={follow} />
                </dt>
                <dd>
                  <InlineText content={row[1] ?? []} follow={follow} />
                </dd>
              </div>
            ))}
          </dl>
        );
    }
  });
}

function TopicList({ topics, onOpen }: { topics: readonly Topic[]; onOpen: (id: string) => void }) {
  return (
    <ul className="help-topics">
      {topics.map((topic) => (
        <li key={topic.id}>
          <button type="button" onClick={() => onOpen(topic.id)}>
            {topic.title}
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M6 3.5 10.5 8 6 12.5" />
            </svg>
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Help over the current screen: list of topics, search and one topic at a time (REQ-001, 002). */
export function HelpPanel({ api }: { api: IpcApi }) {
  const { topic, open, close } = useHelp();
  if (topic === null) return null;
  return <OpenPanel api={api} topic={topic} open={open} close={close} />;
}

function OpenPanel({
  api,
  topic,
  open,
  close,
}: {
  api: IpcApi;
  topic: string;
  open: (topic: string) => void;
  close: () => void;
}) {
  const { t, lang } = useI18n();
  const tour = useTour();
  const [query, setQuery] = useState('');
  const [failed, setFailed] = useState(false);
  const titleId = useId();
  const panel = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const topics = guideTopics(lang);
  const shown = flatTopics(topics).find((item) => item.id === topic);
  const found = query.trim() === '' ? null : searchGuide(topics, query);

  // Not modal: the focus can leave it. It closes rather than hide what has the focus (REQ-050).
  useEffect(() => {
    const onFocusIn = ({ target }: FocusEvent) => {
      const box = panel.current;
      if (box === null || !(target instanceof Element) || box.contains(target)) return;
      // A dialog and the popover of the guided tour are drawn above the panel.
      if (target.closest('[aria-modal="true"], .driver-popover') !== null) return;
      const at = target.getBoundingClientRect();
      const over = box.getBoundingClientRect();
      // Under it: more than half of the element, sideways and below the title bar.
      if (at.width > 0 && at.left + at.width / 2 > over.left && at.top + at.height / 2 > over.top) {
        close();
      }
    };
    document.addEventListener('focusin', onFocusIn);
    return () => document.removeEventListener('focusin', onFocusIn);
  }, [close]);

  // Focus goes in when it opens and back to where it was when it closes.
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const box = panel.current;
    box?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      // Also from the screen next to it, but the Escape of a dialog is only for the dialog.
      const ofDialog = (at: EventTarget) =>
        at instanceof Element && at.getAttribute('aria-modal') === 'true';
      if (event.composedPath().some(ofDialog)) return;
      close();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      const { activeElement } = document;
      if (box?.contains(activeElement) === true || activeElement === document.body)
        previous?.focus();
    };
  }, [close]);

  const go = (id: string) => {
    setQuery('');
    setFailed(false);
    open(id);
    if (body.current !== null) body.current.scrollTop = 0;
    // What was pressed is gone: the reader goes on from the title of what opened.
    requestAnimationFrame(() => title.current?.focus());
  };
  const follow: Follow = {
    topics,
    onTopic: go,
    onLink: (link) => {
      setFailed(false);
      api.openLink(link).catch(() => setFailed(true));
    },
  };
  const chapter = shown === undefined ? null : chapterOfTopic(shown.id);

  return (
    <div className="help-panel" role="dialog" aria-labelledby={titleId} tabIndex={-1} ref={panel}>
      <div className="help-head">
        <h2 id={titleId}>{t('help.title')}</h2>
        <button type="button" className="btn-ghost btn-sm" onClick={close}>
          {t('help.close')}
        </button>
      </div>
      <div className="help-find">
        <input
          type="search"
          value={query}
          placeholder={t('help.search')}
          aria-label={t('help.search')}
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>
      <div className="help-body" ref={body}>
        {found !== null ? (
          <>
            <p role="status" className="help-count">
              {found.length === 0 ? t('help.none') : t('help.found', { count: found.length })}
            </p>
            <TopicList topics={found} onOpen={go} />
          </>
        ) : shown === undefined ? (
          <TopicList topics={topics} onOpen={go} />
        ) : (
          <>
            <button type="button" className="link-btn help-back" onClick={() => go('index')}>
              {t('help.allTopics')}
            </button>
            <h3 tabIndex={-1} ref={title}>
              {shown.title}
            </h3>
            {chapter !== null && (
              <button
                type="button"
                className="btn-sm"
                disabled={tour.blocked}
                onClick={() => tour.start(chapter)}
              >
                {t('help.showMe')}
              </button>
            )}
            <Blocks blocks={shown.blocks} follow={follow} />
            {shown.children.length > 0 && <TopicList topics={shown.children} onOpen={go} />}
          </>
        )}
      </div>
      <div className="help-foot">
        <button type="button" disabled={tour.blocked} onClick={() => tour.start('all')}>
          {t('help.tour')}
        </button>
        <button type="button" className="link-btn" onClick={() => follow.onLink('bug')}>
          {t('about.bugGo')}
        </button>
        {(tour.blocked || failed) && (
          <p role="status">{t(failed ? 'about.openFailed' : 'help.tourBusy')}</p>
        )}
      </div>
    </div>
  );
}
