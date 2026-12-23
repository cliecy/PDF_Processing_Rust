import { useCallback, useMemo, useRef, useState } from 'react';

/** Pages chosen by clicking (shift-click for a range) or by text. */
export function usePageSelection() {
  const [pages, setPages] = useState<number[]>([]);
  const anchor = useRef<number | null>(null);
  const selected = useMemo(() => new Set(pages), [pages]);

  const click = useCallback((page: number, extend: boolean) => {
    const from = extend && anchor.current !== null ? anchor.current : page;
    anchor.current = page;
    setPages((current) => {
      const next = new Set(current);
      if (from === page) {
        if (!next.delete(page)) next.add(page);
      } else {
        for (let i = Math.min(from, page); i <= Math.max(from, page); i++) next.add(i);
      }
      return [...next].sort((a, b) => a - b);
    });
  }, []);

  return { pages, selected, setPages, click };
}
