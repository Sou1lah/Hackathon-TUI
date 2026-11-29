'use client';

import { useEffect, useState, useCallback } from 'react';
import styles from './admin.module.css';

type Member = { name: string; github: string };
type Team = {
  id: number;
  name: string;
  repo: string;
  members: Member[];
  seat: string | null;
  project?: string;
};
type Config = {
  event: string;
  start: string;
  deadline: string;
  theme: string;
  teams: Team[];
};

type RowState = {
  inputValue: string;
  status: 'idle' | 'saving' | 'ok' | 'error';
  errorMsg?: string;
};

export default function AdminPage() {
  const [token, setToken] = useState<string | null>(null);
  const [tokenInput, setTokenInput] = useState('');
  const [config, setConfig] = useState<Config | null>(null);
  const [rows, setRows] = useState<Record<number, RowState>>({});
  const [fetchError, setFetchError] = useState('');
  const [savingAll, setSavingAll] = useState(false);

  // Check localStorage for token on mount
  useEffect(() => {
    const stored = typeof window !== 'undefined' ? localStorage.getItem('admin_token') : null;
    setToken(stored);
  }, []);

  const fetchTeams = useCallback(async () => {
    if (!token) return;
    try {
      const res = await fetch('/api/teams');
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data: Config = await res.json();
      setConfig(data);
      // Initialize row states
      setRows((prev) => {
        const next: Record<number, RowState> = {};
        data.teams.forEach((t) => {
          next[t.id] = prev[t.id] ?? { inputValue: t.repo ?? '', status: 'idle' };
          if (!(t.id in prev)) {
            next[t.id] = { inputValue: t.repo ?? '', status: 'idle' };
          }
        });
        return next;
      });
    } catch (e) {
      setFetchError('Failed to load teams.');
      console.error(e);
    }
  }, [token]);

  useEffect(() => {
    if (token) fetchTeams();
  }, [token, fetchTeams]);

  const handleLogin = (e: React.FormEvent) => {
    e.preventDefault();
    const t = tokenInput.trim();
    if (!t) return;
    localStorage.setItem('admin_token', t);
    setToken(t);
  };

  const handleLogout = () => {
    localStorage.removeItem('admin_token');
    setToken(null);
    setConfig(null);
  };

  const saveTeam = useCallback(
    async (teamId: number) => {
      if (!token) return;
      const repo = rows[teamId]?.inputValue ?? '';
      if (repo !== '' && !repo.startsWith('http://') && !repo.startsWith('https://')) {
        setRows((prev) => ({
          ...prev,
          [teamId]: { ...prev[teamId], status: 'error', errorMsg: 'Invalid URL' },
        }));
        return;
      }
      setRows((prev) => ({ ...prev, [teamId]: { ...prev[teamId], status: 'saving' } }));
      try {
        const res = await fetch(`/api/teams/${teamId}`, {
          method: 'PATCH',
          headers: {
            'Content-Type': 'application/json',
            Authorization: `Bearer ${token}`,
          },
          body: JSON.stringify({ repo }),
        });
        if (res.status === 401) {
          setRows((prev) => ({
            ...prev,
            [teamId]: { ...prev[teamId], status: 'error', errorMsg: 'Unauthorized' },
          }));
          return;
        }
        if (!res.ok) {
          const data = await res.json().catch(() => ({}));
          throw new Error(data.error ?? `HTTP ${res.status}`);
        }
        setRows((prev) => ({ ...prev, [teamId]: { ...prev[teamId], status: 'ok' } }));
        // Reset to idle after 2 seconds
        setTimeout(() => {
          setRows((prev) => ({ ...prev, [teamId]: { ...prev[teamId], status: 'idle' } }));
        }, 2000);
      } catch (err: unknown) {
        const msg = err instanceof Error ? err.message : 'Unknown error';
        setRows((prev) => ({
          ...prev,
          [teamId]: { ...prev[teamId], status: 'error', errorMsg: msg },
        }));
      }
    },
    [token, rows]
  );

  const saveAll = useCallback(async () => {
    if (!config) return;
    setSavingAll(true);
    await Promise.all(config.teams.map((t) => saveTeam(t.id)));
    setSavingAll(false);
  }, [config, saveTeam]);

  // Password screen
  if (!token) {
    return (
      <div className={styles.loginOverlay}>
        <form onSubmit={handleLogin} className={styles.loginBox}>
          <h1 className={styles.loginTitle}>Admin Access</h1>
          <p className={styles.loginSub}>Enter your admin token to continue.</p>
          <input
            type="password"
            className={styles.loginInput}
            placeholder="Admin token"
            value={tokenInput}
            onChange={(e) => setTokenInput(e.target.value)}
            autoFocus
          />
          <button type="submit" className={styles.loginBtn}>
            Login
          </button>
        </form>
      </div>
    );
  }

  if (fetchError) {
    return (
      <div className={styles.main}>
        <div className={styles.errorMsg}>{fetchError}</div>
      </div>
    );
  }

  if (!config) {
    return (
      <div className={styles.main}>
        <div className={styles.loading}>Loading…</div>
      </div>
    );
  }

  return (
    <div className={styles.main}>
      <div className={styles.header}>
        <div>
          <h1 className={styles.title}>Admin — Repo Manager</h1>
          <p className={styles.eventName}>{config.event}</p>
        </div>
        <div className={styles.headerActions}>
          <button
            className={styles.saveAllBtn}
            onClick={saveAll}
            disabled={savingAll}
          >
            {savingAll ? 'Saving…' : 'Save All'}
          </button>
          <a href="/" className={styles.backLink}>← Dashboard</a>
          <button onClick={handleLogout} className={styles.logoutBtn}>
            Logout
          </button>
        </div>
      </div>

      <div className={styles.tableWrapper}>
        <table className={styles.table}>
          <thead>
            <tr>
              <th className={styles.th}>Team</th>
              <th className={styles.th}>Leader</th>
              <th className={styles.th}>Current Repo</th>
              <th className={styles.th}>New Repo URL</th>
              <th className={styles.th}>Action</th>
            </tr>
          </thead>
          <tbody>
            {config.teams.map((team) => {
              const row = rows[team.id] ?? { inputValue: team.repo ?? '', status: 'idle' };
              const leader = team.members?.[0];
              return (
                <tr key={team.id} className={styles.tr}>
                  <td className={styles.td}>
                    <span className={styles.teamName}>{team.name}</span>
                    {team.seat && <span className={styles.seat}>{team.seat}</span>}
                  </td>
                  <td className={styles.td}>
                    {leader ? (
                      <span className={styles.leaderName}>
                        👑 {leader.name}
                      </span>
                    ) : (
                      <span className={styles.dash}>—</span>
                    )}
                  </td>
                  <td className={styles.td}>
                    {team.repo ? (
                      <a
                        href={team.repo}
                        target="_blank"
                        rel="noopener noreferrer"
                        className={styles.repoLink}
                      >
                        {team.repo.replace(/^https?:\/\//, '').slice(0, 40)}
                        {team.repo.replace(/^https?:\/\//, '').length > 40 ? '…' : ''}
                      </a>
                    ) : (
                      <span className={styles.dash}>—</span>
                    )}
                  </td>
                  <td className={styles.td}>
                    <input
                      type="url"
                      className={styles.urlInput}
                      placeholder="https://github.com/..."
                      value={row.inputValue}
                      onChange={(e) =>
                        setRows((prev) => ({
                          ...prev,
                          [team.id]: { ...prev[team.id], inputValue: e.target.value, status: 'idle' },
                        }))
                      }
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') saveTeam(team.id);
                      }}
                      disabled={row.status === 'saving'}
                    />
                    {row.status === 'error' && (
                      <div className={styles.inlineError}>{row.errorMsg}</div>
                    )}
                  </td>
                  <td className={styles.td}>
                    <button
                      className={styles.saveBtn}
                      onClick={() => saveTeam(team.id)}
                      disabled={row.status === 'saving'}
                    >
                      {row.status === 'saving' ? (
                        <span className={styles.spinner} />
                      ) : row.status === 'ok' ? (
                        '✓'
                      ) : row.status === 'error' ? (
                        '✗'
                      ) : (
                        'Save'
                      )}
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
