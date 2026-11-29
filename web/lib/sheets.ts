import { execFile } from 'child_process';

const PYTHON_SCRIPT = '/home/wael/Projects/bithack/sheets-sync.py';

export async function syncRepoToSheet(teamId: number, repo: string): Promise<void> {
  const sheetId = process.env.SHEET_ID;
  const credentialsPath = process.env.GOOGLE_CREDENTIALS_PATH;

  if (!sheetId) {
    console.warn('[sheets-sync] SHEET_ID not set — skipping Google Sheets sync');
    return;
  }

  return new Promise((resolve) => {
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      SHEET_ID: sheetId,
      GOOGLE_CREDENTIALS_PATH: credentialsPath ?? '',
    };

    execFile(
      'python3',
      [PYTHON_SCRIPT, String(teamId), repo],
      { env },
      (error, stdout, stderr) => {
        if (error) {
          console.error('[sheets-sync] Error:', error.message);
          if (stderr) console.error('[sheets-sync] stderr:', stderr);
        } else {
          if (stdout) console.log('[sheets-sync]', stdout.trim());
        }
        resolve();
      }
    );
  });
}
