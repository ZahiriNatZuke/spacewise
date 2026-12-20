// One step of the tour on screen, with driver.js. The order of the steps and what the app shows in
// each one belong to `TourRunner`; here there is only a focus, its message and its buttons.

import { driver, type Driver } from 'driver.js';
import 'driver.js/dist/driver.css';
import './tour.css';

export interface StepView {
  element: Element;
  press: boolean;
  title: string;
  text: string;
  progress: string;
  /** `2/5`, for the tests. */
  where: string;
  labels: { next: string; back: string; close: string; skip: string | null };
  canGoBack: boolean;
  onNext: () => void;
  onBack: () => void;
  onSkip: () => void;
  onClose: () => void;
}

/** Frames without a change before what is on screen counts as settled. */
const SETTLED = 3;

const touches = (a: DOMRect, b: DOMRect) =>
  a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

/** A real click: React and `<summary>` react to it, and SVG shapes have no `click()`. */
export function pressElement(element: Element): void {
  element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
}

export function showStep(view: StepView): () => void {
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  let over = false;
  const once = (run: () => void) => () => {
    if (over) return;
    over = true;
    run();
  };
  const next = once(view.onNext);
  const back = once(view.onBack);
  const skip = once(view.onSkip);
  const close = once(view.onClose);
  const guide: Driver = driver({
    animate: !reduced,
    smoothScroll: false,
    overlayOpacity: 0.55,
    stagePadding: 6,
    stageRadius: 8,
    popoverOffset: 12,
    popoverClass: 'tour',
    allowClose: false,
    allowKeyboardControl: false,
    overlayClickBehavior: 'none',
    disableActiveInteraction: !view.press,
    // The window can still be moved, resized and closed.
    allowedElements: '.titlebar-drag, .titlebar-window',
    onPopoverRender: (popover) => {
      popover.wrapper.dataset['step'] = view.where;
      popover.previousButton.disabled = !view.canGoBack;
      if (view.labels.skip === null) return;
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'tour-skip';
      button.textContent = view.labels.skip;
      button.addEventListener('click', skip);
      popover.footer.after(button);
    },
  });
  guide.highlight({
    element: view.element,
    popover: {
      title: view.title,
      description: view.text,
      showButtons: ['previous', 'next', 'close'],
      showProgress: true,
      progressText: view.progress,
      nextBtnText: view.labels.next,
      prevBtnText: view.labels.back,
      closeBtnLabel: view.labels.close,
      onNextClick: () => {
        // Pressing «Next» does the same as pressing the element.
        if (view.press) pressElement(view.element);
        else next();
      },
      onPrevClick: back,
      onCloseClick: close,
    },
  });
  // After the app has handled the click, so the next screen is already on its way.
  const pressed = () => window.setTimeout(next, 0);
  if (view.press) view.element.addEventListener('click', pressed);
  // Nothing else of the example reacts, with the pointer or with the keyboard.
  const onlyThis = (event: Event) => {
    const { target } = event;
    if (!(target instanceof Element)) return;
    if (target.closest('.driver-popover, .titlebar-window') !== null) return;
    if (view.press && view.element.contains(target)) return;
    event.preventDefault();
    event.stopPropagation();
  };
  document.addEventListener('click', onlyThis, true);
  const box = () => document.querySelector<HTMLElement>('.driver-popover');
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'Tab') {
      // Between the buttons of the message and, when it is to be pressed, the element.
      const stops = [...(box()?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
      if (view.press) stops.push(view.element as HTMLElement);
      const at = stops.indexOf(document.activeElement as HTMLElement);
      const to = event.shiftKey ? (at <= 0 ? stops.length - 1 : at - 1) : (at + 1) % stops.length;
      event.preventDefault();
      stops[to]?.focus();
      return;
    }
    // The keys of the window itself: its menu and closing it.
    if (event.altKey && (event.code === 'Space' || event.key === 'F4')) return;
    if (event.key === 'Enter' || event.key === ' ') {
      const on = document.activeElement;
      // The buttons of the message work by themselves, and so does the element when it is one.
      if (on instanceof HTMLElement && box()?.contains(on)) return;
      if (view.press && on !== null && view.element.contains(on)) {
        if (!(on instanceof SVGElement)) return;
        event.preventDefault();
        event.stopPropagation();
        pressElement(view.element);
        return;
      }
    }
    if (['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Escape') close();
  };
  window.addEventListener('keydown', onKey, true);
  // The app and the window move the element (a list that loads, a resize, a scroll): the focus and
  // the message follow it, and after a resize it is brought back into sight.
  let last = '';
  let still = 0;
  let size = '';
  let frame = 0;
  // Where in its panel the element may go, when in the middle the message does not fit beside it.
  let places: ScrollLogicalPosition[] = [];
  const reveal = () => {
    places = ['start', 'end', 'center'];
    view.element.scrollIntoView({ block: 'center', inline: 'nearest' });
  };
  const follow = () => {
    const at = view.element.getBoundingClientRect();
    const tip = box()?.getBoundingClientRect();
    const now = [at.left, at.top, at.width, at.height, tip?.width, tip?.height].join();
    still = now === last ? still + 1 : 0;
    if (still === 0 || still === SETTLED) guide.refresh();
    last = now;
    // A map that has just been laid out again: the place it was scrolled to was for its old size.
    const grown = `${Math.round(at.width)}x${Math.round(at.height)}`;
    if (still === SETTLED && grown !== size) {
      size = grown;
      reveal();
    }
    if (still === SETTLED + 2 && tip !== undefined && touches(at, tip)) {
      const block = places.shift();
      if (block !== undefined) view.element.scrollIntoView({ block, inline: 'nearest' });
    }
    frame = requestAnimationFrame(follow);
  };
  reveal();
  follow();
  box()?.querySelector<HTMLElement>('.driver-popover-next-btn')?.focus();
  window.addEventListener('resize', reveal);
  return () => {
    over = true;
    cancelAnimationFrame(frame);
    window.removeEventListener('resize', reveal);
    view.element.removeEventListener('click', pressed);
    document.removeEventListener('click', onlyThis, true);
    window.removeEventListener('keydown', onKey, true);
    guide.destroy();
  };
}
