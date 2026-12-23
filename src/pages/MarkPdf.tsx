import { ReactNode, useEffect, useState } from 'react';
import { Loader2, Stamp } from 'lucide-react';
import Button from '../components/Button';
import PdfPicker from '../components/PdfPicker';
import ToolPage from '../components/ToolPage';
import { PdfFile, usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { Marks, useTauri } from '../hooks/useTauri';
import { drawWatermark } from '../lib/watermark';

const POSITIONS = [
  { vertical: 'top', horizontal: 'left', label: '左上' },
  { vertical: 'top', horizontal: 'center', label: '中上' },
  { vertical: 'top', horizontal: 'right', label: '右上' },
  { vertical: 'bottom', horizontal: 'left', label: '左下' },
  { vertical: 'bottom', horizontal: 'center', label: '中下' },
  { vertical: 'bottom', horizontal: 'right', label: '右下' },
] as const;
const DEFAULT_POSITION = 4;
const OPACITIES = [
  { value: 0.15, label: '浅' },
  { value: 0.3, label: '中' },
  { value: 0.5, label: '深' },
] as const;
const MAX_NUMBER = 999_999;

/** A whole number from `min` to `max`, or null */
const parseNumber = (text: string, min: number, max: number) => {
  const number = /^\s*\d+\s*$/.test(text) ? Number(text) : NaN;
  return number >= min && number <= max ? number : null;
};

export default function MarkPdf() {
  const source = usePdfFile();
  const { file } = source;
  const [kind, setKind] = useState<'numbers' | 'watermark'>('numbers');
  const [position, setPosition] = useState(DEFAULT_POSITION);
  const [firstPageText, setFirstPageText] = useState('1');
  const [firstNumberText, setFirstNumberText] = useState('1');
  const [showTotal, setShowTotal] = useState(false);
  const [text, setText] = useState('');
  const [opacity, setOpacity] = useState<number>(0.3);
  const [diagonal, setDiagonal] = useState(true);
  const { loading, result, start, clearResult } = useProcess();
  const { markPdf, selectOutputFile } = useTauri();

  const firstPage = parseNumber(firstPageText, 1, file?.info.page_count ?? 1);
  const firstNumber = parseNumber(firstNumberText, 0, MAX_NUMBER);
  const ready =
    kind === 'numbers' ? firstPage !== null && firstNumber !== null : text.trim() !== '';

  const createMarks = async (): Promise<Marks> => {
    if (kind === 'watermark') {
      return { kind, picture: await drawWatermark(text.trim()), opacity, diagonal };
    }
    const { vertical, horizontal } = POSITIONS[position];
    return {
      kind,
      vertical,
      horizontal,
      firstPage: firstPage ?? 1,
      firstNumber: firstNumber ?? 1,
      showTotal,
    };
  };

  const handleSave = () =>
    start(async () => {
      const name = kind === 'numbers' ? 'numbered.pdf' : 'watermarked.pdf';
      const outputPath = file && (await selectOutputFile(name));
      return outputPath ? markPdf(file, await createMarks(), outputPath) : null;
    });

  return (
    <ToolPage
      title="页码与水印"
      description="在每一页上添加页码或文字水印"
      icon={<Stamp size={28} />}
      iconColor="bg-indigo-500/10 text-indigo-400"
      result={result}
      onReset={() => {
        source.clear();
        setFirstPageText('1');
        setFirstNumberText('1');
        clearResult();
      }}
      onBack={clearResult}
      wide={file !== null}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose(() => setFirstPageText('1'))}
        prompt="选择要添加页码或水印的 PDF 文件"
        iconColor="bg-indigo-500/10 text-indigo-400"
      />
      {file && (
        <div className="flex flex-wrap items-start gap-6">
          <div className="flex-1 min-w-[16rem]">
            <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-6 mb-6 space-y-6">
              <div className="grid grid-cols-2 gap-3">
                <Choice selected={kind === 'numbers'} onSelect={() => setKind('numbers')}>
                  页码
                </Choice>
                <Choice selected={kind === 'watermark'} onSelect={() => setKind('watermark')}>
                  水印
                </Choice>
              </div>

              {kind === 'numbers' ? (
                <>
                  <Setting label="位置">
                    <div className="grid grid-cols-3 gap-3">
                      {POSITIONS.map(({ label }, index) => (
                        <Choice
                          key={label}
                          selected={position === index}
                          onSelect={() => setPosition(index)}
                        >
                          {label}
                        </Choice>
                      ))}
                    </div>
                  </Setting>
                  <div className="grid grid-cols-2 gap-3">
                    <TextField
                      label="从第几页开始"
                      value={firstPageText}
                      onChange={setFirstPageText}
                      invalid={firstPage === null}
                      numeric
                    />
                    <TextField
                      label="起始数字"
                      value={firstNumberText}
                      onChange={setFirstNumberText}
                      invalid={firstNumber === null}
                      numeric
                    />
                  </div>
                  <label className="flex items-center gap-3 text-sm text-zinc-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={showTotal}
                      onChange={(event) => setShowTotal(event.target.checked)}
                      className="w-4 h-4 accent-indigo-500"
                    />
                    显示总数，例如 1 / 12
                  </label>
                </>
              ) : (
                <>
                  <TextField label="文字" value={text} onChange={setText} maxLength={60} autoFocus />
                  <Setting label="深浅">
                    <div className="grid grid-cols-3 gap-3">
                      {OPACITIES.map(({ value, label }) => (
                        <Choice
                          key={value}
                          selected={opacity === value}
                          onSelect={() => setOpacity(value)}
                        >
                          {label}
                        </Choice>
                      ))}
                    </div>
                  </Setting>
                  <Setting label="方向">
                    <div className="grid grid-cols-2 gap-3">
                      <Choice selected={diagonal} onSelect={() => setDiagonal(true)}>
                        斜向
                      </Choice>
                      <Choice selected={!diagonal} onSelect={() => setDiagonal(false)}>
                        水平
                      </Choice>
                    </div>
                  </Setting>
                </>
              )}
            </div>
            <Button
              onClick={handleSave}
              loading={loading}
              disabled={!ready}
              icon={<Stamp size={18} />}
            >
              {kind === 'numbers' ? '添加页码' : '添加水印'}
            </Button>
          </div>
          <Preview
            file={file}
            page={kind === 'numbers' ? firstPage : 1}
            // Everything the picture depends on
            settings={
              ready
                ? JSON.stringify([kind, position, firstPage, firstNumber, showTotal, text.trim(), opacity, diagonal])
                : null
            }
            createMarks={createMarks}
          />
        </div>
      )}
    </ToolPage>
  );
}

interface PreviewProps {
  file: PdfFile;
  page: number | null;
  /** Null if there is nothing to add yet: then the page is shown as it is. */
  settings: string | null;
  createMarks: () => Promise<Marks>;
}

/** The first page that changes, drawn from the result the tool would save. */
function Preview({ file, page, settings, createMarks }: PreviewProps) {
  const { previewMarks } = useTauri();
  const [picture, setPicture] = useState<{ url: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => () => void (picture && URL.revokeObjectURL(picture.url)), [picture]);
  useEffect(() => setPicture(null), [file]);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(async () => {
      try {
        const marks = settings === null ? null : await createMarks();
        const jpeg = await previewMarks(file, page ?? 1, marks);
        if (!current) return;
        setPicture({ url: URL.createObjectURL(new Blob([jpeg], { type: 'image/jpeg' })) });
        setError(null);
      } catch (error) {
        if (current) setError(String(error));
      }
    }, 150);
    return () => {
      current = false;
      clearTimeout(timer);
    };
    // `settings` stands for `createMarks`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file, page, settings]);

  return (
    <div className="flex-1 min-w-[16rem] h-[32rem] flex items-center justify-center">
      {error ? (
        <p role="alert" className="text-sm text-red-400 whitespace-pre-line break-words">
          {error}
        </p>
      ) : picture ? (
        <img
          src={picture.url}
          alt={`第 ${page ?? 1} 页预览`}
          className="max-w-full max-h-full rounded-sm shadow-lg shadow-black/40"
        />
      ) : (
        <Loader2 className="animate-spin text-zinc-600" size={24} />
      )}
    </div>
  );
}

function Setting({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div>
      <h3 className="text-sm text-zinc-400 mb-3">{label}</h3>
      {children}
    </div>
  );
}

interface ChoiceProps {
  selected: boolean;
  onSelect: () => void;
  children: ReactNode;
}

function Choice({ selected, onSelect, children }: ChoiceProps) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={onSelect}
      className={`px-3 py-2.5 rounded-xl border text-sm font-medium transition-all ${
        selected
          ? 'bg-indigo-500/20 border-indigo-500/40 text-indigo-300'
          : 'bg-[#22222b] border-transparent text-zinc-400 hover:border-[#3e3e48]'
      }`}
    >
      {children}
    </button>
  );
}

interface TextFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  invalid?: boolean;
  numeric?: boolean;
  maxLength?: number;
  autoFocus?: boolean;
}

function TextField({ label, value, onChange, invalid, numeric, ...rest }: TextFieldProps) {
  return (
    <label className="block">
      <span className="block text-sm text-zinc-400 mb-3">{label}</span>
      <input
        type="text"
        inputMode={numeric ? 'numeric' : undefined}
        aria-invalid={invalid}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className={`w-full px-4 py-2.5 bg-[#22222b] border rounded-xl text-white text-sm focus:outline-none ${
          invalid ? 'border-red-500/60' : 'border-[#2e2e38] focus:border-indigo-500'
        }`}
        {...rest}
      />
    </label>
  );
}
