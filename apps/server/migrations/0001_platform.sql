-- SQLx baseline. A pre-existing Flyway V9 database is adopted without replaying DDL.
-- Refuse partial/unknown legacy schemas rather than guessing how to upgrade them.
DO $baseline$
BEGIN
 IF to_regclass('principals') IS NOT NULL THEN
   IF to_regclass('flyway_schema_history') IS NULL OR NOT EXISTS
     (SELECT 1 FROM flyway_schema_history WHERE version='9' AND success)
     OR EXISTS (SELECT 1 FROM flyway_schema_history WHERE NOT success OR version::int > 9) THEN
     RAISE EXCEPTION 'Unsupported legacy schema: upgrade the previous server to Flyway V9 first';
   END IF;
   RETURN;
 END IF;
-- V1__public_service.sql
create table principals (
 id varchar(36) primary key, kind varchar(16) not null, login varchar(120) unique,
 password_hash varchar(255), role varchar(16) not null default 'USER', blocked boolean not null default false,
 block_reason varchar(500), reset_required boolean not null default false,
 created_at timestamptz not null, last_seen_at timestamptz not null,
 storage_quota bigint not null, version bigint not null default 0
);
create table auth_sessions (
 token_hash varchar(64) primary key, owner_id varchar(36) not null references principals(id),
 expires_at timestamptz not null, revoked boolean not null default false
);
create index sessions_owner on auth_sessions(owner_id);
create table password_resets (
 token_hash varchar(64) primary key, owner_id varchar(36) not null references principals(id),
 expires_at timestamptz not null, used_at timestamptz
);
create table platform_config (
 id integer primary key check(id=1), max_parallel integer not null check(max_parallel>=0),
 paused boolean not null default false, version bigint not null default 0
);
create table blobs (
 id varchar(36) primary key, sha256 varchar(64) not null, size_bytes bigint not null,
 object_key varchar(500) not null unique, created_at timestamptz not null,
 unique(sha256,size_bytes)
);
create table uploads (
 id varchar(36) primary key, owner_id varchar(36) not null references principals(id),
 original_name varchar(200) not null, expected_bytes bigint not null,
 state varchar(20) not null, blob_id varchar(36) references blobs(id),
 printer_model varchar(200), profile_id varchar(100), created_at timestamptz not null,
 expires_at timestamptz, version bigint not null default 0
);
create index uploads_owner on uploads(owner_id);
create table queue_jobs (
 id varchar(36) primary key, owner_id varchar(36) not null references principals(id),
 kind varchar(16) not null, status varchar(24) not null, input_blob_id varchar(36) not null references blobs(id),
 original_name varchar(200) not null, profile_id varchar(100) not null, profile_json text not null,
 params_json text not null, request_key varchar(100) not null, request_hash varchar(64) not null,
 read_token_hash varchar(64), phase varchar(32) not null, progress integer not null default 0,
 message varchar(1000), error varchar(2000), result_json text,
 created_at timestamptz not null, started_at timestamptz, finished_at timestamptz, expires_at timestamptz,
 worker_id varchar(100), fence bigint not null default 0, lease_until timestamptz, deadline_at timestamptz,
 cancel_requested boolean not null default false, reserved_bytes bigint not null default 0,
 version bigint not null default 0, unique(owner_id,request_key)
);
create index jobs_claim on queue_jobs(status,created_at,id);
create index jobs_owner on queue_jobs(owner_id,created_at desc);
create index jobs_expiry on queue_jobs(expires_at);
create table artifacts (
 id varchar(36) primary key, job_id varchar(36) not null references queue_jobs(id) on delete cascade,
 name varchar(200) not null, download_name varchar(240) not null, object_key varchar(500) not null unique,
 size_bytes bigint not null, debug boolean not null, created_at timestamptz not null,
 unique(job_id,name)
);
create table worker_nodes (
 id varchar(100) primary key, boot_id varchar(36) not null, cpu_limit double precision not null,
 memory_limit_bytes bigint not null, capacity integer not null, active_count integer not null,
 last_seen_at timestamptz not null, mode varchar(20) not null
);
create table audit_events (
 id varchar(36) primary key, actor_id varchar(36), target_id varchar(36), action varchar(100) not null,
 details varchar(1000) not null, created_at timestamptz not null
);
create table request_limits (
 key varchar(180) primary key, window_start timestamptz not null, used integer not null
);
create table read_grants (
 owner_id varchar(36) not null references principals(id), job_id varchar(36) not null references queue_jobs(id) on delete cascade,
 expires_at timestamptz not null, primary key(owner_id,job_id)
);
create table object_gc (
 object_key varchar(500) primary key, size_bytes bigint not null, not_before timestamptz not null
);

-- V2__production_guards.sql
-- Append-only migration: V1 has already been applied to user deployments.
alter table queue_jobs add column attempt_count integer not null default 0;
alter table queue_jobs add column available_at timestamptz not null default now();
alter table queue_jobs add column compute_reserved_seconds bigint not null default 0;
alter table queue_jobs add column runner_image varchar(255);
update queue_jobs set attempt_count=1 where fence>0;
create table job_attempts (
 id varchar(36) primary key, job_id varchar(36) not null references queue_jobs(id) on delete cascade,
 fence bigint not null, worker_id varchar(100) not null, boot_id varchar(36) not null,
 started_at timestamptz not null, finished_at timestamptz, status varchar(24) not null,
 message varchar(2000), unique(job_id,fence)
);
create table compute_budgets (
 owner_id varchar(36) not null, day date not null, used_seconds bigint not null default 0,
 reserved_seconds bigint not null default 0, primary key(owner_id,day)
);
alter table queue_jobs add column budget_day date;
create table bot_challenges (
 id varchar(36) primary key, owner_id varchar(36) not null references principals(id),
 salt varchar(100) not null, difficulty integer not null, expires_at timestamptz not null, used boolean not null default false
);
create index challenge_expiry on bot_challenges(expires_at);
alter table uploads add column writer_token varchar(36);
create table operational_state (id integer primary key check(id=1), maintenance boolean not null default false);
insert into operational_state(id,maintenance) values(1,false);
alter table worker_nodes add column host_id varchar(100) not null default '';
alter table object_gc add column deleting boolean not null default false;

-- V3__job_stage.sql
-- Append-only migration: текущий этап пакера (JSON JobStage) для степпера прогресса.
alter table queue_jobs add column stage_json text;

-- V4__job_layout.sql
-- Append-only migration: последняя раскладка пакера (JSON layout-события) для сцены стола.
-- Отдельно от stage_json: живёт и после успеха, не обрезается.
alter table queue_jobs add column layout_json text;

-- V5__upload_project_bed.sql
-- Append-only migration: стол из 3MF неизвестного принтера (JSON ProjectBed) — фронт рисует его
-- и предлагает как «свой стол»; null — принтер распознан или в проекте нет прямоугольного стола.
alter table uploads add column project_bed_json text;

-- V6__job_check.sql
-- Append-only migration: «Проверить нарезкой» живёт внутри исходной упаковки. Проверка — внутренняя
-- дочерняя строка очереди (воркер и пакер те же), родитель ссылается на последнюю через check_job_id.
-- Дети не показываются в списке задач и удаляются вместе с родителем.
alter table queue_jobs add column parent_job_id varchar(36) references queue_jobs(id) on delete cascade;
alter table queue_jobs add column check_job_id varchar(36);
create index queue_jobs_parent_job_id_idx on queue_jobs(parent_job_id);

-- V7__probe_cache.sql
-- Append-only migration: persistent probe cache of the packer (colored_3mf_packer --cache-dir). The runner is
-- untrusted and has no shared directory, so the trusted worker keeps the entries as objects
-- `probe-cache/<owner>/<group>/<name>`: per owner (a guest is an owner too), so one account's job can never feed
-- another's cache. `group_key` = SHA-256 of the job input (the model); `name` = the packer's entry file name.
create table probe_cache_entries (
 owner_id varchar(36) not null, group_key varchar(64) not null, name varchar(100) not null,
 object_key varchar(500) not null unique, size_bytes bigint not null,
 created_at timestamptz not null, last_used_at timestamptz not null,
 primary key (owner_id, group_key, name)
);
create index probe_cache_owner_used on probe_cache_entries(owner_id, last_used_at);
create index probe_cache_used on probe_cache_entries(last_used_at);

-- V8__drop_job_check.sql
-- Append-only migration: «Проверить нарезкой» убрана из webapp (2026-11-17): серверная нарезка не доказывает
-- нарезку в GUI пользователя. Внутренние строки проверок (parent_job_id не null) удаляются так же, как их удаляло
-- удаление задачи: файлы их артефактов уходят в object_gc (если их не держит блоб), зарезервированный
-- вычислительный бюджет ещё идущих проверок возвращается (у завершённых он уже 0), строки удаляются
-- (артефакты, попытки и доступы — каскадом). Блоб состояния родителя, который проверка брала на вход, держится
-- артефактом родителя и уходит вместе с ним. Затем колонки проверки больше не нужны.
insert into object_gc(object_key,size_bytes,not_before)
 select a.object_key,a.size_bytes,now() from artifacts a join queue_jobs c on c.id=a.job_id
 where c.parent_job_id is not null and not exists(select 1 from blobs b where b.object_key=a.object_key)
 on conflict do nothing;

update compute_budgets b set reserved_seconds=greatest(0,b.reserved_seconds-r.seconds)
 from (select owner_id,budget_day,sum(compute_reserved_seconds) seconds from queue_jobs
       where parent_job_id is not null and budget_day is not null and compute_reserved_seconds>0
       group by owner_id,budget_day) r
 where b.owner_id=r.owner_id and b.day=r.budget_day;

update compute_budgets b set reserved_seconds=greatest(0,b.reserved_seconds-r.seconds)
 from (select budget_day,sum(compute_reserved_seconds) seconds from queue_jobs
       where parent_job_id is not null and budget_day is not null and compute_reserved_seconds>0
       group by budget_day) r
 where b.owner_id='GLOBAL' and b.day=r.budget_day;

delete from queue_jobs where parent_job_id is not null;

drop index if exists queue_jobs_parent_job_id_idx;
alter table queue_jobs drop column parent_job_id;
alter table queue_jobs drop column check_job_id;

-- V9__worker_benchmark.sql
-- Append-only migration: calibration workload of the packer (colored_3mf_packer --benchmark) that a worker runs once
-- at boot under the same CPU limit, RAYON_NUM_THREADS and image as its jobs. The browser compares its own run with
-- it to estimate "this computer vs the server". NULL = not measured (yet, or the run failed).
alter table worker_nodes add column benchmark_seconds double precision, add column benchmark_threads integer;

END;
$baseline$;
