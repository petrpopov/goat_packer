import type { PendingSubmission } from '@/hooks/useJobSubmission';
import { tr } from '@/i18n';

export default function SubmissionNotice({ pending }: { pending: PendingSubmission }) {
  if (!pending) return null;
  return (
    <div className="form-actions">
      <span role="status">{pending.text}</span>
      <button type="button" className="btn" onClick={pending.cancel}>{tr('Отменить')}</button>
    </div>
  );
}
