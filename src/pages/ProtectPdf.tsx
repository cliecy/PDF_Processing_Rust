import { useState } from 'react';
import { Lock, LockOpen } from 'lucide-react';
import Button from '../components/Button';
import PdfPicker from '../components/PdfPicker';
import ToolPage from '../components/ToolPage';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';

export default function ProtectPdf() {
  const source = usePdfFile();
  const { file } = source;
  const [newPassword, setNewPassword] = useState('');
  const { loading, result, start, clearResult } = useProcess();
  const { protectPdf, unlockPdf, selectOutputFile } = useTauri();

  const handleProtect = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('protected.pdf'));
      return outputPath ? protectPdf(file, newPassword, outputPath) : null;
    });

  const handleUnlock = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('unlocked.pdf'));
      return outputPath ? unlockPdf(file, outputPath) : null;
    });

  return (
    <ToolPage
      title="密码保护"
      description="为 PDF 添加或移除打开密码"
      icon={<Lock size={28} />}
      iconColor="bg-teal-500/10 text-teal-400"
      result={result}
      onReset={() => {
        source.clear();
        setNewPassword('');
        clearResult();
      }}
      onBack={clearResult}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose(() => setNewPassword(''))}
        prompt="选择要添加或移除密码的 PDF 文件"
        iconColor="bg-teal-500/10 text-teal-400"
        unlockedNote="已解锁"
      />
      {file &&
        (file.info.is_encrypted ? (
          <Button onClick={handleUnlock} loading={loading} icon={<LockOpen size={18} />}>
            移除密码
          </Button>
        ) : (
          <form
            onSubmit={(event) => {
              event.preventDefault();
              if (newPassword && !loading) handleProtect();
            }}
          >
            <label className="block bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 mb-6">
              <span className="block text-white font-medium mb-4">打开密码</span>
              {/* Shown as typed: a typing mistake would lock the user out of the new file. */}
              <input
                type="text"
                autoFocus
                autoComplete="off"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                value={newPassword}
                onChange={(event) => setNewPassword(event.target.value)}
                className="w-full px-4 py-3 bg-[#22222b] border border-[#2e2e38] rounded-xl text-white focus:outline-none focus:border-teal-500"
              />
              <span className="block text-xs text-zinc-500 mt-3">
                使用 AES-256 加密。忘记密码后无法找回，请妥善保存。
              </span>
            </label>
            <Button
              type="submit"
              loading={loading}
              disabled={!newPassword}
              icon={<Lock size={18} />}
            >
              添加密码
            </Button>
          </form>
        ))}
    </ToolPage>
  );
}
