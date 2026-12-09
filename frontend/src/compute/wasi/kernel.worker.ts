/// <reference lib="webworker" />
/**
 * Ядро WASI: файловая система в памяти и одна таблица дескрипторов на все потоки пакера. Поток
 * кладёт вызов в общий канал (channel.ts) и ждёт; ядро выполняет его над общей памятью WASM.
 * Пока программа идёт, ядро крутится в цикле Atomics.wait и сообщений не принимает; после STOP
 * отдаёт файлы из каталога `collect` и завершается.
 */
import { CTL, FN, type RuntimeMessage, STATE } from './channel';

export interface KernelInit {
  memory: WebAssembly.Memory;
  channel: SharedArrayBuffer;
  /** Каталоги, которые есть до старта (кроме корня). */
  dirs: string[];
  files: Record<string, Uint8Array>;
  /** Префиксы путей, файлы под которыми ядро возвращает после завершения. */
  collect: string[];
}

const ERRNO = { OK: 0, BADF: 8, EXIST: 20, INVAL: 28, ISDIR: 31, NOENT: 44, NOSYS: 52, NOTDIR: 54, NOTEMPTY: 55 };
const FILETYPE = { CHAR: 2, DIR: 3, FILE: 4 };
const OFLAGS = { CREAT: 1, DIRECTORY: 2, EXCL: 4, TRUNC: 8 };
const FDFLAG_APPEND = 1;
/** Предоткрытый корень: wasi-libc ищет абсолютные пути среди предоткрытых каталогов. */
const ROOT_FD = 3;
const ALL_RIGHTS = 0xffff_ffff_ffff_ffffn;
const MIN_FILE_CAPACITY = 4096;

interface FileNode {
  data: Uint8Array;
  size: number;
}
interface Descriptor {
  path: string;
  dir: boolean;
  pos: number;
  append: boolean;
}

const files = new Map<string, FileNode>();
const dirs = new Set<string>(['/']);
const fds = new Map<number, Descriptor>();
const inodes = new Map<string, number>();
let nextFd = ROOT_FD + 1;
let memory: WebAssembly.Memory;

const post = (message: RuntimeMessage) => postMessage(message);
const bytes = () => new Uint8Array(memory.buffer);
const view = () => new DataView(memory.buffer);

/** Копия из общей памяти: TextDecoder не принимает представления SharedArrayBuffer. */
function copyOut(ptr: number, len: number): Uint8Array {
  const copy = new Uint8Array(len);
  copy.set(bytes().subarray(ptr, ptr + len));
  return copy;
}

function normalize(path: string): string {
  const parts: string[] = [];
  for (const part of path.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') parts.pop();
    else parts.push(part);
  }
  return '/' + parts.join('/');
}

const parentOf = (path: string) => normalize(path + '/..');

function resolve(dirfd: number, ptr: number, len: number): string | null {
  const base = fds.get(dirfd);
  if (!base) return null;
  const relative = new TextDecoder().decode(copyOut(ptr, len));
  return normalize(relative.startsWith('/') ? relative : `${base.path}/${relative}`);
}

const kindOf = (path: string) => (dirs.has(path) ? FILETYPE.DIR : files.has(path) ? FILETYPE.FILE : 0);

function inodeOf(path: string): number {
  if (!inodes.has(path)) inodes.set(path, inodes.size + 1);
  return inodes.get(path)!;
}

function writeFilestat(ptr: number, path: string, type: number) {
  const v = view();
  v.setBigUint64(ptr, 0n, true);
  v.setBigUint64(ptr + 8, BigInt(inodeOf(path)), true);
  v.setUint8(ptr + 16, type);
  v.setBigUint64(ptr + 24, 1n, true);
  v.setBigUint64(ptr + 32, BigInt(type === FILETYPE.FILE ? files.get(path)!.size : 0), true);
  for (const offset of [40, 48, 56]) v.setBigUint64(ptr + offset, 0n, true);
}

function reserve(file: FileNode, size: number) {
  if (file.data.length >= size) return;
  const grown = new Uint8Array(Math.max(size, file.data.length * 2, MIN_FILE_CAPACITY));
  grown.set(file.data.subarray(0, file.size));
  file.data = grown;
}

function iovecs(ptr: number, count: number): [number, number][] {
  const v = view();
  return Array.from({ length: count }, (_, i) => [v.getUint32(ptr + i * 8, true), v.getUint32(ptr + i * 8 + 4, true)]);
}

function children(dir: string): [string, number, string][] {
  const prefix = dir === '/' ? '/' : dir + '/';
  const direct = (path: string) => path !== dir && path.startsWith(prefix) && !path.slice(prefix.length).includes('/');
  const entries: [string, number, string][] = [];
  for (const path of dirs) if (direct(path)) entries.push([path.slice(prefix.length), FILETYPE.DIR, path]);
  for (const path of files.keys()) if (direct(path)) entries.push([path.slice(prefix.length), FILETYPE.FILE, path]);
  return entries.sort((a, b) => (a[0] < b[0] ? -1 : 1));
}

type Handler = (...args: number[]) => number;
type WideHandler = (...args: (number | bigint)[]) => number;

const handlers: Record<number, Handler | WideHandler> = {
  [FN.fd_prestat_get]: (fd: number, buf: number) => {
    if (fd !== ROOT_FD) return ERRNO.BADF;
    view().setUint8(buf, 0);
    view().setUint32(buf + 4, 1, true);
    return ERRNO.OK;
  },
  [FN.fd_prestat_dir_name]: (fd: number, buf: number) => {
    if (fd !== ROOT_FD) return ERRNO.BADF;
    bytes()[buf] = '/'.charCodeAt(0);
    return ERRNO.OK;
  },
  [FN.fd_fdstat_get]: (fd: number, buf: number) => {
    let type = FILETYPE.CHAR;
    if (fd > 2) {
      const descriptor = fds.get(fd);
      if (!descriptor) return ERRNO.BADF;
      type = descriptor.dir ? FILETYPE.DIR : FILETYPE.FILE;
    }
    const v = view();
    v.setUint8(buf, type);
    v.setUint16(buf + 2, 0, true);
    v.setBigUint64(buf + 8, ALL_RIGHTS, true);
    v.setBigUint64(buf + 16, ALL_RIGHTS, true);
    return ERRNO.OK;
  },
  [FN.fd_filestat_get]: (fd: number, buf: number) => {
    if (fd <= 2) {
      writeFilestat(buf, `/dev/std${fd}`, FILETYPE.CHAR);
      return ERRNO.OK;
    }
    const descriptor = fds.get(fd);
    if (!descriptor) return ERRNO.BADF;
    writeFilestat(buf, descriptor.path, descriptor.dir ? FILETYPE.DIR : FILETYPE.FILE);
    return ERRNO.OK;
  },
  [FN.path_filestat_get]: (fd: number, _flags: number, ptr: number, len: number, buf: number) => {
    const path = resolve(fd, ptr, len);
    if (!path) return ERRNO.BADF;
    const type = kindOf(path);
    if (!type) return ERRNO.NOENT;
    writeFilestat(buf, path, type);
    return ERRNO.OK;
  },
  [FN.path_open]: (...raw: (number | bigint)[]) => {
    const [dirfd, , ptr, len, oflags, , , fdflags, out] = raw.map(Number);
    const path = resolve(dirfd, ptr, len);
    if (!path) return ERRNO.BADF;
    let type = kindOf(path);
    if (type && oflags & OFLAGS.EXCL) return ERRNO.EXIST;
    if (!type) {
      if (!(oflags & OFLAGS.CREAT) || !dirs.has(parentOf(path))) return ERRNO.NOENT;
      files.set(path, { data: new Uint8Array(0), size: 0 });
      type = FILETYPE.FILE;
    }
    if (oflags & OFLAGS.DIRECTORY && type !== FILETYPE.DIR) return ERRNO.NOTDIR;
    if (type === FILETYPE.FILE && oflags & OFLAGS.TRUNC) files.get(path)!.size = 0;
    const fd = nextFd++;
    fds.set(fd, { path, dir: type === FILETYPE.DIR, pos: 0, append: (fdflags & FDFLAG_APPEND) !== 0 });
    view().setUint32(out, fd, true);
    return ERRNO.OK;
  },
  [FN.fd_close]: (fd: number) => (fd <= ROOT_FD || fds.delete(fd) ? ERRNO.OK : ERRNO.BADF),
  [FN.fd_read]: (fd: number, iovs: number, count: number, out: number) => {
    if (fd === 0) {
      view().setUint32(out, 0, true);
      return ERRNO.OK;
    }
    const descriptor = fds.get(fd);
    if (!descriptor) return ERRNO.BADF;
    if (descriptor.dir) return ERRNO.ISDIR;
    const file = files.get(descriptor.path)!;
    const mem = bytes();
    let total = 0;
    for (const [buf, len] of iovecs(iovs, count)) {
      const take = Math.max(0, Math.min(len, file.size - descriptor.pos));
      mem.set(file.data.subarray(descriptor.pos, descriptor.pos + take), buf);
      descriptor.pos += take;
      total += take;
      if (take < len) break;
    }
    view().setUint32(out, total, true);
    return ERRNO.OK;
  },
  [FN.fd_write]: (fd: number, iovs: number, count: number, out: number) => {
    let total = 0;
    if (fd === 1 || fd === 2) {
      for (const [buf, len] of iovecs(iovs, count)) {
        post({ kind: 'output', fd, text: new TextDecoder().decode(copyOut(buf, len)) });
        total += len;
      }
      view().setUint32(out, total, true);
      return ERRNO.OK;
    }
    const descriptor = fds.get(fd);
    if (!descriptor) return ERRNO.BADF;
    if (descriptor.dir) return ERRNO.ISDIR;
    const file = files.get(descriptor.path)!;
    if (descriptor.append) descriptor.pos = file.size;
    const mem = bytes();
    for (const [buf, len] of iovecs(iovs, count)) {
      reserve(file, descriptor.pos + len);
      file.data.set(mem.subarray(buf, buf + len), descriptor.pos);
      descriptor.pos += len;
      total += len;
      file.size = Math.max(file.size, descriptor.pos);
    }
    view().setUint32(out, total, true);
    return ERRNO.OK;
  },
  [FN.fd_seek]: (...raw: (number | bigint)[]) => {
    const [fd, offset, whence, out] = [Number(raw[0]), raw[1], Number(raw[2]), Number(raw[3])];
    const descriptor = fds.get(fd);
    if (!descriptor || descriptor.dir) return ERRNO.BADF;
    const base = whence === 0 ? 0 : whence === 1 ? descriptor.pos : files.get(descriptor.path)!.size;
    const pos = base + Number(offset);
    if (pos < 0) return ERRNO.INVAL;
    descriptor.pos = pos;
    view().setBigUint64(out, BigInt(pos), true);
    return ERRNO.OK;
  },
  [FN.fd_readdir]: (...raw: (number | bigint)[]) => {
    const [fd, buf, bufLen, cookie, out] = [
      Number(raw[0]),
      Number(raw[1]),
      Number(raw[2]),
      Number(raw[3]),
      Number(raw[4]),
    ];
    const descriptor = fds.get(fd);
    if (!descriptor || !descriptor.dir) return ERRNO.BADF;
    const entries = children(descriptor.path);
    const encoder = new TextEncoder();
    const mem = bytes();
    let used = 0;
    for (let i = cookie; i < entries.length && used < bufLen; i++) {
      const [name, type, path] = entries[i];
      const nameBytes = encoder.encode(name);
      const entry = new Uint8Array(24 + nameBytes.length);
      const ev = new DataView(entry.buffer);
      ev.setBigUint64(0, BigInt(i + 1), true);
      ev.setBigUint64(8, BigInt(inodeOf(path)), true);
      ev.setUint32(16, nameBytes.length, true);
      ev.setUint8(20, type);
      entry.set(nameBytes, 24);
      const take = Math.min(entry.length, bufLen - used);
      mem.set(entry.subarray(0, take), buf + used);
      used += take;
    }
    view().setUint32(out, used, true);
    return ERRNO.OK;
  },
  [FN.path_create_directory]: (fd: number, ptr: number, len: number) => {
    const path = resolve(fd, ptr, len);
    if (!path) return ERRNO.BADF;
    if (kindOf(path)) return ERRNO.EXIST;
    if (!dirs.has(parentOf(path))) return ERRNO.NOENT;
    dirs.add(path);
    return ERRNO.OK;
  },
  [FN.path_remove_directory]: (fd: number, ptr: number, len: number) => {
    const path = resolve(fd, ptr, len);
    if (!path) return ERRNO.BADF;
    if (!dirs.has(path)) return ERRNO.NOENT;
    if (children(path).length > 0) return ERRNO.NOTEMPTY;
    dirs.delete(path);
    return ERRNO.OK;
  },
  [FN.path_unlink_file]: (fd: number, ptr: number, len: number) => {
    const path = resolve(fd, ptr, len);
    if (!path) return ERRNO.BADF;
    if (dirs.has(path)) return ERRNO.ISDIR;
    return files.delete(path) ? ERRNO.OK : ERRNO.NOENT;
  },
  [FN.path_rename]: (fd: number, ptr: number, len: number, toFd: number, toPtr: number, toLen: number) => {
    const from = resolve(fd, ptr, len);
    const to = resolve(toFd, toPtr, toLen);
    if (!from || !to) return ERRNO.BADF;
    if (files.has(from)) {
      if (dirs.has(to)) return ERRNO.ISDIR;
      files.set(to, files.get(from)!);
      files.delete(from);
      return ERRNO.OK;
    }
    if (!dirs.has(from)) return ERRNO.NOENT;
    const moved = (path: string) => to + path.slice(from.length);
    for (const dir of [...dirs]) {
      if (dir === from || dir.startsWith(from + '/')) {
        dirs.delete(dir);
        dirs.add(moved(dir));
      }
    }
    for (const [path, file] of [...files]) {
      if (path.startsWith(from + '/')) {
        files.delete(path);
        files.set(moved(path), file);
      }
    }
    return ERRNO.OK;
  },
};

/** Аргументы i64 (смещения, права, cookie) остаются BigInt; остальные — i32. */
const WIDE = new Set<number>([FN.path_open, FN.fd_seek, FN.fd_readdir]);

function serve(channel: SharedArrayBuffer) {
  const ctl = new Int32Array(channel, 0, 4);
  const args = new BigInt64Array(channel, 16, 10);
  for (;;) {
    const state = Atomics.load(ctl, CTL.STATE);
    if (state !== STATE.REQUEST) {
      Atomics.wait(ctl, CTL.STATE, state);
      continue;
    }
    const fn = ctl[CTL.FN];
    if (fn === FN.STOP) {
      ctl[CTL.RET] = ERRNO.OK;
      Atomics.store(ctl, CTL.STATE, STATE.RESPONSE);
      Atomics.notify(ctl, CTL.STATE);
      return;
    }
    const handler = handlers[fn];
    let result: number;
    try {
      const values = Array.from(args);
      result = !handler
        ? ERRNO.NOSYS
        : WIDE.has(fn)
          ? (handler as WideHandler)(...values)
          : (handler as Handler)(...values.map((value) => Number(BigInt.asIntN(32, value))));
    } catch (error) {
      post({ kind: 'output', fd: 2, text: `kernel: call ${fn} failed: ${String(error)}\n` });
      result = ERRNO.INVAL;
    }
    ctl[CTL.RET] = result;
    Atomics.store(ctl, CTL.STATE, STATE.RESPONSE);
    Atomics.notify(ctl, CTL.STATE);
  }
}

self.onmessage = ({ data }: MessageEvent<KernelInit>) => {
  memory = data.memory;
  for (const dir of data.dirs) {
    for (let path = normalize(dir); path !== '/'; path = parentOf(path)) dirs.add(path);
  }
  for (const [path, content] of Object.entries(data.files))
    files.set(normalize(path), { data: content, size: content.length });
  fds.set(ROOT_FD, { path: '/', dir: true, pos: 0, append: false });
  post({ kind: 'kernel-ready' });
  serve(data.channel);
  const collected: Record<string, Uint8Array> = {};
  for (const [path, file] of files) {
    if (data.collect.some((prefix) => path.startsWith(prefix))) collected[path] = file.data.slice(0, file.size);
  }
  post({ kind: 'files', files: collected });
};
