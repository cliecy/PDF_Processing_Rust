import { useEffect, useState } from 'react';
import type { Parsed } from '../lib/pageRanges';

interface PageTextInputProps<T> {
  label: string;
  placeholder: string;
  /** The current pages. Shown as `format` writes them, unless the user is typing. */
  value: T;
  format: (value: T) => string;
  parse: (text: string) => Parsed<T>;
  onChange: (value: T) => void;
  /** Whether the text cannot be used, so that the tool must not run. */
  onInvalid: (invalid: boolean) => void;
}

/** Pages as text. Typing changes the page pictures, and the other way round. */
export default function PageTextInput<T>({
  label,
  placeholder,
  value,
  format,
  parse,
  onChange,
  onInvalid,
}: PageTextInputProps<T>) {
  const formatted = format(value);
  // What the user typed. It is dropped when the pages change in another way.
  const [draft, setDraft] = useState<{ text: string; means: string; error: string | null } | null>(
    null
  );
  const typed = draft && draft.means === formatted ? draft : null;
  const error = typed?.error ?? null;

  useEffect(() => onInvalid(error !== null), [error, onInvalid]);

  const handleChange = (text: string) => {
    const parsed = parse(text);
    if (parsed.ok) {
      setDraft({ text, means: format(parsed.value), error: null });
      onChange(parsed.value);
    } else {
      setDraft({ text, means: formatted, error: parsed.error });
    }
  };

  return (
    <div className="flex-1 min-w-[14rem]">
      <input
        type="text"
        aria-label={label}
        aria-invalid={error !== null}
        placeholder={placeholder}
        value={typed ? typed.text : formatted}
        onChange={(event) => handleChange(event.target.value)}
        onBlur={() => !error && setDraft(null)}
        className={`w-full px-4 py-2.5 bg-[#22222b] border rounded-xl text-white text-sm placeholder:text-zinc-500 focus:outline-none ${
          error ? 'border-red-500/60' : 'border-[#2e2e38] focus:border-[#52525e]'
        }`}
      />
      {error && (
        <p role="alert" className="text-xs text-red-400 mt-1.5">
          {error}
        </p>
      )}
    </div>
  );
}
