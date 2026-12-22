/** Версия и коммит сборки (vite.config.ts → define). */
declare const __GOAT_BUILD__: { version: string; commit: string };
declare const __PRINTER_BRANDS__: [string, number][];
declare const __PRINTER_ROWS__: PrinterDirectoryEntry[];
type PrinterDirectoryEntry = {
  name: string;
  vendor: string;
  width: number;
  depth: number;
  margin: number;
  exclusions: number;
  purge: number;
  round: boolean;
  preview: boolean;
  tested: boolean;
  path: string;
};
