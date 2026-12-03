import type { ErrorDto } from "./bindings/ErrorDto";
import { IpcError } from "./client";

/** The backend's error of a rejection; anything else becomes `internal` with its text as detail. */
export function errorOf(e: unknown): ErrorDto {
  if (e instanceof IpcError) return e.dto;
  return { code: "internal", params: {}, action: null, detail: String(e) };
}
