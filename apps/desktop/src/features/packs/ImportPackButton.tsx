import { Component, lazy, Suspense, type ReactNode } from "react";
import { usePacks } from "./packStore";

// "Import modpack" is the item "Modpack file (.mrpack)…" of the Import menu
// (`features/import/ImportMenu.tsx`, DESIGN.md 11.1).

/** The dialog and its errors are their own chunk; asked for when the instances view shows. */
const Host = lazy(() => import("./ImportPackDialog").then((m) => ({ default: m.ImportPackHost })));

/** A chunk that cannot be loaded leaves the view as it is (the preview is dropped). */
class Boundary extends Component<{ children: ReactNode }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch() {
    usePacks.getState().closePreview(false);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Renders nothing until there is a refused file or a preview to show. */
export function LazyImportPackHost() {
  const wanted = usePacks((s) => s.preview !== null || s.chooseError !== null);
  if (!wanted) return null;
  return (
    <Boundary>
      <Suspense fallback={null}>
        <Host />
      </Suspense>
    </Boundary>
  );
}
