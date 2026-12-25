import { tr } from '@/i18n';
import { serverMode, standalone } from '@/api/http';
import { useRef, useState } from 'react';
import type { DragEvent } from 'react';
import { pushToast } from '@/store/useToastStore';
import { formatBytes } from '@/utils/format';

/** Предел файла, МБ: сервер принимает меньше, чем локальный бэкенд. */
const MAX_FILE_SIZE_MB = serverMode ? 50 : 200;
const MAX_FILE_SIZE_BYTES = MAX_FILE_SIZE_MB * 1024 * 1024;

interface FileDropProps {
  file: File | null;
  onFileChange: (file: File | null) => void;
  disabled?: boolean;
  /** Упаковка принимает и STL (сервер соберёт проект сам); расписание и калибровка — только 3MF. */
  allowStl?: boolean;
}

export function validateFile(file: File, allowStl: boolean): string | null {
  const name = file.name.toLowerCase();
  if (!name.endsWith('.3mf') && !(allowStl && name.endsWith('.stl')))
    return allowStl ? tr('Выберите .3mf или .stl') : tr('Поддерживаются только файлы .3mf');
  if (file.size === 0) return tr('Файл пуст');
  if (file.size > MAX_FILE_SIZE_BYTES) return tr('Файл больше {0} МБ', MAX_FILE_SIZE_MB);
  return null;
}

export default function FileDrop({ file, onFileChange, disabled = false, allowStl = false }: FileDropProps) {
  const kinds = allowStl ? tr('.3mf или .stl') : '.3mf';
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragOver, setDragOver] = useState(false);

  const accept = (candidate: File | null | undefined) => {
    if (disabled || !candidate) return;
    const problem = validateFile(candidate, allowStl);
    if (problem) {
      pushToast(problem, 'error');
      if (inputRef.current) inputRef.current.value = '';
      onFileChange(null);
      return;
    }
    onFileChange(candidate);
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragOver(false);
    if (disabled) return;
    accept(event.dataTransfer.files?.[0]);
  };

  return (
    <div
      className={`file-drop${dragOver ? ' is-drag' : ''}${file ? ' has-file' : ''}`}
      role="button"
      tabIndex={disabled ? -1 : 0}
      aria-disabled={disabled}
      aria-label={standalone ? tr('Открыть файл {0} на компьютере', kinds) : tr('Загрузить файл {0}', kinds)}
      onClick={() => {
        if (!disabled) inputRef.current?.click();
      }}
      onKeyDown={(event) => {
        if (!disabled && (event.key === 'Enter' || event.key === ' ')) {
          event.preventDefault();
          inputRef.current?.click();
        }
      }}
      onDragOver={(event) => {
        event.preventDefault();
        if (!disabled) setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={handleDrop}
    >
      <svg
        className="file-drop-icon"
        viewBox="0 0 24 24"
        width="22"
        height="22"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d="M12 16V4" />
        <path d="m7 9 5-5 5 5" />
        <path d="M4 16v3a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-3" />
      </svg>
      {file ? (
        <>
          <span className="file-name mono" title={file.name}>{file.name}</span>
          <span className="file-size">
            {formatBytes(file.size)}
            {!disabled && ` ${tr('· нажмите, чтобы выбрать другой файл')}`}
          </span>
        </>
      ) : (
        <>
          <span className="file-name">{tr('Перетащите {0}', kinds)}</span>
          <span className="file-size">{tr('или выберите файл до {0} МБ', MAX_FILE_SIZE_MB)}</span>
        </>
      )}
      <input
        ref={inputRef}
        type="file"
        disabled={disabled}
        accept={allowStl ? '.3mf,.stl' : '.3mf'}
        className="file-drop-input"
        onChange={(event) => {
          accept(event.target.files?.[0]);
          event.target.value = '';
        }}
      />
    </div>
  );
}
