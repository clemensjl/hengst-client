import { create } from "zustand";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { PackPreviewDto } from "@/ipc/bindings/PackPreviewDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";

interface PackState {
  /** The Windows file dialog is open (in Rust) or the chosen file is being read. */
  choosing: boolean;
  /** Choosing or reading the file failed; shown where "Import modpack" is. */
  chooseError: ErrorDto | null;
  /** The pack to import: the import dialog shows while it is set. */
  preview: PackPreviewDto | null;
  /** Opens the file dialog; a second call while one is open does nothing. */
  choose: () => Promise<void>;
  /** The dialog closed. `used`: the import started, so the preview is gone in the backend too. */
  closePreview: (used: boolean) => void;
  dismissChooseError: () => void;
}

// Before the first await: a double click opens one dialog.
let opening = false;

export const usePacks = create<PackState>()((set, get) => ({
  choosing: false,
  chooseError: null,
  preview: null,

  choose: async () => {
    if (opening || get().preview) return;
    opening = true;
    set({ choosing: true, chooseError: null });
    try {
      const answer = await api.packChoose();
      if (answer.kind === "preview") set({ preview: answer.preview });
    } catch (e) {
      set({ chooseError: errorOf(e) });
    } finally {
      opening = false;
      set({ choosing: false });
    }
  },

  closePreview: (used) => {
    const p = get().preview;
    // A preview the user did not import is forgotten in the backend too.
    if (p && !used) void api.packDiscard(p.previewId).catch(() => {});
    set({ preview: null });
  },

  dismissChooseError: () => set({ chooseError: null }),
}));
