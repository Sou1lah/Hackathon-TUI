import { NextResponse } from 'next/server';
import { readTeams } from '@/lib/teams';

export async function GET() {
  try {
    const config = await readTeams();
    return NextResponse.json(config, { status: 200 });
  } catch (err) {
    console.error('[GET /api/teams]', err);
    return NextResponse.json({ error: 'Failed to read teams' }, { status: 500 });
  }
}
