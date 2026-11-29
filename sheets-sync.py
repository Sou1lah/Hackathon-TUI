#!/usr/bin/env python3
"""
Usage: sheets-sync.py <team_id> <repo_url>
Env:   SHEET_ID, GOOGLE_CREDENTIALS_PATH

Finds the row in the Google Sheet where column A (Team ID) matches team_id,
then writes repo_url to column E (Repo Link) of that row.

If column A contains a team name instead of ID, it falls back to matching
by reading teams.json and looking up the team name.

Sheet format expected (row 1 = headers):
  A: Team ID  B: Team Name  C: Leader Name  D: Leader Phone  E: Repo Link  F: Status
"""
import sys, os, json, pathlib


def main():
    if len(sys.argv) < 3:
        print("Usage: sheets-sync.py <team_id> <repo_url>", file=sys.stderr)
        sys.exit(1)

    team_id = int(sys.argv[1])
    repo_url = sys.argv[2]
    sheet_id = os.environ.get("SHEET_ID", "")
    creds_path = os.environ.get("GOOGLE_CREDENTIALS_PATH", "")

    if not sheet_id:
        print("SHEET_ID not set, skipping Google Sheets sync", file=sys.stderr)
        sys.exit(0)

    if not creds_path or not pathlib.Path(creds_path).exists():
        print(f"Credentials file not found: {creds_path}", file=sys.stderr)
        sys.exit(1)

    try:
        from google.oauth2 import service_account
        from googleapiclient.discovery import build
    except ImportError:
        print(
            "Missing: pip install google-auth google-auth-httplib2 google-api-python-client",
            file=sys.stderr,
        )
        sys.exit(1)

    SCOPES = ["https://www.googleapis.com/auth/spreadsheets"]
    creds = service_account.Credentials.from_service_account_file(
        creds_path, scopes=SCOPES
    )
    service = build("sheets", "v4", credentials=creds)
    sheet = service.spreadsheets()

    # Read column A to find the right row
    result = sheet.values().get(spreadsheetId=sheet_id, range="A:A").execute()
    values = result.get("values", [])

    target_row = None
    for i, row in enumerate(values):
        if i == 0:
            continue  # skip header
        if row and str(row[0]).strip() == str(team_id):
            target_row = i + 1  # 1-indexed
            break

    if target_row is None:
        # Fallback: try matching by team name from teams.json
        script_dir = pathlib.Path(__file__).parent
        # Try active event first
        active_event_file = script_dir / ".active-event"
        teams_file = script_dir / "teams.json"
        if active_event_file.exists():
            slug = active_event_file.read_text().strip()
            candidate = script_dir / "events" / slug / "teams.json"
            if candidate.exists():
                teams_file = candidate

        config = json.loads(teams_file.read_text())
        team = next((t for t in config["teams"] if t["id"] == team_id), None)
        if team:
            for i, row in enumerate(values):
                if i == 0:
                    continue
                if row and str(row[0]).strip().lower() == team["name"].lower():
                    target_row = i + 1
                    break

    if target_row is None:
        print(f"Team ID {team_id} not found in sheet column A", file=sys.stderr)
        sys.exit(1)

    # Write to column E
    sheet.values().update(
        spreadsheetId=sheet_id,
        range=f"E{target_row}",
        valueInputOption="RAW",
        body={"values": [[repo_url]]},
    ).execute()

    print(f"Updated row {target_row} column E with: {repo_url}")


if __name__ == "__main__":
    main()
