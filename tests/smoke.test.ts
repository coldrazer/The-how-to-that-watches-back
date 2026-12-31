import { afterEach, describe, expect, it } from "vitest";
import { GET } from "@/app/api/health/route";

const FLAG_KEYS = ["LIVE_ENABLED", "DUPLEX_ENABLED", "TEACH_ENABLED"] as const;

describe("GET /api/health", () => {
  const originalEnv: Partial<Record<(typeof FLAG_KEYS)[number], string | undefined>> = {};

  for (const key of FLAG_KEYS) {
    originalEnv[key] = process.env[key];
  }

  afterEach(() => {
    for (const key of FLAG_KEYS) {
      if (originalEnv[key] === undefined) {
        delete process.env[key];
      } else {
        process.env[key] = originalEnv[key];
      }
    }
  });

  it("returns all flags false when env vars are unset", async () => {
    delete process.env.LIVE_ENABLED;
    delete process.env.DUPLEX_ENABLED;
    delete process.env.TEACH_ENABLED;

    const response = await GET();
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      live: false,
      duplex: false,
      teach: false,
    });
  });

  it('enables flags only when set to "true"', async () => {
    process.env.LIVE_ENABLED = "true";
    process.env.DUPLEX_ENABLED = "1";
    process.env.TEACH_ENABLED = "true";

    const response = await GET();
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      live: true,
      duplex: false,
      teach: true,
    });
  });
});
