import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { translate, useLanguage } from '@pos/i18n';
import { isText, texts } from './texts';

// The same shapes as in core/src/engine.rs and core/src/settings.rs.

export type PrinterState =
  | 'ready'
  | 'unknown'
  | 'paper_out'
  | 'cover_open'
  | 'trouble'
  | 'offline';
export type Connection = { kind: 'network'; host: string; port: number } | { kind: 'screen' };
export type PrinterSettings = {
  id: string;
  name: string;
  paperDots: number;
  connection: Connection;
};
export type Printer = PrinterSettings & { state: PrinterState | null; waiting: number };
export type Outcome = 'printed' | 'failed' | 'part_way';
export type Job = {
  id: string;
  at: string;
  orderNumber: number;
  table: string;
  isTakeaway: boolean;
  kind: 'order' | 'change' | 'void' | 'test' | null;
  station: string;
  printer: string;
  outcome: Outcome | null;
  state: PrinterState | null;
  isCopy: boolean;
  isDuplicate: boolean;
  isBackup: boolean;
};
export type Snapshot = {
  isConnected: boolean;
  server: string;
  outlet: string;
  line: 'connecting' | 'online' | 'sleeping' | 'offline';
  light: 'green' | 'amber' | 'red';
  printers: Printer[];
  lastPrinted: Job | null;
  needsUpdate: boolean;
};
export type Alert = { printer: string; job: Job };
export type Approval = { staffId: string; pin: string };
export type Manager = { id: string; name: string };

export const core = {
  connect: (address: string, code: string, name: string) =>
    invoke<void>('connect', { address, code, name }),
  managers: () => invoke<Manager[]>('managers'),
  addPrinter: (printer: PrinterSettings, approval: Approval) =>
    invoke<void>('add_printer', { printer, approval }),
  editPrinter: (printer: PrinterSettings) => invoke<void>('edit_printer', { printer }),
  removePrinter: (id: string, approval: Approval) =>
    invoke<void>('remove_printer', { id, approval }),
  disconnect: (approval: Approval) => invoke<void>('disconnect', { approval }),
  testPrint: (id: string) => invoke<string>('test_print', { id }),
  findPrinters: () => invoke<string[]>('find_printers'),
  printAgain: (id: string) => invoke<void>('print_again', { id }),
  preview: (id: string) => invoke<string | null>('preview', { id }),
  setTrayWords: (tooltip: string, open: string, quit: string) =>
    invoke<void>('set_tray_words', { tooltip, open, quit }),
};

/** Fresh again after every change in the core. */
function useFresh<Value>(command: string): Value | null {
  const [value, setValue] = useState<Value | null>(null);
  useEffect(() => {
    let isOver = false;
    const look = () =>
      void invoke<Value>(command).then((fresh) => {
        if (!isOver) setValue(fresh);
      });
    const listening = listen('changed', look);
    // After the listener is there, so nothing falls in between.
    void listening.then(look);
    return () => {
      isOver = true;
      void listening.then((stop) => stop());
    };
  }, [command]);
  return value;
}
export const useSnapshot = () => useFresh<Snapshot>('snapshot');
export const useJobs = () => useFresh<Job[]>('jobs');

/** What the core's code means, in the language of this window. */
export function problemText(error: unknown): string {
  const { code = '', triesLeft } = (error ?? {}) as { code?: string; triesLeft?: number };
  const key = `problem_${code}`;
  const { language } = useLanguage.getState();
  return translate(texts, language, isText(key) ? key : 'problem_other', {
    count: triesLeft ?? 0,
  });
}

/** Runs one thing at a time and keeps what went wrong. */
export function useAction() {
  const [isBusy, setIsBusy] = useState(false);
  const [problem, setProblem] = useState('');
  async function run(action: () => Promise<unknown>, onDone?: () => void) {
    setIsBusy(true);
    setProblem('');
    try {
      await action();
      onDone?.();
    } catch (error) {
      setProblem(problemText(error));
    } finally {
      setIsBusy(false);
    }
  }
  return { isBusy, problem, run, clear: () => setProblem('') };
}
