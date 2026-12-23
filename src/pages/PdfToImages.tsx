import { useState } from 'react';
import { Image } from 'lucide-react';
import Button from '../components/Button';
import PdfPicker from '../components/PdfPicker';
import ToolPage from '../components/ToolPage';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';

const DPI_OPTIONS = [
  { value: 72, label: '72 DPI', description: '屏幕显示' },
  { value: 150, label: '150 DPI', description: '标准质量' },
  { value: 300, label: '300 DPI', description: '高清打印' },
];

export default function PdfToImages() {
  const source = usePdfFile('read');
  const { file } = source;
  const [format, setFormat] = useState<'png' | 'jpg'>('png');
  const [dpi, setDpi] = useState(150);
  const [donePages, setDonePages] = useState(0);
  const { loading, result, start, clearResult } = useProcess();
  const { pdfToImages, selectOutputDir } = useTauri();
  const pageCount = file?.info.page_count ?? 0;

  const handleConvert = () =>
    start(async () => {
      setDonePages(0);
      const outputDir = file && (await selectOutputDir());
      return outputDir ? pdfToImages(file, outputDir, format, dpi, setDonePages) : null;
    });

  return (
    <ToolPage
      title="PDF 转图片"
      description="将 PDF 页面转换为图片"
      icon={<Image size={28} />}
      iconColor="bg-pink-500/10 text-pink-400"
      result={result}
      onReset={() => {
        source.clear();
        setFormat('png');
        setDpi(150);
        clearResult();
      }}
      onBack={clearResult}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose()}
        prompt="选择要转换的 PDF 文件"
        iconColor="bg-pink-500/10 text-pink-400"
        unlockedNote="已解锁"
      />
      {file && (
        <>
          <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 mb-6">
            <h3 className="text-white font-medium mb-4">输出格式</h3>
            <div className="flex gap-3">
              {(['png', 'jpg'] as const).map((f) => (
                <button
                  key={f}
                  onClick={() => setFormat(f)}
                  className={`flex-1 flex flex-col items-center gap-2 p-4 rounded-xl transition-all ${
                    format === f
                      ? 'bg-pink-500/20 border border-pink-500/40'
                      : 'bg-[#22222b] border border-transparent hover:border-[#3e3e48]'
                  }`}
                >
                  <Image
                    className={format === f ? 'text-pink-400' : 'text-zinc-400'}
                    size={24}
                  />
                  <span
                    className={`text-sm font-medium uppercase ${
                      format === f ? 'text-pink-400' : 'text-zinc-400'
                    }`}
                  >
                    {f}
                  </span>
                  <span className="text-xs text-zinc-600">
                    {f === 'png' ? '无损压缩' : '体积更小'}
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 mb-6">
            <h3 className="text-white font-medium mb-4">图片质量 (DPI)</h3>
            <div className="flex gap-3">
              {DPI_OPTIONS.map((option) => (
                <button
                  key={option.value}
                  onClick={() => setDpi(option.value)}
                  className={`flex-1 flex flex-col items-center gap-1 p-4 rounded-xl transition-all ${
                    dpi === option.value
                      ? 'bg-pink-500/20 border border-pink-500/40'
                      : 'bg-[#22222b] border border-transparent hover:border-[#3e3e48]'
                  }`}
                >
                  <span
                    className={`text-sm font-medium ${
                      dpi === option.value ? 'text-pink-400' : 'text-zinc-400'
                    }`}
                  >
                    {option.label}
                  </span>
                  <span className="text-xs text-zinc-600">{option.description}</span>
                </button>
              ))}
            </div>
            <p className="text-xs text-zinc-600 mt-3">
              DPI 越高，图片越清晰，但文件也越大。预计生成 {pageCount} 张图片。
            </p>
          </div>

          <Button onClick={handleConvert} loading={loading} icon={<Image size={18} />}>
            {loading && donePages > 0
              ? `正在转换 ${donePages} / ${pageCount}`
              : `转换为 ${format.toUpperCase()} 图片`}
          </Button>
        </>
      )}
    </ToolPage>
  );
}
