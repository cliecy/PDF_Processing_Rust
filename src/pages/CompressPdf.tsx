import { useState } from 'react';
import { Minimize2 } from 'lucide-react';
import Button from '../components/Button';
import PdfPicker from '../components/PdfPicker';
import ToolPage from '../components/ToolPage';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';

const OPTIMIZATION_LEVELS = [
  { value: 25, label: '轻度优化', shortLabel: '轻度' },
  { value: 50, label: '标准优化', shortLabel: '标准' },
  { value: 75, label: '深度优化', shortLabel: '深度' },
  { value: 90, label: '最大优化', shortLabel: '最大' },
] as const;

export default function CompressPdf() {
  const source = usePdfFile();
  const { file } = source;
  const [quality, setQuality] = useState(75);
  const { loading, result, start, clearResult } = useProcess();
  const { compressPdf, selectOutputFile } = useTauri();

  const handleCompress = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('compressed.pdf'));
      return outputPath ? compressPdf(file, outputPath, quality) : null;
    });

  const selectedLevelIndex = OPTIMIZATION_LEVELS.findIndex((level) => level.value === quality);

  return (
    <ToolPage
      title="PDF 压缩"
      description="减小 PDF 文件体积"
      icon={<Minimize2 size={28} />}
      iconColor="bg-green-500/10 text-green-400"
      result={result}
      onReset={() => {
        source.clear();
        setQuality(75);
        clearResult();
      }}
      onBack={clearResult}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose()}
        prompt="选择要压缩的 PDF 文件"
        iconColor="bg-green-500/10 text-green-400"
      />
      {file && (
        <>
          <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 mb-6">
            <h3 className="text-white font-medium mb-4">优化级别</h3>
            <div className="space-y-4">
              <input
                type="range"
                min="0"
                max={OPTIMIZATION_LEVELS.length - 1}
                step="1"
                value={selectedLevelIndex}
                onChange={(e) =>
                  setQuality(OPTIMIZATION_LEVELS[Number(e.target.value)].value)
                }
                className="w-full h-2 bg-[#22222b] rounded-lg appearance-none cursor-pointer accent-green-500"
              />
              <div className="flex justify-between text-xs text-zinc-500">
                {OPTIMIZATION_LEVELS.map((level) => (
                  <span key={level.value}>{level.shortLabel}</span>
                ))}
              </div>
              <div className="text-center">
                <span className="inline-block px-4 py-2 bg-green-500/10 rounded-lg text-green-400 font-medium">
                  {OPTIMIZATION_LEVELS[selectedLevelIndex].label}
                </span>
              </div>
            </div>
          </div>

          <p className="text-xs text-zinc-500 mb-6">
            无损优化，不会降低图片质量。级别越高，清理得越彻底。
          </p>

          <Button onClick={handleCompress} loading={loading} icon={<Minimize2 size={18} />}>
            压缩 PDF
          </Button>
        </>
      )}
    </ToolPage>
  );
}
