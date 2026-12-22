import { standalone } from '@/api/http';
import { tr } from '@/i18n';
import { randomId } from '../utils/randomId';
import { useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { detectProfile } from '@/api/services';
import type { PrinterProfile } from '@/api/types';

/** Сколько файла ушло на сервер, байт; null — отправка ещё не началась или уже закончилась. */
export type UploadState = { sent: number; total: number } | null;

/**
 * File objects stringify to {}, so each selection needs its own key. Abort obsolete uploads.
 * Прогресс отправки — для полосы под полем файла (на сервере файл весит десятки МБ).
 */
export function useProfileDetection(file: File | null, profiles: PrinterProfile[]) {
  const selection = useMemo(() => (file ? randomId() : null), [file]);
  const [upload, setUpload] = useState<UploadState>(null);
  const query = useQuery({
    queryKey: ['profile-detection', selection],
    // Определение на сервере идёт в браузере по каталогу: без каталога его не сделать.
    enabled: file !== null && profiles.length > 0,
    queryFn: async ({ signal }) => {
      if (!file) throw new Error(tr('Файл не выбран'));
      if (!standalone) setUpload({ sent: 0, total: file.size });
      try {
        return await detectProfile(file, profiles, signal, (sent, total) => setUpload({ sent, total }));
      } finally {
        setUpload(null);
      }
    },
    retry: false,
    staleTime: Infinity,
    gcTime: 0,
  });
  return { ...query, upload };
}
