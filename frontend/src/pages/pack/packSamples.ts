import { queryOptions } from '@tanstack/react-query';
import type { Route } from '@/utils/routes';

type Sample = 'goat' | 'tag';

export function packDraftSource(route: Route, search: string, free: boolean) {
  // PackPage stays mounted in other tools. Only the active draft owns this query.
  const params = new URLSearchParams(route.name === 'pack' && !route.jobId ? search : '');
  // The server image does not include /free/ assets.
  const raw = free ? params.get('sample') : null;
  const sample: Sample | null = raw === 'goat' || raw === 'supports' ? 'goat' : raw === 'tag' ? 'tag' : null;
  return { sample, printer: params.get('printer') || null };
}

export function sampleHref(sample: Sample, printer?: string | null) {
  const params = new URLSearchParams({ sample });
  if (printer) params.set('printer', printer);
  return '/pack?' + params;
}

// Cache the public tag independently of user files. A late response can populate
// this cache, but it can never write to a draft or replace the user's selection.
export function tagSampleOptions(sample: Sample | null) {
  return queryOptions({
    queryKey: ['pack-sample', sample],
    enabled: sample === 'tag',
    staleTime: Infinity,
    retry: false,
    queryFn: async () => {
      const response = await fetch('/free/goat-tag.3mf');
      if (!response.ok || response.headers.get('content-type')?.toLowerCase().startsWith('text/html')) {
        throw new Error('Sample unavailable');
      }
      const blob = await response.blob();
      if (!blob.size) throw new Error('Empty sample');
      return new File([blob], 'goat-tag.3mf', { type: 'model/3mf' });
    },
  });
}
