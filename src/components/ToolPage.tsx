import { ReactNode } from 'react';
import { ProcessResult, useTauri } from '../hooks/useTauri';
import PageHeader from './PageHeader';
import ResultCard from './ResultCard';

interface ToolPageProps {
  title: string;
  description: string;
  icon: ReactNode;
  iconColor: string;
  result: ProcessResult | null;
  /** Start again with nothing selected. */
  onReset: () => void;
  /** Go back to the unchanged settings after an error. */
  onBack: () => void;
  /** Use the width of the window, for page pictures. */
  wide?: boolean;
  children: ReactNode;
}

/** Header, and either the tool or its result. */
export default function ToolPage({
  title,
  description,
  icon,
  iconColor,
  result,
  onReset,
  onBack,
  wide = false,
  children,
}: ToolPageProps) {
  const { openFolder, copyToClipboard } = useTauri();
  const outputPath = result?.output_path;

  return (
    <div className={`${wide && !result ? 'max-w-6xl' : 'max-w-2xl'} mx-auto`}>
      <PageHeader title={title} description={description} icon={icon} iconColor={iconColor} />
      {result ? (
        <ResultCard
          success={result.success}
          message={result.message}
          outputPath={outputPath || undefined}
          onReset={result.success ? onReset : onBack}
          onOpenFolder={outputPath ? () => openFolder(outputPath) : undefined}
          onCopyPath={outputPath ? () => copyToClipboard(outputPath) : undefined}
        />
      ) : (
        children
      )}
    </div>
  );
}
