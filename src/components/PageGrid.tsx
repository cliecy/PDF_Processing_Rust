import {
  DragEvent,
  KeyboardEvent,
  memo,
  ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { ImageOff } from 'lucide-react';
import type { Thumbnails } from '../lib/thumbnails';

/** Start drawing pages this far outside the visible part. */
const PRELOAD_MARGIN = '300px';
/** Dragging this close to the top or bottom scrolls the pages. */
const SCROLL_EDGE = 80;

interface PageGridProps {
  thumbnails: Thumbnails;
  /** Page numbers in the order to show them. */
  pages: number[];
  /** Classes for a highlighted page's frame. */
  highlight?: string;
  isHighlighted?: (page: number) => boolean;
  isDimmed?: (page: number) => boolean;
  /** Clockwise degrees to turn a page picture by. */
  rotationOf?: (page: number) => number;
  /** Text on the top left corner of a page. */
  badgeOf?: (page: number) => ReactNode;
  describe: (page: number) => string;
  onPageClick?: (page: number, extend: boolean) => void;
  /** Pages can be dragged. `gap` is the position the page is dropped in front of. */
  onMove?: (from: number, gap: number) => void;
}

/** Pictures of the pages, which are only drawn when they are scrolled into view. */
export default function PageGrid({
  thumbnails,
  pages,
  highlight = '',
  isHighlighted,
  isDimmed,
  rotationOf,
  badgeOf,
  describe,
  onPageClick,
  onMove,
}: PageGridProps) {
  const grid = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState<ReadonlySet<number>>(new Set());
  const [observer, setObserver] = useState<IntersectionObserver | null>(null);
  const [dragged, setDragged] = useState<number | null>(null);
  const [gap, setGap] = useState<number | null>(null);
  // What the handlers work with: a quick drop comes before React has shown the last move.
  const drag = useRef<{ page: number; gap: number | null } | null>(null);
  const refocus = useRef<number | null>(null);

  useEffect(() => {
    const created = new IntersectionObserver(
      (entries) =>
        setVisible((current) => {
          const next = new Set(current);
          for (const entry of entries) {
            const page = Number((entry.target as HTMLElement).dataset.page);
            if (entry.isIntersecting) next.add(page);
            else next.delete(page);
          }
          return next;
        }),
      { root: grid.current?.closest('main'), rootMargin: PRELOAD_MARGIN }
    );
    setObserver(created);
    return () => created.disconnect();
  }, []);

  // Moving a page with the keyboard moves its element, which can lose the focus.
  useLayoutEffect(() => {
    if (refocus.current === null) return;
    grid.current?.querySelector<HTMLElement>(`[data-page="${refocus.current}"]`)?.focus();
    refocus.current = null;
  }, [pages]);

  // Stable handlers, so that a change only redraws the pages it affects.
  const latest = useRef({ pages, onPageClick, onMove });
  latest.current = { pages, onPageClick, onMove };

  const handleClick = useCallback(
    (page: number, extend: boolean) => latest.current.onPageClick?.(page, extend),
    []
  );

  const handleKeyDown = useCallback((event: KeyboardEvent, page: number) => {
    const { pages, onMove } = latest.current;
    const offset = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!onMove || !offset) return;
    event.preventDefault();
    const from = pages.indexOf(page);
    const to = from + offset;
    if (to < 0 || to >= pages.length) return;
    refocus.current = page;
    onMove(from, offset > 0 ? to + 1 : to);
  }, []);

  const handleDragStart = useCallback((event: DragEvent, page: number) => {
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData('text/plain', String(page));
    drag.current = { page, gap: null };
    setDragged(page);
  }, []);

  /** Between two pages, the last position stays. */
  const updateGap = (event: DragEvent) => {
    if (!drag.current) return;
    const cell = (event.target as HTMLElement).closest<HTMLElement>('[data-page]');
    if (cell) {
      const { left, width } = cell.getBoundingClientRect();
      const index = pages.indexOf(Number(cell.dataset.page));
      drag.current.gap = event.clientX < left + width / 2 ? index : index + 1;
      setGap(drag.current.gap);
    }
  };

  const handleDragOver = (event: DragEvent) => {
    if (!drag.current) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    updateGap(event);

    const scroller = grid.current?.closest('main');
    if (scroller) {
      const { top, bottom } = scroller.getBoundingClientRect();
      if (event.clientY < top + SCROLL_EDGE) scroller.scrollBy(0, -16);
      else if (event.clientY > bottom - SCROLL_EDGE) scroller.scrollBy(0, 16);
    }
  };

  const endDrag = () => {
    drag.current = null;
    setDragged(null);
    setGap(null);
  };

  const handleDrop = (event: DragEvent) => {
    if (!drag.current) return;
    event.preventDefault();
    updateGap(event);
    const { page, gap } = drag.current;
    if (gap !== null) onMove?.(pages.indexOf(page), gap);
    endDrag();
  };

  return (
    <div
      ref={grid}
      onDragOver={handleDragOver}
      onDrop={handleDrop}
      onDragEnd={endDrag}
      className="grid gap-x-3 gap-y-4 grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))]"
    >
      {pages.map((page, index) => (
        <PageCell
          key={page}
          page={page}
          thumbnails={thumbnails}
          observer={observer}
          visible={visible.has(page)}
          frame={isHighlighted?.(page) ? highlight : ''}
          dimmed={dragged === page || Boolean(isDimmed?.(page))}
          rotation={rotationOf?.(page) ?? 0}
          badge={badgeOf?.(page)}
          label={describe(page)}
          marker={
            gap === index ? 'before' : gap === pages.length && index === gap - 1 ? 'after' : null
          }
          onClick={onPageClick && handleClick}
          onKeyDown={onMove && handleKeyDown}
          onDragStart={onMove && handleDragStart}
        />
      ))}
    </div>
  );
}

interface PageCellProps {
  page: number;
  thumbnails: Thumbnails;
  observer: IntersectionObserver | null;
  visible: boolean;
  frame: string;
  dimmed: boolean;
  rotation: number;
  badge: ReactNode;
  label: string;
  marker: 'before' | 'after' | null;
  onClick?: (page: number, extend: boolean) => void;
  onKeyDown?: (event: KeyboardEvent, page: number) => void;
  onDragStart?: (event: DragEvent, page: number) => void;
}

const PageCell = memo(function PageCell({
  page,
  thumbnails,
  observer,
  visible,
  frame,
  dimmed,
  rotation,
  badge,
  label,
  marker,
  onClick,
  onKeyDown,
  onDragStart,
}: PageCellProps) {
  const cell = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const element = cell.current;
    if (!element || !observer) return;
    observer.observe(element);
    return () => observer.unobserve(element);
  }, [observer]);

  return (
    <button
      ref={cell}
      type="button"
      data-page={page}
      aria-label={label}
      aria-pressed={onClick && Boolean(frame)}
      draggable={Boolean(onDragStart)}
      onClick={(event) => onClick?.(page, event.shiftKey)}
      onKeyDown={(event) => onKeyDown?.(event, page)}
      onDragStart={(event) => onDragStart?.(event, page)}
      className={`relative rounded-xl border p-2 text-center transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-white/60 ${
        frame || 'bg-[#1a1a21] border-[#2e2e38] hover:border-[#52525e]'
      } ${onDragStart ? 'cursor-grab active:cursor-grabbing' : ''}`}
    >
      {marker && (
        <span
          className={`absolute top-0 h-full w-1 rounded-full bg-cyan-400 ${
            marker === 'before' ? '-left-2' : '-right-2'
          }`}
        />
      )}
      <PagePicture
        page={page}
        thumbnails={thumbnails}
        visible={visible}
        rotation={rotation}
        dimmed={dimmed}
      />
      <span className="block mt-1.5 text-xs text-zinc-400">{page}</span>
      {badge}
    </button>
  );
});

interface PagePictureProps {
  page: number;
  thumbnails: Thumbnails;
  visible: boolean;
  rotation: number;
  dimmed: boolean;
}

function PagePicture({ page, thumbnails, visible, rotation, dimmed }: PagePictureProps) {
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!visible) return;
    return thumbnails.request(page, (picture) => {
      setUrl(picture);
      setFailed(picture === null);
    });
  }, [thumbnails, page, visible]);

  return (
    // A square, also in old WebKit versions that do not know `aspect-ratio`.
    <span
      className={`relative block pb-[100%] transition-opacity ${dimmed ? 'opacity-25' : ''}`}
    >
      <span className="absolute top-0 left-0 w-full h-full flex items-center justify-center">
      {visible && url && (
        <img
          src={url}
          alt=""
          draggable={false}
          style={{ transform: `rotate(${rotation}deg)` }}
          className="max-w-full max-h-full rounded-sm shadow-md shadow-black/40 transition-transform duration-200"
        />
      )}
      {failed && <ImageOff size={20} className="text-zinc-600" aria-label="无法显示这一页" />}
      </span>
    </span>
  );
}
