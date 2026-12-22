/** API серверного режима (/api/v2): сессия, «Мои задачи», загрузки и админка. */

import { bindLocalOwner } from '@/compute/localStore';
import { serverApi } from './http';
import type {
  AdminUser,
  AuditEntry,
  JobStatusResponse,
  PageOf,
  Session,
  SystemState,
  UploadedFile,
  UserKindFilter,
} from './types';

/** Чтение витрины не создаёт сессию. CSRF нужен форме входа и уже вошедшему кабинету. */
export const prepareCsrf = () => serverApi.get('/auth/csrf');
export async function loadSession(): Promise<Session | null> {
  const user = await serverApi.get<Session | null>('/auth/session');
  if (user) {
    await prepareCsrf();
    bindLocalOwner(user.id);
  }
  return user;
}

export const logout = () => serverApi.post('/auth/logout');

export const listJobs = (page: number) => serverApi.get<PageOf<JobStatusResponse>>(`/jobs?page=${page}`);
export const removeJob = (id: string) => serverApi.delete(`/jobs/${id}`);

export const listUploads = () => serverApi.get<UploadedFile[]>('/uploads');
export const cancelUpload = (id: string) => serverApi.post<void>(`/uploads/${encodeURIComponent(id)}/cancel`);
export const removeUpload = (id: string) => serverApi.delete(`/uploads/${id}`);

/** Ключи кэша админки: действия сбрасывают свои списки и журнал. */
export const ADMIN_QUERY_KEYS = {
  system: ['admin-system'],
  users: ['admin-users'],
  audit: ['admin-audit'],
} as const;

/** Длина причины административного действия (бэкенд пишет её в журнал). */
export const ADMIN_REASON_LENGTH = { min: 3, max: 500 } as const;

export const fetchSystemState = () => serverApi.get<SystemState>('/admin/system');
export const updateSystemSettings = (settings: { maxParallel: number; paused: boolean; reason: string }) =>
  serverApi.post('/admin/system', settings);

export const listUsers = (kind: UserKindFilter, query: string, page: number) =>
  serverApi.get<PageOf<AdminUser>>(`/admin/users?kind=${kind}&query=${encodeURIComponent(query)}&page=${page}`);
export const setUserBlocked = (id: string, blocked: boolean, reason: string) =>
  serverApi.post(`/admin/users/${id}/block`, { blocked, reason });
/** Одноразовый токен сброса пароля (сессии пользователя отзываются). */
export const resetUserPassword = (id: string, reason: string) =>
  serverApi.post<{ token: string }>(`/admin/users/${id}/password-reset`, { reason });

export const fetchAudit = () => serverApi.get<AuditEntry[]>('/admin/audit');
