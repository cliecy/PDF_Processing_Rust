/** What to say before saving about pages that will be missing, or null if there are none. */
export const damagedPagesNote = (unreadablePages: number): string | null =>
  unreadablePages > 0 ? `另有 ${unreadablePages} 页已损坏，无法读取` : null;
