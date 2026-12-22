import { kernelCaller } from './channel';
import { runMain, runPooled, type ThreadInit } from './program';

self.onmessage = ({ data }: MessageEvent<ThreadInit>) => {
  const call = kernelCaller(data.channel);
  if (data.role === 'main') runMain(data, call);
  else runPooled(data, call);
};
