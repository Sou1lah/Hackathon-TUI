import { NextRequest, NextResponse } from 'next/server';
import { writeTeamRepo } from '@/lib/teams';
import { syncRepoToSheet } from '@/lib/sheets';

export async function PATCH(
  request: NextRequest,
  { params }: { params: Promise<{ id: string }> }
) {
  // Auth check
  const authHeader = request.headers.get('Authorization');
  const adminSecret = process.env.ADMIN_SECRET;
  if (!authHeader || authHeader !== `Bearer ${adminSecret}`) {
    return NextResponse.json({ error: 'Unauthorized' }, { status: 401 });
  }

  const { id } = await params;
  const teamId = parseInt(id, 10);
  if (isNaN(teamId)) {
    return NextResponse.json({ error: 'Invalid team id' }, { status: 400 });
  }

  let body: { repo?: string };
  try {
    body = await request.json();
  } catch {
    return NextResponse.json({ error: 'Invalid JSON body' }, { status: 400 });
  }

  const repo = body.repo ?? '';
  if (repo !== '' && !repo.startsWith('http://') && !repo.startsWith('https://')) {
    return NextResponse.json(
      { error: 'repo must be empty or a valid http/https URL' },
      { status: 400 }
    );
  }

  try {
    await writeTeamRepo(teamId, repo);
  } catch (err) {
    console.error('[PATCH /api/teams/:id] writeTeamRepo error:', err);
    return NextResponse.json({ error: 'Failed to update team' }, { status: 500 });
  }

  // Fire-and-forget sheets sync
  syncRepoToSheet(teamId, repo).catch((err) => {
    console.error('[PATCH /api/teams/:id] syncRepoToSheet error:', err);
  });

  return NextResponse.json({ ok: true }, { status: 200 });
}
