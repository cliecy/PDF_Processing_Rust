import { ReactNode } from 'react';

/** The controls of a page tool. They stay in reach while the pages scroll below them. */
export default function ToolBar({ children }: { children: ReactNode }) {
  return (
    <div className="sticky top-0 z-10 -mx-2 px-2 py-3 mb-3 bg-[#0f0f12] flex flex-wrap items-start gap-3">
      {children}
    </div>
  );
}
