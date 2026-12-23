import { useState } from 'react';
import type { ProcessResult } from './useTauri';

/** Runs a tool once at a time and keeps its result. `run` returns null if the user cancelled. */
export function useProcess() {
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<ProcessResult | null>(null);

  const start = async (run: () => Promise<ProcessResult | null>) => {
    setLoading(true);
    try {
      setResult(await run());
    } catch (error) {
      setResult({ success: false, message: String(error), output_path: null });
    } finally {
      setLoading(false);
    }
  };

  return { loading, result, start, clearResult: () => setResult(null) };
}
