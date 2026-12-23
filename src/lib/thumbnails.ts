import { invoke } from '@tauri-apps/api/core';

/** Twice the size on screen, for high-density displays. */
const MAX_SIDE = 360;
const PARALLEL_REQUESTS = 3;

/** Page pictures of one opened file. Pages that scrolled away before their turn are skipped. */
export class Thumbnails {
  private urls = new Map<number, Promise<string>>();
  private waiting: { page: number; start: () => void }[] = [];
  private running = 0;
  private closed = false;

  constructor(
    private filePath: string,
    private password: string | null
  ) {}

  /** Calls `onReady` with an image URL, or with null if the page cannot be drawn. */
  request(page: number, onReady: (url: string | null) => void): () => void {
    let cancelled = false;
    const deliver = (picture: Promise<string>) =>
      picture.then(
        (url) => !cancelled && onReady(url),
        () => !cancelled && onReady(null)
      );

    const existing = this.urls.get(page);
    if (existing) {
      deliver(existing);
      return () => {
        cancelled = true;
      };
    }

    const entry = {
      page,
      start: () => {
        const picture = this.urls.get(page) ?? this.load(page);
        this.urls.set(page, picture);
        deliver(picture);
      },
    };
    this.waiting.push(entry);
    this.next();
    return () => {
      cancelled = true;
      this.waiting = this.waiting.filter((other) => other !== entry);
    };
  }

  close() {
    this.closed = true;
    this.waiting = [];
    this.urls.forEach((picture) => picture.then(URL.revokeObjectURL, () => undefined));
    this.urls.clear();
  }

  private next() {
    while (!this.closed && this.running < PARALLEL_REQUESTS && this.waiting.length > 0) {
      this.waiting.shift()!.start();
    }
  }

  private async load(page: number): Promise<string> {
    this.running++;
    try {
      const jpeg = await invoke<ArrayBuffer>('page_thumbnail', {
        filePath: this.filePath,
        password: this.password,
        page,
        maxSide: MAX_SIDE,
      });
      return URL.createObjectURL(new Blob([jpeg], { type: 'image/jpeg' }));
    } finally {
      this.running--;
      this.next();
    }
  }
}
