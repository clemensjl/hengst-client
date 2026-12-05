import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, expect, test } from "vitest";
import { AlertDialog, AlertDialogContent, AlertDialogTitle } from "@/components/ui/alert-dialog";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Toaster } from "@/components/ui/sonner";

/* DESIGN.md 10.10: while a modal dialog is open, toasts take no pointer events (a click on the
   dialog's footer is never caught by a toast lying over it); they stay shown and announced. */

afterEach(() => {
  act(() => {
    toast.dismiss();
  });
  cleanup();
});

function toaster(): HTMLElement | null {
  return document.querySelector<HTMLElement>("[data-sonner-toaster]");
}

function Screen({ dialog, alert }: { dialog: boolean; alert: boolean }) {
  return (
    <>
      <Toaster />
      <Dialog open={dialog}>
        <DialogContent>
          <DialogTitle>Create instance</DialogTitle>
        </DialogContent>
      </Dialog>
      <AlertDialog open={alert}>
        <AlertDialogContent>
          <AlertDialogTitle>Delete Alpha?</AlertDialogTitle>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

test("toasts let pointer events through to an open dialog and stay shown", async () => {
  const { rerender } = render(<Screen dialog={false} alert={false} />);
  act(() => {
    toast.success("Alpha created");
  });
  await screen.findByText("Alpha created");
  // No dialog: a toast takes the pointer (hover pauses it).
  expect(toaster()?.style.pointerEvents).toBe("");

  rerender(<Screen dialog={true} alert={false} />);
  await screen.findByRole("dialog");
  expect(toaster()?.style.pointerEvents).toBe("none");
  // Still there and not faded: it is only passed through, not hidden.
  expect(screen.queryByText("Alpha created")).not.toBeNull();
  expect(toaster()?.style.opacity).toBe("");

  rerender(<Screen dialog={false} alert={false} />);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(toaster()?.style.pointerEvents).toBe("");
});

test("a confirmation counts as a modal dialog too", async () => {
  const { rerender } = render(<Screen dialog={false} alert={true} />);
  await screen.findByRole("alertdialog");
  act(() => {
    toast.success("Beta created");
  });
  await screen.findByText("Beta created");
  expect(toaster()?.style.pointerEvents).toBe("none");

  // Two at once, one closes: a dialog is still open.
  rerender(<Screen dialog={true} alert={true} />);
  await screen.findByRole("dialog");
  rerender(<Screen dialog={true} alert={false} />);
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(toaster()?.style.pointerEvents).toBe("none");

  rerender(<Screen dialog={false} alert={false} />);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(toaster()?.style.pointerEvents).toBe("");
});
