import { create } from "zustand";

interface ImportState {
  /** The dialog "Import from another launcher" is wanted open. */
  open: boolean;
  openDialog: () => void;
  close: () => void;
}

export const useImports = create<ImportState>()((set) => ({
  open: false,
  openDialog: () => set({ open: true }),
  close: () => set({ open: false }),
}));
