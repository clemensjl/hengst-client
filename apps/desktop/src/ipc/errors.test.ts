import { describe, expect, it } from "vitest";
import { IpcError } from "./client";
import { errorOf } from "./errors";

describe("errorOf", () => {
  it("keeps the backend's error and wraps anything else as internal", () => {
    const dto = { code: "busy", params: {}, action: null, detail: "d" } as const;
    expect(errorOf(new IpcError(dto))).toBe(dto);
    expect(errorOf(new Error("boom"))).toEqual({
      code: "internal",
      params: {},
      action: null,
      detail: "Error: boom",
    });
  });
});
