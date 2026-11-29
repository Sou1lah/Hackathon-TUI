import fs from 'fs/promises';
import path from 'path';

export type Member = { name: string; github: string };
export type Team = {
  id: number;
  name: string;
  repo: string;
  members: Member[];
  seat: string | null;
  project?: string;
};
export type Config = {
  event: string;
  start: string;
  deadline: string;
  theme: string;
  teams: Team[];
  rules: string[];
};

const PROJECT_ROOT = path.join(process.cwd(), '..');

export function getTeamsFilePath(): string {
  const activeEventFile = path.join(PROJECT_ROOT, '.active-event');
  let slug = '';
  try {
    // synchronous read for path resolution
    const { readFileSync } = require('fs');
    slug = readFileSync(activeEventFile, 'utf-8').trim();
  } catch {
    // no active event file
  }
  if (slug) {
    return path.join(PROJECT_ROOT, 'events', slug, 'teams.json');
  }
  return path.join(PROJECT_ROOT, 'teams.json');
}

export async function readTeams(): Promise<Config> {
  const filePath = getTeamsFilePath();
  const raw = await fs.readFile(filePath, 'utf-8');
  return JSON.parse(raw) as Config;
}

export async function writeTeamRepo(teamId: number, repo: string): Promise<void> {
  const filePath = getTeamsFilePath();
  const raw = await fs.readFile(filePath, 'utf-8');
  const config = JSON.parse(raw) as Config;
  const team = config.teams.find((t) => t.id === teamId);
  if (!team) {
    throw new Error(`Team with id ${teamId} not found`);
  }
  team.repo = repo;
  await fs.writeFile(filePath, JSON.stringify(config, null, 2), 'utf-8');
}
