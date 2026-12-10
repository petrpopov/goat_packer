import { useQuery } from '@tanstack/react-query';
import { serverMode } from '@/api/http';
import { loadSession } from '@/api/server';
import { SESSION_STALE_MS } from '@/config';

/** Сессия серверного режима; общий кэш для шлюза, меню и админки. */
export function useSession() {
  return useQuery({
    queryKey: ['session'],
    queryFn: loadSession,
    enabled: serverMode,
    refetchOnWindowFocus: true,
    retry: false,
    staleTime: SESSION_STALE_MS,
  });
}
