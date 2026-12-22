import { CTL, FN, STATE } from './channel';
import { collectFiles, dispatch, mount, type KernelInit as FilesInit } from './filesystem';

export interface KernelInit extends FilesInit {
  channel: SharedArrayBuffer;
}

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
      ctl[CTL.RET] = 0;
      Atomics.store(ctl, CTL.STATE, STATE.RESPONSE);
      Atomics.notify(ctl, CTL.STATE);
      return;
    }
    ctl[CTL.RET] = dispatch(fn, ...args);
    Atomics.store(ctl, CTL.STATE, STATE.RESPONSE);
    Atomics.notify(ctl, CTL.STATE);
  }
}

self.onmessage = ({ data }: MessageEvent<KernelInit>) => {
  mount(data);
  postMessage({ kind: 'kernel-ready' });
  serve(data.channel);
  collectFiles(data);
};
