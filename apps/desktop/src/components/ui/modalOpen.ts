import { useEffect, useSyncExternalStore } from "react";

/* DESIGN.md 10.10: while a modal dialog is open, toasts take no pointer events. The dialogs count
   themselves here: a mark inside their popup, which is mounted only while the dialog is shown. */

let open = 0;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Rendered inside a dialog's popup: the dialog counts as open while the mark is mounted. */
export function ModalMark(): null {
  useEffect(() => {
    open += 1;
    emit();
    return () => {
      open -= 1;
      emit();
    };
  }, []);
  return null;
}

/** Whether a modal dialog (dialog or confirmation) is open. */
export function useModalOpen(): boolean {
  return useSyncExternalStore(subscribe, () => open > 0);
}
