import type { CalibrationInfo } from '@/api/types';
import { locale } from './index';

// The server includes its original Russian instructions in the download.
export function calibrationGuide(info: CalibrationInfo): string {
  if (locale() === 'ru') return info.instructions;
  const changes = info.changesSliced ?? info.changesExpected;
  return [
    '# AMS filament change calibration',
    'Print both test files using the same printer, PLA spools, AMS slots and calibration settings. The files use your project settings. Allow the printer to cool for 15 minutes before each print.',
    '1. Print `calib_A.3mf` in one color. Record the time you press Print and the time you get the completion notification (HH:MM).',
    '2. Remove the test part and allow the printer to cool.',
    '3. Print `calib_B.3mf` with ' + changes + ' filament changes. Record the same two times.',
    '## Calculate the correction',
    'Enter all four times below. If a print finished after midnight, enter the clock time as usual.',
    'Test A measures the baseline overhead. We subtract it from the extra time in B, divide by the number of changes, then add the change time already included by the slicer.',
    'Check your entries if the extra time per change is negative or exceeds 200 seconds.',
    info.source === 'model' ? 'These estimates use model geometry. The change count is from the project, not verified in G-code.' : '',
  ].join('\n\n');
}
