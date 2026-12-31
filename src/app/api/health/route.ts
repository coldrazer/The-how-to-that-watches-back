import { NextResponse } from "next/server";

export const dynamic = "force-dynamic";

export type HealthResponse = {
  live: boolean;
  duplex: boolean;
  teach: boolean;
};

export async function GET(): Promise<NextResponse<HealthResponse>> {
  return NextResponse.json(
    {
      live: process.env.LIVE_ENABLED === "true",
      duplex: process.env.DUPLEX_ENABLED === "true",
      teach: process.env.TEACH_ENABLED === "true",
    },
    {
      headers: {
        "Cache-Control": "no-store",
      },
    },
  );
}
