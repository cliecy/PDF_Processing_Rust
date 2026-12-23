import { createContext, FormEvent, ReactNode, useCallback, useContext, useState } from 'react';
import { Lock } from 'lucide-react';
import Button from './Button';

export interface PasswordQuestion {
  fileName: string;
  /** What the password is for: opening the file, or lifting its author's restrictions. */
  kind: 'open' | 'permissions';
  wrong: boolean;
}

type Ask = (question: PasswordQuestion) => Promise<string | null>;

const PasswordContext = createContext<Ask>(async () => null);

/** Ask for a password. Resolves to null if the user cancels. */
export const useAskPassword = () => useContext(PasswordContext);

export function PasswordProvider({ children }: { children: ReactNode }) {
  const [pending, setPending] = useState<
    (PasswordQuestion & { answer: (password: string | null) => void }) | null
  >(null);
  const [password, setPassword] = useState('');

  const ask = useCallback<Ask>(
    (question) =>
      new Promise((resolve) => {
        setPassword('');
        setPending({ ...question, answer: resolve });
      }),
    []
  );

  const answer = (value: string | null) => {
    pending?.answer(value);
    setPending(null);
    setPassword('');
  };

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (password) answer(password);
  };

  return (
    <PasswordContext.Provider value={ask}>
      {children}
      {pending && (
        <div className="fixed top-0 left-0 w-full h-full z-50 flex items-center justify-center bg-black/60 p-6">
          <form
            role="dialog"
            aria-modal="true"
            aria-labelledby="password-title"
            onSubmit={handleSubmit}
            onKeyDown={(event) => event.key === 'Escape' && answer(null)}
            className="w-full max-w-sm bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 animate-fade-in"
          >
            <h2 id="password-title" className="flex items-center gap-2 text-white font-medium">
              <Lock size={18} className="text-amber-400" />
              {pending.kind === 'open' ? '需要密码' : '需要权限密码'}
            </h2>
            <p className="text-sm text-zinc-400 mt-2 break-words">
              {pending.kind === 'open'
                ? pending.fileName
                : `${pending.fileName} 的作者限制了编辑，输入权限密码才能继续。`}
            </p>
            <input
              key={String(pending.wrong)}
              type="password"
              autoFocus
              aria-label="密码"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              className="w-full mt-4 px-4 py-3 bg-[#22222b] border border-[#2e2e38] rounded-xl text-white focus:outline-none focus:border-orange-500"
            />
            {pending.wrong && !password && (
              <p role="alert" className="text-sm text-red-400 mt-2">
                密码不正确，请重试
              </p>
            )}
            <div className="flex justify-end gap-3 mt-5">
              <Button variant="ghost" size="sm" onClick={() => answer(null)}>
                取消
              </Button>
              <Button type="submit" size="sm" disabled={!password}>
                打开
              </Button>
            </div>
          </form>
        </div>
      )}
    </PasswordContext.Provider>
  );
}
